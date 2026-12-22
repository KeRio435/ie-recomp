//! Sign-in in the browser: OAuth 2.0 with PKCE and a loopback listener (RFC 8252).

use super::*;

/// PKCE verifier, S256 challenge, and CSRF state for one browser sign-in attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkceChallenge {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl PkceChallenge {
    pub fn generate() -> Self {
        let mut verifier_bytes = [0u8; 32];
        let mut state_bytes = [0u8; 24];
        OsRng.fill_bytes(&mut verifier_bytes);
        OsRng.fill_bytes(&mut state_bytes);
        let verifier = base64url_encode(&verifier_bytes);
        let challenge = Self::challenge_for(&verifier);
        let state = base64url_encode(&state_bytes);
        Self { verifier, challenge, state }
    }

    pub fn challenge_for(verifier: &str) -> String {
        base64url_encode(&Sha256::digest(verifier.as_bytes()))
    }
}

/// Builds the server's `/oauth/authorize` URL for the requested sign-in provider.
pub fn authorize_url(
    base_url: &str,
    redirect_uri: &str,
    pkce: &PkceChallenge,
    provider: &str,
) -> Result<String, String> {
    authorize_url_with_lang(base_url, redirect_uri, pkce, provider, None)
}

/// Builds `/oauth/authorize` with an optional UI language (`?lang=`) so server sign-in pages match the launcher.
pub fn authorize_url_with_lang(
    base_url: &str,
    redirect_uri: &str,
    pkce: &PkceChallenge,
    provider: &str,
    lang: Option<&str>,
) -> Result<String, String> {
    if !matches!(provider, "password" | "discord" | "google") {
        return Err(api_err("account.errors.unknownProvider", "Unsupported sign-in provider"));
    }
    let mut pairs = vec![
        ("response_type", "code"),
        ("client_id", LAUNCHER_CLIENT_ID),
        ("redirect_uri", redirect_uri),
        ("code_challenge", &pkce.challenge),
        ("code_challenge_method", "S256"),
        ("state", &pkce.state),
        ("provider", provider),
    ];
    let norm_lang = lang.map(|l| normalize_accept_language(Some(l)));
    if let Some(code) = norm_lang {
        pairs.push(("lang", code));
    }
    let qs = form_encode(&pairs);
    Ok(format!("{}/oauth/authorize?{qs}", base_url.trim_end_matches('/')))
}

/// Ephemeral loopback HTTP listener (`127.0.0.1:0`) receiving the OAuth2 redirect callback.
pub struct LoopbackListener {
    listener: TcpListener,
    port: u16,
}

