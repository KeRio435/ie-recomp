//! Local WebSocket tunnel for IE1 online play (roadmap 5.2).
//!
//! The DS engine speaks RFC 6455 itself but has no TLS: it accepts `ws://` only to a loopback
//! host and expects the launcher to carry the connection to the real `wss://` server (engine
//! `docs/online/IE1-PROTOCOL.md`, section 2, « local launcher TLS proxy »). This module listens on
//! `127.0.0.1:<free port>`, takes the game's HTTP upgrade request for the gateway path only,
//! rewrites its `Host` for the server, opens the TLS connection (rustls, the system's root
//! certificates, the same as the launcher's HTTPS requests) and then copies bytes both ways until
//! one side closes. The one-time ticket travels inside the WebSocket and is never read here.
//!
//! It also answers the game's ticket refresh itself (`GET /v1/online/ticket-refresh`, engine
//! `docs/online/IE1-RECONNECT.md`): after a drop, the game asks for a new one-time ticket with the
//! per-launch key it was given (`NTR_ONLINE_TICKET_KEY`), and the launcher, which holds the
//! account, gets it from the server. Neither the key nor a ticket is ever logged.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_HEAD_BYTES: usize = 8 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);

/// The path the game asks a new ticket on; never forwarded to the server.
pub const TICKET_REFRESH_PATH: &str = "/v1/online/ticket-refresh";
/// At most one ticket refresh per this interval (the game asks far less often).
const TICKET_REFRESH_INTERVAL: Duration = Duration::from_secs(1);

/// What the tunnel answers a ticket refresh with: the server's status and JSON body as they are,
/// or that the account is gone (`401`), or that the server cannot be reached (`503`).
pub use crate::account::TicketRefresh;

/// The game's ticket refresh: the per-launch key and how to get a ticket from the server.
#[derive(Clone)]
pub struct TicketRefresher {
    key: Arc<str>,
    fetch: Arc<dyn Fn() -> TicketRefresh + Send + Sync>,
    last: Arc<Mutex<Option<Instant>>>,
}

impl TicketRefresher {
    /// A refresher with a fresh random key (32 bytes from the system, in hex).
    pub fn new(fetch: impl Fn() -> TicketRefresh + Send + Sync + 'static) -> Self {
        use rand_core06::{OsRng, RngCore};
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let key: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        bytes.fill(0);
        Self::with_key(key, fetch)
    }

    fn with_key(key: String, fetch: impl Fn() -> TicketRefresh + Send + Sync + 'static) -> Self {
        Self { key: key.into(), fetch: Arc::new(fetch), last: Arc::new(Mutex::new(None)) }
    }

    /// The key given to the game (`NTR_ONLINE_TICKET_KEY`).
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl std::fmt::Debug for TicketRefresher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TicketRefresher { key: <hidden> }")
    }
}

/// Compares two secrets in a time that does not depend on where they differ.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The `Authorization: Bearer` value of a request head, if any.
fn bearer_of(head: &str) -> Option<&str> {
    head.split("\r\n").skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("authorization") {
            return None;
        }
        let value = value.trim();
        let (scheme, token) = value.split_once(' ')?;
        scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
    })
}

