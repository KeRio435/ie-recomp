//! Token exchange, the refresh that never uses a spent token twice, and authenticated calls.

use super::*;

pub(super) fn exchange_token_form(client: &Client, base_url: &str, pairs: &[(&str, &str)]) -> Result<WireTokens, String> {
    let url = format!("{}/oauth/token", base_url.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form_encode(pairs))
        .send()
        .map_err(|e| api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}")))?;
    let status = resp.status();
    let retry_after = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(map_http_error(status, retry_after.as_deref(), &body));
    }
    serde_json::from_str::<WireTokens>(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable token response"))
}

/// Completes OAuth 2.0 + PKCE sign-in using a caller-provided URL opener (system browser in
/// production; local loopback test harness in unit tests).
pub fn sign_in_with(
    data_dir: &Path,
    base_url: &str,
    provider: &str,
    timeout: Duration,
    open_url: impl FnOnce(&str) -> Result<(), String>,
) -> Result<AccountProfile, String> {
    let lang = launcher_language(data_dir);
    let pkce = PkceChallenge::generate();
    let listener = LoopbackListener::bind()?;
    let redirect_uri = listener.redirect_uri();
    let auth_url = authorize_url_with_lang(base_url, &redirect_uri, &pkce, provider, Some(lang))?;
    open_url(&auth_url)?;
    let code = listener.wait_for_code(&pkce.state, timeout)?;
    let client = http_client_for_lang(lang)?;
    let device_name = default_device_name();
    let tokens = exchange_token_form(
        &client,
        base_url,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", LAUNCHER_CLIENT_ID),
            ("code", &code),
            ("redirect_uri", &redirect_uri),
            ("code_verifier", &pkce.verifier),
            ("device_name", &device_name),
            ("platform", crate::updates::OS),
        ],
    )?;
    let session = StoredSession {
        server_url: base_url.trim_end_matches('/').to_string(),
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        expires_at: now_secs().saturating_add(tokens.expires_in),
        device_id: tokens.device_id,
        cached_profile: None,
    };
    save_session(data_dir, &session)?;
    // `fetch_me` stores the profile itself, in place: saving `session` again here could put back
    // a refresh token already rotated by a request running at the same time.
    fetch_me(data_dir, base_url)
}

/// Interactive browser OAuth 2.0 + PKCE sign-in flow.
pub fn sign_in_browser(data_dir: &Path, base_url: &str, provider: &str) -> Result<AccountProfile, String> {
    sign_in_with(
        data_dir,
        base_url,
        provider,
        Duration::from_secs(DEFAULT_OAUTH_TIMEOUT_SECS),
        open_system_browser,
    )
}

/// What made a refresh necessary.
#[derive(Clone, Copy)]
pub(super) enum RefreshReason<'a> {
    /// The stored access token is about to expire.
    Expiring,
    /// The server refused this access token (`401`): refresh only if no other request did already.
    Rejected(&'a str),
}

/// Refresh codes after which the stored refresh token can never work again (sign-in needed).
pub(super) fn is_definitive_refresh_refusal(code: Option<&str>) -> bool {
    matches!(code, Some("invalid_grant" | "invalid_token" | "revoked" | "expired_token"))
}

