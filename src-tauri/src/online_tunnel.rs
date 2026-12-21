//! Local WebSocket tunnel for IE1 online play (roadmap 5.2).
//!
//! The DS engine speaks RFC 6455 itself but has no TLS: it accepts `ws://` only to a loopback
//! host and expects the launcher to carry the connection to the real `wss://` server (engine
//! `docs/online/IE1-PROTOCOL.md`, section 2, « local launcher TLS proxy »). This module listens on
//! `127.0.0.1:<free port>`, takes the game's HTTP upgrade request for the gateway path only,
//! rewrites its `Host` for the server, opens the TLS connection (rustls, the system's root
//! certificates, the same as the launcher's HTTPS requests) and then copies bytes both ways until
//! one side closes. The one-time ticket travels inside the WebSocket and is never read here.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const MAX_HEAD_BYTES: usize = 8 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);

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

/// Starts the tunnel for the gateway path `ws_path` (`/v1/online/ws`).
pub fn start(upstream: Upstream, ws_path: &str) -> io::Result<Tunnel> {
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
            let (upstream, ws_path) = (upstream.clone(), ws_path.clone());
            std::thread::spawn(move || {
                if let Err(e) = handle(game, &upstream, &ws_path) {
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

fn handle(mut game: TcpStream, upstream: &Upstream, ws_path: &str) -> io::Result<()> {
    let _ = game.set_nodelay(true);
    let (head, rest) = read_head(&mut game)?;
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
        let tunnel = start(Upstream { host: "127.0.0.1".into(), port: server_port, tls: false }, "/v1/online/ws").unwrap();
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
}