fn reason_of(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

/// A complete HTTP answer with a JSON body (empty body: no content type).
fn http_answer(status: u16, body: &[u8], extra: &str) -> Vec<u8> {
    let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    let mut out = format!(
        "HTTP/1.1 {status} {}\r\n{kind}{extra}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        reason_of(status),
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// The answer to a ticket-refresh request head (the caller already checked its path).
pub fn answer_ticket_refresh(head: &[u8], refresher: &TicketRefresher) -> Vec<u8> {
    let text = std::str::from_utf8(head).unwrap_or("");
    if !text.starts_with("GET ") {
        return http_answer(405, b"", "Allow: GET\r\n");
    }
    let authorized = bearer_of(text).is_some_and(|k| same_secret(k.as_bytes(), refresher.key.as_bytes()));
    if !authorized {
        return http_answer(401, b"", "");
    }
    {
        let mut last = refresher.last.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if last.is_some_and(|t| now.duration_since(t) < TICKET_REFRESH_INTERVAL) {
            return http_answer(429, b"", "Retry-After: 1\r\n");
        }
        *last = Some(now);
    }
    match (refresher.fetch)() {
        TicketRefresh::Server { status, body } => http_answer(status, &body, ""),
        TicketRefresh::SignedOut => http_answer(401, b"", ""),
        TicketRefresh::Unavailable => http_answer(503, b"", ""),
    }
}

/// The path of a request head (without its query), if the request line is well formed.
fn path_of(head: &[u8]) -> Option<&str> {
    let line = std::str::from_utf8(head).ok()?.split("\r\n").next()?;
    let target = line.split(' ').nth(1)?;
    target.split('?').next()
}

/// Where the tunnel goes: the account server's host, its port, and whether it speaks TLS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstream {
    pub host: String,
    pub port: u16,
    pub tls: bool,
}

/// The server to reach, from the launcher's validated server address (`https://host[:port]`, or
/// `http://` on a loopback host for a local development server).
pub fn upstream_of(base_url: &str) -> Result<Upstream, String> {
    let url = reqwest::Url::parse(base_url.trim()).map_err(|e| e.to_string())?;
    let host = url.host_str().ok_or("server address without host")?.trim_matches(['[', ']']).to_string();
    let tls = match url.scheme() {
        "https" => true,
        "http" if is_loopback_host(&host) => false,
        other => return Err(format!("unsupported server scheme {other}")),
    };
    let port = url.port_or_known_default().ok_or("server address without port")?;
    Ok(Upstream { host, port, tls })
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// A running tunnel; stops listening when dropped (connections already open finish on their own
/// when the game closes them).
pub struct Tunnel {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Tunnel {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The address given to the game (`NTR_ONLINE_SERVER`).
    pub fn ws_url(&self, ws_path: &str) -> String {
        format!("ws://127.0.0.1:{}{}", self.port, ws_path)
    }

    /// The address the game asks a new ticket on (`NTR_ONLINE_TICKET_URL`).
    pub fn ticket_refresh_url(&self) -> String {
        format!("http://127.0.0.1:{}{}", self.port, TICKET_REFRESH_PATH)
    }

    pub fn stop(&self) {
        if !self.stop.swap(true, Ordering::SeqCst) {
            // Wakes the accept loop so it sees the flag.
            let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_millis(300));
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts the tunnel for the gateway path `ws_path` (`/v1/online/ws`), answering the game's
/// ticket refresh with `refresher` when given.
pub fn start(upstream: Upstream, ws_path: &str, refresher: Option<TicketRefresher>) -> io::Result<Tunnel> {
    if !ws_path.starts_with('/') || ws_path.contains(['\r', '\n', ' ']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad gateway path"));
    }
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_loop = stop.clone();
    let ws_path = ws_path.to_string();
    let upstream = Arc::new(upstream);
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            if stop_loop.load(Ordering::SeqCst) {
                break;
            }
            let Ok(game) = conn else { continue };
            if !game.peer_addr().is_ok_and(|a| a.ip().is_loopback()) {
                continue;
            }
            let (upstream, ws_path, refresher) = (upstream.clone(), ws_path.clone(), refresher.clone());
            std::thread::spawn(move || {
                if let Err(e) = handle(game, &upstream, &ws_path, refresher.as_ref()) {
                    eprintln!("[online] tunnel connection ended: {e}");
                }
            });
        }
    });
    Ok(Tunnel { port, stop })
}

/// Reads the game's HTTP request head (up to the blank line). Returns the head and any bytes
/// read past it.
fn read_head(game: &mut TcpStream) -> io::Result<(Vec<u8>, Vec<u8>)> {
    game.set_read_timeout(Some(HEAD_TIMEOUT))?;
    let mut data = Vec::with_capacity(1024);
    let mut buf = [0u8; 1024];
    loop {
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = data.split_off(end + 4);
            return Ok((data, rest));
        }
        if data.len() > MAX_HEAD_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "request head too large"));
        }
        let n = game.read(&mut buf)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "game closed before its request"));
        }
        data.extend_from_slice(&buf[..n]);
    }
}

