//! Tests of the account client against a local HTTP server that answers as scripted (no network).

use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::sync::{Arc, Mutex as StdMutex};

mod api;
mod live_server;
mod online;
mod online_matches;
mod online_social;
mod refresh;

pub(crate) fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ie-account-{name}-{}-{}", std::process::id(), now_ms()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub(crate) struct MockReq {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) body: Vec<u8>,
}

pub(crate) struct MockResp {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    retry_after: Option<&'static str>,
}

impl MockResp {
    pub(crate) fn json(status: &'static str, val: serde_json::Value) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: val.to_string().into_bytes(),
            retry_after: None,
        }
    }
    pub(crate) fn text(status: &'static str, body: &'static str) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: body.as_bytes().to_vec(),
            retry_after: None,
        }
    }
    pub(crate) fn empty(status: &'static str) -> Self {
        Self { status, content_type: "text/plain", body: Vec::new(), retry_after: None }
    }
    pub(crate) fn with_retry_after(mut self, secs: &'static str) -> Self {
        self.retry_after = Some(secs);
        self
    }
}

/// Tiny single-process local mock HTTP server on `127.0.0.1:0` (zero external network).
pub(crate) fn spawn_mock(
    max_requests: usize,
    handler: impl Fn(MockReq) -> MockResp + Send + 'static,
) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://127.0.0.1:{}", addr.port());
    let handle = std::thread::spawn(move || {
        for _ in 0..max_requests {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let req = read_http_req(&mut stream);
            let resp = handler(req);
            let retry_line = resp
                .retry_after
                .map(|s| format!("Retry-After: {s}\r\n"))
                .unwrap_or_default();
            let head = format!(
                "HTTP/1.1 {}\r\nContent-Type: {}\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                resp.status,
                resp.content_type,
                retry_line,
                resp.body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&resp.body);
            let _ = stream.flush();
        }
    });
    (url, handle)
}

pub(crate) fn read_http_req(stream: &mut TcpStream) -> MockReq {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    let _ = reader.read_line(&mut line);
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut headers = BTreeMap::new();
    let mut content_len = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_len = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        let _ = reader.read_exact(&mut body);
    }
    MockReq { method, target, headers, body }
}

pub(crate) fn save_valid_session(dir: &Path, base_url: &str) {
    save_session(
        dir,
        &StoredSession {
            server_url: base_url.to_string(),
            access_token: "iea_valid".into(),
            refresh_token: "ier_valid".into(),
            expires_at: now_secs() + 600,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();
}

pub(crate) fn seed_session(dir: &Path, base_url: &str, expires_at: u64) {
    save_session(
        dir,
        &StoredSession {
            server_url: base_url.to_string(),
            access_token: "iea_1".into(),
            refresh_token: "ier_1".into(),
            expires_at,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();
}
