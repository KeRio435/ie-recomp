//! Joining: the queue, the ticket, and the online save that goes with them.

use super::*;

/// What the launcher answers the game's ticket refresh with (engine `docs/online/IE1-RECONNECT.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TicketRefresh {
    /// The server's answer to `POST /v1/online/ticket`, status and body as they are.
    Server { status: u16, body: Vec<u8> },
    /// No account on this launcher any more (signed out, device revoked).
    SignedOut,
    /// The server could not be reached; the game tries again later.
    Unavailable,
}

/// Asks the server for a fresh one-time ticket for the running game, with the account's token
/// (refreshed first when needed, through the same single-flight refresh as every request).
pub fn online_ticket_refresh(data_dir: &Path, base_url: &str) -> TicketRefresh {
    online_ticket_refresh_in(data_dir, base_url, online_game(), None)
}

/// [`online_ticket_refresh`] for one game and the cartridge being played (see [`ticket_body`]).
pub fn online_ticket_refresh_in(data_dir: &Path, base_url: &str, game: &str, cartridge: Option<&str>) -> TicketRefresh {
    if load_session(data_dir, base_url).is_none() {
        return TicketRefresh::SignedOut;
    }
    let url = online_url_in(base_url, "/v1/online/ticket", game);
    let body = ticket_body(game, cartridge);
    match authed_send(data_dir, base_url, |c| with_ticket_body(c.post(&url), &body)) {
        Ok((status, _, body)) => TicketRefresh::Server { status: status.as_u16(), body },
        // A refresh refused by the server clears the session: the device was revoked.
        Err(_) if load_session(data_dir, base_url).is_none() => TicketRefresh::SignedOut,
        Err(_) => TicketRefresh::Unavailable,
    }
}