/// Single-flight refresh: under the in-process lock and `account.lock`, re-reads the stored
/// session; if another request (or another launcher) already rotated the tokens, uses them;
/// otherwise rotates once and persists the new pair. The session is cleared only on a definitive
/// refusal of the very refresh token that was sent (`invalid_grant`…), never on a network error,
/// a timeout, a server error or an unreadable answer.
pub(super) fn refresh_session_locked(data_dir: &Path, base_url: &str, reason: RefreshReason<'_>) -> Result<StoredSession, String> {
    let _guard = REFRESH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _process = ProcessLock::acquire(data_dir);
    let session = load_session(data_dir, base_url)
        .ok_or_else(|| api_err("account.errors.notSignedIn", "Sign in to your IE Recomp account first"))?;
    let fresh = now_secs().saturating_add(TOKEN_REFRESH_SKEW_SECS) < session.expires_at;
    match reason {
        RefreshReason::Expiring if fresh => return Ok(session),
        // Someone else refreshed while this request waited: its new access token is the answer.
        RefreshReason::Rejected(rejected) if session.access_token != rejected => return Ok(session),
        _ => {}
    }
    let client = http_client_for_lang(launcher_language(data_dir))?;
    let url = format!("{}/oauth/token", base_url.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form_encode(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", &session.refresh_token),
        ]))
        .send()
        .map_err(|e| api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}")))?;
    let status = resp.status();
    let retry_after = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::BAD_REQUEST {
        let (code, _) = parse_server_error(&body);
        if is_definitive_refresh_refusal(code.as_deref()) {
            clear_session_if_refresh(data_dir, base_url, &session.refresh_token);
            return Err(api_err("account.errors.sessionExpired", "Your session expired: sign in again"));
        }
    }
    if !status.is_success() {
        return Err(map_http_error(status, retry_after.as_deref(), &body));
    }
    let tokens: WireTokens = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable refresh response"))?;
    let updated = StoredSession {
        server_url: base_url.trim_end_matches('/').to_string(),
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        expires_at: now_secs().saturating_add(tokens.expires_in),
        device_id: if tokens.device_id.is_empty() { session.device_id } else { tokens.device_id },
        cached_profile: session.cached_profile,
    };
    // The old refresh token is spent on the server now: losing the new one signs the player out
    // at the next refresh, so the write is retried before giving up.
    let mut saved = save_session(data_dir, &updated);
    for attempt in 0..3u64 {
        if saved.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100 * (attempt + 1)));
        saved = save_session(data_dir, &updated);
    }
    saved?;
    Ok(updated)
}

/// Returns a currently valid access token, automatically rotating the refresh token if expired.
pub fn ensure_access_token(data_dir: &Path, base_url: &str) -> Result<String, String> {
    let session = load_session(data_dir, base_url)
        .ok_or_else(|| api_err("account.errors.notSignedIn", "Sign in to your IE Recomp account first"))?;
    if now_secs().saturating_add(TOKEN_REFRESH_SKEW_SECS) < session.expires_at {
        return Ok(session.access_token);
    }
    Ok(refresh_session_locked(data_dir, base_url, RefreshReason::Expiring)?.access_token)
}

pub(super) fn is_reauth_401(body: &str) -> bool {
    let (code, _) = parse_server_error(body);
    matches!(
        code.as_deref(),
        Some("password_required" | "totp_required" | "bad_totp" | "recent_sign_in_required")
    )
}

/// Executes an authenticated request with `Accept-Language`, automatically refreshing and retrying once on expired-token `401`.
pub(crate) fn authed_send(
    data_dir: &Path,
    base_url: &str,
    build: impl Fn(&Client) -> RequestBuilder,
) -> Result<(StatusCode, reqwest::header::HeaderMap, Vec<u8>), String> {
    let client = http_client_for_lang(launcher_language(data_dir))?;
    let token = ensure_access_token(data_dir, base_url)?;
    let resp = send_once(&client, build(&client).bearer_auth(&token))?;
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.bytes().map(|b| b.to_vec()).unwrap_or_default();
    if status == StatusCode::UNAUTHORIZED {
        let text = String::from_utf8_lossy(&bytes);
        if !is_reauth_401(&text) {
            let refreshed = refresh_session_locked(data_dir, base_url, RefreshReason::Rejected(&token))?;
            let resp2 = send_once(&client, build(&client).bearer_auth(&refreshed.access_token))?;
            let status2 = resp2.status();
            let headers2 = resp2.headers().clone();
            let bytes2 = resp2.bytes().map(|b| b.to_vec()).unwrap_or_default();
            return Ok((status2, headers2, bytes2));
        }
    }
    Ok((status, headers, bytes))
}

pub(super) fn send_once(_client: &Client, req: RequestBuilder) -> Result<Response, String> {
    req.send().map_err(|e| {
        api_err_with(
            "account.errors.network",
            &[("detail", e.to_string())],
            &format!("Could not reach server: {e}"),
        )
    })
}