/// The request for the server: the same request line and headers, with the server's `Host`.
/// Only `GET <ws_path>` (optionally with a query) is let through.
pub fn rewrite_head(head: &[u8], upstream: &Upstream, ws_path: &str) -> Result<Vec<u8>, &'static str> {
    let text = std::str::from_utf8(head).map_err(|_| "request head is not text")?;
    let mut lines = text.split("\r\n");
    let request_line = lines.next().ok_or("empty request")?;
    let mut parts = request_line.split(' ');
    let (method, target, version) = (parts.next(), parts.next(), parts.next());
    if method != Some("GET") || parts.next().is_some() || !version.is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err("not a WebSocket upgrade request");
    }
    let target = target.unwrap_or("");
    let path = target.split('?').next().unwrap_or("");
    if path != ws_path {
        return Err("only the online gateway goes through the tunnel");
    }
    let default_port = if upstream.tls { 443 } else { 80 };
    let host = if upstream.host.contains(':') { format!("[{}]", upstream.host) } else { upstream.host.clone() };
    let host = if upstream.port == default_port { host } else { format!("{host}:{}", upstream.port) };
    let mut out = format!("{request_line}\r\nHost: {host}\r\n");
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let name = line.split(':').next().unwrap_or("").trim();
        if name.eq_ignore_ascii_case("host") {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    Ok(out.into_bytes())
}

fn connect(upstream: &Upstream) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "server address not found");
    for addr in (upstream.host.as_str(), upstream.port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn handle(mut game: TcpStream, upstream: &Upstream, ws_path: &str, refresher: Option<&TicketRefresher>) -> io::Result<()> {
    let _ = game.set_nodelay(true);
    let (head, rest) = read_head(&mut game)?;
    if path_of(&head) == Some(TICKET_REFRESH_PATH) {
        let answer = match refresher {
            Some(r) => answer_ticket_refresh(&head, r),
            None => http_answer(404, b"", ""),
        };
        game.write_all(&answer)?;
        let _ = game.flush();
        let _ = game.shutdown(std::net::Shutdown::Both);
        return Ok(());
    }
    let request = match rewrite_head(&head, upstream, ws_path) {
        Ok(r) => r,
        Err(why) => {
            let _ = game.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return Err(io::Error::new(io::ErrorKind::InvalidData, why));
        }
    };
    let server = match connect(upstream) {
        Ok(s) => s,
        Err(e) => {
            let _ = game.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return Err(e);
        }
    };
    game.set_read_timeout(None)?;
    let mut first = request;
    first.extend_from_slice(&rest);
    if upstream.tls {
        pump_tls(game, server, &upstream.host, &first)
    } else {
        pump_plain(game, server, &first)
    }
}

fn pump_plain(game: TcpStream, mut server: TcpStream, first: &[u8]) -> io::Result<()> {
    server.write_all(first)?;
    let (mut game_r, mut server_w) = (game.try_clone()?, server.try_clone()?);
    let up = std::thread::spawn(move || {
        let _ = io::copy(&mut game_r, &mut server_w);
        let _ = server_w.shutdown(std::net::Shutdown::Write);
    });
    let (mut server_r, mut game_w) = (server, game);
    let _ = io::copy(&mut server_r, &mut game_w);
    let _ = game_w.shutdown(std::net::Shutdown::Both);
    let _ = up.join();
    Ok(())
}

fn tls_config() -> io::Result<Arc<rustls::ClientConfig>> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = rustls::RootCertStore::empty();
            let found = rustls_native_certs::load_native_certs();
            let (added, _) = roots.add_parsable_certificates(found.certs);
            if added == 0 {
                return Err("no root certificate found on this system".to_string());
            }
            // ring, as reqwest uses here (its post-quantum-ready successor needs aws-lc, a C build).
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map(|b| Arc::new(b.with_root_certificates(roots).with_no_client_auth()))
                .map_err(|e| e.to_string())
        })
        .clone()
        .map_err(io::Error::other)
}

fn would_block(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted)
}

/// Writes everything to a non-blocking socket, waiting while its buffer is full (10 s at most).
fn write_all_nb(out: &mut TcpStream, mut data: &[u8]) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !data.is_empty() {
        match out.write(data) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => data = &data[n..],
            Err(e) if would_block(&e) && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(1)),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// One thread drives both directions over non-blocking sockets (a rustls connection cannot be