pub(super) fn parse_queue(status: StatusCode, headers: &reqwest::header::HeaderMap, bytes: &[u8]) -> Result<OnlineQueueState, String> {
    let body = String::from_utf8_lossy(bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineQueueState = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable queue response"))?;
    Ok(OnlineQueueState {
        status: w.status,
        position: w.position,
        queue_len: w.queue_len,
        online_players: w.online_players,
        max_players: w.max_players,
        estimated_wait_secs: w.estimated_wait_secs,
    })
}

pub fn online_queue_join(data_dir: &Path, base_url: &str) -> Result<OnlineQueueState, String> {
    let url = format!("{}/v1/online/queue/join", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    parse_queue(status, &headers, &bytes)
}

pub fn online_queue_status(data_dir: &Path, base_url: &str) -> Result<OnlineQueueState, String> {
    let url = format!("{}/v1/online/queue/status", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    parse_queue(status, &headers, &bytes)
}

pub fn online_queue_leave(data_dir: &Path, base_url: &str) -> Result<(), String> {
    let url = format!("{}/v1/online/queue", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url))?;
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

/// The body of `POST /v1/online/ticket`: the cartridge being played, sent for IE2 only (Feu and
/// Glace share one character; the session shows the cartridge played). IE1 sends none, as before.
pub(super) fn ticket_body(game: &str, cartridge: Option<&str>) -> Option<serde_json::Value> {
    let code = cartridge?.trim().to_ascii_uppercase();
    (game == ONLINE_GAME_IE2 && !code.is_empty()).then(|| serde_json::json!({ "cartridge": code }))
}

/// The ticket request. `X-Legal-Notices` tells the server that this launcher can show new terms and
/// have them accepted, so it may answer `403 terms_not_accepted`.
pub(super) fn with_ticket_body(req: RequestBuilder, body: &Option<serde_json::Value>) -> RequestBuilder {
    let req = req.header("X-Legal-Notices", "1");
    match body {
        Some(b) => req.json(b),
        None => req,
    }
}

/// Requests a one-time WebSocket ticket (`POST /v1/online/ticket`) for the chosen game.
pub fn online_request_ticket(data_dir: &Path, base_url: &str) -> Result<OnlineTicketResult, String> {
    online_request_ticket_in(data_dir, base_url, online_game(), None)
}

/// [`online_request_ticket`] for one game and the cartridge being played (see [`ticket_body`]).
pub fn online_request_ticket_in(data_dir: &Path, base_url: &str, game: &str, cartridge: Option<&str>) -> Result<OnlineTicketResult, String> {
    let url = online_url_in(base_url, "/v1/online/ticket", game);
    let body = ticket_body(game, cartridge);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| with_ticket_body(c.post(&url), &body))?;
    let body = String::from_utf8_lossy(&bytes);
    if status != StatusCode::OK && status != StatusCode::ACCEPTED {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineTicket = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable ticket response"))?;
    Ok(OnlineTicketResult {
        status: w.status,
        ticket: w.ticket,
        expires_in: w.expires_in,
        protocol_version: w.protocol_version,
        ws_path: w.ws_path,
        position: w.position,
        queue_len: w.queue_len,
        online_players: w.online_players,
        max_players: w.max_players,
        estimated_wait_secs: w.estimated_wait_secs,
    })
}

/// The IE1 cartridges of the shared online world (European editions; `YEEJ` stays out).
pub const ONLINE_IE1_CARTRIDGES: &[&str] = &["YEEF", "YEEP", "YEEI", "YEES"];

/// The server's copy of the character's online save (`GET /v1/online/saves/current`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineSaveCopy {
    pub version: i32,
    pub data: Vec<u8>,
}

/// Downloads the online save the server keeps for the character; `None` before the first one.
pub fn online_save_download(data_dir: &Path, base_url: &str) -> Result<Option<OnlineSaveCopy>, String> {
    online_save_download_in(data_dir, base_url, online_game())
}

/// [`online_save_download`] for one game (`?game=`).
pub fn online_save_download_in(data_dir: &Path, base_url: &str, game: &str) -> Result<Option<OnlineSaveCopy>, String> {
    let url = online_url_in(base_url, "/v1/online/saves/current", game);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    let version = headers
        .get("x-online-version")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<i32>().ok())
        .ok_or_else(|| api_err("account.errors.badResponse", "Online save without version"))?;
    Ok(Some(OnlineSaveCopy { version, data: bytes }))
}

/// Sends the online save after a session (`PUT /v1/online/saves/current`); the server checks it
/// (same cartridge, no solo import, progression limits) and returns its new version.
pub fn online_save_upload(data_dir: &Path, base_url: &str, base_version: i32, data: &[u8]) -> Result<i32, String> {
    online_save_upload_in(data_dir, base_url, online_game(), base_version, data)
}

/// [`online_save_upload`] for one game (`?game=`).
pub fn online_save_upload_in(data_dir: &Path, base_url: &str, game: &str, base_version: i32, data: &[u8]) -> Result<i32, String> {
    let url = online_url_in(base_url, "/v1/online/saves/current", game);
    let sha = sha256_hex(data);
    let body = data.to_vec();
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| {
        c.put(&url)
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .header("X-Online-Base-Version", base_version.to_string())
            .header("X-Online-Sha256", sha.clone())
            .body(body.clone())
    })?;
    let text = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let (code, _) = parse_server_error(&text);
        if status == StatusCode::CONFLICT && code.as_deref() == Some("version_mismatch") {
            return Err(api_err("online.errors.saveConflict", "The online save changed on the server meanwhile"));
        }
        match code.as_deref() {
            Some("ie2_online_only") => return Err(api_err("online.errors.ie2OnlineOnly", "This character takes Inazuma Eleven 2 saves only")),
            Some("ie1_online_only") => return Err(api_err("online.errors.ie1OnlineOnly", "This character takes Inazuma Eleven saves only")),
            Some("cartridge_mismatch") => return Err(cartridge_mismatch_err()),
            _ => {}
        }
        if status == StatusCode::UNPROCESSABLE_ENTITY || status == StatusCode::BAD_REQUEST {
            if let Some(code) = code.filter(|c| c != "missing_base_version") {
                return Err(api_err_with(
                    "online.errors.saveRefused",
                    &[("reason", code.clone())],
                    &format!("The server refused the online save ({code})"),
                ));
            }
        }
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable save response"))?;
    v.get("version")
        .and_then(|x| x.as_i64())
        .map(|x| x as i32)
        .ok_or_else(|| api_err("account.errors.badResponse", "Online save response without version"))
}