impl LoopbackListener {
    pub fn bind() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| {
            api_err_with(
                "account.errors.loopbackFailed",
                &[("detail", e.to_string())],
                &format!("Could not open local sign-in callback port: {e}"),
            )
        })?;
        let port = listener
            .local_addr()
            .map_err(|e| api_err_with("account.errors.loopbackFailed", &[("detail", e.to_string())], &e.to_string()))?
            .port();
        listener.set_nonblocking(true).map_err(|e| {
            api_err_with("account.errors.loopbackFailed", &[("detail", e.to_string())], &e.to_string())
        })?;
        Ok(Self { listener, port })
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port)
    }

    /// Waits up to `timeout` for `GET /callback?code=...&state=...` with matching CSRF `state`.
    pub fn wait_for_code(self, expected_state: &str, timeout: Duration) -> Result<String, String> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let mut buf = vec![0u8; MAX_CALLBACK_REQUEST_BYTES];
                    let n = match stream.read(&mut buf) {
                        Ok(n) if n > 0 => n,
                        _ => continue,
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let target = parts.next().unwrap_or("");
                    let (path, query) = target.split_once('?').unwrap_or((target, ""));
                    if path == "/favicon.ico" {
                        let _ = write_http_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", "Not found");
                        continue;
                    }
                    if method != "GET" || path != "/callback" {
                        let _ = write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            "text/html; charset=utf-8",
                            &callback_html("Sign-in cancelled", "Unexpected callback request. You can close this tab.", true),
                        );
                        return Err(api_err_with(
                            "account.errors.oauthFailed",
                            &[("detail", "invalid_callback".into())],
                            "Invalid OAuth callback request",
                        ));
                    }
                    let params = parse_query(query);
                    if let Some(err_code) = params.get("error") {
                        let _ = write_http_response(
                            &mut stream,
                            "200 OK",
                            "text/html; charset=utf-8",
                            &callback_html("Sign-in cancelled", "Sign-in was not completed. You can close this tab and try again in the launcher.", true),
                        );
                        if err_code == "access_denied" {
                            return Err(api_err("account.errors.accessDenied", "Sign-in was cancelled"));
                        }
                        return Err(api_err_with(
                            "account.errors.oauthFailed",
                            &[("detail", err_code.clone())],
                            &format!("Sign-in was refused ({err_code})"),
                        ));
                    }
                    let got_state = params.get("state").map(String::as_str).unwrap_or("");
                    if !constant_time_eq(got_state.as_bytes(), expected_state.as_bytes()) {
                        let _ = write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            "text/html; charset=utf-8",
                            &callback_html("Security check rejected", "The sign-in state did not match. Return to the launcher and try again.", true),
                        );
                        return Err(api_err("account.errors.stateMismatch", "OAuth state check did not match"));
                    }
                    let code = params.get("code").map(|s| s.trim()).filter(|s| !s.is_empty());
                    let Some(code) = code else {
                        let _ = write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            "text/html; charset=utf-8",
                            &callback_html("Sign-in incomplete", "No authorization code was received. Try again from the launcher.", true),
                        );
                        return Err(api_err_with(
                            "account.errors.oauthFailed",
                            &[("detail", "no_code".into())],
                            "No authorization code received",
                        ));
                    };
                    let _ = write_http_response(
                        &mut stream,
                        "200 OK",
                        "text/html; charset=utf-8",
                        &callback_html("Signed in to IE Recomp", "You are signed in. You can close this tab and return to the IE Recomp launcher.", false),
                    );
                    return Ok(code.to_string());
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Err(api_err("account.errors.signInTimeout", "Sign-in timed out before completing in the browser"));
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => {
                    return Err(api_err_with(
                        "account.errors.loopbackFailed",
                        &[("detail", e.to_string())],
                        &format!("Local callback listener stopped: {e}"),
                    ));
                }
            }
        }
    }
}

pub(super) fn write_http_response(stream: &mut impl Write, status: &str, content_type: &str, body: &str) -> std::io::Result<()> {
    let headers = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

pub(super) fn callback_html(title: &str, body: &str, is_err: bool) -> String {
    let accent = if is_err { "#ff7a7a" } else { "#3ad0ff" };
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <title>{title}</title>\
         <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#050b1e;color:#eaf1ff;font-family:system-ui,sans-serif}}\
         main{{max-width:420px;padding:28px 32px;background:#0c1838;border:1px solid {accent};border-radius:8px;box-shadow:0 16px 40px rgba(0,0,0,.5)}}\
         h1{{margin:0 0 10px;font-size:20px;color:{accent}}}p{{margin:0;line-height:1.5;color:#cfe0ff}}</style>\
         </head><body><main><h1>{title}</h1><p>{body}</p></main></body></html>"
    )
}

/// Opens a validated `https://` or loopback `http://` URL in the user's system browser.
pub fn open_system_browser(url: &str) -> Result<(), String> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url);
    crate::process::spawn_reaped(&mut cmd).map_err(|e| {
        api_err_with(
            "account.errors.browserFailed",
            &[("detail", e.to_string())],
            &format!("Could not open the browser: {e}"),
        )
    })
}

pub(super) fn default_device_name() -> String {
    for var in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(v) = std::env::var(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return trimmed.chars().take(48).collect();
            }
        }
    }
    format!("IE Recomp ({})", crate::updates::OS)
}