/// shared between two threads).
fn pump_tls(mut game: TcpStream, mut sock: TcpStream, host: &str, first: &[u8]) -> io::Result<()> {
    let name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut conn = rustls::ClientConnection::new(tls_config()?, name).map_err(io::Error::other)?;
    sock.set_read_timeout(Some(CONNECT_TIMEOUT))?;
    sock.set_write_timeout(Some(CONNECT_TIMEOUT))?;
    while conn.is_handshaking() {
        conn.complete_io(&mut sock)?;
    }
    conn.writer().write_all(first)?;
    sock.set_read_timeout(None)?;
    sock.set_write_timeout(None)?;
    game.set_nonblocking(true)?;
    sock.set_nonblocking(true)?;
    let mut buf = vec![0u8; 16 * 1024];
    let mut game_open = true;
    loop {
        let mut idle = true;
        if game_open {
            match game.read(&mut buf) {
                Ok(0) => {
                    game_open = false;
                    conn.send_close_notify();
                }
                Ok(n) => {
                    conn.writer().write_all(&buf[..n])?;
                    idle = false;
                }
                Err(e) if would_block(&e) => {}
                Err(e) => return Err(e),
            }
        }
        while conn.wants_write() {
            match conn.write_tls(&mut sock) {
                Ok(_) => idle = false,
                Err(e) if would_block(&e) => break,
                Err(e) => return Err(e),
            }
        }
        if !game_open && !conn.wants_write() {
            return Ok(());
        }
        let mut server_eof = false;
        match conn.read_tls(&mut sock) {
            Ok(0) => server_eof = true,
            Ok(_) => idle = false,
            Err(e) if would_block(&e) => {}
            Err(e) => return Err(e),
        }
        conn.process_new_packets().map_err(io::Error::other)?;
        loop {
            match conn.reader().read(&mut buf) {
                Ok(0) => {
                    let _ = game.shutdown(std::net::Shutdown::Both);
                    return Ok(());
                }
                Ok(n) => {
                    write_all_nb(&mut game, &buf[..n])?;
                    idle = false;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    let _ = game.shutdown(std::net::Shutdown::Both);
                    return Err(e);
                }
            }
        }
        if server_eof {
            let _ = game.shutdown(std::net::Shutdown::Both);
            return Ok(());
        }
        if idle {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_from_server_address() {
        assert_eq!(
            upstream_of("https://api.example.org").unwrap(),
            Upstream { host: "api.example.org".into(), port: 443, tls: true }
        );
        assert_eq!(
            upstream_of("https://api.example.org:8443/").unwrap(),
            Upstream { host: "api.example.org".into(), port: 8443, tls: true }
        );
        assert_eq!(
            upstream_of("http://127.0.0.1:8080").unwrap(),
            Upstream { host: "127.0.0.1".into(), port: 8080, tls: false }
        );
        assert!(upstream_of("http://api.example.org").is_err(), "plaintext only to a loopback server");
        assert!(upstream_of("ftp://127.0.0.1").is_err());
    }

    #[test]
    fn head_rewrite_sets_the_server_host_and_refuses_other_paths() {
        let up = Upstream { host: "api.example.org".into(), port: 443, tls: true };
        let head = b"GET /v1/online/ws HTTP/1.1\r\nHost: 127.0.0.1:5000\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: abc\r\nSec-WebSocket-Version: 13\r\n\r\n";
        let out = String::from_utf8(rewrite_head(head, &up, "/v1/online/ws").unwrap()).unwrap();
        assert!(out.starts_with("GET /v1/online/ws HTTP/1.1\r\nHost: api.example.org\r\n"), "{out}");
        assert!(!out.contains("127.0.0.1"));
        assert!(out.contains("Sec-WebSocket-Key: abc\r\n"));
        assert!(out.ends_with("\r\n\r\n"));
        let dev = Upstream { host: "127.0.0.1".into(), port: 8080, tls: false };
        let out = String::from_utf8(rewrite_head(head, &dev, "/v1/online/ws").unwrap()).unwrap();
        assert!(out.contains("Host: 127.0.0.1:8080\r\n"));
        assert!(rewrite_head(b"GET /v1/me HTTP/1.1\r\nHost: x\r\n\r\n", &up, "/v1/online/ws").is_err());
        assert!(rewrite_head(b"POST /v1/online/ws HTTP/1.1\r\n\r\n", &up, "/v1/online/ws").is_err());
        assert!(rewrite_head(b"GET /v1/online/ws/../x HTTP/1.1\r\n\r\n", &up, "/v1/online/ws").is_err());
    }

    #[test]
    fn plain_tunnel_carries_bytes_both_ways_with_the_server_host() {
        // A stand-in for the server: checks the rewritten request, answers the upgrade, echoes.
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let server_port = server.local_addr().unwrap().port();
        let server_thread = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let (head, _) = read_head(&mut s).unwrap();
            let head = String::from_utf8(head).unwrap();
            assert!(head.contains(&format!("Host: 127.0.0.1:{server_port}\r\n")), "{head}");
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").unwrap();
            let mut buf = [0u8; 5];
            s.read_exact(&mut buf).unwrap();
            assert_eq!(&buf, b"hello");
            s.write_all(b"world").unwrap();
        });
        let tunnel = start(Upstream { host: "127.0.0.1".into(), port: server_port, tls: false }, "/v1/online/ws", None).unwrap();
        let mut game = TcpStream::connect(("127.0.0.1", tunnel.port())).unwrap();
        game.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        game.write_all(b"GET /v1/online/ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\n\r\n").unwrap();
        let (answer, rest) = read_head(&mut game).unwrap();
        assert!(String::from_utf8(answer).unwrap().starts_with("HTTP/1.1 101"));
        assert!(rest.is_empty());
        game.write_all(b"hello").unwrap();
        let mut buf = [0u8; 5];
        game.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"world");
        server_thread.join().unwrap();
        assert!(tunnel.ws_url("/v1/online/ws").starts_with("ws://127.0.0.1:"));

        // Another path is answered 404 by the tunnel itself.
        let mut other = TcpStream::connect(("127.0.0.1", tunnel.port())).unwrap();
        other.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        other.write_all(b"GET /v1/me HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut answer = String::new();
        let _ = other.read_to_string(&mut answer);
        assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
        tunnel.stop();
    }

    fn ask(port: u16, head: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(head.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn same_secret_compares_whole_values() {
        assert!(same_secret(b"abcd", b"abcd"));
        assert!(!same_secret(b"abcd", b"abce"));
        assert!(!same_secret(b"abcd", b"abc"));
        assert!(!same_secret(b"", b"a"));
    }

    #[test]
    fn refresher_key_is_random_hex_of_32_bytes_and_hidden_from_debug() {
        let a = TicketRefresher::new(|| TicketRefresh::Unavailable);
        let b = TicketRefresher::new(|| TicketRefresh::Unavailable);
        assert_eq!(a.key().len(), 64);
        assert!(a.key().bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a.key(), b.key());
        assert!(!format!("{a:?}").contains(a.key()));
    }

    #[test]
    fn ticket_refresh_checks_the_key_and_returns_the_server_answer_verbatim() {
        let calls = Arc::new(Mutex::new(0u32));
        let counted = calls.clone();
        let r = TicketRefresher::with_key("k3y".into(), move || {
            *counted.lock().unwrap() += 1;
            TicketRefresh::Server { status: 200, body: br#"{"status":"admitted","ticket":"iet_x","ws_path":"/v1/online/ws"}"#.to_vec() }
        });
        let get = |auth: &str| format!("GET /v1/online/ticket-refresh HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}\r\n");
        // No key, a wrong key, another scheme: 401, and the server is not asked.
        for auth in ["", "Authorization: Bearer nope\r\n", "Authorization: Basic k3y\r\n", "Authorization: Bearer k3y0\r\n"] {
            let a = String::from_utf8(answer_ticket_refresh(get(auth).as_bytes(), &r)).unwrap();
            assert!(a.starts_with("HTTP/1.1 401 "), "{a}");
        }
        assert_eq!(*calls.lock().unwrap(), 0);
        let post = answer_ticket_refresh(b"POST /v1/online/ticket-refresh HTTP/1.1\r\nAuthorization: Bearer k3y\r\n\r\n", &r);
        assert!(String::from_utf8(post).unwrap().starts_with("HTTP/1.1 405 "));
        let a = String::from_utf8(answer_ticket_refresh(get("authorization: bearer k3y\r\n").as_bytes(), &r)).unwrap();
        assert!(a.starts_with("HTTP/1.1 200 OK\r\n"), "{a}");
        assert!(a.contains("Connection: close\r\n"));
        assert!(a.ends_with(concat!("\r\n\r\n", r#"{"status":"admitted","ticket":"iet_x","ws_path":"/v1/online/ws"}"#)), "{a}");
        let body_len = a.split("\r\n\r\n").nth(1).unwrap().len();
        assert!(a.contains(&format!("Content-Length: {body_len}\r\n")));
        // A second ask within a second is refused without asking the server.
        let a = String::from_utf8(answer_ticket_refresh(get("Authorization: Bearer k3y\r\n").as_bytes(), &r)).unwrap();
        assert!(a.starts_with("HTTP/1.1 429 "), "{a}");
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[test]
    fn ticket_refresh_maps_queue_signed_out_and_unavailable() {
        let get = b"GET /v1/online/ticket-refresh HTTP/1.1\r\nAuthorization: Bearer k\r\n\r\n";
        let queued = TicketRefresher::with_key("k".into(), || TicketRefresh::Server { status: 202, body: br#"{"status":"queued","position":2}"#.to_vec() });
        let a = String::from_utf8(answer_ticket_refresh(get, &queued)).unwrap();
        assert!(a.starts_with("HTTP/1.1 202 Accepted\r\n") && a.ends_with(r#"{"status":"queued","position":2}"#), "{a}");
        let out = TicketRefresher::with_key("k".into(), || TicketRefresh::SignedOut);
        assert!(String::from_utf8(answer_ticket_refresh(get, &out)).unwrap().starts_with("HTTP/1.1 401 "));
        let down = TicketRefresher::with_key("k".into(), || TicketRefresh::Unavailable);
        assert!(String::from_utf8(answer_ticket_refresh(get, &down)).unwrap().starts_with("HTTP/1.1 503 "));
    }

    #[test]
    fn tunnel_answers_ticket_refresh_locally_and_never_forwards_it() {
        // An upstream that must never be reached: the refresh is answered by the tunnel itself.
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        upstream.set_nonblocking(true).unwrap();
        let r = TicketRefresher::new(|| TicketRefresh::Server { status: 200, body: br#"{"ticket":"iet_y"}"#.to_vec() });
        let key = r.key().to_string();
        let tunnel = start(Upstream { host: "127.0.0.1".into(), port: up_port, tls: false }, "/v1/online/ws", Some(r)).unwrap();
        assert_eq!(tunnel.ticket_refresh_url(), format!("http://127.0.0.1:{}/v1/online/ticket-refresh", tunnel.port()));
        let bad = ask(tunnel.port(), "GET /v1/online/ticket-refresh HTTP/1.1\r\nAuthorization: Bearer wrong\r\n\r\n");
        assert!(bad.starts_with("HTTP/1.1 401 "), "{bad}");
        let good = ask(tunnel.port(), &format!("GET /v1/online/ticket-refresh HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {key}\r\n\r\n"));
        assert!(good.starts_with("HTTP/1.1 200 ") && good.ends_with(r#"{"ticket":"iet_y"}"#), "{good}");
        assert!(upstream.accept().is_err(), "the refresh must not reach the server");
        tunnel.stop();

        // Without a refresher (older callers) the path is unknown: 404.
        let plain = start(Upstream { host: "127.0.0.1".into(), port: up_port, tls: false }, "/v1/online/ws", None).unwrap();
        let none = ask(plain.port(), &format!("GET /v1/online/ticket-refresh HTTP/1.1\r\nAuthorization: Bearer {key}\r\n\r\n"));
        assert!(none.starts_with("HTTP/1.1 404 "), "{none}");
        plain.stop();
    }
}
