//! IE Recomp Account client, OAuth 2.0 + PKCE loopback sign-in (RFC 8252), token persistence,
//! and IE1 Online API client (decisions 0011 and 0012; server contract: `ie-recomp-server`).
//!
//! Offline by default: the server address comes strictly from the `IE_SERVER_URL` environment
//! variable. When unset or empty, this module performs zero network requests and zero disk writes.

use rand_core06::{OsRng, RngCore};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Environment variable configuring the IE Recomp server base URL (empty = offline/disabled).
pub const SERVER_URL_ENV: &str = "IE_SERVER_URL";
/// Public RFC 8252 native client identifier registered on `ie-recomp-server` (no client secret).
pub const LAUNCHER_CLIENT_ID: &str = "ie-recomp-launcher";
/// Allowed `Accept-Language` codes matching the 6 full launcher locales and `ie-recomp-server`.
pub const ALLOWED_LANGS: &[&str] = &["en", "fr", "it", "ja", "es", "de"];

const ACCOUNT_FILE: &str = "account.json";
/// Advisory lock taken while the refresh token is rotated (shared with another launcher process).
const ACCOUNT_LOCK_FILE: &str = "account.lock";
const MAX_CALLBACK_REQUEST_BYTES: usize = 8 * 1024;
const TOKEN_REFRESH_SKEW_SECS: u64 = 60;
const DEFAULT_OAUTH_TIMEOUT_SECS: u64 = 180;
const HTTP_CONNECT_TIMEOUT_SECS: u64 = 10;
const HTTP_TOTAL_TIMEOUT_SECS: u64 = 25;
const APPEAL_TEXT_MAX_CHARS: usize = 2000;
const REPORT_REASON_MAX_CHARS: usize = 500;
const REPORT_CONTEXT_MAX_BYTES: usize = 2048;
const REPORT_CONTEXT_MAX_KEYS: usize = 16;
const REPORT_CONTEXT_MAX_DEPTH: usize = 3;

/// Serialises refresh-token rotations so concurrent commands never reuse a spent refresh token
/// (the server revokes the device if a rotated refresh token is presented twice). Held across the
/// network call; a second process sharing the data folder is kept out by `account.lock`.
static REFRESH_LOCK: Mutex<()> = Mutex::new(());
/// Guards every read and write of `account.json` in this process (held only for file I/O), so a
/// reader never sees the file between two writes and no write overwrites a newer token pair.
static SESSION_FILE_LOCK: Mutex<()> = Mutex::new(());

// ---------- structured errors (translated under account.errors.* / cloud.errors.* / online.errors.*) ----------

pub(crate) fn api_err(code: &str, message: &str) -> String {
    serde_json::json!({ "code": code, "params": {}, "message": message }).to_string()
}

pub(crate) fn api_err_with(code: &str, params: &[(&str, String)], message: &str) -> String {
    let mut map = serde_json::Map::new();
    for (k, v) in params {
        map.insert((*k).to_string(), serde_json::Value::String(v.clone()));
    }
    serde_json::json!({ "code": code, "params": map, "message": message }).to_string()
}

/// Parses an API error body (`{"error": "<code>", ...}`) returned by `ie-recomp-server`.
pub(crate) fn parse_server_error(body: &str) -> (Option<String>, Option<String>) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, None);
    };
    let code = v.get("error").and_then(|e| e.as_str()).map(String::from);
    let reason = v.get("reason").and_then(|r| r.as_str()).map(String::from);
    (code, reason)
}

/// Maps an HTTP status and server error payload to a stable translatable error string.
pub(crate) fn map_http_error(status: StatusCode, retry_after: Option<&str>, body: &str) -> String {
    let (code, reason) = parse_server_error(body);
    match (status, code.as_deref()) {
        (StatusCode::TOO_MANY_REQUESTS, _) => {
            let secs = retry_after.unwrap_or("60").trim().to_string();
            api_err_with(
                "account.errors.rateLimited",
                &[("seconds", secs.clone())],
                &format!("Too many requests: try again in {secs} s"),
            )
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("cloud_paused")) => {
            api_err("cloud.errors.paused", "Cloud saves are temporarily paused by the server")
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("online_disabled")) => {
            api_err("online.errors.disabled", "Online multiplayer is currently disabled on this server")
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("provider_not_configured")) => {
            api_err("account.errors.providerUnavailable", "This sign-in provider is not configured on the server")
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("waiting_list")) => {
            api_err("account.errors.waitingList", "New accounts are on a waiting list while capacity is full")
        }
        (StatusCode::FORBIDDEN, Some("email_not_verified")) => {
            api_err("account.errors.emailNotVerified", "Confirm your e-mail address before using cloud or online services")
        }
        (StatusCode::FORBIDDEN, Some("account_pending_deletion")) => {
            api_err("account.errors.pendingDeletion", "This account is scheduled for deletion; cancel deletion first")
        }
        (StatusCode::FORBIDDEN, Some("age_not_declared")) => {
            api_err("online.errors.ageRequired", "Declare your birth year on your account before playing online")
        }
        (StatusCode::FORBIDDEN, Some("account_banned")) => {
            api_err("online.errors.banned", "This account is currently restricted from online play")
        }
        (StatusCode::FORBIDDEN, Some("too_young")) => {
            api_err("account.errors.tooYoung", "You must be at least 13 years old to use online services")
        }
        (StatusCode::FORBIDDEN, Some("blocked")) => {
            api_err("online.errors.blocked", "This action is blocked between these accounts")
        }
        (StatusCode::FORBIDDEN, Some("friend_requests_closed")) => {
            api_err("online.errors.friendRequestsClosed", "This player does not accept friend requests")
        }
        (StatusCode::FORBIDDEN, Some("friend_requests_friends_of_friends")) => {
            api_err("online.errors.friendRequestsFriendsOfFriends", "This player only accepts requests from friends of their friends")
        }
        (StatusCode::FORBIDDEN, Some("chat_restricted_by_age")) => {
            api_err("online.errors.globalChatAge", "Global chat opens at 16")
        }
        (_, Some("muted")) => api_err(
            "online.errors.muted",
            "Your chat is muted for now; see Settings > Account for the sanction and how to appeal it",
        ),
        (_, Some("profanity_blocked")) => {
            api_err("online.errors.profanityBlocked", "The chat filter blocked this text")
        }
        (_, Some("links_not_allowed")) => {
            api_err("online.errors.linksNotAllowed", "Links and invitations to other apps are not allowed")
        }
        (StatusCode::UNAUTHORIZED, Some("password_required")) => {
            api_err("account.errors.passwordRequired", "Enter your account password to confirm")
        }
        (StatusCode::UNAUTHORIZED, Some("totp_required")) => {
            api_err("account.errors.totpRequired", "Enter your two-factor authentication code")
        }
        (StatusCode::UNAUTHORIZED, Some("bad_totp")) => {
            api_err("account.errors.badTotp", "Wrong two-factor authentication code")
        }
        (StatusCode::UNAUTHORIZED, Some("recent_sign_in_required")) => {
            api_err("account.errors.recentSignInRequired", "Sign in again to confirm this sensitive action")
        }
        (StatusCode::UNAUTHORIZED, _) => {
            api_err("account.errors.sessionExpired", "Your session expired: sign in again")
        }
        (StatusCode::CONFLICT, Some("save_limit")) => {
            api_err("cloud.errors.saveLimit", "This game already has the maximum of 3 cloud saves")
        }
        (StatusCode::CONFLICT, Some("character_name_taken")) => {
            api_err("online.errors.nameTaken", "That online character name is already taken")
        }
        (StatusCode::CONFLICT, Some("character_already_exists")) => {
            api_err("online.errors.characterExists", "You already have an online character for Inazuma Eleven")
        }
        (StatusCode::CONFLICT, Some("friend_limit")) => {
            api_err("online.errors.friendLimit", "You have reached the maximum number of friends (100)")
        }
        (StatusCode::CONFLICT, Some("friendship_already_exists")) => {
            api_err("online.errors.friendshipExists", "A friendship or pending request already exists with this player")
        }
        (StatusCode::CONFLICT, Some("already_in_club")) => {
            api_err("online.errors.alreadyInClub", "You are already a member of a club")
        }
        (StatusCode::CONFLICT, Some("club_name_taken")) => {
            api_err("online.errors.clubNameTaken", "That club name is already taken")
        }
        (StatusCode::CONFLICT, Some("club_tag_taken")) => {
            api_err("online.errors.clubTagTaken", "That club tag is already taken")
        }
        (StatusCode::CONFLICT, Some("club_full")) => {
            api_err("online.errors.clubFull", "This club is already full (50 members)")
        }
        (StatusCode::CONFLICT, Some("age_already_declared")) => {
            api_err("account.errors.ageAlreadyDeclared", "Your birth year is already set on this account")
        }
        (StatusCode::CONFLICT, Some("no_deletion_pending")) => {
            api_err("account.errors.noDeletionPending", "No account deletion is scheduled")
        }
        (StatusCode::CONFLICT, Some("appeal_already_submitted")) => {
            crate::error::fail("account.appealAlreadySubmitted").into()
        }
        (StatusCode::CONFLICT, Some("sanction_revoked")) => {
            crate::error::fail("account.sanctionRevoked").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_character_name" | "bad_team_name")) => {
            api_err("online.errors.badName", "That name is not allowed; choose another name")
        }
        (StatusCode::BAD_REQUEST, Some("bad_look")) => bad_look_err(),
        (StatusCode::BAD_REQUEST, Some("bad_avatar")) => bad_avatar_err(),
        (StatusCode::BAD_REQUEST, Some("missing_target")) => {
            api_err("online.errors.missingTarget", "Enter a player name first")
        }
        (StatusCode::BAD_REQUEST, Some("cannot_friend_self")) => {
            api_err("online.errors.cannotFriendSelf", "You cannot add yourself as a friend")
        }
        (StatusCode::BAD_REQUEST, Some("bad_club_name")) => {
            api_err("online.errors.badClubName", "Club name must be 3 to 20 allowed characters")
        }
        (StatusCode::BAD_REQUEST, Some("bad_club_tag")) => {
            api_err("online.errors.badClubTag", "Club tag must be 2 to 5 letters or digits")
        }
        (StatusCode::BAD_REQUEST, Some("unsupported_cartridge")) if reason.as_deref() == Some("game_not_enabled") => {
            api_err("online.errors.gameNotEnabled", "This game is not open online on this server yet")
        }
        (_, Some("game_not_enabled")) => {
            api_err("online.errors.gameNotEnabled", "This game is not open online on this server yet")
        }
        (_, Some("unsupported_game")) => {
            api_err("online.errors.unsupportedGame", "This game does not play online")
        }
        (_, Some("wrong_game")) => {
            api_err("online.errors.wrongGame", "This player is in another game")
        }
        (_, Some("pvp_unavailable")) => {
            api_err("online.errors.pvpUnavailable", "Online matches are not available for this game yet")
        }
        (_, Some("ie2_online_only")) => {
            api_err("online.errors.ie2OnlineOnly", "This character takes Inazuma Eleven 2 saves only")
        }
        (_, Some("ie1_online_only")) => {
            api_err("online.errors.ie1OnlineOnly", "This character takes Inazuma Eleven saves only")
        }
        (_, Some("cartridge_mismatch")) => cartridge_mismatch_err(),
        (StatusCode::BAD_REQUEST, Some("avatar_unsupported")) => avatar_unsupported_err(),
        (StatusCode::BAD_REQUEST, Some("unsupported_cartridge")) => {
            api_err("online.errors.unsupportedCartridge", "Online mode supports European Inazuma Eleven cartridges (FR, EN, IT, ES)")
        }
        (StatusCode::BAD_REQUEST, Some("bad_birth_year")) => {
            api_err("account.errors.badBirthYear", "Enter a valid birth year")
        }
        (StatusCode::BAD_REQUEST, Some("bad_doc_kind")) => {
            crate::error::fail("account.badDocKind").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_doc_version")) => {
            crate::error::fail("account.badDocVersion").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_appeal_text")) => {
            crate::error::fail("account.badAppealText").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_report_category" | "bad_report_kind")) => {
            crate::error::fail("account.badReportCategory").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_reason")) => {
            crate::error::fail("account.badReportReason").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_report_context")) => {
            crate::error::fail("account.badReportContext").into()
        }
        (StatusCode::BAD_REQUEST, Some("cannot_report_self")) => {
            crate::error::fail("account.cannotReportSelf").into()
        }
        (StatusCode::PAYLOAD_TOO_LARGE, _) => {
            api_err("cloud.errors.tooLarge", "The save file exceeds the server size limit")
        }
        (StatusCode::INSUFFICIENT_STORAGE, _) => {
            api_err("cloud.errors.quotaFull", "Cloud storage quota (25 MB) is full")
        }
        (StatusCode::UNPROCESSABLE_ENTITY, _) => {
            let detail = reason.or(code).unwrap_or_else(|| "invalid_file".into());
            api_err_with(
                "cloud.errors.invalidFile",
                &[("detail", detail.clone())],
                &format!("The server rejected the save file ({detail})"),
            )
        }
        _ => {
            let detail = code.unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
            api_err_with(
                "account.errors.httpStatus",
                &[("status", status.as_u16().to_string()), ("detail", detail.clone())],
                &format!("Server answered {} ({detail})", status.as_u16()),
            )
        }
    }
}

// ---------- server configuration ----------

/// Validates a configured server base URL.
///
/// Accepts `https://<host>[:port][/path]` or loopback `http://127.0.0.1`, `http://localhost`,
/// `http://[::1]` for local development and tests. Rejects plain `http://` to non-loopback hosts,
/// userinfo (`@`), queries, fragments, and control characters.
pub fn validate_server_url(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return Err(api_err("account.errors.badServerUrl", "Invalid IE_SERVER_URL configuration"));
    }
    let normalized = trimmed.trim_end_matches('/').to_string();
    let (is_https, rest) = if let Some(r) = normalized.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = normalized.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(api_err("account.errors.badServerUrl", "Invalid IE_SERVER_URL configuration"));
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(api_err("account.errors.badServerUrl", "Invalid IE_SERVER_URL configuration"));
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((h, after)) = bracketed.split_once(']') else {
            return Err(api_err("account.errors.badServerUrl", "Invalid IE_SERVER_URL configuration"));
        };
        if !after.is_empty() && !after.starts_with(':') {
            return Err(api_err("account.errors.badServerUrl", "Invalid IE_SERVER_URL configuration"));
        }
        format!("[{h}]")
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    if host.is_empty() {
        return Err(api_err("account.errors.badServerUrl", "Invalid IE_SERVER_URL configuration"));
    }
    if !is_https {
        let loopback = host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "[::1]";
        if !loopback {
            return Err(api_err(
                "account.errors.insecureServerUrl",
                "Server URL must use HTTPS (plain HTTP is allowed only for localhost / 127.0.0.1)",
            ));
        }
    }
    Ok(Some(normalized))
}

/// Returns the validated server base URL from `IE_SERVER_URL`, or `None` when offline/disabled.
pub fn server_url() -> Option<String> {
    let raw = std::env::var(SERVER_URL_ENV).ok()?;
    validate_server_url(&raw).ok().flatten()
}

/// Requires a configured `IE_SERVER_URL`, returning a structured error when disabled.
pub fn require_server_url() -> Result<String, String> {
    let raw = std::env::var(SERVER_URL_ENV).unwrap_or_default();
    match validate_server_url(&raw)? {
        Some(url) => Ok(url),
        None => Err(api_err("account.errors.notConfigured", "Online account server is not configured")),
    }
}

/// Validates a path-segment identifier (UUID or ASCII token without traversal or delimiters).
pub(crate) fn valid_path_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Normalises a language tag (e.g. `"fr-FR"`, `"ES"`, `"ja_JP"`) into one of [`ALLOWED_LANGS`],
/// defaulting to `"en"` when empty or unsupported.
pub fn normalize_accept_language(raw: Option<&str>) -> &'static str {
    let Some(s) = raw else { return "en" };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return "en";
    }
    let primary = trimmed.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    ALLOWED_LANGS.iter().copied().find(|&code| code == primary).unwrap_or("en")
}

/// Reads the launcher UI language from `[ui] language` in the active version's `.ini` file (or any
/// existing version `.ini` file in `data_dir`), defaulting to `"en"`. Never writes to disk.
pub fn launcher_language(data_dir: &Path) -> &'static str {
    let active = crate::game::ini(data_dir);
    if let Ok(text) = std::fs::read_to_string(&active) {
        if let Some(raw) = crate::game::ini_get(&text, "ui", "language") {
            return normalize_accept_language(Some(&raw));
        }
    }
    for v in crate::cartridge::versions() {
        let p = crate::game::ini_of(data_dir, v);
        if p == active {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&p) {
            if let Some(raw) = crate::game::ini_get(&text, "ui", "language") {
                return normalize_accept_language(Some(&raw));
            }
        }
    }
    "en"
}

/// Builds the server URL for a public legal document (`terms` or `privacy`) in the requested UI language.
pub fn legal_doc_url(base_url: &str, doc_kind: &str, lang: &str) -> Result<String, String> {
    let kind = doc_kind.trim();
    if !matches!(kind, "terms" | "privacy") {
        return Err(crate::error::fail("account.badDocKind").into());
    }
    let norm_lang = normalize_accept_language(Some(lang));
    Ok(format!("{}/{kind}?lang={norm_lang}", base_url.trim_end_matches('/')))
}

pub(crate) fn http_client_for_lang(lang: &str) -> Result<Client, String> {
    let norm = normalize_accept_language(Some(lang));
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::ACCEPT_LANGUAGE,
        reqwest::header::HeaderValue::from_static(norm),
    );
    Client::builder()
        .connect_timeout(Duration::from_secs(HTTP_CONNECT_TIMEOUT_SECS))
        .timeout(Duration::from_secs(HTTP_TOTAL_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .default_headers(headers)
        .user_agent(format!("IE-Recomp-Launcher/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("HTTP client setup failed: {e}")))
}

#[cfg(test)]
pub(crate) fn http_client() -> Result<Client, String> {
    http_client_for_lang("en")
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// ---------- encoding helpers (zero extra crate dependencies) ----------

/// RFC 4648 URL-safe Base64 without padding (used for PKCE verifier, challenge, and state).
pub fn base64url_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        }
    }
    out
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    hex_lower(&Sha256::digest(data))
}

pub(crate) fn percent_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn form_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn parse_query(query: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ---------- OAuth 2.0 + PKCE (RFC 8252) ----------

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

fn write_http_response(stream: &mut impl Write, status: &str, content_type: &str, body: &str) -> std::io::Result<()> {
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

fn callback_html(title: &str, body: &str, is_err: bool) -> String {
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

fn default_device_name() -> String {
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

// ---------- data types ----------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegalVersions {
    pub terms: String,
    pub privacy: String,
}

#[derive(Debug, Deserialize)]
struct WireLegalVersions {
    #[serde(default)]
    terms: String,
    #[serde(default)]
    privacy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerPolicy {
    pub paused: bool,
    pub min_launcher_version: String,
    pub version: String,
    pub online_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_versions: Option<LegalVersions>,
}

#[derive(Debug, Deserialize)]
struct WirePolicy {
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    min_launcher_version: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    online_enabled: bool,
    #[serde(default)]
    legal_versions: Option<WireLegalVersions>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConsentRecord {
    pub id: String,
    pub doc_kind: String,
    pub doc_version: String,
    pub accepted_at: String,
    pub ip_truncated: String,
    #[serde(default)]
    pub already_recorded: bool,
}

#[derive(Debug, Deserialize)]
struct WireConsentRecord {
    id: String,
    doc_kind: String,
    doc_version: String,
    #[serde(default)]
    accepted_at: String,
    #[serde(default)]
    ip_truncated: String,
    #[serde(default)]
    already_recorded: bool,
}

impl From<WireConsentRecord> for ConsentRecord {
    fn from(w: WireConsentRecord) -> Self {
        Self {
            id: w.id,
            doc_kind: w.doc_kind,
            doc_version: w.doc_version,
            accepted_at: w.accepted_at,
            ip_truncated: w.ip_truncated,
            already_recorded: w.already_recorded,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountConsents {
    pub current_versions: LegalVersions,
    pub consents: Vec<ConsentRecord>,
}

#[derive(Debug, Deserialize)]
struct WireAccountConsents {
    #[serde(default)]
    current_versions: Option<WireLegalVersions>,
    #[serde(default)]
    consents: Vec<WireConsentRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountSanction {
    pub id: String,
    pub kind: String,
    pub scope: String,
    pub reason_code: String,
    pub reason_text: String,
    pub issued_at: String,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
    pub active: bool,
    pub appeal_status: String,
    pub appeal_text: Option<String>,
    pub appealed_at: Option<String>,
    pub decided_at: Option<String>,
    pub decided_note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireSanctions {
    #[serde(default)]
    sanctions: Vec<WireSanction>,
}

#[derive(Debug, Deserialize)]
struct WireSanction {
    id: String,
    kind: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    reason_code: String,
    #[serde(default)]
    reason_text: String,
    #[serde(default)]
    issued_at: String,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    revoked_at: Option<String>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    appeal_status: String,
    #[serde(default)]
    appeal_text: Option<String>,
    #[serde(default)]
    appealed_at: Option<String>,
    #[serde(default)]
    decided_at: Option<String>,
    #[serde(default)]
    decided_note: Option<String>,
}

impl From<WireSanction> for AccountSanction {
    fn from(w: WireSanction) -> Self {
        Self {
            id: w.id,
            kind: w.kind,
            scope: w.scope,
            reason_code: w.reason_code,
            reason_text: w.reason_text,
            issued_at: w.issued_at,
            expires_at: w.expires_at,
            revoked_at: w.revoked_at,
            active: w.active,
            appeal_status: if w.appeal_status.is_empty() { "none".into() } else { w.appeal_status },
            appeal_text: w.appeal_text,
            appealed_at: w.appealed_at,
            decided_at: w.decided_at,
            decided_note: w.decided_note,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SanctionAppealResult {
    pub id: String,
    pub appeal_status: String,
    pub appeal_text: String,
    pub appealed_at: String,
}

#[derive(Debug, Deserialize)]
struct WireSanctionAppealResult {
    id: String,
    #[serde(default)]
    appeal_status: String,
    #[serde(default)]
    appeal_text: String,
    #[serde(default)]
    appealed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineReportReceipt {
    pub id: String,
    pub target_account_id: String,
    pub category: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineReportReceipt {
    id: String,
    #[serde(default)]
    target_account_id: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub id: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub sign_in_methods: Vec<String>,
    pub totp_enabled: bool,
    pub recovery_codes_remaining: Option<i64>,
    pub age_declared: bool,
    pub locale: String,
    pub created_at: String,
    pub deletion_scheduled_for: Option<String>,
    pub device_id: String,
}

#[derive(Debug, Deserialize)]
struct WireProfile {
    id: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
    #[serde(default)]
    sign_in_methods: Vec<String>,
    #[serde(default)]
    totp_enabled: bool,
    #[serde(default)]
    recovery_codes_remaining: Option<i64>,
    #[serde(default)]
    age_declared: bool,
    #[serde(default)]
    locale: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    deletion_scheduled_for: Option<String>,
    #[serde(default)]
    device_id: String,
}

impl From<WireProfile> for AccountProfile {
    fn from(w: WireProfile) -> Self {
        Self {
            id: w.id,
            email: w.email,
            email_verified: w.email_verified,
            sign_in_methods: w.sign_in_methods,
            totp_enabled: w.totp_enabled,
            recovery_codes_remaining: w.recovery_codes_remaining,
            age_declared: w.age_declared,
            locale: w.locale,
            created_at: w.created_at,
            deletion_scheduled_for: w.deletion_scheduled_for,
            device_id: w.device_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub created_at: String,
    pub last_seen_at: String,
    pub current: bool,
}

#[derive(Debug, Deserialize)]
struct WireDevices {
    #[serde(default)]
    devices: Vec<WireDevice>,
}

#[derive(Debug, Deserialize)]
struct WireDevice {
    id: String,
    name: String,
    platform: String,
    created_at: String,
    last_seen_at: String,
    current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub configured: bool,
    pub signed_in: bool,
    pub profile: Option<AccountProfile>,
    pub policy: Option<ServerPolicy>,
    pub offline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeletionScheduled {
    pub deletion_scheduled_for: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredSession {
    pub server_url: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_profile: Option<AccountProfile>,
}

#[derive(Debug, Deserialize)]
struct WireTokens {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
    #[serde(default)]
    device_id: String,
}

// ---------- token storage (`<data>/account.json` with `0o600` on Unix) ----------

pub fn session_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ACCOUNT_FILE)
}

/// Persists account tokens atomically with owner-only (`0o600`) permissions on Unix.
pub fn save_session(data_dir: &Path, session: &StoredSession) -> Result<(), String> {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_session_unlocked(data_dir, session)
}

fn save_session_unlocked(data_dir: &Path, session: &StoredSession) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| {
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not create account folder: {e}"))
    })?;
    let json = serde_json::to_string_pretty(session).map_err(|e| {
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;
    let dest = session_path(data_dir);
    let tmp = data_dir.join(format!(".account.{}.tmp", now_ms()));
    write_private_file(&tmp, json.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not write session file: {e}"))
    })?;
    replace_file(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not save session file: {e}"))
    })?;
    enforce_private_perms(&dest);
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
    #[cfg(not(unix))]
    {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
}

/// Moves the new file over the old one. The old file is never deleted first: on Windows an
/// antivirus or indexer often holds a just-written file for a moment, and deleting `account.json`
/// before a failed move signed the player out and lost the rotated refresh token. The move is
/// retried for about two seconds, then the bytes are written in place as a last resort.
fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for attempt in 0..12u64 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(20 * (attempt + 1)));
    }
    let bytes = std::fs::read(from)?;
    match write_private_file(to, &bytes) {
        Ok(()) => {
            let _ = std::fs::remove_file(from);
            Ok(())
        }
        Err(_) => Err(last.unwrap_or_else(|| std::io::Error::other("rename failed"))),
    }
}

fn enforce_private_perms(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Loads stored tokens only if they belong to the exact configured `base_url`.
pub fn load_session(data_dir: &Path, base_url: &str) -> Option<StoredSession> {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_session_unlocked(data_dir, base_url)
}

/// Reads `account.json`. A file that exists but cannot be read right now (held by another
/// program for a moment on Windows) is retried briefly instead of being taken for « signed out ».
fn read_session_file(path: &Path) -> Option<String> {
    for attempt in 0..6u64 {
        match std::fs::read_to_string(path) {
            Ok(text) => return Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => std::thread::sleep(Duration::from_millis(15 * (attempt + 1))),
        }
    }
    None
}

fn load_session_unlocked(data_dir: &Path, base_url: &str) -> Option<StoredSession> {
    let text = read_session_file(&session_path(data_dir))?;
    let session: StoredSession = serde_json::from_str(&text).ok()?;
    let normalized = base_url.trim_end_matches('/');
    if session.server_url.trim_end_matches('/') != normalized
        || session.access_token.is_empty()
        || session.refresh_token.is_empty()
    {
        return None;
    }
    Some(session)
}

pub fn clear_session(data_dir: &Path) {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_file(session_path(data_dir));
}

/// Changes the stored session in place (read, change, write under the file lock), so a field
/// update such as the cached profile never puts back a refresh token that was already rotated.
fn update_session(data_dir: &Path, base_url: &str, change: impl FnOnce(&mut StoredSession)) {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut s) = load_session_unlocked(data_dir, base_url) {
        change(&mut s);
        let _ = save_session_unlocked(data_dir, &s);
    }
}

/// Removes the stored session only if it still holds `refresh_token`: a sign-in finished in the
/// meantime is never thrown away because an older token was refused.
fn clear_session_if_refresh(data_dir: &Path, base_url: &str, refresh_token: &str) -> bool {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match load_session_unlocked(data_dir, base_url) {
        Some(s) if s.refresh_token == refresh_token => {
            let _ = std::fs::remove_file(session_path(data_dir));
            true
        }
        _ => false,
    }
}

/// Cross-process advisory lock on `<data>/account.lock`, held while the refresh token is rotated:
/// two launchers sharing a data folder (an installed one and a development build) would otherwise
/// both spend the same refresh token, and the server revokes the device on reuse.
struct ProcessLock(Option<std::fs::File>);

impl ProcessLock {
    fn acquire(data_dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(data_dir);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(data_dir.join(ACCOUNT_LOCK_FILE))
            .ok();
        // A file system without locks only loses the cross-process guard, never the sign-in.
        let file = file.filter(|f| f.lock().is_ok());
        ProcessLock(file)
    }
}

impl Drop for ProcessLock {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = f.unlock();
        }
    }
}

// ---------- token exchange, automatic refresh rotation, and authenticated HTTP ----------

fn exchange_token_form(client: &Client, base_url: &str, pairs: &[(&str, &str)]) -> Result<WireTokens, String> {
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
enum RefreshReason<'a> {
    /// The stored access token is about to expire.
    Expiring,
    /// The server refused this access token (`401`): refresh only if no other request did already.
    Rejected(&'a str),
}

/// Refresh codes after which the stored refresh token can never work again (sign-in needed).
fn is_definitive_refresh_refusal(code: Option<&str>) -> bool {
    matches!(code, Some("invalid_grant" | "invalid_token" | "revoked" | "expired_token"))
}

/// Single-flight refresh: under the in-process lock and `account.lock`, re-reads the stored
/// session; if another request (or another launcher) already rotated the tokens, uses them;
/// otherwise rotates once and persists the new pair. The session is cleared only on a definitive
/// refusal of the very refresh token that was sent (`invalid_grant`…), never on a network error,
/// a timeout, a server error or an unreadable answer.
fn refresh_session_locked(data_dir: &Path, base_url: &str, reason: RefreshReason<'_>) -> Result<StoredSession, String> {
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

fn is_reauth_401(body: &str) -> bool {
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

fn send_once(_client: &Client, req: RequestBuilder) -> Result<Response, String> {
    req.send().map_err(|e| {
        api_err_with(
            "account.errors.network",
            &[("detail", e.to_string())],
            &format!("Could not reach server: {e}"),
        )
    })
}

// ---------- public policy & account endpoints ----------

pub fn fetch_policy(base_url: &str) -> Result<ServerPolicy, String> {
    fetch_policy_with_lang(base_url, "en")
}

pub fn fetch_policy_with_lang(base_url: &str, lang: &str) -> Result<ServerPolicy, String> {
    let client = http_client_for_lang(lang)?;
    let url = format!("{}/v1/policy", base_url.trim_end_matches('/'));
    let resp = client.get(&url).send().map_err(|e| {
        api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}"))
    })?;
    let status = resp.status();
    let retry = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(map_http_error(status, retry.as_deref(), &body));
    }
    let w: WirePolicy = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable policy response"))?;
    let legal_versions = w.legal_versions.and_then(|lv| {
        let terms = lv.terms.trim().to_string();
        let privacy = lv.privacy.trim().to_string();
        if terms.is_empty() && privacy.is_empty() {
            None
        } else {
            Some(LegalVersions { terms, privacy })
        }
    });
    Ok(ServerPolicy {
        paused: w.paused,
        min_launcher_version: w.min_launcher_version,
        version: w.version,
        online_enabled: w.online_enabled,
        legal_versions,
    })
}

pub fn fetch_me(data_dir: &Path, base_url: &str) -> Result<AccountProfile, String> {
    let url = format!("{}/v1/me", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireProfile = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable profile response"))?;
    let profile: AccountProfile = wire.into();
    update_session(data_dir, base_url, |s| s.cached_profile = Some(profile.clone()));
    Ok(profile)
}

/// Returns the account status. When `base_url` is `None`, performs zero network and disk I/O.
pub fn account_status(data_dir: &Path, base_url: Option<&str>) -> AccountStatus {
    let Some(base_url) = base_url else {
        return AccountStatus {
            configured: false,
            signed_in: false,
            profile: None,
            policy: None,
            offline: false,
            server_url: None,
        };
    };
    let normalized_url = base_url.trim_end_matches('/').to_string();
    let policy = fetch_policy_with_lang(base_url, launcher_language(data_dir)).ok();
    let stored = load_session(data_dir, base_url);
    let Some(session) = stored else {
        return AccountStatus {
            configured: true,
            signed_in: false,
            profile: None,
            offline: policy.is_none(),
            policy,
            server_url: Some(normalized_url),
        };
    };
    match fetch_me(data_dir, base_url) {
        Ok(profile) => AccountStatus {
            configured: true,
            signed_in: true,
            profile: Some(profile),
            offline: false,
            policy,
            server_url: Some(normalized_url),
        },
        Err(err) => {
            // If refresh cleared the session, report signed-out; otherwise stay signed-in offline.
            let still_stored = load_session(data_dir, base_url).is_some();
            if !still_stored {
                return AccountStatus {
                    configured: true,
                    signed_in: false,
                    profile: None,
                    offline: false,
                    policy,
                    server_url: Some(normalized_url),
                };
            }
            let _ = err;
            AccountStatus {
                configured: true,
                signed_in: true,
                profile: session.cached_profile,
                offline: true,
                policy,
                server_url: Some(normalized_url),
            }
        }
    }
}

pub fn set_age(data_dir: &Path, base_url: &str, birth_year: i32) -> Result<(), String> {
    let url = format!("{}/v1/account/age", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({ "birth_year": birth_year });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

/// Lists recorded versioned legal consents and current document versions (`GET /v1/account/consents`).
pub fn list_consents(data_dir: &Path, base_url: &str) -> Result<AccountConsents, String> {
    let url = format!("{}/v1/account/consents", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireAccountConsents = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable consents response"))?;
    let cv = wire.current_versions.unwrap_or(WireLegalVersions {
        terms: String::new(),
        privacy: String::new(),
    });
    Ok(AccountConsents {
        current_versions: LegalVersions {
            terms: cv.terms,
            privacy: cv.privacy,
        },
        consents: wire.consents.into_iter().map(Into::into).collect(),
    })
}

fn validate_doc_version(raw: &str) -> Result<&str, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(crate::error::fail("account.badDocVersion").into());
    }
    Ok(trimmed)
}

/// Records explicit versioned consent for `terms` or `privacy` (`POST /v1/account/consents`).
pub fn accept_consent(
    data_dir: &Path,
    base_url: &str,
    doc_kind: &str,
    doc_version: &str,
) -> Result<ConsentRecord, String> {
    let kind = doc_kind.trim();
    if !matches!(kind, "terms" | "privacy") {
        return Err(crate::error::fail("account.badDocKind").into());
    }
    let version = validate_doc_version(doc_version)?;
    let url = format!("{}/v1/account/consents", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "doc_kind": kind,
        "doc_version": version,
    });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireConsentRecord = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable consent response"))?;
    Ok(wire.into())
}

/// Lists DSA Art. 17 reasoned moderation sanctions and appeal state (`GET /v1/account/sanctions`).
pub fn list_sanctions(data_dir: &Path, base_url: &str) -> Result<Vec<AccountSanction>, String> {
    let url = format!("{}/v1/account/sanctions", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireSanctions = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable sanctions response"))?;
    Ok(wire.sanctions.into_iter().map(Into::into).collect())
}

/// Submits a single human-reviewed DSA Art. 17 appeal for a sanction (`POST /v1/account/sanctions/{id}/appeal`).
pub fn appeal_sanction(
    data_dir: &Path,
    base_url: &str,
    sanction_id: &str,
    reason: &str,
) -> Result<SanctionAppealResult, String> {
    if !valid_path_id(sanction_id) {
        return Err(api_err("account.errors.badId", "Invalid sanction identifier"));
    }
    let text = reason.trim();
    if text.is_empty()
        || text.chars().count() > APPEAL_TEXT_MAX_CHARS
        || text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(crate::error::fail("account.badAppealText").into());
    }
    let url = format!("{}/v1/account/sanctions/{sanction_id}/appeal", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({ "appeal_text": text });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireSanctionAppealResult = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable appeal response"))?;
    Ok(SanctionAppealResult {
        id: wire.id,
        appeal_status: wire.appeal_status,
        appeal_text: wire.appeal_text,
        appealed_at: wire.appealed_at,
    })
}

/// Opens a server legal document (`terms` or `privacy`) in the system browser using the player's UI language.
pub fn open_legal_doc(data_dir: &Path, base_url: &str, doc_kind: &str, lang: Option<&str>) -> Result<(), String> {
    let chosen = match lang.map(str::trim).filter(|s| !s.is_empty()) {
        Some(l) => normalize_accept_language(Some(l)),
        None => launcher_language(data_dir),
    };
    let url = legal_doc_url(base_url, doc_kind, chosen)?;
    open_system_browser(&url)
}

pub fn list_devices(data_dir: &Path, base_url: &str) -> Result<Vec<DeviceInfo>, String> {
    let url = format!("{}/v1/devices", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireDevices = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable devices response"))?;
    Ok(wire
        .devices
        .into_iter()
        .map(|d| DeviceInfo {
            id: d.id,
            name: d.name,
            platform: d.platform,
            created_at: d.created_at,
            last_seen_at: d.last_seen_at,
            current: d.current,
        })
        .collect())
}

pub fn remove_device(data_dir: &Path, base_url: &str, device_id: &str) -> Result<(), String> {
    if !valid_path_id(device_id) {
        return Err(api_err("account.errors.badId", "Invalid device identifier"));
    }
    let url = format!("{}/v1/devices/{device_id}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url))?;
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

/// Signs out by revoking the refresh token on the server (`POST /oauth/revoke`) and clearing local tokens.
pub fn logout(data_dir: &Path, base_url: &str) -> Result<(), String> {
    if let Some(session) = load_session(data_dir, base_url) {
        if let Ok(client) = http_client_for_lang(launcher_language(data_dir)) {
            let url = format!("{}/oauth/revoke", base_url.trim_end_matches('/'));
            let _ = client
                .post(&url)
                .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(form_encode(&[("token", &session.refresh_token)]))
                .send();
        }
    }
    clear_session(data_dir);
    Ok(())
}

/// Schedules discreet account deletion (`DELETE /v1/account`, 30-day grace period, all devices signed out).
pub fn delete_account(
    data_dir: &Path,
    base_url: &str,
    password: Option<&str>,
    totp: Option<&str>,
) -> Result<DeletionScheduled, String> {
    let url = format!("{}/v1/account", base_url.trim_end_matches('/'));
    let mut payload = serde_json::Map::new();
    if let Some(p) = password.filter(|s| !s.is_empty()) {
        payload.insert("password".into(), serde_json::Value::String(p.to_string()));
    }
    if let Some(code) = totp.map(str::trim).filter(|s| !s.is_empty()) {
        payload.insert("totp".into(), serde_json::Value::String(code.to_string()));
    }
    let body_val = serde_json::Value::Object(payload);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url).json(&body_val))?;
    let text = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable deletion response"))?;
    let scheduled = v
        .get("deletion_scheduled_for")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    clear_session(data_dir);
    Ok(DeletionScheduled { deletion_scheduled_for: scheduled })
}

/// Cancels a pending 30-day account deletion after signing back in (`POST /v1/account/deletion/cancel`).
pub fn cancel_deletion(data_dir: &Path, base_url: &str) -> Result<(), String> {
    let url = format!("{}/v1/account/deletion/cancel", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

/// Two-factor step 1: a new secret, not active until a right code is sent back.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TotpSetup {
    pub secret: String,
    pub otpauth_uri: String,
    /// The same link as a QR code (SVG), for the authenticator app on the phone.
    pub qr_svg: String,
}

pub fn totp_setup(data_dir: &Path, base_url: &str, password: Option<&str>) -> Result<TotpSetup, String> {
    let url = format!("{}/v1/account/2fa/setup", base_url.trim_end_matches('/'));
    let mut payload = serde_json::Map::new();
    if let Some(p) = password.filter(|s| !s.is_empty()) {
        payload.insert("password".into(), serde_json::Value::String(p.to_string()));
    }
    let body_val = serde_json::Value::Object(payload);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&body_val))?;
    let text = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable two-factor response"))?;
    let field = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let uri = field("otpauth_uri");
    let qr_svg = qrcode::QrCode::new(uri.as_bytes())
        .map(|q| q.render::<qrcode::render::svg::Color>().min_dimensions(180, 180).quiet_zone(true).build())
        .unwrap_or_default();
    Ok(TotpSetup { secret: field("secret"), otpauth_uri: uri, qr_svg })
}

/// Two-factor step 2: a right code turns it on; the recovery codes come back once.
pub fn totp_enable(data_dir: &Path, base_url: &str, code: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/v1/account/2fa/enable", base_url.trim_end_matches('/'));
    let body_val = serde_json::json!({ "code": code.trim() });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&body_val))?;
    let text = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable two-factor response"))?;
    Ok(v.get("recovery_codes")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
        .unwrap_or_default())
}

// ---------- Online multiplayer endpoints (strictly separated from solo saves) ----------

/// The online games (`?game=` of the server, roadmap 5.8).
pub const ONLINE_GAME_IE1: &str = "ie1";
pub const ONLINE_GAME_IE2: &str = "ie2";
/// The IE2 cartridges playable online (French Feu and Glace: one game, one world).
pub const ONLINE_IE2_CARTRIDGES: &[&str] = &["BEEF", "BEBF"];
/// The looks of an IE2 online character (server `ie_protocol::IE2_LOOKS`): the default only.
pub const ONLINE_IE2_LOOKS: [u16; 1] = [ONLINE_DEFAULT_LOOK];

/// The online game chosen on the Multiplayer side: account calls (`characters/me`, friends,
/// clubs...) are about this game's character.
static ONLINE_GAME: Mutex<&'static str> = Mutex::new(ONLINE_GAME_IE1);

/// The online game of a cartridge code; `None` when the cartridge does not play online.
pub fn online_game_of(cartridge: &str) -> Option<&'static str> {
    let code = cartridge.trim().to_ascii_uppercase();
    if ONLINE_IE1_CARTRIDGES.contains(&code.as_str()) {
        Some(ONLINE_GAME_IE1)
    } else if ONLINE_IE2_CARTRIDGES.contains(&code.as_str()) {
        Some(ONLINE_GAME_IE2)
    } else {
        None
    }
}

/// Reads an online game name (`ie1`, `ie2`).
pub fn parse_online_game(game: &str) -> Result<&'static str, String> {
    match game.trim().to_ascii_lowercase().as_str() {
        "ie1" => Ok(ONLINE_GAME_IE1),
        "ie2" => Ok(ONLINE_GAME_IE2),
        _ => Err(api_err("online.errors.unsupportedGame", "This game does not play online")),
    }
}

/// Chooses the game of the next account calls.
pub fn set_online_game(game: &str) -> Result<&'static str, String> {
    let g = parse_online_game(game)?;
    *ONLINE_GAME.lock().unwrap_or_else(|e| e.into_inner()) = g;
    Ok(g)
}

/// The game of account calls.
pub fn online_game() -> &'static str {
    *ONLINE_GAME.lock().unwrap_or_else(|e| e.into_inner())
}

/// The address of an account-level online route for `game`: `?game=` is added for IE2 only, so
/// IE1 calls stay exactly what older servers know.
pub fn online_url_in(base_url: &str, path: &str, game: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if game == ONLINE_GAME_IE1 {
        return format!("{base}{path}");
    }
    let sep = if path.contains('?') { '&' } else { '?' };
    format!("{base}{path}{sep}game={game}")
}

/// [`online_url_in`] for the game chosen on the Multiplayer side.
fn online_url(base_url: &str, path: &str) -> String {
    online_url_in(base_url, path, online_game())
}

/// The looks a character of `game` may take, as the launcher knows them.
pub fn online_looks_of(game: &str) -> &'static [u16] {
    if game == ONLINE_GAME_IE2 {
        &ONLINE_IE2_LOOKS
    } else {
        &ONLINE_IE1_LOOKS
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineServerStatus {
    pub enabled: bool,
    pub protocol_version: u32,
    pub games: Vec<String>,
    pub cartridges: Vec<String>,
    /// What each open game offers online (`game_details`); empty from older servers.
    pub game_details: Vec<OnlineGameDetails>,
    pub online_players: usize,
    pub max_players: usize,
    pub queue_len: usize,
    pub reserved_slots: usize,
}

/// One game open online (`GET /v1/online/status`, `game_details`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineGameDetails {
    pub game: String,
    pub cartridges: Vec<String>,
    pub looks: Vec<u16>,
    /// Live PvP matches (ranked, challenges, spectating) exist for this game.
    pub pvp: bool,
    /// Made-to-measure avatars exist for this game.
    pub avatar: bool,
    pub min_protocol_version: u32,
}

#[derive(Debug, Deserialize)]
struct WireOnlineGameDetails {
    #[serde(default)]
    game: String,
    #[serde(default)]
    cartridges: Vec<String>,
    #[serde(default)]
    looks: Vec<u16>,
    #[serde(default)]
    pvp: bool,
    /// Older servers do not say: only IE1 had avatars then.
    #[serde(default)]
    avatar: Option<bool>,
    #[serde(default)]
    min_protocol_version: u32,
}

impl From<WireOnlineGameDetails> for OnlineGameDetails {
    fn from(w: WireOnlineGameDetails) -> Self {
        let avatar = w.avatar.unwrap_or(w.game == ONLINE_GAME_IE1);
        Self {
            game: w.game,
            cartridges: w.cartridges,
            looks: w.looks,
            pvp: w.pvp,
            avatar,
            min_protocol_version: w.min_protocol_version,
        }
    }
}

#[derive(Debug, Deserialize)]
struct WireOnlineStatus {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    protocol_version: u32,
    #[serde(default)]
    games: Vec<String>,
    #[serde(default)]
    cartridges: Vec<String>,
    #[serde(default)]
    game_details: Vec<WireOnlineGameDetails>,
    #[serde(default)]
    online_players: usize,
    #[serde(default)]
    max_players: usize,
    #[serde(default)]
    queue_len: usize,
    #[serde(default)]
    reserved_slots: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineSaveInfo {
    pub version: i32,
    pub sha256: String,
    pub summary: serde_json::Value,
    pub saved_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineCharacter {
    pub id: String,
    pub game: String,
    pub cartridge: String,
    pub name: String,
    pub team_name: String,
    pub map_id: i32,
    pub created_at: Option<String>,
    pub save: Option<OnlineSaveInfo>,
    /// The look other players see on the map ([`ONLINE_IE1_LOOKS`]).
    pub look: u16,
    /// The looks the server allows (its list, or [`ONLINE_IE1_LOOKS`] when it sends none).
    pub looks: Vec<u16>,
    /// The avatar built part by part (avatar.rs), drawn instead of the look; none when unset.
    pub avatar: Option<crate::avatar::Avatar>,
}

/// The looks an online character can take: IE1 character IDs (server `ie_protocol::IE1_LOOKS`).
/// The engine draws that character's field sprite from each player's own cartridge; the launcher
/// shows names only. Mark (`1`) is the default.
pub const ONLINE_IE1_LOOKS: [u16; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 30];
pub const ONLINE_DEFAULT_LOOK: u16 = 1;

fn default_online_look() -> u16 {
    ONLINE_DEFAULT_LOOK
}

fn allowed_looks(from_server: Vec<u16>) -> Vec<u16> {
    if from_server.is_empty() {
        ONLINE_IE1_LOOKS.to_vec()
    } else {
        from_server
    }
}

#[derive(Debug, Deserialize)]
struct WireOnlineSaveInfo {
    version: i32,
    sha256: String,
    #[serde(default)]
    summary: serde_json::Value,
    #[serde(default)]
    saved_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineCharacter {
    id: String,
    #[serde(default)]
    game: String,
    cartridge: String,
    name: String,
    team_name: String,
    #[serde(default)]
    map_id: i32,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    save: Option<WireOnlineSaveInfo>,
    #[serde(default = "default_online_look")]
    look: u16,
    #[serde(default)]
    looks: Vec<u16>,
    /// Older servers send none; a value the launcher cannot read counts as none.
    #[serde(default, deserialize_with = "lenient_avatar")]
    avatar: Option<crate::avatar::Avatar>,
}

fn lenient_avatar<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<crate::avatar::Avatar>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<crate::avatar::Avatar>(v).ok().filter(|a| a.in_range()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineQueueState {
    pub status: String,
    pub position: Option<usize>,
    pub queue_len: Option<usize>,
    pub online_players: usize,
    pub max_players: usize,
    pub estimated_wait_secs: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineQueueState {
    status: String,
    #[serde(default)]
    position: Option<usize>,
    #[serde(default)]
    queue_len: Option<usize>,
    #[serde(default)]
    online_players: usize,
    #[serde(default)]
    max_players: usize,
    #[serde(default)]
    estimated_wait_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineTicketResult {
    pub status: String,
    pub ticket: Option<String>,
    pub expires_in: Option<i64>,
    pub protocol_version: Option<u32>,
    pub ws_path: Option<String>,
    pub position: Option<usize>,
    pub queue_len: Option<usize>,
    pub online_players: Option<usize>,
    pub max_players: Option<usize>,
    pub estimated_wait_secs: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineTicket {
    status: String,
    #[serde(default)]
    ticket: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    protocol_version: Option<u32>,
    #[serde(default)]
    ws_path: Option<String>,
    #[serde(default)]
    position: Option<usize>,
    #[serde(default)]
    queue_len: Option<usize>,
    #[serde(default)]
    online_players: Option<usize>,
    #[serde(default)]
    max_players: Option<usize>,
    #[serde(default)]
    estimated_wait_secs: Option<u64>,
}

/// Public, privacy-safe summary of one participant in a live PvP match (`GET /v1/online/matches/live`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLiveMatchPlayer {
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineLiveMatchPlayer {
    #[serde(default)]
    character_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    cartridge: String,
}

/// Public, privacy-safe summary of one active live PvP match (`GET /v1/online/matches/live`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLiveMatch {
    pub match_id: String,
    pub mode: String,
    pub rated: bool,
    pub phase: String,
    pub home: OnlineLiveMatchPlayer,
    pub away: OnlineLiveMatchPlayer,
    pub score_home: u8,
    pub score_away: u8,
    pub tick: u32,
    pub spectator_count: usize,
    pub max_spectators: usize,
    pub spectatable: bool,
    pub started_at_ms: i64,
}

#[derive(Debug, Deserialize)]
struct WireOnlineLiveMatch {
    match_id: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    rated: bool,
    #[serde(default)]
    phase: String,
    home: WireOnlineLiveMatchPlayer,
    away: WireOnlineLiveMatchPlayer,
    #[serde(default)]
    score_home: u8,
    #[serde(default)]
    score_away: u8,
    #[serde(default)]
    tick: u32,
    #[serde(default)]
    spectator_count: usize,
    #[serde(default)]
    max_spectators: usize,
    #[serde(default)]
    spectatable: bool,
    #[serde(default)]
    started_at_ms: i64,
}

/// Response payload from `GET /v1/online/matches/live`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLiveMatches {
    pub active_count: usize,
    pub total_spectators: usize,
    pub matches: Vec<OnlineLiveMatch>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineLiveMatches {
    #[serde(default)]
    active_count: usize,
    #[serde(default)]
    total_spectators: usize,
    #[serde(default)]
    matches: Vec<WireOnlineLiveMatch>,
}

/// One ranked player entry in the public seasonal Elo leaderboard (`GET /v1/online/leaderboard`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLeaderboardEntry {
    pub rank: usize,
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub elo: i32,
    pub wins: i32,
    pub losses: i32,
    pub draws: i32,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineLeaderboardEntry {
    #[serde(default)]
    rank: usize,
    character_id: String,
    name: String,
    #[serde(default)]
    cartridge: String,
    #[serde(default)]
    elo: i32,
    #[serde(default)]
    wins: i32,
    #[serde(default)]
    losses: i32,
    #[serde(default)]
    draws: i32,
    #[serde(default)]
    updated_at: String,
}

/// Response payload from `GET /v1/online/leaderboard`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLeaderboard {
    pub season: i32,
    pub entries: Vec<OnlineLeaderboardEntry>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineLeaderboard {
    season: i32,
    #[serde(default)]
    entries: Vec<WireOnlineLeaderboardEntry>,
}

/// Seasonal Elo rating snapshot for the signed-in online character (`GET /v1/online/matches/me`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineRating {
    pub season: i32,
    pub elo: i32,
    pub wins: i32,
    pub losses: i32,
    pub draws: i32,
}

#[derive(Debug, Deserialize)]
struct WireOnlineRating {
    season: i32,
    elo: i32,
    #[serde(default)]
    wins: i32,
    #[serde(default)]
    losses: i32,
    #[serde(default)]
    draws: i32,
}

/// One historical PvP match entry for the signed-in online character (`GET /v1/online/matches/me`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineMatchHistoryEntry {
    pub id: String,
    pub mode: String,
    pub status: String,
    pub opponent_character_id: String,
    pub opponent_name: String,
    pub opponent_cartridge: String,
    pub my_score: Option<i16>,
    pub opponent_score: Option<i16>,
    pub elo_delta: i32,
    pub created_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineMatchHistoryEntry {
    id: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    opponent_character_id: String,
    #[serde(default)]
    opponent_name: String,
    #[serde(default)]
    opponent_cartridge: String,
    #[serde(default)]
    my_score: Option<i16>,
    #[serde(default)]
    opponent_score: Option<i16>,
    #[serde(default)]
    elo_delta: i32,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    finished_at: Option<String>,
}

/// Personal seasonal rating and recent match history (`GET /v1/online/matches/me`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineMyMatches {
    pub rating: OnlineRating,
    pub matches: Vec<OnlineMatchHistoryEntry>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineMyMatches {
    rating: WireOnlineRating,
    #[serde(default)]
    matches: Vec<WireOnlineMatchHistoryEntry>,
}

/// Public IE1 online server status (`GET /v1/online/status`).
pub fn online_status(base_url: &str) -> Result<OnlineServerStatus, String> {
    online_status_with_lang(base_url, "en")
}

/// Public IE1 online server status (`GET /v1/online/status`) with an explicit `Accept-Language` header.
pub fn online_status_with_lang(base_url: &str, lang: &str) -> Result<OnlineServerStatus, String> {
    let client = http_client_for_lang(lang)?;
    let url = format!("{}/v1/online/status", base_url.trim_end_matches('/'));
    let resp = client.get(&url).send().map_err(|e| {
        api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}"))
    })?;
    let status = resp.status();
    let retry = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(map_http_error(status, retry.as_deref(), &body));
    }
    let w: WireOnlineStatus = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable online status"))?;
    Ok(OnlineServerStatus {
        enabled: w.enabled,
        protocol_version: w.protocol_version,
        games: w.games,
        cartridges: w.cartridges,
        game_details: w.game_details.into_iter().map(Into::into).collect(),
        online_players: w.online_players,
        max_players: w.max_players,
        queue_len: w.queue_len,
        reserved_slots: w.reserved_slots,
    })
}

/// Public read-only summary of active live PvP matches (`GET /v1/online/matches/live`).
pub fn online_live_matches(base_url: &str) -> Result<OnlineLiveMatches, String> {
    online_live_matches_with_lang(base_url, "en")
}

/// Public read-only summary of active live PvP matches (`GET /v1/online/matches/live`) with an
/// explicit `Accept-Language` header.
pub fn online_live_matches_with_lang(base_url: &str, lang: &str) -> Result<OnlineLiveMatches, String> {
    let client = http_client_for_lang(lang)?;
    let url = format!("{}/v1/online/matches/live", base_url.trim_end_matches('/'));
    let resp = client.get(&url).send().map_err(|e| {
        api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}"))
    })?;
    let status = resp.status();
    let retry = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(map_http_error(status, retry.as_deref(), &body));
    }
    let w: WireOnlineLiveMatches = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable live matches response"))?;
    Ok(OnlineLiveMatches {
        active_count: w.active_count,
        total_spectators: w.total_spectators,
        matches: w
            .matches
            .into_iter()
            .map(|m| OnlineLiveMatch {
                match_id: m.match_id,
                mode: m.mode,
                rated: m.rated,
                phase: m.phase,
                home: OnlineLiveMatchPlayer {
                    character_id: m.home.character_id,
                    name: m.home.name,
                    cartridge: m.home.cartridge,
                },
                away: OnlineLiveMatchPlayer {
                    character_id: m.away.character_id,
                    name: m.away.name,
                    cartridge: m.away.cartridge,
                },
                score_home: m.score_home,
                score_away: m.score_away,
                tick: m.tick,
                spectator_count: m.spectator_count,
                max_spectators: m.max_spectators,
                spectatable: m.spectatable,
                started_at_ms: m.started_at_ms,
            })
            .collect(),
    })
}

/// Public read-only seasonal Elo leaderboard (`GET /v1/online/leaderboard`).
pub fn online_leaderboard(base_url: &str, season: Option<i32>) -> Result<OnlineLeaderboard, String> {
    online_leaderboard_with_lang(base_url, season, "en")
}

/// Public read-only seasonal Elo leaderboard (`GET /v1/online/leaderboard[?season=<n>]`) with an
/// explicit `Accept-Language` header.
pub fn online_leaderboard_with_lang(
    base_url: &str,
    season: Option<i32>,
    lang: &str,
) -> Result<OnlineLeaderboard, String> {
    let client = http_client_for_lang(lang)?;
    let base = base_url.trim_end_matches('/');
    let url = match season {
        Some(s) => format!("{base}/v1/online/leaderboard?season={}", s.max(1)),
        None => format!("{base}/v1/online/leaderboard"),
    };
    let resp = client.get(&url).send().map_err(|e| {
        api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}"))
    })?;
    let status = resp.status();
    let retry = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(map_http_error(status, retry.as_deref(), &body));
    }
    let w: WireOnlineLeaderboard = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable leaderboard response"))?;
    Ok(OnlineLeaderboard {
        season: w.season,
        entries: w
            .entries
            .into_iter()
            .map(|e| OnlineLeaderboardEntry {
                rank: e.rank,
                character_id: e.character_id,
                name: e.name,
                cartridge: e.cartridge,
                elo: e.elo,
                wins: e.wins,
                losses: e.losses,
                draws: e.draws,
                updated_at: e.updated_at,
            })
            .collect(),
    })
}

fn parse_online_my_matches(
    status: StatusCode,
    retry_after: Option<&str>,
    body: &str,
) -> Result<OnlineMyMatches, String> {
    if !status.is_success() {
        return Err(map_http_error(status, retry_after, body));
    }
    let w: WireOnlineMyMatches = serde_json::from_str(body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable match history response"))?;
    Ok(OnlineMyMatches {
        rating: OnlineRating {
            season: w.rating.season,
            elo: w.rating.elo,
            wins: w.rating.wins,
            losses: w.rating.losses,
            draws: w.rating.draws,
        },
        matches: w
            .matches
            .into_iter()
            .map(|m| OnlineMatchHistoryEntry {
                id: m.id,
                mode: m.mode,
                status: m.status,
                opponent_character_id: m.opponent_character_id,
                opponent_name: m.opponent_name,
                opponent_cartridge: m.opponent_cartridge,
                my_score: m.my_score,
                opponent_score: m.opponent_score,
                elo_delta: m.elo_delta,
                created_at: m.created_at,
                finished_at: m.finished_at,
            })
            .collect(),
    })
}

/// Fetches the signed-in character's seasonal rating and recent match history (`GET /v1/online/matches/me`)
/// using an explicit Bearer access token and `Accept-Language` header.
pub fn online_my_matches_with_lang(
    base_url: &str,
    access_token: &str,
    lang: &str,
) -> Result<OnlineMyMatches, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err(api_err("account.errors.notSignedIn", "Sign in to your IE Recomp account first"));
    }
    let client = http_client_for_lang(lang)?;
    let url = online_url(base_url, "/v1/online/matches/me");
    let resp = client.get(&url).bearer_auth(token).send().map_err(|e| {
        api_err_with("account.errors.network", &[("detail", e.to_string())], &format!("Could not reach server: {e}"))
    })?;
    let status = resp.status();
    let retry = resp.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()).map(String::from);
    let body = resp.text().unwrap_or_default();
    parse_online_my_matches(status, retry.as_deref(), &body)
}

/// Fetches the signed-in character's seasonal rating and recent match history (`GET /v1/online/matches/me`)
/// with automatic session token refresh rotation and launcher `Accept-Language`.
pub fn online_my_matches(data_dir: &Path, base_url: &str) -> Result<OnlineMyMatches, String> {
    let url = online_url(base_url, "/v1/online/matches/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
    let body = String::from_utf8_lossy(&bytes);
    parse_online_my_matches(status, retry, &body)
}

// ---------- IE1 Online Social & Co-op History (5.2 friends, clubs, trades; 5.4 co-op milestones) ----------

/// One accepted friend returned by `GET /v1/online/friends`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriend {
    pub id: String,
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub online: bool,
    pub map_id: Option<u32>,
    pub channel_id: Option<u16>,
    pub since: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineFriend {
    id: String,
    character_id: String,
    name: String,
    #[serde(default)]
    cartridge: String,
    #[serde(default)]
    online: bool,
    #[serde(default)]
    map_id: Option<u32>,
    #[serde(default)]
    channel_id: Option<u16>,
    #[serde(default)]
    since: String,
}

/// One pending incoming or outgoing friend request returned by `GET /v1/online/friends`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriendRequest {
    pub id: String,
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineFriendRequest {
    id: String,
    character_id: String,
    name: String,
    #[serde(default)]
    cartridge: String,
    #[serde(default)]
    created_at: String,
}

/// Complete friends list and pending requests (`GET /v1/online/friends`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriends {
    pub friends: Vec<OnlineFriend>,
    pub incoming_requests: Vec<OnlineFriendRequest>,
    pub outgoing_requests: Vec<OnlineFriendRequest>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineFriends {
    friends: Vec<WireOnlineFriend>,
    #[serde(default)]
    incoming_requests: Vec<WireOnlineFriendRequest>,
    #[serde(default)]
    outgoing_requests: Vec<WireOnlineFriendRequest>,
}

/// Receipt returned by `POST /v1/online/friends/requests`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriendRequestReceipt {
    pub id: String,
    pub status: String,
    pub target_character_id: String,
    pub target_name: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineFriendRequestReceipt {
    id: String,
    #[serde(default)]
    status: String,
    target_character_id: String,
    #[serde(default)]
    target_name: String,
}

/// Result returned by `POST /v1/online/friends/{id}/accept`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriendAcceptResult {
    pub id: String,
    pub status: String,
    pub friend_character_id: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineFriendAcceptResult {
    id: String,
    #[serde(default)]
    status: String,
    friend_character_id: String,
}

/// One member inside a player club (`GET /v1/online/clubs/me` or `POST /v1/online/clubs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClubMember {
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub role: String,
    pub online: bool,
    pub joined_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineClubMember {
    character_id: String,
    name: String,
    #[serde(default)]
    cartridge: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    online: bool,
    #[serde(default)]
    joined_at: Option<String>,
}

/// Current player club details and roster (`GET /v1/online/clubs/me` and `POST /v1/online/clubs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClub {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub leader_character_id: String,
    pub my_role: String,
    pub created_at: Option<String>,
    pub members: Vec<OnlineClubMember>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineClub {
    id: String,
    name: String,
    tag: String,
    leader_character_id: String,
    #[serde(default, alias = "role")]
    my_role: String,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    members: Vec<WireOnlineClubMember>,
}

impl From<WireOnlineClub> for OnlineClub {
    fn from(w: WireOnlineClub) -> Self {
        Self {
            id: w.id,
            name: w.name,
            tag: w.tag,
            leader_character_id: w.leader_character_id,
            my_role: if w.my_role.is_empty() { "member".into() } else { w.my_role },
            created_at: w.created_at,
            members: w
                .members
                .into_iter()
                .map(|m| OnlineClubMember {
                    character_id: m.character_id,
                    name: m.name,
                    cartridge: m.cartridge,
                    role: if m.role.is_empty() { "member".into() } else { m.role },
                    online: m.online,
                    joined_at: m.joined_at,
                })
                .collect(),
        }
    }
}

/// Membership confirmation returned by `POST /v1/online/clubs/join/{club_id}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClubMembership {
    pub club_id: String,
    pub name: String,
    pub tag: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineClubMembership {
    club_id: String,
    name: String,
    tag: String,
    #[serde(default)]
    role: String,
}

/// Leave or disband receipt returned by `POST /v1/online/clubs/leave`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClubLeaveResult {
    pub status: String,
    pub club_id: String,
    pub new_leader_character_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireOnlineClubLeaveResult {
    status: String,
    club_id: String,
    #[serde(default)]
    new_leader_character_id: Option<String>,
}

/// One completed trade receipt returned by `GET /v1/online/trades/me`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineTradeReceipt {
    pub id: String,
    pub partner_character_id: String,
    pub partner_name: String,
    pub partner_cartridge: String,
    pub given: serde_json::Value,
    pub received: serde_json::Value,
    pub completed_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineTradeReceipt {
    id: String,
    partner_character_id: String,
    partner_name: String,
    #[serde(default)]
    partner_cartridge: String,
    #[serde(default)]
    given: serde_json::Value,
    #[serde(default)]
    received: serde_json::Value,
    #[serde(default)]
    completed_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineMyTrades {
    trades: Vec<WireOnlineTradeReceipt>,
}

/// One recorded co-op story milestone returned by `GET /v1/online/coop/milestones/me` (roadmap 5.4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineCoopMilestone {
    pub id: String,
    pub party_id: String,
    pub chapter: i16,
    pub milestone_id: i32,
    pub leader_character_id: String,
    pub participant_count: i32,
    pub recorded_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineCoopMilestone {
    id: String,
    party_id: String,
    chapter: i16,
    milestone_id: i32,
    leader_character_id: String,
    participant_count: i32,
    #[serde(default)]
    recorded_at: String,
}

#[derive(Debug, Deserialize)]
struct WireOnlineMyCoopMilestones {
    milestones: Vec<WireOnlineCoopMilestone>,
}

/// Lists accepted friends and pending incoming/outgoing requests (`GET /v1/online/friends`).
pub fn online_friends(data_dir: &Path, base_url: &str) -> Result<OnlineFriends, String> {
    let url = online_url(base_url, "/v1/online/friends");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineFriends = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable friends response"))?;
    Ok(OnlineFriends {
        friends: w
            .friends
            .into_iter()
            .map(|f| OnlineFriend {
                id: f.id,
                character_id: f.character_id,
                name: f.name,
                cartridge: f.cartridge,
                online: f.online,
                map_id: f.map_id,
                channel_id: f.channel_id,
                since: f.since,
            })
            .collect(),
        incoming_requests: w
            .incoming_requests
            .into_iter()
            .map(|r| OnlineFriendRequest {
                id: r.id,
                character_id: r.character_id,
                name: r.name,
                cartridge: r.cartridge,
                created_at: r.created_at,
            })
            .collect(),
        outgoing_requests: w
            .outgoing_requests
            .into_iter()
            .map(|r| OnlineFriendRequest {
                id: r.id,
                character_id: r.character_id,
                name: r.name,
                cartridge: r.cartridge,
                created_at: r.created_at,
            })
            .collect(),
    })
}

/// Sends a friend request by character name or character ID (`POST /v1/online/friends/requests`).
pub fn online_send_friend_request(
    data_dir: &Path,
    base_url: &str,
    target_name: Option<&str>,
    target_character_id: Option<&str>,
) -> Result<OnlineFriendRequestReceipt, String> {
    let payload = if let Some(raw_id) = target_character_id.map(str::trim).filter(|s| !s.is_empty()) {
        if !valid_path_id(raw_id) {
            return Err(api_err("online.errors.badId", "Invalid online identifier"));
        }
        serde_json::json!({ "target_character_id": raw_id })
    } else if let Some(raw_name) = target_name.map(str::trim).filter(|s| !s.is_empty()) {
        if raw_name.chars().count() > 64 || raw_name.chars().any(|c| c.is_control()) {
            return Err(api_err("online.errors.badName", "That name is not allowed; choose another name"));
        }
        serde_json::json!({ "target_name": raw_name })
    } else {
        return Err(api_err("online.errors.missingTarget", "Enter a player name first"));
    };

    let url = online_url(base_url, "/v1/online/friends/requests");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.playerNotFound", "No online player matches that name"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineFriendRequestReceipt = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable friend request response"))?;
    Ok(OnlineFriendRequestReceipt {
        id: w.id,
        status: w.status,
        target_character_id: w.target_character_id,
        target_name: w.target_name,
    })
}

/// Accepts an incoming friend request (`POST /v1/online/friends/{id}/accept`).
pub fn online_accept_friend_request(
    data_dir: &Path,
    base_url: &str,
    friendship_id: &str,
) -> Result<OnlineFriendAcceptResult, String> {
    let id = friendship_id.trim();
    if !valid_path_id(id) {
        return Err(api_err("online.errors.badId", "Invalid online identifier"));
    }
    let url = online_url(base_url, &format!("/v1/online/friends/{id}/accept"));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.friendNotFound", "That friend request no longer exists"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineFriendAcceptResult = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable accept friend response"))?;
    Ok(OnlineFriendAcceptResult {
        id: w.id,
        status: w.status,
        friend_character_id: w.friend_character_id,
    })
}

/// Removes an accepted friend or cancels/declines a pending request (`DELETE /v1/online/friends/{id}`).
pub fn online_remove_friend(data_dir: &Path, base_url: &str, id: &str) -> Result<(), String> {
    let clean = id.trim();
    if !valid_path_id(clean) {
        return Err(api_err("online.errors.badId", "Invalid online identifier"));
    }
    let url = online_url(base_url, &format!("/v1/online/friends/{clean}"));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url))?;
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.friendNotFound", "That friend or request no longer exists"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

/// Fetches the signed-in character's current club and member roster (`GET /v1/online/clubs/me`);
/// returns `Ok(None)` when the character is not in any club (`404` or `null`).
pub fn online_my_club(data_dir: &Path, base_url: &str) -> Result<Option<OnlineClub>, String> {
    let url = online_url(base_url, "/v1/online/clubs/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    if body.trim() == "null" {
        return Ok(None);
    }
    let w: WireOnlineClub = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable club response"))?;
    Ok(Some(w.into()))
}

/// Creates a new player club (`POST /v1/online/clubs`).
pub fn online_create_club(
    data_dir: &Path,
    base_url: &str,
    name: &str,
    tag: &str,
) -> Result<OnlineClub, String> {
    let trimmed_name = name.trim();
    let name_len = trimmed_name.chars().count();
    if !(3..=20).contains(&name_len) || trimmed_name.chars().any(|c| c.is_control()) {
        return Err(api_err("online.errors.badClubName", "Club name must be 3 to 20 allowed characters"));
    }
    let upper_tag = tag.trim().to_ascii_uppercase();
    if upper_tag.len() < 2 || upper_tag.len() > 5 || !upper_tag.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(api_err("online.errors.badClubTag", "Club tag must be 2 to 5 letters or digits"));
    }
    let url = online_url(base_url, "/v1/online/clubs");
    let payload = serde_json::json!({
        "name": trimmed_name,
        "tag": upper_tag,
    });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineClub = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable create club response"))?;
    Ok(w.into())
}

/// Joins an existing club by its identifier (`POST /v1/online/clubs/join/{club_id}`).
pub fn online_join_club(
    data_dir: &Path,
    base_url: &str,
    club_id: &str,
) -> Result<OnlineClubMembership, String> {
    let id = club_id.trim();
    if !valid_path_id(id) {
        return Err(api_err("online.errors.badId", "Invalid online identifier"));
    }
    let url = online_url(base_url, &format!("/v1/online/clubs/join/{id}"));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.clubNotFound", "No club matches that identifier"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineClubMembership = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable join club response"))?;
    Ok(OnlineClubMembership {
        club_id: w.club_id,
        name: w.name,
        tag: w.tag,
        role: if w.role.is_empty() { "member".into() } else { w.role },
    })
}

/// Leaves the current club (`POST /v1/online/clubs/leave`), transferring leadership or disbanding if empty.
pub fn online_leave_club(data_dir: &Path, base_url: &str) -> Result<OnlineClubLeaveResult, String> {
    let url = online_url(base_url, "/v1/online/clubs/leave");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.notInClub", "You are not currently in a club"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineClubLeaveResult = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable leave club response"))?;
    Ok(OnlineClubLeaveResult {
        status: w.status,
        club_id: w.club_id,
        new_leader_character_id: w.new_leader_character_id,
    })
}

/// Fetches the recent 20 completed trade receipts for the signed-in character (`GET /v1/online/trades/me`).
pub fn online_my_trades(data_dir: &Path, base_url: &str) -> Result<Vec<OnlineTradeReceipt>, String> {
    let url = online_url(base_url, "/v1/online/trades/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineMyTrades = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable trade history response"))?;
    Ok(w.trades
        .into_iter()
        .map(|tr| OnlineTradeReceipt {
            id: tr.id,
            partner_character_id: tr.partner_character_id,
            partner_name: tr.partner_name,
            partner_cartridge: tr.partner_cartridge,
            given: tr.given,
            received: tr.received,
            completed_at: tr.completed_at,
        })
        .collect())
}

/// Fetches the recent 20 co-op story milestones where the signed-in character participated
/// (`GET /v1/online/coop/milestones/me`, roadmap 5.4).
pub fn online_my_coop_milestones(data_dir: &Path, base_url: &str) -> Result<Vec<OnlineCoopMilestone>, String> {
    let url = online_url(base_url, "/v1/online/coop/milestones/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineMyCoopMilestones = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable co-op milestones response"))?;
    Ok(w.milestones
        .into_iter()
        .map(|m| OnlineCoopMilestone {
            id: m.id,
            party_id: m.party_id,
            chapter: m.chapter,
            milestone_id: m.milestone_id,
            leader_character_id: m.leader_character_id,
            participant_count: m.participant_count,
            recorded_at: m.recorded_at,
        })
        .collect())
}

/// Fetches the signed-in player's online character of the chosen game (`GET /v1/online/characters/me`);
/// `None` if not created yet.
pub fn online_character_me(data_dir: &Path, base_url: &str) -> Result<Option<OnlineCharacter>, String> {
    online_character_me_in(data_dir, base_url, online_game())
}

/// [`online_character_me`] for one game (`?game=`).
pub fn online_character_me_in(data_dir: &Path, base_url: &str, game: &str) -> Result<Option<OnlineCharacter>, String> {
    let url = online_url_in(base_url, "/v1/online/characters/me", game);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineCharacter = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable online character"))?;
    Ok(Some(OnlineCharacter {
        id: w.id,
        game: w.game,
        cartridge: w.cartridge,
        name: w.name,
        team_name: w.team_name,
        map_id: w.map_id,
        created_at: w.created_at,
        save: w.save.map(|s| OnlineSaveInfo {
            version: s.version,
            sha256: s.sha256,
            summary: s.summary,
            saved_at: s.saved_at,
        }),
        look: w.look,
        looks: allowed_looks(w.looks),
        avatar: w.avatar,
    }))
}

/// Creates a fresh online character (`POST /v1/online/characters`) for the cartridge's game:
/// European IE1 (`YEEF`, `YEEP`, `YEEI`, `YEES`) or French IE2 (`BEEF`, `BEBF`) when the server
/// opens it. IE2 characters have one look and no avatar.
pub fn online_create_character(
    data_dir: &Path,
    base_url: &str,
    cartridge: &str,
    name: &str,
    team_name: &str,
    look: Option<u16>,
    avatar: Option<crate::avatar::Avatar>,
) -> Result<OnlineCharacter, String> {
    let code = cartridge.trim().to_ascii_uppercase();
    let Some(game) = online_game_of(&code) else {
        return Err(api_err(
            "online.errors.unsupportedCartridge",
            "Online mode supports European Inazuma Eleven cartridges (YEEF, YEEP, YEEI, YEES)",
        ));
    };
    if look.is_some_and(|l| !online_looks_of(game).contains(&l)) {
        return Err(bad_look_err());
    }
    if game == ONLINE_GAME_IE2 && avatar.is_some() {
        return Err(avatar_unsupported_err());
    }
    let url = format!("{}/v1/online/characters", base_url.trim_end_matches('/'));
    let mut payload = serde_json::json!({
        "cartridge": code,
        "name": name.trim(),
        "team_name": team_name.trim(),
    });
    if let Some(l) = look {
        payload["look"] = l.into();
    }
    if let Some(a) = avatar {
        if !a.in_range() {
            return Err(bad_avatar_err());
        }
        payload["avatar"] = serde_json::json!(a);
    }
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineCharacter = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable character response"))?;
    Ok(OnlineCharacter {
        id: w.id,
        game: w.game,
        cartridge: w.cartridge,
        name: w.name,
        team_name: w.team_name,
        map_id: w.map_id,
        created_at: w.created_at,
        save: None,
        look: w.look,
        looks: allowed_looks(w.looks),
        avatar: w.avatar,
    })
}

fn bad_look_err() -> String {
    api_err("online.errors.badLook", "This look cannot be chosen")
}

/// Changes the character's look (`PATCH /v1/online/characters/me`); returns the look the server
/// kept. Other players see it from the character's next connection.
pub fn online_set_look(data_dir: &Path, base_url: &str, look: u16) -> Result<u16, String> {
    if !online_looks_of(online_game()).contains(&look) {
        return Err(bad_look_err());
    }
    let url = online_url(base_url, "/v1/online/characters/me");
    let payload = serde_json::json!({ "look": look });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.patch(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    #[derive(Deserialize)]
    struct WireLook {
        #[serde(default = "default_online_look")]
        look: u16,
    }
    let w: WireLook = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable look response"))?;
    Ok(w.look)
}

fn bad_avatar_err() -> String {
    api_err("online.errors.badAvatar", "This avatar cannot be chosen")
}

fn avatar_unsupported_err() -> String {
    api_err("online.errors.avatarUnsupported", "Made-to-measure characters are not available for this game yet")
}

fn cartridge_mismatch_err() -> String {
    api_err("online.errors.cartridgeMismatch", "This cartridge cannot play this online character")
}

/// Changes the character's avatar (`PATCH /v1/online/characters/me`, `null` removes it); returns
/// the avatar the server kept. Other players see it from the character's next connection.
pub fn online_set_avatar(data_dir: &Path, base_url: &str, avatar: Option<crate::avatar::Avatar>) -> Result<Option<crate::avatar::Avatar>, String> {
    if avatar.is_some_and(|a| !a.in_range()) {
        return Err(bad_avatar_err());
    }
    if avatar.is_some() && online_game() == ONLINE_GAME_IE2 {
        return Err(avatar_unsupported_err());
    }
    let url = online_url(base_url, "/v1/online/characters/me");
    let payload = serde_json::json!({ "avatar": avatar });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.patch(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    #[derive(Deserialize)]
    struct WireAvatar {
        #[serde(default, deserialize_with = "lenient_avatar")]
        avatar: Option<crate::avatar::Avatar>,
    }
    let w: WireAvatar = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable avatar response"))?;
    Ok(w.avatar)
}

/// The player's online preferences (`GET/PATCH /v1/online/preferences`), saved on the account.
/// The server applies `appear_offline` and `friend_requests`; the launcher passes the others to
/// the game at launch ([`OnlinePreferences::engine_env`], engine `docs/online/IE1-PREFERENCES.md`).
/// The chat filter is always strict and is not a setting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePreferences {
    pub appear_offline: bool,
    /// `everyone`, `friends_of_friends` or `nobody`.
    pub friend_requests: String,
    pub friend_online_notify: bool,
    /// `local`, `global` or `lang`.
    pub default_chat_channel: String,
    pub show_names: bool,
    pub chat_bubbles: bool,
    /// Global chat is closed under 16: the launcher does not offer it.
    pub chat_restricted_by_age: bool,
}

impl Default for OnlinePreferences {
    fn default() -> Self {
        Self {
            appear_offline: false,
            friend_requests: "everyone".into(),
            friend_online_notify: true,
            default_chat_channel: "local".into(),
            show_names: true,
            chat_bubbles: true,
            chat_restricted_by_age: false,
        }
    }
}

pub const ONLINE_FRIEND_REQUESTS: [&str; 3] = ["everyone", "friends_of_friends", "nobody"];
pub const ONLINE_CHAT_CHANNELS: [&str; 3] = ["local", "global", "lang"];

impl OnlinePreferences {
    /// The variables the game reads (engine `docs/online/IE1-PREFERENCES.md`).
    pub fn engine_env(&self) -> [(&'static str, String); 4] {
        let flag = |b: bool| if b { "1" } else { "0" }.to_string();
        let channel = if ONLINE_CHAT_CHANNELS.contains(&self.default_chat_channel.as_str())
            && !(self.chat_restricted_by_age && self.default_chat_channel == "global")
        {
            self.default_chat_channel.clone()
        } else {
            "local".into()
        };
        [
            ("NTR_ONLINE_SHOW_NAMES", flag(self.show_names)),
            ("NTR_ONLINE_CHAT_BUBBLES", flag(self.chat_bubbles)),
            ("NTR_ONLINE_FRIEND_NOTIFY", flag(self.friend_online_notify)),
            ("NTR_ONLINE_CHAT_CHANNEL", channel),
        ]
    }
}

#[derive(Deserialize)]
struct WireOnlinePreferences {
    #[serde(default)]
    appear_offline: bool,
    #[serde(default = "default_friend_requests")]
    friend_requests: String,
    #[serde(default = "default_true")]
    friend_online_notify: bool,
    #[serde(default = "default_chat_channel")]
    default_chat_channel: String,
    #[serde(default = "default_true")]
    show_names: bool,
    #[serde(default = "default_true")]
    chat_bubbles: bool,
    #[serde(default)]
    chat_restricted_by_age: bool,
}

fn default_friend_requests() -> String {
    "everyone".into()
}
fn default_chat_channel() -> String {
    "local".into()
}
fn default_true() -> bool {
    true
}

impl From<WireOnlinePreferences> for OnlinePreferences {
    fn from(w: WireOnlinePreferences) -> Self {
        let friend_requests = if ONLINE_FRIEND_REQUESTS.contains(&w.friend_requests.as_str()) { w.friend_requests } else { default_friend_requests() };
        let default_chat_channel = if ONLINE_CHAT_CHANNELS.contains(&w.default_chat_channel.as_str()) { w.default_chat_channel } else { default_chat_channel() };
        Self {
            appear_offline: w.appear_offline,
            friend_requests,
            friend_online_notify: w.friend_online_notify,
            default_chat_channel,
            show_names: w.show_names,
            chat_bubbles: w.chat_bubbles,
            chat_restricted_by_age: w.chat_restricted_by_age,
        }
    }
}

/// A change to the preferences: only the fields set are sent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePreferencesPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appear_offline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_requests: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_online_notify: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_chat_channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_names: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_bubbles: Option<bool>,
}

fn read_online_preferences(status: StatusCode, headers: &reqwest::header::HeaderMap, bytes: &[u8]) -> Result<OnlinePreferences, String> {
    let body = String::from_utf8_lossy(bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlinePreferences = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable online preferences"))?;
    Ok(w.into())
}

/// Reads the account's online preferences (`GET /v1/online/preferences`).
pub fn online_preferences(data_dir: &Path, base_url: &str) -> Result<OnlinePreferences, String> {
    let url = format!("{}/v1/online/preferences", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    read_online_preferences(status, &headers, &bytes)
}

/// Changes some online preferences (`PATCH /v1/online/preferences`); returns them all as saved.
/// Values outside the server's lists are refused before any request.
pub fn online_set_preferences(data_dir: &Path, base_url: &str, patch: &OnlinePreferencesPatch) -> Result<OnlinePreferences, String> {
    if patch.friend_requests.as_deref().is_some_and(|v| !ONLINE_FRIEND_REQUESTS.contains(&v))
        || patch.default_chat_channel.as_deref().is_some_and(|v| !ONLINE_CHAT_CHANNELS.contains(&v))
    {
        return Err(api_err("online.errors.badPreference", "This choice is not available"));
    }
    let url = format!("{}/v1/online/preferences", base_url.trim_end_matches('/'));
    let payload = serde_json::to_value(OnlinePreferencesWire::from(patch)).map_err(|e| e.to_string())?;
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.patch(&url).json(&payload))?;
    read_online_preferences(status, &headers, &bytes)
}

/// The PATCH body in the server's names (snake_case).
#[derive(Serialize)]
struct OnlinePreferencesWire<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    appear_offline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    friend_requests: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    friend_online_notify: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_chat_channel: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    show_names: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_bubbles: Option<bool>,
}

impl<'a> From<&'a OnlinePreferencesPatch> for OnlinePreferencesWire<'a> {
    fn from(p: &'a OnlinePreferencesPatch) -> Self {
        Self {
            appear_offline: p.appear_offline,
            friend_requests: p.friend_requests.as_deref(),
            friend_online_notify: p.friend_online_notify,
            default_chat_channel: p.default_chat_channel.as_deref(),
            show_names: p.show_names,
            chat_bubbles: p.chat_bubbles,
        }
    }
}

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

fn parse_queue(status: StatusCode, headers: &reqwest::header::HeaderMap, bytes: &[u8]) -> Result<OnlineQueueState, String> {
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
fn ticket_body(game: &str, cartridge: Option<&str>) -> Option<serde_json::Value> {
    let code = cartridge?.trim().to_ascii_uppercase();
    (game == ONLINE_GAME_IE2 && !code.is_empty()).then(|| serde_json::json!({ "cartridge": code }))
}

fn with_ticket_body(req: RequestBuilder, body: &Option<serde_json::Value>) -> RequestBuilder {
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

fn validate_context_node(val: &serde_json::Value, depth: usize) -> bool {
    if depth > REPORT_CONTEXT_MAX_DEPTH {
        return false;
    }
    match val {
        serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => true,
        serde_json::Value::String(s) => {
            s.chars().count() <= REPORT_REASON_MAX_CHARS && !s.chars().any(|c| c.is_control() && c != ' ')
        }
        serde_json::Value::Array(arr) => {
            arr.len() <= REPORT_CONTEXT_MAX_KEYS && arr.iter().all(|v| validate_context_node(v, depth + 1))
        }
        serde_json::Value::Object(map) => {
            map.len() <= REPORT_CONTEXT_MAX_KEYS
                && map.iter().all(|(k, v)| {
                    !k.is_empty()
                        && k.len() <= 64
                        && k.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
                        && validate_context_node(v, depth + 1)
                })
        }
    }
}

/// Validates optional DSA Art. 16 report `context_json`: shallow bounded JSON object (<= 2 KiB, depth <= 3).
pub fn validate_report_context(raw: Option<&serde_json::Value>) -> Result<(), String> {
    let Some(val) = raw else { return Ok(()) };
    if !val.is_object() || !validate_context_node(val, 0) {
        return Err(crate::error::fail("account.badReportContext").into());
    }
    let bytes = serde_json::to_vec(val).map_err(|_| String::from(crate::error::fail("account.badReportContext")))?;
    if bytes.len() > REPORT_CONTEXT_MAX_BYTES {
        return Err(crate::error::fail("account.badReportContext").into());
    }
    Ok(())
}

/// Submits a DSA Art. 16 player abuse/chat/username report (`POST /v1/reports`).
pub fn submit_report(
    data_dir: &Path,
    base_url: &str,
    category: &str,
    target_id: &str,
    reason: &str,
    context: Option<serde_json::Value>,
) -> Result<OnlineReportReceipt, String> {
    let target = target_id.trim();
    if !valid_path_id(target) {
        return Err(api_err("account.errors.badId", "Invalid account identifier"));
    }
    let cat = category.trim();
    if !matches!(
        cat,
        "abuse" | "chat" | "username" | "harassment" | "profanity" | "cheating" | "impersonation" | "other"
    ) {
        return Err(crate::error::fail("account.badReportCategory").into());
    }
    let trimmed_reason = reason.trim();
    if trimmed_reason.is_empty()
        || trimmed_reason.chars().count() > REPORT_REASON_MAX_CHARS
        || trimmed_reason.chars().any(|c| c.is_control() && c != ' ')
    {
        return Err(crate::error::fail("account.badReportReason").into());
    }
    validate_report_context(context.as_ref())?;

    let mut body_map = serde_json::Map::new();
    body_map.insert("target_account_id".into(), serde_json::Value::String(target.to_string()));
    body_map.insert("category".into(), serde_json::Value::String(cat.to_string()));
    body_map.insert("reason".into(), serde_json::Value::String(trimmed_reason.to_string()));
    if let Some(ctx) = context {
        body_map.insert("context_json".into(), ctx);
    }
    let payload = serde_json::Value::Object(body_map);

    let url = format!("{}/v1/reports", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let wire: WireOnlineReportReceipt = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable report response"))?;
    Ok(OnlineReportReceipt {
        id: wire.id,
        target_account_id: wire.target_account_id,
        category: wire.category,
        status: wire.status,
        created_at: wire.created_at,
    })
}

// ---------- unit & mock-HTTP integration tests (zero external network) ----------

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpStream;
    use std::sync::{Arc, Mutex as StdMutex};

    #[test]
    fn ie2_online_game_query_ticket_and_errors() {
        // `?game=` only for IE2, so IE1 calls stay what older servers know.
        assert_eq!(online_url_in("https://api.x/", "/v1/online/friends", "ie1"), "https://api.x/v1/online/friends");
        assert_eq!(online_url_in("https://api.x", "/v1/online/friends", "ie2"), "https://api.x/v1/online/friends?game=ie2");
        assert_eq!(online_url_in("https://api.x", "/v1/online/a?b=1", "ie2"), "https://api.x/v1/online/a?b=1&game=ie2");
        assert_eq!(online_game_of("yeef"), Some(ONLINE_GAME_IE1));
        assert_eq!(online_game_of("BEBF"), Some(ONLINE_GAME_IE2));
        assert_eq!(online_game_of("BEEP"), None);
        assert_eq!(online_game_of("YEEJ"), None);
        assert!(parse_online_game("ie3").is_err());
        assert_eq!(online_looks_of(ONLINE_GAME_IE2), &[ONLINE_DEFAULT_LOOK]);
        // The ticket names the cartridge played for IE2 only (Feu and Glace share one character).
        assert_eq!(ticket_body("ie2", Some("bebf")), Some(serde_json::json!({ "cartridge": "BEBF" })));
        assert_eq!(ticket_body("ie1", Some("YEEF")), None);
        assert_eq!(ticket_body("ie2", None), None);
        let code = |status, body: &str| crate::error::code_of(&map_http_error(status, None, body));
        for (status, body, want) in [
            (StatusCode::FORBIDDEN, r#"{"error":"game_not_enabled","game":"ie2"}"#, "online.errors.gameNotEnabled"),
            (StatusCode::BAD_REQUEST, r#"{"error":"unsupported_cartridge","reason":"game_not_enabled"}"#, "online.errors.gameNotEnabled"),
            (StatusCode::BAD_REQUEST, r#"{"error":"unsupported_cartridge"}"#, "online.errors.unsupportedCartridge"),
            (StatusCode::BAD_REQUEST, r#"{"error":"unsupported_game"}"#, "online.errors.unsupportedGame"),
            (StatusCode::BAD_REQUEST, r#"{"error":"wrong_game"}"#, "online.errors.wrongGame"),
            (StatusCode::BAD_REQUEST, r#"{"error":"pvp_unavailable"}"#, "online.errors.pvpUnavailable"),
            (StatusCode::UNPROCESSABLE_ENTITY, r#"{"error":"ie2_online_only"}"#, "online.errors.ie2OnlineOnly"),
            (StatusCode::BAD_REQUEST, r#"{"error":"cartridge_mismatch"}"#, "online.errors.cartridgeMismatch"),
            (StatusCode::BAD_REQUEST, r#"{"error":"avatar_unsupported"}"#, "online.errors.avatarUnsupported"),
        ] {
            assert_eq!(code(status, body).as_deref(), Some(want), "{body}");
        }
        // Status: game details read, an older server's missing `avatar` read as IE1-only.
        let w: WireOnlineStatus = serde_json::from_str(
            r#"{"enabled":true,"games":["ie1","ie2"],"game_details":[{"game":"ie1","cartridges":["YEEF"],"looks":[1,2],"pvp":true,"min_protocol_version":1},{"game":"ie2","cartridges":["BEEF","BEBF"],"looks":[1],"pvp":false,"avatar":false,"min_protocol_version":2}]}"#,
        )
        .unwrap();
        let details: Vec<OnlineGameDetails> = w.game_details.into_iter().map(Into::into).collect();
        assert!(details[0].avatar && details[0].pvp);
        assert!(!details[1].avatar && !details[1].pvp);
        assert_eq!(details[1].cartridges, vec!["BEEF", "BEBF"]);
    }

    #[test]
    fn chat_moderation_codes_map_to_translated_errors() {
        let code = |status, body: &str| crate::error::code_of(&map_http_error(status, None, body));
        assert_eq!(
            code(StatusCode::FORBIDDEN, r#"{"error":"muted"}"#).as_deref(),
            Some("online.errors.muted")
        );
        assert_eq!(
            code(StatusCode::UNPROCESSABLE_ENTITY, r#"{"error":"profanity_blocked"}"#).as_deref(),
            Some("online.errors.profanityBlocked")
        );
        assert_eq!(
            code(StatusCode::BAD_REQUEST, r#"{"error":"links_not_allowed"}"#).as_deref(),
            Some("online.errors.linksNotAllowed")
        );
    }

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
        fn text(status: &'static str, body: &'static str) -> Self {
            Self {
                status,
                content_type: "application/json",
                body: body.as_bytes().to_vec(),
                retry_after: None,
            }
        }
        fn empty(status: &'static str) -> Self {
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

    fn read_http_req(stream: &mut TcpStream) -> MockReq {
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

    #[test]
    fn server_url_validation() {
        assert_eq!(validate_server_url("").unwrap(), None);
        assert_eq!(validate_server_url("   ").unwrap(), None);
        assert_eq!(
            validate_server_url("https://api.example.org/").unwrap().as_deref(),
            Some("https://api.example.org")
        );
        assert_eq!(
            validate_server_url("http://127.0.0.1:8080/").unwrap().as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(
            validate_server_url("http://localhost:3000").unwrap().as_deref(),
            Some("http://localhost:3000")
        );
        assert_eq!(
            validate_server_url("http://[::1]:8080").unwrap().as_deref(),
            Some("http://[::1]:8080")
        );
        // Reject insecure non-loopback HTTP and sneaky host prefixes.
        assert!(validate_server_url("http://api.example.org").is_err());
        assert!(validate_server_url("http://localhost.evil.example").is_err());
        assert!(validate_server_url("http://127.0.0.1.evil.example").is_err());
        assert!(validate_server_url("https://user@api.example.org").is_err());
        assert!(validate_server_url("https://api.example.org?x=1").is_err());
        assert!(validate_server_url("ftp://api.example.org").is_err());
    }

    #[test]
    fn offline_when_unconfigured_zero_io() {
        let dir = tmp_dir("offline");
        let st = account_status(&dir, None);
        assert!(!st.configured && !st.signed_in && !st.offline);
        assert!(st.profile.is_none() && st.policy.is_none());
        assert!(!session_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pkce_challenge_and_authorize_url_match_server_contract() {
        // RFC 7636 Appendix B test vector.
        let challenge = PkceChallenge::challenge_for("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");

        let pkce = PkceChallenge::generate();
        assert_eq!(pkce.verifier.len(), 43);
        assert_eq!(pkce.challenge.len(), 43);
        assert_eq!(pkce.state.len(), 32);
        assert_eq!(PkceChallenge::challenge_for(&pkce.verifier), pkce.challenge);

        let url = authorize_url("https://api.example.org", "http://127.0.0.1:49152/callback", &pkce, "discord").unwrap();
        assert!(url.starts_with("https://api.example.org/oauth/authorize?"));
        assert!(url.contains("client_id=ie-recomp-launcher"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("provider=discord"));
        assert!(authorize_url("https://api.example.org", "http://127.0.0.1:49152/callback", &pkce, "other").is_err());
    }

    #[test]
    fn pkce_loopback_sign_in_and_state_mismatch_rejection() {
        // 1. State mismatch must be rejected cleanly.
        let listener = LoopbackListener::bind().unwrap();
        let redirect = listener.redirect_uri();
        let client_thread = std::thread::spawn(move || {
            let client = http_client().unwrap();
            let resp = client.get(format!("{redirect}?code=abc&state=wrong-state")).send().unwrap();
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        });
        let err = listener.wait_for_code("expected-state", Duration::from_secs(2)).unwrap_err();
        client_thread.join().unwrap();
        assert!(err.contains("account.errors.stateMismatch"));

        // 2. Full PKCE sign-in -> token exchange -> /v1/me -> 0o600 session persistence.
        let dir = tmp_dir("pkce-ok");
        let captured_challenge = Arc::new(StdMutex::new(String::new()));
        let cc = captured_challenge.clone();
        let (base_url, server_join) = spawn_mock(2, move |req| {
            if req.method == "POST" && req.target == "/oauth/token" {
                let form = parse_query(&String::from_utf8_lossy(&req.body));
                assert_eq!(form.get("grant_type").map(String::as_str), Some("authorization_code"));
                assert_eq!(form.get("client_id").map(String::as_str), Some(LAUNCHER_CLIENT_ID));
                assert_eq!(form.get("code").map(String::as_str), Some("auth-code-42"));
                let verifier = form.get("code_verifier").unwrap();
                assert_eq!(PkceChallenge::challenge_for(verifier), *cc.lock().unwrap());
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "access_token": "iea_initial",
                        "token_type": "Bearer",
                        "expires_in": 900,
                        "refresh_token": "ier_initial",
                        "device_id": "11111111-1111-1111-1111-111111111111"
                    }),
                )
            } else if req.method == "GET" && req.target == "/v1/me" {
                assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_initial"));
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "id": "22222222-2222-2222-2222-222222222222",
                        "email": "player@example.org",
                        "email_verified": true,
                        "sign_in_methods": ["password", "discord"],
                        "totp_enabled": false,
                        "recovery_codes_remaining": null,
                        "age_declared": true,
                        "locale": "en",
                        "created_at": "2026-12-11T10:00:00Z",
                        "deletion_scheduled_for": null,
                        "device_id": "11111111-1111-1111-1111-111111111111"
                    }),
                )
            } else {
                MockResp::empty("404 Not Found")
            }
        });

        let cc_open = captured_challenge.clone();
        let profile = sign_in_with(&dir, &base_url, "password", Duration::from_secs(3), move |url| {
            let (_, query) = url.split_once('?').unwrap();
            let params = parse_query(query);
            *cc_open.lock().unwrap() = params.get("code_challenge").unwrap().clone();
            let redirect_uri = params.get("redirect_uri").unwrap().clone();
            let state = params.get("state").unwrap().clone();
            std::thread::spawn(move || {
                let c = http_client().unwrap();
                // Verify favicon probe is ignored gracefully before callback arrives.
                let base_cb = redirect_uri.strip_suffix("/callback").unwrap();
                let _ = c.get(format!("{base_cb}/favicon.ico")).send();
                let resp = c.get(format!("{redirect_uri}?code=auth-code-42&state={state}")).send().unwrap();
                assert_eq!(resp.status(), StatusCode::OK);
                assert!(resp.text().unwrap().contains("Signed in to IE Recomp"));
            });
            Ok(())
        })
        .unwrap();

        server_join.join().unwrap();
        assert_eq!(profile.email.as_deref(), Some("player@example.org"));
        assert!(profile.email_verified && profile.age_declared);

        // Verify restrictive Unix 0o600 permissions on account.json.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(session_path(&dir)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let saved = load_session(&dir, &base_url).unwrap();
        assert_eq!(saved.access_token, "iea_initial");
        assert_eq!(saved.refresh_token, "ier_initial");
        // Session bound to another server URL is never loaded.
        assert!(load_session(&dir, "https://other.example.org").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_refresh_rotation_and_logout_and_delete() {
        let dir = tmp_dir("refresh");
        let revoked = Arc::new(StdMutex::new(Vec::<String>::new()));
        let rev_clone = revoked.clone();
        let (base_url, server_join) = spawn_mock(4, move |req| match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/oauth/token") => {
                let form = parse_query(&String::from_utf8_lossy(&req.body));
                assert_eq!(form.get("grant_type").map(String::as_str), Some("refresh_token"));
                assert_eq!(form.get("refresh_token").map(String::as_str), Some("ier_old"));
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "access_token": "iea_rotated",
                        "token_type": "Bearer",
                        "expires_in": 900,
                        "refresh_token": "ier_rotated",
                        "device_id": "dev-1"
                    }),
                )
            }
            ("GET", "/v1/me") => {
                assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_rotated"));
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "id": "acc-1", "email": "a@example.org", "email_verified": true,
                        "sign_in_methods": ["password"], "totp_enabled": false,
                        "age_declared": true, "locale": "en", "created_at": "2026-12-11T00:00:00Z",
                        "device_id": "dev-1"
                    }),
                )
            }
            ("DELETE", "/v1/account") => {
                let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(body["password"], "secret-pass-123");
                MockResp::json("200 OK", serde_json::json!({ "deletion_scheduled_for": "2027-01-15T00:00:00Z" }))
            }
            ("POST", "/oauth/revoke") => {
                let form = parse_query(&String::from_utf8_lossy(&req.body));
                rev_clone.lock().unwrap().push(form.get("token").cloned().unwrap_or_default());
                MockResp::empty("200 OK")
            }
            _ => MockResp::empty("404 Not Found"),
        });

        // Expired access token triggers automatic refresh rotation.
        save_session(
            &dir,
            &StoredSession {
                server_url: base_url.clone(),
                access_token: "iea_expired".into(),
                refresh_token: "ier_old".into(),
                expires_at: 1,
                device_id: "dev-1".into(),
                cached_profile: None,
            },
        )
        .unwrap();

        let me = fetch_me(&dir, &base_url).unwrap();
        assert_eq!(me.id, "acc-1");
        let rotated = load_session(&dir, &base_url).unwrap();
        assert_eq!(rotated.access_token, "iea_rotated");
        assert_eq!(rotated.refresh_token, "ier_rotated");

        // Discreet account deletion clears local tokens and returns grace-period date.
        let del = delete_account(&dir, &base_url, Some("secret-pass-123"), None).unwrap();
        assert_eq!(del.deletion_scheduled_for, "2027-01-15T00:00:00Z");
        assert!(load_session(&dir, &base_url).is_none());

        // Re-save a session and test logout revoking refresh token.
        save_session(&dir, &rotated).unwrap();
        logout(&dir, &base_url).unwrap();
        assert!(!session_path(&dir).exists());

        server_join.join().unwrap();
        assert_eq!(*revoked.lock().unwrap(), vec!["ier_rotated".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_ie1_status_character_queue_and_ticket_flow() {
        let dir = tmp_dir("online-ie1");
        let (base_url, server_join) = spawn_mock(8, move |req| match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/v1/online/status") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "enabled": true,
                    "protocol_version": 1,
                    "games": ["ie1"],
                    "cartridges": ["YEEF", "YEEP", "YEEI", "YEES"],
                    "online_players": 12,
                    "max_players": 100,
                    "queue_len": 0,
                    "reserved_slots": 1
                }),
            ),
            ("GET", "/v1/online/characters/me") => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
            ("POST", "/v1/online/characters") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                let cart = b["cartridge"].as_str().unwrap();
                assert!(matches!(cart, "YEEF" | "YEEP" | "YEEI" | "YEES"));
                MockResp::json(
                    "201 Created",
                    serde_json::json!({
                        "id": if cart == "YEES" { "char-es" } else { "char-1" },
                        "game": "ie1",
                        "cartridge": cart,
                        "name": b["name"],
                        "team_name": b["team_name"],
                        "map_id": 0,
                        "save_version": 0
                    }),
                )
            }
            ("POST", "/v1/online/queue/join") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "status": "queued",
                    "position": 3,
                    "queue_len": 5,
                    "online_players": 100,
                    "max_players": 100,
                    "estimated_wait_secs": 45
                }),
            ),
            ("GET", "/v1/online/queue/status") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "status": "ready",
                    "position": 0,
                    "queue_len": 2,
                    "online_players": 99,
                    "max_players": 100
                }),
            ),
            ("POST", "/v1/online/ticket") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "status": "admitted",
                    "ticket": "iet_onetime_secret",
                    "expires_in": 60,
                    "protocol_version": 1,
                    "ws_path": "/v1/online/ws"
                }),
            ),
            ("DELETE", "/v1/online/queue") => MockResp::empty("204 No Content"),
            _ => MockResp::empty("404 Not Found"),
        });

        save_session(
            &dir,
            &StoredSession {
                server_url: base_url.clone(),
                access_token: "iea_valid".into(),
                refresh_token: "ier_valid".into(),
                expires_at: now_secs() + 600,
                device_id: "dev-1".into(),
                cached_profile: None,
            },
        )
        .unwrap();

        let st = online_status(&base_url).unwrap();
        assert!(st.enabled && st.online_players == 12 && st.max_players == 100);
        assert_eq!(st.cartridges, vec!["YEEF", "YEEP", "YEEI", "YEES"]);

        // Unsupported cartridges (JP IE1, IE2 other than French, 3DS) are rejected client-side
        // before any HTTP call; IE2 looks other than the default too.
        assert!(online_create_character(&dir, &base_url, "YEEJ", "Endou", "Raimon", None, None).is_err());
        assert!(online_create_character(&dir, &base_url, "BEEP", "Mark", "Raimon", None, None).is_err());
        assert!(online_create_character(&dir, &base_url, "BEEF", "Mark", "Raimon", Some(10), None).is_err());
        assert!(online_create_character(&dir, &base_url, "BEES", "Mark", "Raimon", None, None).is_err());

        assert!(online_character_me(&dir, &base_url).unwrap().is_none());
        let ch = online_create_character(&dir, &base_url, "YEEF", "Mark", "Raimon", None, None).unwrap();
        assert_eq!(ch.id, "char-1");
        assert_eq!(ch.cartridge, "YEEF");

        // Spanish IE1 cartridge (YEES) is accepted and normalized to uppercase.
        let ch_es = online_create_character(&dir, &base_url, "yees", "Mark", "Raimon", None, None).unwrap();
        assert_eq!(ch_es.id, "char-es");
        assert_eq!(ch_es.cartridge, "YEES");

        let q1 = online_queue_join(&dir, &base_url).unwrap();
        assert_eq!(q1.status, "queued");
        assert_eq!(q1.position, Some(3));

        let q2 = online_queue_status(&dir, &base_url).unwrap();
        assert_eq!(q2.status, "ready");

        let ticket = online_request_ticket(&dir, &base_url).unwrap();
        assert_eq!(ticket.status, "admitted");
        assert_eq!(ticket.ticket.as_deref(), Some("iet_onetime_secret"));
        assert_eq!(ticket.ws_path.as_deref(), Some("/v1/online/ws"));

        online_queue_leave(&dir, &base_url).unwrap();
        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_character_look_is_sent_read_and_changed() {
        let dir = tmp_dir("online-look");
        let (base_url, server_join) = spawn_mock(4, move |req| match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/v1/online/characters") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(b["look"], 13);
                MockResp::json("201 Created", serde_json::json!({
                    "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Nelly", "team_name": "Raimon", "look": 13
                }))
            }
            ("GET", "/v1/online/characters/me") => MockResp::json("200 OK", serde_json::json!({
                // An older server without looks: Mark, and the launcher's own list.
                "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Nelly", "team_name": "Raimon"
            })),
            ("PATCH", "/v1/online/characters/me") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                if b["look"] == 30 {
                    MockResp::json("200 OK", serde_json::json!({ "id": "c1", "look": 30 }))
                } else {
                    MockResp::json("400 Bad Request", serde_json::json!({ "error": "bad_look", "looks": [1, 30] }))
                }
            }
            _ => MockResp::empty("404 Not Found"),
        });
        save_session(&dir, &StoredSession {
            server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
            expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
        }).unwrap();
        // A look outside the list is refused before any request.
        assert!(online_create_character(&dir, &base_url, "YEEF", "Nelly", "Raimon", Some(16), None).unwrap_err().contains("online.errors.badLook"));
        assert!(online_set_look(&dir, &base_url, 0).unwrap_err().contains("online.errors.badLook"));
        let ch = online_create_character(&dir, &base_url, "YEEF", "Nelly", "Raimon", Some(13), None).unwrap();
        assert_eq!(ch.look, 13);
        assert_eq!(ch.looks, ONLINE_IE1_LOOKS.to_vec());
        let me = online_character_me(&dir, &base_url).unwrap().unwrap();
        assert_eq!(me.look, ONLINE_DEFAULT_LOOK);
        assert_eq!(me.looks.len(), 16);
        assert_eq!(online_set_look(&dir, &base_url, 30).unwrap(), 30);
        // The server's own refusal is shown kindly too.
        assert!(online_set_look(&dir, &base_url, 2).unwrap_err().contains("online.errors.badLook"));
        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_character_avatar_is_sent_read_and_changed() {
        use crate::avatar::Avatar;
        let dir = tmp_dir("online-avatar");
        let jude = Avatar { head: 30, head_palette: 30, outfit: 431, kit1: Some(31), ..Default::default() };
        let (base_url, server_join) = spawn_mock(5, move |req| match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/v1/online/characters") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                // Compact: unset colours are left out.
                assert_eq!(b["avatar"], serde_json::json!({ "head": 30, "head_palette": 30, "body_type": 0, "outfit": 431, "body_palette": 0, "kit1": 31 }));
                MockResp::json("201 Created", serde_json::json!({
                    "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Jude", "team_name": "Raimon", "look": 30, "avatar": b["avatar"]
                }))
            }
            ("GET", "/v1/online/characters/me") => MockResp::json("200 OK", serde_json::json!({
                // A value the launcher cannot read counts as none.
                "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Jude", "team_name": "Raimon", "avatar": { "head": 0 }
            })),
            ("PATCH", "/v1/online/characters/me") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                match &b["avatar"] {
                    serde_json::Value::Null => MockResp::json("200 OK", serde_json::json!({ "id": "c1", "look": 30, "avatar": null })),
                    a if a["outfit"] == 401 => MockResp::json("400 Bad Request", serde_json::json!({ "error": "bad_avatar", "part": "outfit" })),
                    a => MockResp::json("200 OK", serde_json::json!({ "id": "c1", "look": 30, "avatar": a })),
                }
            }
            _ => MockResp::empty("404 Not Found"),
        });
        save_session(&dir, &StoredSession {
            server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
            expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
        }).unwrap();
        // Out of range: refused before any request.
        let bad = Avatar { head: 0, ..jude };
        assert!(online_create_character(&dir, &base_url, "YEEF", "Jude", "Raimon", Some(30), Some(bad)).unwrap_err().contains("online.errors.badAvatar"));
        assert!(online_set_avatar(&dir, &base_url, Some(bad)).unwrap_err().contains("online.errors.badAvatar"));
        let ch = online_create_character(&dir, &base_url, "YEEF", "Jude", "Raimon", Some(30), Some(jude)).unwrap();
        assert_eq!(ch.avatar, Some(jude));
        assert_eq!(online_character_me(&dir, &base_url).unwrap().unwrap().avatar, None);
        let red = Avatar { kit1: Some(0x1F), hair: Some(0), ..jude };
        assert_eq!(online_set_avatar(&dir, &base_url, Some(red)).unwrap(), Some(red));
        assert!(online_set_avatar(&dir, &base_url, Some(Avatar { outfit: 401, ..jude })).unwrap_err().contains("online.errors.badAvatar"));
        assert_eq!(online_set_avatar(&dir, &base_url, None).unwrap(), None);
        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_preferences_are_read_changed_and_passed_to_the_game() {
        let dir = tmp_dir("online-prefs");
        let (base_url, server_join) = spawn_mock(3, move |req| match (req.method.as_str(), req.target.as_str()) {
            // An older or partial answer: the defaults fill the gaps, unknown values are ignored.
            ("GET", "/v1/online/preferences") => MockResp::json("200 OK", serde_json::json!({
                "appear_offline": true, "friend_requests": "strangers", "chat_filter": "strict", "chat_restricted_by_age": true
            })),
            ("PATCH", "/v1/online/preferences") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                if b.get("default_chat_channel").is_some() {
                    return MockResp::json("403 Forbidden", serde_json::json!({ "error": "chat_restricted_by_age" }));
                }
                // Only the fields changed are sent, in the server's names.
                assert_eq!(b, serde_json::json!({ "show_names": false, "friend_requests": "nobody" }));
                MockResp::json("200 OK", serde_json::json!({
                    "appear_offline": false, "friend_requests": "nobody", "friend_online_notify": true,
                    "default_chat_channel": "lang", "show_names": false, "chat_bubbles": true, "chat_filter": "strict"
                }))
            }
            _ => MockResp::empty("404 Not Found"),
        });
        save_session(&dir, &StoredSession {
            server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
            expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
        }).unwrap();
        let p = online_preferences(&dir, &base_url).unwrap();
        assert!(p.appear_offline && p.chat_restricted_by_age);
        assert_eq!(p.friend_requests, "everyone");
        assert_eq!(p.default_chat_channel, "local");
        assert!(p.show_names && p.chat_bubbles && p.friend_online_notify);

        let bad = OnlinePreferencesPatch { friend_requests: Some("anyone".into()), ..Default::default() };
        assert!(online_set_preferences(&dir, &base_url, &bad).unwrap_err().contains("online.errors.badPreference"));
        let patch = OnlinePreferencesPatch { show_names: Some(false), friend_requests: Some("nobody".into()), ..Default::default() };
        let saved = online_set_preferences(&dir, &base_url, &patch).unwrap();
        assert_eq!(saved.friend_requests, "nobody");
        assert!(!saved.show_names);
        let env = saved.engine_env();
        assert_eq!(env[0], ("NTR_ONLINE_SHOW_NAMES", "0".to_string()));
        assert_eq!(env[1], ("NTR_ONLINE_CHAT_BUBBLES", "1".to_string()));
        assert_eq!(env[2], ("NTR_ONLINE_FRIEND_NOTIFY", "1".to_string()));
        assert_eq!(env[3], ("NTR_ONLINE_CHAT_CHANNEL", "lang".to_string()));
        let global = OnlinePreferencesPatch { default_chat_channel: Some("global".into()), ..Default::default() };
        assert!(online_set_preferences(&dir, &base_url, &global).unwrap_err().contains("online.errors.globalChatAge"));
        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_preferences_env_never_asks_global_chat_under_16() {
        let mut p = OnlinePreferences { default_chat_channel: "global".into(), ..Default::default() };
        assert_eq!(p.engine_env()[3].1, "global");
        p.chat_restricted_by_age = true;
        assert_eq!(p.engine_env()[3].1, "local");
        let d = OnlinePreferences::default().engine_env();
        assert_eq!(d.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["1", "1", "1", "local"]);
    }

    #[test]
    fn online_ticket_refresh_returns_the_server_answer_or_signed_out() {
        let dir = tmp_dir("online-ticket-refresh");
        let (base_url, server_join) = spawn_mock(2, move |req| {
            assert_eq!((req.method.as_str(), req.target.as_str()), ("POST", "/v1/online/ticket"));
            assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_valid"));
            MockResp::json("202 Accepted", serde_json::json!({ "status": "queued", "position": 4 }))
        });
        assert_eq!(online_ticket_refresh(&dir, &base_url), TicketRefresh::SignedOut);
        save_session(&dir, &StoredSession {
            server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
            expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
        }).unwrap();
        match online_ticket_refresh(&dir, &base_url) {
            TicketRefresh::Server { status, body } => {
                assert_eq!(status, 202);
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(v["position"], 4);
            }
            other => panic!("{other:?}"),
        }
        // The mock serves one more request then stops: the next call cannot reach a server.
        let _ = online_ticket_refresh(&dir, &base_url);
        server_join.join().unwrap();
        assert_eq!(online_ticket_refresh(&dir, &base_url), TicketRefresh::Unavailable);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_live_matches_fetches_public_summary_and_maps_errors() {
        let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
        let langs_ref = seen_langs.clone();
        let calls = Arc::new(StdMutex::new(0usize));
        let calls_ref = calls.clone();
        let (base_url, server_join) = spawn_mock(3, move |req| {
            assert_eq!(req.method, "GET");
            assert_eq!(req.target, "/v1/online/matches/live");
            langs_ref
                .lock()
                .unwrap()
                .push(req.headers.get("accept-language").cloned().unwrap_or_default());
            let mut n = calls_ref.lock().unwrap();
            *n += 1;
            match *n {
                1 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "active_count": 1,
                        "total_spectators": 3,
                        "matches": [
                            {
                                "match_id": "match-1",
                                "mode": "ranked",
                                "rated": true,
                                "phase": "first_half",
                                "home": {
                                    "character_id": "char-fr",
                                    "name": "Mark",
                                    "cartridge": "YEEF"
                                },
                                "away": {
                                    "character_id": "char-es",
                                    "name": "Axel",
                                    "cartridge": "YEES"
                                },
                                "score_home": 2,
                                "score_away": 1,
                                "tick": 240,
                                "spectator_count": 3,
                                "max_spectators": 20,
                                "spectatable": true,
                                "started_at_ms": 1765929600000_i64
                            }
                        ]
                    }),
                ),
                2 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "active_count": 0,
                        "total_spectators": 0,
                        "matches": []
                    }),
                ),
                _ => MockResp::json(
                    "503 Service Unavailable",
                    serde_json::json!({ "error": "online_disabled" }),
                ),
            }
        });

        let live = online_live_matches_with_lang(&base_url, "es-ES").unwrap();
        assert_eq!(live.active_count, 1);
        assert_eq!(live.total_spectators, 3);
        assert_eq!(live.matches.len(), 1);
        let m = &live.matches[0];
        assert_eq!(m.match_id, "match-1");
        assert_eq!(m.mode, "ranked");
        assert!(m.rated);
        assert_eq!(m.phase, "first_half");
        assert_eq!(m.home.name, "Mark");
        assert_eq!(m.home.cartridge, "YEEF");
        assert_eq!(m.away.name, "Axel");
        assert_eq!(m.away.cartridge, "YEES");
        assert_eq!((m.score_home, m.score_away, m.tick), (2, 1, 240));
        assert_eq!((m.spectator_count, m.max_spectators, m.spectatable), (3, 20, true));
        assert_eq!(m.started_at_ms, 1765929600000);

        let empty = online_live_matches(&base_url).unwrap();
        assert_eq!(empty.active_count, 0);
        assert_eq!(empty.total_spectators, 0);
        assert!(empty.matches.is_empty());

        let err = online_live_matches(&base_url).unwrap_err();
        assert!(err.contains("online.errors.disabled"));

        server_join.join().unwrap();
        assert_eq!(*seen_langs.lock().unwrap(), vec!["es", "en", "en"]);
    }

    #[test]
    fn reauth_401_preserves_session_and_maps_error() {
        let dir = tmp_dir("reauth-401");
        let (base_url, server_join) = spawn_mock(1, move |req| {
            assert_eq!(req.method, "DELETE");
            assert_eq!(req.target, "/v1/account");
            MockResp::json("401 Unauthorized", serde_json::json!({ "error": "password_required" }))
        });
        save_session(
            &dir,
            &StoredSession {
                server_url: base_url.clone(),
                access_token: "iea_valid".into(),
                refresh_token: "ier_valid".into(),
                expires_at: now_secs() + 600,
                device_id: "dev-1".into(),
                cached_profile: None,
            },
        )
        .unwrap();

        let err = delete_account(&dir, &base_url, None, None).unwrap_err();
        server_join.join().unwrap();
        assert!(err.contains("account.errors.passwordRequired"));
        // Session MUST stay intact because 401 password_required is not an expired token.
        assert!(load_session(&dir, &base_url).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loopback_timeout_and_access_denied() {
        let listener = LoopbackListener::bind().unwrap();
        let err = listener.wait_for_code("state-1", Duration::from_millis(60)).unwrap_err();
        assert!(err.contains("account.errors.signInTimeout"));

        let listener2 = LoopbackListener::bind().unwrap();
        let redirect = listener2.redirect_uri();
        let handle = std::thread::spawn(move || {
            let c = http_client().unwrap();
            let _ = c.get(format!("{redirect}?error=access_denied&state=state-2")).send();
        });
        let err2 = listener2.wait_for_code("state-2", Duration::from_secs(2)).unwrap_err();
        handle.join().unwrap();
        assert!(err2.contains("account.errors.accessDenied"));
    }

    fn save_valid_session(dir: &Path, base_url: &str) {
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

    #[test]
    fn accept_language_normalization_and_http_header() {
        assert_eq!(normalize_accept_language(None), "en");
        assert_eq!(normalize_accept_language(Some("")), "en");
        assert_eq!(normalize_accept_language(Some("   ")), "en");
        assert_eq!(normalize_accept_language(Some("pt-BR")), "en");
        assert_eq!(normalize_accept_language(Some("en")), "en");
        assert_eq!(normalize_accept_language(Some("fr-FR")), "fr");
        assert_eq!(normalize_accept_language(Some("IT")), "it");
        assert_eq!(normalize_accept_language(Some("ja_JP")), "ja");
        assert_eq!(normalize_accept_language(Some("es-ES")), "es");
        assert_eq!(normalize_accept_language(Some("de-DE")), "de");

        let dir = tmp_dir("accept-lang");
        assert_eq!(launcher_language(&dir), "en");
        std::fs::write(dir.join("ie2firestorm.ini"), "[ui]\nlanguage = es\n").unwrap();
        assert_eq!(launcher_language(&dir), "es");

        let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
        let langs_ref = seen_langs.clone();
        let (base_url, server_join) = spawn_mock(3, move |req| {
            langs_ref
                .lock()
                .unwrap()
                .push(req.headers.get("accept-language").cloned().unwrap_or_default());
            match req.target.as_str() {
                "/v1/policy" => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "paused": false,
                        "min_launcher_version": "0.1.32",
                        "version": "0.1.0",
                        "online_enabled": true,
                        "legal_versions": { "terms": "2026-12-16", "privacy": "2026-12-16" }
                    }),
                ),
                "/v1/me" => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "id": "acc-1", "email": "u@example.org", "email_verified": true,
                        "sign_in_methods": ["password"], "totp_enabled": false,
                        "age_declared": true, "locale": "es", "created_at": "2026-12-16T00:00:00Z",
                        "device_id": "dev-1"
                    }),
                ),
                "/v1/online/status" => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "enabled": true, "protocol_version": 1, "games": ["ie1"],
                        "cartridges": ["YEEF", "YEEP", "YEEI", "YEES"],
                        "online_players": 1, "max_players": 50, "queue_len": 0, "reserved_slots": 0
                    }),
                ),
                _ => MockResp::empty("404 Not Found"),
            }
        });

        save_valid_session(&dir, &base_url);
        let status = account_status(&dir, Some(&base_url));
        assert!(status.configured && status.signed_in);
        assert_eq!(status.server_url.as_deref(), Some(base_url.as_str()));
        let _ = online_status_with_lang(&base_url, "de-AT").unwrap();
        server_join.join().unwrap();

        assert_eq!(*seen_langs.lock().unwrap(), vec!["es", "es", "de"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn policy_parses_optional_legal_versions() {
        let (base_url, server_join) = spawn_mock(2, move |req| {
            assert_eq!(req.target, "/v1/policy");
            if req.headers.get("accept-language").map(String::as_str) == Some("fr") {
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "paused": false,
                        "min_launcher_version": "0.1.32",
                        "version": "0.1.0",
                        "online_enabled": true,
                        "legal_versions": { "terms": "2026-12-16", "privacy": "2026-12-17" }
                    }),
                )
            } else {
                // Legacy server without legal_versions field.
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "paused": false,
                        "min_launcher_version": "0.1.32",
                        "version": "0.1.0",
                        "online_enabled": false
                    }),
                )
            }
        });

        let modern = fetch_policy_with_lang(&base_url, "fr").unwrap();
        assert_eq!(
            modern.legal_versions,
            Some(LegalVersions {
                terms: "2026-12-16".into(),
                privacy: "2026-12-17".into(),
            })
        );
        let legacy = fetch_policy(&base_url).unwrap();
        assert_eq!(legacy.legal_versions, None);
        server_join.join().unwrap();
    }

    #[test]
    fn consents_list_accept_idempotent_and_validation() {
        let dir = tmp_dir("consents");
        let (base_url, server_join) = spawn_mock(3, move |req| match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/v1/account/consents") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "current_versions": { "terms": "2026-12-16", "privacy": "2026-12-16" },
                    "consents": [
                        {
                            "id": "c-1",
                            "doc_kind": "terms",
                            "doc_version": "2026-10-01",
                            "accepted_at": "2026-10-01T12:00:00Z",
                            "ip_truncated": "192.0.2.0/24"
                        }
                    ]
                }),
            ),
            ("POST", "/v1/account/consents") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                if b["doc_kind"] == "terms" {
                    MockResp::json(
                        "201 Created",
                        serde_json::json!({
                            "id": "c-2",
                            "doc_kind": "terms",
                            "doc_version": b["doc_version"],
                            "accepted_at": "2026-12-16T18:00:00Z",
                            "ip_truncated": "192.0.2.0/24"
                        }),
                    )
                } else {
                    MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "id": "c-3",
                            "doc_kind": "privacy",
                            "doc_version": b["doc_version"],
                            "accepted_at": "2026-12-16T18:01:00Z",
                            "ip_truncated": "192.0.2.0/24",
                            "already_recorded": true
                        }),
                    )
                }
            }
            _ => MockResp::empty("404 Not Found"),
        });

        save_valid_session(&dir, &base_url);

        // Client-side validation rejects invalid doc_kind / doc_version before any network call.
        assert_eq!(
            crate::error::code_of(&accept_consent(&dir, &base_url, "cookies", "2026-12-16").unwrap_err()).as_deref(),
            Some("account.badDocKind")
        );
        assert_eq!(
            crate::error::code_of(&accept_consent(&dir, &base_url, "terms", "").unwrap_err()).as_deref(),
            Some("account.badDocVersion")
        );
        assert_eq!(
            crate::error::code_of(&accept_consent(&dir, &base_url, "privacy", "2026/12/16").unwrap_err()).as_deref(),
            Some("account.badDocVersion")
        );
        assert_eq!(
            legal_doc_url("https://api.ierecomp.com/", "terms", "fr-FR").unwrap(),
            "https://api.ierecomp.com/terms?lang=fr"
        );
        assert_eq!(
            legal_doc_url("https://api.ierecomp.com", "privacy", "unknown").unwrap(),
            "https://api.ierecomp.com/privacy?lang=en"
        );
        assert_eq!(
            crate::error::code_of(&legal_doc_url("https://api.ierecomp.com", "other", "en").unwrap_err()).as_deref(),
            Some("account.badDocKind")
        );

        let listed = list_consents(&dir, &base_url).unwrap();
        assert_eq!(listed.current_versions.terms, "2026-12-16");
        assert_eq!(listed.consents.len(), 1);
        assert_eq!(listed.consents[0].doc_version, "2026-10-01");

        let rec1 = accept_consent(&dir, &base_url, "terms", "2026-12-16").unwrap();
        assert_eq!(rec1.id, "c-2");
        assert!(!rec1.already_recorded);

        let rec2 = accept_consent(&dir, &base_url, "privacy", "2026-12-16").unwrap();
        assert_eq!(rec2.id, "c-3");
        assert!(rec2.already_recorded);

        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanctions_list_appeal_validation_and_conflict_mapping() {
        let dir = tmp_dir("sanctions");
        let (base_url, server_join) = spawn_mock(4, move |req| match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/v1/account/sanctions") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "sanctions": [
                        {
                            "id": "sanc-1",
                            "kind": "mute",
                            "scope": "online",
                            "reason_code": "chat_abuse",
                            "reason_text": "Repeated spam in global chat.",
                            "issued_at": "2026-12-15T10:00:00Z",
                            "expires_at": "2026-12-22T10:00:00Z",
                            "revoked_at": null,
                            "active": true,
                            "appeal_status": "none",
                            "appeal_text": null,
                            "appealed_at": null,
                            "decided_at": null,
                            "decided_note": null
                        },
                        {
                            "id": "sanc-2",
                            "kind": "warn",
                            "scope": "online",
                            "reason_code": "name_policy",
                            "reason_text": "Disallowed character name.",
                            "issued_at": "2026-12-01T08:00:00Z",
                            "expires_at": null,
                            "revoked_at": "2026-12-02T09:00:00Z",
                            "active": false,
                            "appeal_status": "overturned",
                            "appeal_text": "False positive.",
                            "appealed_at": "2026-12-01T12:00:00Z",
                            "decided_at": "2026-12-02T09:00:00Z",
                            "decided_note": "Confirmed false positive, warning lifted."
                        }
                    ]
                }),
            ),
            ("POST", "/v1/account/sanctions/sanc-1/appeal") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(b["appeal_text"], "My keyboard stuck, sorry.");
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "id": "sanc-1",
                        "appeal_status": "pending",
                        "appeal_text": "My keyboard stuck, sorry.",
                        "appealed_at": "2026-12-16T19:00:00Z"
                    }),
                )
            }
            ("POST", "/v1/account/sanctions/sanc-dup/appeal") => MockResp::json(
                "409 Conflict",
                serde_json::json!({ "error": "appeal_already_submitted" }),
            ),
            ("POST", "/v1/account/sanctions/sanc-2/appeal") => MockResp::json(
                "409 Conflict",
                serde_json::json!({ "error": "sanction_revoked" }),
            ),
            _ => MockResp::empty("404 Not Found"),
        });

        save_valid_session(&dir, &base_url);

        // Client-side validation before network.
        assert!(appeal_sanction(&dir, &base_url, "../evil", "reason").unwrap_err().contains("account.errors.badId"));
        assert_eq!(
            crate::error::code_of(&appeal_sanction(&dir, &base_url, "sanc-1", "   ").unwrap_err()).as_deref(),
            Some("account.badAppealText")
        );
        let too_long = "a".repeat(2001);
        assert_eq!(
            crate::error::code_of(&appeal_sanction(&dir, &base_url, "sanc-1", &too_long).unwrap_err()).as_deref(),
            Some("account.badAppealText")
        );
        assert_eq!(
            crate::error::code_of(&appeal_sanction(&dir, &base_url, "sanc-1", "bad\x07bell").unwrap_err()).as_deref(),
            Some("account.badAppealText")
        );

        let list = list_sanctions(&dir, &base_url).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].kind, "mute");
        assert!(list[0].active);
        assert_eq!(list[0].appeal_status, "none");
        assert_eq!(list[1].appeal_status, "overturned");
        assert_eq!(
            list[1].decided_note.as_deref(),
            Some("Confirmed false positive, warning lifted.")
        );

        let appealed = appeal_sanction(&dir, &base_url, "sanc-1", "  My keyboard stuck, sorry.  ").unwrap();
        assert_eq!(appealed.appeal_status, "pending");
        assert_eq!(appealed.appeal_text, "My keyboard stuck, sorry.");

        // 409 appeal_already_submitted and sanction_revoked map cleanly via error.rs.
        let dup_err = appeal_sanction(&dir, &base_url, "sanc-dup", "Second attempt").unwrap_err();
        assert_eq!(crate::error::code_of(&dup_err).as_deref(), Some("account.appealAlreadySubmitted"));
        let rev_err = appeal_sanction(&dir, &base_url, "sanc-2", "Already lifted").unwrap_err();
        assert_eq!(crate::error::code_of(&rev_err).as_deref(), Some("account.sanctionRevoked"));

        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_report_submission_and_validation() {
        let dir = tmp_dir("reports");
        let (base_url, server_join) = spawn_mock(2, move |req| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.target, "/v1/reports");
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            if b["target_account_id"] == "self-acc" {
                return MockResp::json("400 Bad Request", serde_json::json!({ "error": "cannot_report_self" }));
            }
            assert_eq!(b["category"], "chat");
            assert_eq!(b["reason"], "Abusive message in room");
            assert_eq!(b["context_json"]["channel"], "room");
            MockResp::json(
                "201 Created",
                serde_json::json!({
                    "id": "rep-1",
                    "target_account_id": b["target_account_id"],
                    "category": "chat",
                    "status": "open",
                    "created_at": "2026-12-16T19:30:00Z"
                }),
            )
        });

        save_valid_session(&dir, &base_url);

        // Client-side validation rejects bad inputs before any HTTP call.
        assert_eq!(
            crate::error::code_of(&submit_report(&dir, &base_url, "invalid", "target-1", "reason", None).unwrap_err()).as_deref(),
            Some("account.badReportCategory")
        );
        assert!(submit_report(&dir, &base_url, "chat", "../bad", "reason", None).unwrap_err().contains("account.errors.badId"));
        assert_eq!(
            crate::error::code_of(&submit_report(&dir, &base_url, "chat", "target-1", "   ", None).unwrap_err()).as_deref(),
            Some("account.badReportReason")
        );
        let long_reason = "x".repeat(501);
        assert_eq!(
            crate::error::code_of(&submit_report(&dir, &base_url, "chat", "target-1", &long_reason, None).unwrap_err()).as_deref(),
            Some("account.badReportReason")
        );
        assert_eq!(
            crate::error::code_of(&submit_report(&dir, &base_url, "chat", "target-1", "line1\nline2", None).unwrap_err()).as_deref(),
            Some("account.badReportReason")
        );
        // Context must be a shallow bounded JSON object (not array, not too deep, <= 2 KiB).
        assert_eq!(
            crate::error::code_of(
                &submit_report(&dir, &base_url, "chat", "target-1", "valid", Some(serde_json::json!([1, 2]))).unwrap_err()
            ).as_deref(),
            Some("account.badReportContext")
        );
        assert_eq!(
            crate::error::code_of(
                &submit_report(
                    &dir,
                    &base_url,
                    "chat",
                    "target-1",
                    "valid",
                    Some(serde_json::json!({ "a": { "b": { "c": { "d": 1 } } } }))
                )
                .unwrap_err()
            )
            .as_deref(),
            Some("account.badReportContext")
        );

        let receipt = submit_report(
            &dir,
            &base_url,
            "chat",
            "target-1",
            "  Abusive message in room  ",
            Some(serde_json::json!({ "channel": "room", "room_code": "ABC123" })),
        )
        .unwrap();
        assert_eq!(receipt.id, "rep-1");
        assert_eq!(receipt.target_account_id, "target-1");
        assert_eq!(receipt.category, "chat");
        assert_eq!(receipt.status, "open");

        let self_err = submit_report(&dir, &base_url, "abuse", "self-acc", "Testing self report", None).unwrap_err();
        assert_eq!(crate::error::code_of(&self_err).as_deref(), Some("account.cannotReportSelf"));

        server_join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_leaderboard_fetches_entries_season_query_and_maps_errors() {
        let seen = Arc::new(StdMutex::new(Vec::<(String, String)>::new()));
        let seen_ref = seen.clone();
        let calls = Arc::new(StdMutex::new(0usize));
        let calls_ref = calls.clone();
        let (base_url, server_join) = spawn_mock(7, move |req| {
            assert_eq!(req.method, "GET");
            seen_ref.lock().unwrap().push((
                req.target.clone(),
                req.headers.get("accept-language").cloned().unwrap_or_default(),
            ));
            let mut n = calls_ref.lock().unwrap();
            *n += 1;
            match *n {
                1 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "season": 1,
                        "entries": [
                            {
                                "rank": 1,
                                "character_id": "char-fr",
                                "name": "Mark",
                                "cartridge": "YEEF",
                                "elo": 1248,
                                "wins": 14,
                                "losses": 3,
                                "draws": 2,
                                "updated_at": "2026-12-17T08:00:00Z"
                            },
                            {
                                "rank": 2,
                                "character_id": "char-es",
                                "name": "Axel",
                                "cartridge": "YEES",
                                "elo": 1190,
                                "wins": 11,
                                "losses": 5,
                                "draws": 1,
                                "updated_at": "2026-12-17T07:45:00Z"
                            }
                        ]
                    }),
                ),
                2 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "season": 3,
                        "entries": []
                    }),
                ),
                3 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "season": 1,
                        "entries": []
                    }),
                ),
                4 => MockResp::json(
                    "503 Service Unavailable",
                    serde_json::json!({ "error": "online_disabled" }),
                ),
                5 => MockResp::json(
                    "429 Too Many Requests",
                    serde_json::json!({ "error": "rate_limited" }),
                )
                .with_retry_after("45"),
                6 => MockResp::text("200 OK", "{not-valid-json"),
                _ => MockResp::json("200 OK", serde_json::json!({})),
            }
        });

        let lb = online_leaderboard_with_lang(&base_url, None, "fr-FR").unwrap();
        assert_eq!(lb.season, 1);
        assert_eq!(lb.entries.len(), 2);
        assert_eq!(lb.entries[0].rank, 1);
        assert_eq!(lb.entries[0].character_id, "char-fr");
        assert_eq!(lb.entries[0].name, "Mark");
        assert_eq!(lb.entries[0].cartridge, "YEEF");
        assert_eq!((lb.entries[0].elo, lb.entries[0].wins, lb.entries[0].losses, lb.entries[0].draws), (1248, 14, 3, 2));
        assert_eq!(lb.entries[0].updated_at, "2026-12-17T08:00:00Z");
        // Verify camelCase serialization for frontend IPC.
        let serialized = serde_json::to_value(&lb).unwrap();
        assert_eq!(serialized["entries"][0]["characterId"], "char-fr");
        assert_eq!(serialized["entries"][0]["updatedAt"], "2026-12-17T08:00:00Z");

        let s3 = online_leaderboard_with_lang(&base_url, Some(3), "de-DE").unwrap();
        assert_eq!(s3.season, 3);
        assert!(s3.entries.is_empty());

        // Non-positive season values clamp safely to season=1.
        let clamped = online_leaderboard(&base_url, Some(0)).unwrap();
        assert_eq!(clamped.season, 1);

        let disabled_err = online_leaderboard(&base_url, None).unwrap_err();
        assert!(disabled_err.contains("online.errors.disabled"));

        let rate_err = online_leaderboard(&base_url, None).unwrap_err();
        assert!(rate_err.contains("account.errors.rateLimited"));
        assert!(rate_err.contains("45"));

        let syntax_err = online_leaderboard(&base_url, None).unwrap_err();
        assert!(syntax_err.contains("account.errors.badResponse"));

        let schema_err = online_leaderboard(&base_url, None).unwrap_err();
        assert!(schema_err.contains("account.errors.badResponse"));

        server_join.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                ("/v1/online/leaderboard".to_string(), "fr".to_string()),
                ("/v1/online/leaderboard?season=3".to_string(), "de".to_string()),
                ("/v1/online/leaderboard?season=1".to_string(), "en".to_string()),
                ("/v1/online/leaderboard".to_string(), "en".to_string()),
                ("/v1/online/leaderboard".to_string(), "en".to_string()),
                ("/v1/online/leaderboard".to_string(), "en".to_string()),
                ("/v1/online/leaderboard".to_string(), "en".to_string()),
            ]
        );
    }

    #[test]
    fn online_my_matches_with_lang_sends_bearer_and_maps_errors() {
        let seen = Arc::new(StdMutex::new(Vec::<(String, String)>::new()));
        let seen_ref = seen.clone();
        let calls = Arc::new(StdMutex::new(0usize));
        let calls_ref = calls.clone();
        let (base_url, server_join) = spawn_mock(7, move |req| {
            assert_eq!(req.method, "GET");
            assert_eq!(req.target, "/v1/online/matches/me");
            seen_ref.lock().unwrap().push((
                req.headers.get("authorization").cloned().unwrap_or_default(),
                req.headers.get("accept-language").cloned().unwrap_or_default(),
            ));
            let mut n = calls_ref.lock().unwrap();
            *n += 1;
            match *n {
                1 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "rating": {
                            "season": 1,
                            "elo": 1032,
                            "wins": 4,
                            "losses": 2,
                            "draws": 1
                        },
                        "matches": [
                            {
                                "id": "match-win",
                                "mode": "ranked",
                                "status": "completed",
                                "opponent_character_id": "char-es",
                                "opponent_name": "Axel",
                                "opponent_cartridge": "YEES",
                                "my_score": 3,
                                "opponent_score": 1,
                                "elo_delta": 16,
                                "created_at": "2026-12-17T07:50:00Z",
                                "finished_at": "2026-12-17T07:58:00Z"
                            },
                            {
                                "id": "match-active",
                                "mode": "friendly",
                                "status": "active",
                                "opponent_character_id": "char-it",
                                "opponent_name": "Jude",
                                "opponent_cartridge": "YEEI",
                                "my_score": null,
                                "opponent_score": null,
                                "elo_delta": 0,
                                "created_at": "2026-12-17T08:05:00Z",
                                "finished_at": null
                            }
                        ]
                    }),
                ),
                2 => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "rating": {
                            "season": 1,
                            "elo": 1000,
                            "wins": 0,
                            "losses": 0,
                            "draws": 0
                        },
                        "matches": []
                    }),
                ),
                3 => MockResp::json("401 Unauthorized", serde_json::json!({ "error": "invalid_token" })),
                4 => MockResp::json("429 Too Many Requests", serde_json::json!({ "error": "rate_limited" }))
                    .with_retry_after("30"),
                5 => MockResp::json("503 Service Unavailable", serde_json::json!({ "error": "online_disabled" })),
                6 => MockResp::text("200 OK", "not-json"),
                _ => MockResp::json("200 OK", serde_json::json!({ "matches": [] })),
            }
        });

        // Empty token is rejected client-side without hitting the server.
        let empty_tok_err = online_my_matches_with_lang(&base_url, "   ", "en").unwrap_err();
        assert!(empty_tok_err.contains("account.errors.notSignedIn"));

        let res = online_my_matches_with_lang(&base_url, "iea_secret_1", "ja_JP").unwrap();
        assert_eq!(res.rating, OnlineRating { season: 1, elo: 1032, wins: 4, losses: 2, draws: 1 });
        assert_eq!(res.matches.len(), 2);
        assert_eq!(res.matches[0].id, "match-win");
        assert_eq!(res.matches[0].mode, "ranked");
        assert_eq!(res.matches[0].status, "completed");
        assert_eq!(res.matches[0].opponent_character_id, "char-es");
        assert_eq!(res.matches[0].opponent_name, "Axel");
        assert_eq!(res.matches[0].opponent_cartridge, "YEES");
        assert_eq!(res.matches[0].my_score, Some(3));
        assert_eq!(res.matches[0].opponent_score, Some(1));
        assert_eq!(res.matches[0].elo_delta, 16);
        assert_eq!(res.matches[0].finished_at.as_deref(), Some("2026-12-17T07:58:00Z"));
        assert_eq!(res.matches[1].my_score, None);
        assert_eq!(res.matches[1].opponent_score, None);
        assert_eq!(res.matches[1].finished_at, None);
        // Verify camelCase serialization for frontend IPC.
        let serialized = serde_json::to_value(&res).unwrap();
        assert_eq!(serialized["matches"][0]["opponentCharacterId"], "char-es");
        assert_eq!(serialized["matches"][0]["opponentName"], "Axel");
        assert_eq!(serialized["matches"][0]["opponentCartridge"], "YEES");
        assert_eq!(serialized["matches"][0]["myScore"], 3);
        assert_eq!(serialized["matches"][0]["opponentScore"], 1);
        assert_eq!(serialized["matches"][0]["eloDelta"], 16);
        assert_eq!(serialized["matches"][0]["createdAt"], "2026-12-17T07:50:00Z");

        let empty = online_my_matches_with_lang(&base_url, "iea_secret_2", "es-ES").unwrap();
        assert_eq!(empty.rating.elo, 1000);
        assert!(empty.matches.is_empty());

        let unauth_err = online_my_matches_with_lang(&base_url, "iea_bad", "en").unwrap_err();
        assert!(unauth_err.contains("account.errors.sessionExpired"));

        let rate_err = online_my_matches_with_lang(&base_url, "iea_rate", "en").unwrap_err();
        assert!(rate_err.contains("account.errors.rateLimited"));
        assert!(rate_err.contains("30"));

        let disabled_err = online_my_matches_with_lang(&base_url, "iea_off", "en").unwrap_err();
        assert!(disabled_err.contains("online.errors.disabled"));

        let bad_syntax = online_my_matches_with_lang(&base_url, "iea_badjson", "en").unwrap_err();
        assert!(bad_syntax.contains("account.errors.badResponse"));

        let bad_schema = online_my_matches_with_lang(&base_url, "iea_norating", "en").unwrap_err();
        assert!(bad_schema.contains("account.errors.badResponse"));

        server_join.join().unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                ("Bearer iea_secret_1".to_string(), "ja".to_string()),
                ("Bearer iea_secret_2".to_string(), "es".to_string()),
                ("Bearer iea_bad".to_string(), "en".to_string()),
                ("Bearer iea_rate".to_string(), "en".to_string()),
                ("Bearer iea_off".to_string(), "en".to_string()),
                ("Bearer iea_badjson".to_string(), "en".to_string()),
                ("Bearer iea_norating".to_string(), "en".to_string()),
            ]
        );
    }

    #[test]
    fn online_my_matches_refreshes_expired_token_via_session() {
        let dir = tmp_dir("my-matches-refresh");
        std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = it\n").unwrap();
        let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
        let langs_ref = seen_langs.clone();
        let (base_url, server_join) = spawn_mock(2, move |req| {
            langs_ref
                .lock()
                .unwrap()
                .push(req.headers.get("accept-language").cloned().unwrap_or_default());
            match (req.method.as_str(), req.target.as_str()) {
                ("POST", "/oauth/token") => {
                    let form = parse_query(&String::from_utf8_lossy(&req.body));
                    assert_eq!(form.get("grant_type").map(String::as_str), Some("refresh_token"));
                    assert_eq!(form.get("refresh_token").map(String::as_str), Some("ier_stale"));
                    MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "access_token": "iea_fresh",
                            "token_type": "Bearer",
                            "expires_in": 900,
                            "refresh_token": "ier_fresh",
                            "device_id": "dev-1"
                        }),
                    )
                }
                ("GET", "/v1/online/matches/me") => {
                    assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_fresh"));
                    MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "rating": { "season": 2, "elo": 1120, "wins": 6, "losses": 1, "draws": 0 },
                            "matches": []
                        }),
                    )
                }
                _ => MockResp::empty("404 Not Found"),
            }
        });

        save_session(
            &dir,
            &StoredSession {
                server_url: base_url.clone(),
                access_token: "iea_expired".into(),
                refresh_token: "ier_stale".into(),
                expires_at: 1,
                device_id: "dev-1".into(),
                cached_profile: None,
            },
        )
        .unwrap();

        let res = online_my_matches(&dir, &base_url).unwrap();
        assert_eq!(res.rating, OnlineRating { season: 2, elo: 1120, wins: 6, losses: 1, draws: 0 });
        assert!(res.matches.is_empty());
        let rotated = load_session(&dir, &base_url).unwrap();
        assert_eq!(rotated.access_token, "iea_fresh");
        assert_eq!(rotated.refresh_token, "ier_fresh");

        server_join.join().unwrap();
        assert_eq!(*seen_langs.lock().unwrap(), vec!["it", "it"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_friends_flow_validation_and_error_mapping() {
        let dir = tmp_dir("online-friends");
        std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = es\n").unwrap();
        let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
        let langs_ref = seen_langs.clone();
        let req_calls = Arc::new(StdMutex::new(0usize));
        let req_ref = req_calls.clone();

        let (base_url, server_join) = spawn_mock(12, move |req| {
            assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_valid"));
            langs_ref
                .lock()
                .unwrap()
                .push(req.headers.get("accept-language").cloned().unwrap_or_default());
            match (req.method.as_str(), req.target.as_str()) {
                ("GET", "/v1/online/friends") => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "friends": [
                            {
                                "id": "fr-1",
                                "character_id": "char-es",
                                "name": "Axel",
                                "cartridge": "YEES",
                                "online": true,
                                "map_id": 12,
                                "channel_id": 2,
                                "since": "2026-12-16T10:00:00Z"
                            },
                            {
                                "id": "fr-2",
                                "character_id": "char-it",
                                "name": "Jude",
                                "cartridge": "YEEI",
                                "online": false,
                                "map_id": null,
                                "channel_id": null,
                                "since": "2026-12-15T09:00:00Z"
                            }
                        ],
                        "incoming_requests": [
                            {
                                "id": "fr-in-1",
                                "character_id": "char-en",
                                "name": "Nathan",
                                "cartridge": "YEEP",
                                "created_at": "2026-12-17T08:00:00Z"
                            }
                        ],
                        "outgoing_requests": [
                            {
                                "id": "fr-out-1",
                                "character_id": "char-fr",
                                "name": "Kevin",
                                "cartridge": "YEEF",
                                "created_at": "2026-12-17T08:05:00Z"
                            }
                        ]
                    }),
                ),
                ("POST", "/v1/online/friends/requests") => {
                    let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                    let mut n = req_ref.lock().unwrap();
                    *n += 1;
                    match *n {
                        1 => {
                            assert_eq!(b["target_name"], "Byron");
                            assert!(b.get("target_character_id").is_none());
                            MockResp::json(
                                "201 Created",
                                serde_json::json!({
                                    "id": "fr-new-1",
                                    "status": "pending",
                                    "target_character_id": "char-byron",
                                    "target_name": "Byron"
                                }),
                            )
                        }
                        2 => {
                            assert_eq!(b["target_character_id"], "char-uuid-9");
                            MockResp::json(
                                "201 Created",
                                serde_json::json!({
                                    "id": "fr-new-2",
                                    "status": "pending",
                                    "target_character_id": "char-uuid-9",
                                    "target_name": "Shawn"
                                }),
                            )
                        }
                        3 => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
                        4 => MockResp::json("400 Bad Request", serde_json::json!({ "error": "cannot_friend_self" })),
                        5 => MockResp::json("403 Forbidden", serde_json::json!({ "error": "blocked" })),
                        6 => MockResp::json("409 Conflict", serde_json::json!({ "error": "friend_limit" })),
                        _ => MockResp::json("409 Conflict", serde_json::json!({ "error": "friendship_already_exists" })),
                    }
                }
                ("POST", "/v1/online/friends/fr-in-1/accept") => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "id": "fr-in-1",
                        "status": "accepted",
                        "friend_character_id": "char-en"
                    }),
                ),
                ("POST", "/v1/online/friends/fr-missing/accept") => {
                    MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" }))
                }
                ("DELETE", "/v1/online/friends/fr-1") => MockResp::empty("204 No Content"),
                ("DELETE", "/v1/online/friends/fr-gone") => {
                    MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" }))
                }
                _ => MockResp::empty("404 Not Found"),
            }
        });

        save_valid_session(&dir, &base_url);

        // Client-side validation rejects empty targets and path-traversal IDs before any HTTP call.
        assert!(online_send_friend_request(&dir, &base_url, None, None).unwrap_err().contains("online.errors.missingTarget"));
        assert!(online_send_friend_request(&dir, &base_url, Some("   "), None).unwrap_err().contains("online.errors.missingTarget"));
        assert!(online_send_friend_request(&dir, &base_url, None, Some("../evil")).unwrap_err().contains("online.errors.badId"));
        assert!(online_send_friend_request(&dir, &base_url, Some("bad\x07name"), None).unwrap_err().contains("online.errors.badName"));
        for bad_id in ["", "   ", "../evil", "a/b", "id?x=1", "a..b", "id#frag"] {
            assert!(online_accept_friend_request(&dir, &base_url, bad_id).unwrap_err().contains("online.errors.badId"));
            assert!(online_remove_friend(&dir, &base_url, bad_id).unwrap_err().contains("online.errors.badId"));
        }

        let list = online_friends(&dir, &base_url).unwrap();
        assert_eq!(list.friends.len(), 2);
        assert!(list.friends[0].online);
        assert_eq!((list.friends[0].map_id, list.friends[0].channel_id), (Some(12), Some(2)));
        assert!(!list.friends[1].online);
        assert_eq!((list.friends[1].map_id, list.friends[1].channel_id), (None, None));
        assert_eq!(list.incoming_requests.len(), 1);
        assert_eq!(list.outgoing_requests.len(), 1);
        let ser = serde_json::to_value(&list).unwrap();
        assert_eq!(ser["friends"][0]["characterId"], "char-es");
        assert_eq!(ser["friends"][0]["mapId"], 12);
        assert_eq!(ser["friends"][0]["channelId"], 2);
        assert_eq!(ser["incomingRequests"][0]["createdAt"], "2026-12-17T08:00:00Z");
        assert_eq!(ser["outgoingRequests"][0]["characterId"], "char-fr");

        let sent_name = online_send_friend_request(&dir, &base_url, Some("  Byron  "), None).unwrap();
        assert_eq!(sent_name.id, "fr-new-1");
        assert_eq!(sent_name.target_name, "Byron");
        assert_eq!(serde_json::to_value(&sent_name).unwrap()["targetCharacterId"], "char-byron");

        let sent_id = online_send_friend_request(&dir, &base_url, None, Some("  char-uuid-9  ")).unwrap();
        assert_eq!(sent_id.target_character_id, "char-uuid-9");

        assert!(online_send_friend_request(&dir, &base_url, Some("Ghost"), None).unwrap_err().contains("online.errors.playerNotFound"));
        assert!(online_send_friend_request(&dir, &base_url, Some("Self"), None).unwrap_err().contains("online.errors.cannotFriendSelf"));
        assert!(online_send_friend_request(&dir, &base_url, Some("Blocked"), None).unwrap_err().contains("online.errors.blocked"));
        assert!(online_send_friend_request(&dir, &base_url, Some("Cap"), None).unwrap_err().contains("online.errors.friendLimit"));
        assert!(online_send_friend_request(&dir, &base_url, Some("Dup"), None).unwrap_err().contains("online.errors.friendshipExists"));

        let accepted = online_accept_friend_request(&dir, &base_url, " fr-in-1 ").unwrap();
        assert_eq!(accepted.status, "accepted");
        assert_eq!(accepted.friend_character_id, "char-en");
        assert_eq!(serde_json::to_value(&accepted).unwrap()["friendCharacterId"], "char-en");
        assert!(online_accept_friend_request(&dir, &base_url, "fr-missing").unwrap_err().contains("online.errors.friendNotFound"));

        online_remove_friend(&dir, &base_url, "fr-1").unwrap();
        assert!(online_remove_friend(&dir, &base_url, "fr-gone").unwrap_err().contains("online.errors.friendNotFound"));

        server_join.join().unwrap();
        let langs = seen_langs.lock().unwrap();
        assert_eq!(langs.len(), 12);
        assert!(langs.iter().all(|l| l == "es"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_clubs_flow_validation_and_error_mapping() {
        let dir = tmp_dir("online-clubs");
        std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = de\n").unwrap();
        let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
        let langs_ref = seen_langs.clone();
        let me_calls = Arc::new(StdMutex::new(0usize));
        let me_ref = me_calls.clone();
        let create_calls = Arc::new(StdMutex::new(0usize));
        let create_ref = create_calls.clone();
        let leave_calls = Arc::new(StdMutex::new(0usize));
        let leave_ref = leave_calls.clone();

        let (base_url, server_join) = spawn_mock(14, move |req| {
            assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_valid"));
            langs_ref
                .lock()
                .unwrap()
                .push(req.headers.get("accept-language").cloned().unwrap_or_default());
            match (req.method.as_str(), req.target.as_str()) {
                ("GET", "/v1/online/clubs/me") => {
                    let mut n = me_ref.lock().unwrap();
                    *n += 1;
                    match *n {
                        1 => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
                        2 => MockResp::text("200 OK", "null"),
                        _ => MockResp::json(
                            "200 OK",
                            serde_json::json!({
                                "id": "club-1",
                                "name": "Raimon Eleven",
                                "tag": "RMN",
                                "leader_character_id": "char-fr",
                                "my_role": "leader",
                                "created_at": "2026-12-16T12:00:00Z",
                                "members": [
                                    {
                                        "character_id": "char-fr",
                                        "name": "Mark",
                                        "cartridge": "YEEF",
                                        "role": "leader",
                                        "online": true,
                                        "joined_at": "2026-12-16T12:00:00Z"
                                    },
                                    {
                                        "character_id": "char-es",
                                        "name": "Axel",
                                        "cartridge": "YEES",
                                        "role": "officer",
                                        "online": false,
                                        "joined_at": "2026-12-16T13:00:00Z"
                                    }
                                ]
                            }),
                        ),
                    }
                }
                ("POST", "/v1/online/clubs") => {
                    let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                    let mut n = create_ref.lock().unwrap();
                    *n += 1;
                    match *n {
                        1 => {
                            assert_eq!(b["name"], "Raimon Eleven");
                            assert_eq!(b["tag"], "RMN");
                            MockResp::json(
                                "201 Created",
                                serde_json::json!({
                                    "id": "club-1",
                                    "name": "Raimon Eleven",
                                    "tag": "RMN",
                                    "leader_character_id": "char-fr",
                                    "role": "leader",
                                    "members": [
                                        {
                                            "character_id": "char-fr",
                                            "name": "Mark",
                                            "role": "leader"
                                        }
                                    ]
                                }),
                            )
                        }
                        2 => MockResp::json("409 Conflict", serde_json::json!({ "error": "already_in_club" })),
                        3 => MockResp::json("409 Conflict", serde_json::json!({ "error": "club_name_taken" })),
                        _ => MockResp::json("409 Conflict", serde_json::json!({ "error": "club_tag_taken" })),
                    }
                }
                ("POST", "/v1/online/clubs/join/club-42") => MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "club_id": "club-42",
                        "name": "Royal Academy",
                        "tag": "RYL",
                        "role": "member"
                    }),
                ),
                ("POST", "/v1/online/clubs/join/club-missing") => {
                    MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" }))
                }
                ("POST", "/v1/online/clubs/join/club-full") => {
                    MockResp::json("409 Conflict", serde_json::json!({ "error": "club_full" }))
                }
                ("POST", "/v1/online/clubs/join/club-blocked") => {
                    MockResp::json("403 Forbidden", serde_json::json!({ "error": "blocked" }))
                }
                ("POST", "/v1/online/clubs/leave") => {
                    let mut n = leave_ref.lock().unwrap();
                    *n += 1;
                    match *n {
                        1 => MockResp::json(
                            "200 OK",
                            serde_json::json!({
                                "status": "left",
                                "club_id": "club-1",
                                "new_leader_character_id": "char-es"
                            }),
                        ),
                        2 => MockResp::json(
                            "200 OK",
                            serde_json::json!({
                                "status": "disbanded",
                                "club_id": "club-1"
                            }),
                        ),
                        _ => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
                    }
                }
                _ => MockResp::empty("404 Not Found"),
            }
        });

        save_valid_session(&dir, &base_url);

        // Client-side validation rejects invalid names, tags, and path-traversal club IDs before HTTP.
        assert!(online_create_club(&dir, &base_url, "ab", "RMN").unwrap_err().contains("online.errors.badClubName"));
        assert!(online_create_club(&dir, &base_url, &"x".repeat(21), "RMN").unwrap_err().contains("online.errors.badClubName"));
        assert!(online_create_club(&dir, &base_url, "Raimon", "A").unwrap_err().contains("online.errors.badClubTag"));
        assert!(online_create_club(&dir, &base_url, "Raimon", "ABCDEF").unwrap_err().contains("online.errors.badClubTag"));
        assert!(online_create_club(&dir, &base_url, "Raimon", "RM!").unwrap_err().contains("online.errors.badClubTag"));
        for bad_id in ["", "   ", "../admin", "club/1", "club?x=1", "club..1"] {
            assert!(online_join_club(&dir, &base_url, bad_id).unwrap_err().contains("online.errors.badId"));
        }

        // GET /v1/online/clubs/me -> 404 or null yields Ok(None); 200 yields Some(OnlineClub).
        assert!(online_my_club(&dir, &base_url).unwrap().is_none());
        assert!(online_my_club(&dir, &base_url).unwrap().is_none());
        let club = online_my_club(&dir, &base_url).unwrap().unwrap();
        assert_eq!(club.id, "club-1");
        assert_eq!(club.tag, "RMN");
        assert_eq!(club.my_role, "leader");
        assert_eq!(club.members.len(), 2);
        assert!(club.members[0].online);
        let ser_club = serde_json::to_value(&club).unwrap();
        assert_eq!(ser_club["leaderCharacterId"], "char-fr");
        assert_eq!(ser_club["myRole"], "leader");
        assert_eq!(ser_club["createdAt"], "2026-12-16T12:00:00Z");
        assert_eq!(ser_club["members"][0]["characterId"], "char-fr");

        // POST /v1/online/clubs normalizes tag to uppercase and accepts `role` alias.
        let created = online_create_club(&dir, &base_url, "  Raimon Eleven  ", " rmn ").unwrap();
        assert_eq!(created.id, "club-1");
        assert_eq!(created.my_role, "leader");
        assert_eq!(created.members.len(), 1);
        assert!(online_create_club(&dir, &base_url, "Raimon", "RMN").unwrap_err().contains("online.errors.alreadyInClub"));
        assert!(online_create_club(&dir, &base_url, "Raimon", "RMN").unwrap_err().contains("online.errors.clubNameTaken"));
        assert!(online_create_club(&dir, &base_url, "Raimon", "RMN").unwrap_err().contains("online.errors.clubTagTaken"));

        // POST /v1/online/clubs/join/{club_id}
        let joined = online_join_club(&dir, &base_url, " club-42 ").unwrap();
        assert_eq!(joined.club_id, "club-42");
        assert_eq!(joined.tag, "RYL");
        assert_eq!(serde_json::to_value(&joined).unwrap()["clubId"], "club-42");
        assert!(online_join_club(&dir, &base_url, "club-missing").unwrap_err().contains("online.errors.clubNotFound"));
        assert!(online_join_club(&dir, &base_url, "club-full").unwrap_err().contains("online.errors.clubFull"));
        assert!(online_join_club(&dir, &base_url, "club-blocked").unwrap_err().contains("online.errors.blocked"));

        // POST /v1/online/clubs/leave
        let left = online_leave_club(&dir, &base_url).unwrap();
        assert_eq!(left.status, "left");
        assert_eq!(left.new_leader_character_id.as_deref(), Some("char-es"));
        assert_eq!(serde_json::to_value(&left).unwrap()["newLeaderCharacterId"], "char-es");
        let disbanded = online_leave_club(&dir, &base_url).unwrap();
        assert_eq!(disbanded.status, "disbanded");
        assert_eq!(disbanded.new_leader_character_id, None);
        assert!(online_leave_club(&dir, &base_url).unwrap_err().contains("online.errors.notInClub"));

        server_join.join().unwrap();
        let langs = seen_langs.lock().unwrap();
        assert_eq!(langs.len(), 14);
        assert!(langs.iter().all(|l| l == "de"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_trades_and_coop_milestones_with_refresh_and_errors() {
        let dir = tmp_dir("online-trades-coop");
        std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = fr\n").unwrap();
        let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
        let langs_ref = seen_langs.clone();
        let trade_calls = Arc::new(StdMutex::new(0usize));
        let trade_ref = trade_calls.clone();
        let coop_calls = Arc::new(StdMutex::new(0usize));
        let coop_ref = coop_calls.clone();

        let (base_url, server_join) = spawn_mock(10, move |req| {
            langs_ref
                .lock()
                .unwrap()
                .push(req.headers.get("accept-language").cloned().unwrap_or_default());
            match (req.method.as_str(), req.target.as_str()) {
                ("POST", "/oauth/token") => {
                    let form = parse_query(&String::from_utf8_lossy(&req.body));
                    assert_eq!(form.get("grant_type").map(String::as_str), Some("refresh_token"));
                    assert_eq!(form.get("refresh_token").map(String::as_str), Some("ier_stale_social"));
                    MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "access_token": "iea_fresh_social",
                            "token_type": "Bearer",
                            "expires_in": 900,
                            "refresh_token": "ier_fresh_social",
                            "device_id": "dev-1"
                        }),
                    )
                }
                ("GET", "/v1/online/trades/me") => {
                    assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_fresh_social"));
                    let mut n = trade_ref.lock().unwrap();
                    *n += 1;
                    match *n {
                        1 => MockResp::json(
                            "200 OK",
                            serde_json::json!({
                                "trades": [
                                    {
                                        "id": "tr-1",
                                        "partner_character_id": "char-es",
                                        "partner_name": "Axel",
                                        "partner_cartridge": "YEES",
                                        "given": [{ "kind": 1, "item_id": 42, "qty": 2 }],
                                        "received": [{ "kind": 2, "item_id": 7, "qty": 1 }],
                                        "completed_at": "2026-12-17T08:10:00Z"
                                    }
                                ]
                            }),
                        ),
                        2 => MockResp::json("200 OK", serde_json::json!({ "trades": [] })),
                        3 => MockResp::json("429 Too Many Requests", serde_json::json!({ "error": "rate_limited" }))
                            .with_retry_after("25"),
                        4 => MockResp::json("200 OK", serde_json::json!({})),
                        _ => MockResp::json("503 Service Unavailable", serde_json::json!({ "error": "online_disabled" })),
                    }
                }
                ("GET", "/v1/online/coop/milestones/me") => {
                    assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_fresh_social"));
                    let mut n = coop_ref.lock().unwrap();
                    *n += 1;
                    match *n {
                        1 => MockResp::json(
                            "200 OK",
                            serde_json::json!({
                                "milestones": [
                                    {
                                        "id": "ms-1",
                                        "party_id": "party-9",
                                        "chapter": 3,
                                        "milestone_id": 102,
                                        "leader_character_id": "char-fr",
                                        "participant_count": 3,
                                        "recorded_at": "2026-12-17T08:15:00Z"
                                    }
                                ]
                            }),
                        ),
                        2 => MockResp::json("200 OK", serde_json::json!({ "milestones": [] })),
                        3 => MockResp::text("200 OK", "{bad-json"),
                        _ => MockResp::json("503 Service Unavailable", serde_json::json!({ "error": "online_disabled" })),
                    }
                }
                _ => MockResp::empty("404 Not Found"),
            }
        });

        // Expired token triggers automatic refresh rotation on the first call.
        save_session(
            &dir,
            &StoredSession {
                server_url: base_url.clone(),
                access_token: "iea_expired_social".into(),
                refresh_token: "ier_stale_social".into(),
                expires_at: 1,
                device_id: "dev-1".into(),
                cached_profile: None,
            },
        )
        .unwrap();

        let trades = online_my_trades(&dir, &base_url).unwrap();
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].id, "tr-1");
        assert_eq!(trades[0].partner_name, "Axel");
        assert_eq!(trades[0].partner_cartridge, "YEES");
        assert_eq!(trades[0].given[0]["qty"], 2);
        assert_eq!(trades[0].received[0]["item_id"], 7);
        let ser_tr = serde_json::to_value(&trades[0]).unwrap();
        assert_eq!(ser_tr["partnerCharacterId"], "char-es");
        assert_eq!(ser_tr["partnerName"], "Axel");
        assert_eq!(ser_tr["partnerCartridge"], "YEES");
        assert_eq!(ser_tr["completedAt"], "2026-12-17T08:10:00Z");

        let rotated = load_session(&dir, &base_url).unwrap();
        assert_eq!(rotated.access_token, "iea_fresh_social");
        assert_eq!(rotated.refresh_token, "ier_fresh_social");

        assert!(online_my_trades(&dir, &base_url).unwrap().is_empty());
        let rate_err = online_my_trades(&dir, &base_url).unwrap_err();
        assert!(rate_err.contains("account.errors.rateLimited") && rate_err.contains("25"));
        assert!(online_my_trades(&dir, &base_url).unwrap_err().contains("account.errors.badResponse"));
        assert!(online_my_trades(&dir, &base_url).unwrap_err().contains("online.errors.disabled"));

        let coop = online_my_coop_milestones(&dir, &base_url).unwrap();
        assert_eq!(coop.len(), 1);
        assert_eq!(coop[0].id, "ms-1");
        assert_eq!(coop[0].party_id, "party-9");
        assert_eq!(coop[0].chapter, 3);
        assert_eq!(coop[0].milestone_id, 102);
        assert_eq!(coop[0].leader_character_id, "char-fr");
        assert_eq!(coop[0].participant_count, 3);
        assert_eq!(coop[0].recorded_at, "2026-12-17T08:15:00Z");
        let ser_ms = serde_json::to_value(&coop[0]).unwrap();
        assert_eq!(ser_ms["partyId"], "party-9");
        assert_eq!(ser_ms["milestoneId"], 102);
        assert_eq!(ser_ms["leaderCharacterId"], "char-fr");
        assert_eq!(ser_ms["participantCount"], 3);
        assert_eq!(ser_ms["recordedAt"], "2026-12-17T08:15:00Z");

        assert!(online_my_coop_milestones(&dir, &base_url).unwrap().is_empty());
        assert!(online_my_coop_milestones(&dir, &base_url).unwrap_err().contains("account.errors.badResponse"));
        assert!(online_my_coop_milestones(&dir, &base_url).unwrap_err().contains("online.errors.disabled"));

        server_join.join().unwrap();
        let langs = seen_langs.lock().unwrap();
        assert_eq!(langs.len(), 10);
        assert!(langs.iter().all(|l| l == "fr"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct TempDirGuard(PathBuf);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn build_live_eu_save(ie1: bool, code: &[u8; 4], chapter: u8) -> Vec<u8> {
        const IE1_VERSION: u32 = 0x1915_0A04;
        const IE1_SUMMARY_OFFSET: u32 = 0x40;
        const IE1_DATA_SIZE: u32 = 0x7DC4;
        const IE2_DATA_SIZE: u32 = 0x7F0C;

        let data_size = if ie1 { IE1_DATA_SIZE } else { IE2_DATA_SIZE };
        let end = 0x40 + data_size as usize;
        let mut d = vec![0xFFu8; crate::saves::SAVE_SIZE];
        d[0..end].fill(0);
        if ie1 {
            d[4..0x14].copy_from_slice(b"INAZUMA_11_EU\0\0\0");
        } else {
            d[4..0x14].copy_from_slice(b"INAZUMA2_12_EU\0\0");
        }
        d[0x14..0x18].copy_from_slice(code);
        d[0x18..0x1C].copy_from_slice(&IE1_VERSION.to_le_bytes());
        d[0x1C..0x20].copy_from_slice(&IE1_SUMMARY_OFFSET.to_le_bytes());
        d[0x24] = 1;

        d[0x48..0x4C].copy_from_slice(&IE1_VERSION.to_le_bytes());
        d[0x4C..0x50].copy_from_slice(&data_size.to_le_bytes());
        d[0x50..0x54].copy_from_slice(&266_922u32.to_le_bytes());
        d[0x54..0x58].copy_from_slice(&[chapter, 7, 1, 9]);
        d[0x58..0x5C].copy_from_slice(&1200u32.to_le_bytes());
        d[0x5C..0x64].copy_from_slice(&[0x82, 0x6C, 0x82, 0x60, 0x82, 0x71, 0x82, 0x6A]);
        d[0x74..0x7A].copy_from_slice(b"Raimon");

        d[0x4D4..0x4D8].copy_from_slice(&1200u32.to_le_bytes());
        d[0x4D8..0x4DC].copy_from_slice(&300u32.to_le_bytes());

        let body_crc = crc32fast::hash(&d[0xC0..end]);
        d[0x44..0x48].copy_from_slice(&body_crc.to_le_bytes());
        let summary_crc = crc32fast::hash(&d[0x44..0xC0]);
        d[0x40..0x44].copy_from_slice(&summary_crc.to_le_bytes());
        let header_crc = crc32fast::hash(&d[4..0x40]);
        d[0..4].copy_from_slice(&header_crc.to_le_bytes());
        d
    }

    fn random_hex(n_bytes: usize) -> String {
        let mut buf = vec![0u8; n_bytes];
        OsRng.fill_bytes(&mut buf);
        hex_lower(&buf)
    }

    fn random_uuid() -> String {
        let mut b = [0u8; 16];
        OsRng.fill_bytes(&mut b);
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let h = hex_lower(&b);
        format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
    }

    fn run_live_psql(container: &str, db: &str, sql: &str) {
        let out = std::process::Command::new("docker")
            .args([
                "exec",
                "-i",
                container,
                "psql",
                "-U",
                "postgres",
                "-d",
                db,
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
                sql,
            ])
            .output()
            .expect("docker exec psql");
        assert!(
            out.status.success(),
            "psql exited with {:?}: stdout={} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
    }

    /// Live cross-repo E2E test against a real running `ie-recomp-server` + PostgreSQL 16.
    ///
    /// Strictly opt-in (`#[ignore]`): skipped in normal `cargo test`.
    /// Set `IE_LIVE_SERVER_URL=http://127.0.0.1:<port>` (plus optional `IE_LIVE_PG_CONTAINER`,
    /// `IE_LIVE_PG_DB`, and `IE_LIVE_ADMIN_TOKEN`) and run:
    /// `cargo test --manifest-path src-tauri/Cargo.toml live_server_cross_repo_e2e -- --ignored --nocapture`
    #[test]
    #[ignore = "requires live ie-recomp-server configured via IE_LIVE_SERVER_URL"]
    fn live_server_cross_repo_e2e() {
        let raw_url = std::env::var("IE_LIVE_SERVER_URL").unwrap_or_default();
        let Some(base_url) = validate_server_url(&raw_url).expect("valid IE_LIVE_SERVER_URL") else {
            return;
        };
        let pg_container = std::env::var("IE_LIVE_PG_CONTAINER")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let pg_db = std::env::var("IE_LIVE_PG_DB")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "ie_recomp_e2e".into());
        let admin_token = std::env::var("IE_LIVE_ADMIN_TOKEN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let dir_a = TempDirGuard(tmp_dir("live-a"));
        let dir_b = TempDirGuard(tmp_dir("live-b"));
        let dir_a_pc2 = TempDirGuard(tmp_dir("live-a-pc2"));
        let dir_b_pc2 = TempDirGuard(tmp_dir("live-b-pc2"));
        std::fs::create_dir_all(dir_a.0.join("saves")).unwrap();
        std::fs::create_dir_all(dir_b.0.join("saves")).unwrap();
        std::fs::create_dir_all(dir_a_pc2.0.join("saves")).unwrap();
        std::fs::create_dir_all(dir_b_pc2.0.join("saves")).unwrap();
        std::fs::write(dir_a.0.join("ie1.ini"), "[ui]\nlanguage = es\n").unwrap();
        std::fs::write(dir_b.0.join("ie1.ini"), "[ui]\nlanguage = fr\n").unwrap();
        std::fs::write(dir_a_pc2.0.join("ie1.ini"), "[ui]\nlanguage = de\n").unwrap();
        std::fs::write(dir_b_pc2.0.join("ie1.ini"), "[ui]\nlanguage = it\n").unwrap();

        // 1. Public endpoints and 6-language negotiation (policy, legal docs, online status, live matches, leaderboard).
        let policy = fetch_policy(&base_url).expect("GET /v1/policy");
        assert!(!policy.paused);
        assert!(policy.online_enabled);
        assert!(!policy.min_launcher_version.is_empty());
        assert!(!policy.version.is_empty());
        let legal_versions = policy.legal_versions.clone().expect("policy must include legal_versions");
        assert!(!legal_versions.terms.is_empty());
        assert!(!legal_versions.privacy.is_empty());

        for lang in ALLOWED_LANGS {
            let pol_l = fetch_policy_with_lang(&base_url, lang).expect("policy with lang");
            assert_eq!(pol_l.legal_versions, Some(legal_versions.clone()));
            let st_l = online_status_with_lang(&base_url, lang).expect("online status with lang");
            assert!(st_l.enabled);
            assert!(st_l.protocol_version >= 1);
            assert!(st_l.games.iter().any(|g| g == "ie1"));
            for code in ["YEEF", "YEEP", "YEEI", "YEES"] {
                assert!(st_l.cartridges.iter().any(|c| c == code), "cartridge {code} advertised");
            }
            let live_l = online_live_matches_with_lang(&base_url, lang).expect("live matches with lang");
            assert_eq!(live_l.active_count, 0);
            assert!(live_l.matches.is_empty());

            let client = http_client_for_lang(lang).unwrap();
            for doc in ["terms", "privacy"] {
                let doc_url = legal_doc_url(&base_url, doc, lang).unwrap();
                let resp = client.get(&doc_url).send().expect("GET legal doc");
                assert_eq!(resp.status(), StatusCode::OK, "GET {doc_url}");
                let html = resp.text().unwrap();
                assert!(html.contains(&format!("lang=\"{lang}\"")), "html lang={lang} for {doc}");
            }
        }

        let lb_default = online_leaderboard_with_lang(&base_url, None, "es").expect("default leaderboard");
        assert_eq!(lb_default.season, 1);
        let lb_empty = online_leaderboard_with_lang(&base_url, Some(99), "de").expect("empty season leaderboard");
        assert_eq!(lb_empty.season, 99);
        assert!(lb_empty.entries.is_empty());

        let pre_status = account_status(&dir_a.0, Some(&base_url));
        assert!(pre_status.configured && !pre_status.signed_in && !pre_status.offline);
        assert!(pre_status.policy.is_some());

        // 2. Register and sign in PlayerA and PlayerB against the real server.
        let run_tag = random_hex(4);
        let email_a = format!("e2e-a-{run_tag}@example.test");
        let email_b = format!("e2e-b-{run_tag}@example.test");
        let pass_a = format!("PassA-{}!9x", random_hex(8));
        let pass_b = format!("PassB-{}!9y", random_hex(8));
        let raw_client = http_client_for_lang("en").unwrap();

        for (email, pass, locale) in [(&email_a, &pass_a, "es"), (&email_b, &pass_b, "fr")] {
            let reg = raw_client
                .post(format!("{base_url}/v1/auth/register"))
                .json(&serde_json::json!({
                    "email": email,
                    "password": pass,
                    "birth_year": 2000,
                    "locale": locale,
                }))
                .send()
                .expect("POST /v1/auth/register");
            assert_eq!(reg.status(), StatusCode::ACCEPTED, "register {email}");
        }

        let login_into = |dir: &Path, email: &str, pass: &str, device: &str| -> StoredSession {
            let resp = raw_client
                .post(format!("{base_url}/v1/auth/login"))
                .json(&serde_json::json!({
                    "email": email,
                    "password": pass,
                    "device_name": device,
                    "platform": "linux",
                }))
                .send()
                .expect("POST /v1/auth/login");
            assert_eq!(resp.status(), StatusCode::OK, "login {email}");
            let body: serde_json::Value = resp.json().expect("login json");
            let session = StoredSession {
                server_url: base_url.clone(),
                access_token: body["access_token"].as_str().unwrap().to_string(),
                refresh_token: body["refresh_token"].as_str().unwrap().to_string(),
                expires_at: now_secs() + body["expires_in"].as_u64().unwrap_or(900),
                device_id: body["device_id"].as_str().unwrap().to_string(),
                cached_profile: None,
            };
            save_session(dir, &session).unwrap();
            session
        };

        let sess_a = login_into(&dir_a.0, &email_a, &pass_a, "Live-E2E-A");
        let sess_b = login_into(&dir_b.0, &email_b, &pass_b, "Live-E2E-B");
        save_session(&dir_b_pc2.0, &sess_b).unwrap();

        // Unverified account check + email_not_verified error mapping.
        let me_a_unverified = fetch_me(&dir_a.0, &base_url).expect("GET /v1/me PlayerA");
        let me_b_unverified = fetch_me(&dir_b.0, &base_url).expect("GET /v1/me PlayerB");
        assert!(!me_a_unverified.email_verified);
        assert!(me_a_unverified.age_declared);
        assert_eq!(me_a_unverified.locale, "es");
        assert_eq!(me_b_unverified.locale, "fr");
        assert!(online_character_me(&dir_a.0, &base_url)
            .unwrap_err()
            .contains("account.errors.emailNotVerified"));
        assert!(crate::cloud::fetch_manifest(&dir_a.0, &base_url, "ie2-eu")
            .unwrap_err()
            .contains("account.errors.emailNotVerified"));

        let Some(pg_name) = pg_container.as_deref() else {
            let _ = logout(&dir_a.0, &base_url);
            let _ = logout(&dir_b.0, &base_url);
            return;
        };

        // Mark both test accounts verified in PostgreSQL.
        assert!(valid_path_id(&me_a_unverified.id) && valid_path_id(&me_b_unverified.id));
        run_live_psql(
            pg_name,
            &pg_db,
            &format!(
                "UPDATE account.accounts SET email_verified_at = now() WHERE id IN ('{}', '{}');",
                me_a_unverified.id, me_b_unverified.id
            ),
        );

        // Verify signed-in account_status, devices, age_already_declared, and real refresh rotation.
        let signed_status = account_status(&dir_a.0, Some(&base_url));
        assert!(signed_status.signed_in && !signed_status.offline);
        let me_a = signed_status.profile.expect("signed-in profile A");
        assert!(me_a.email_verified);
        let me_b = fetch_me(&dir_b.0, &base_url).expect("verified profile B");
        assert!(me_b.email_verified);

        let devices_a = list_devices(&dir_a.0, &base_url).expect("GET /v1/devices");
        assert_eq!(devices_a.len(), 1);
        assert!(devices_a[0].current);
        assert_eq!(devices_a[0].name, "Live-E2E-A");

        assert!(set_age(&dir_a.0, &base_url, 1998)
            .unwrap_err()
            .contains("account.errors.ageAlreadyDeclared"));

        // Force token expiry locally to exercise real POST /oauth/token refresh rotation.
        let mut stale = load_session(&dir_a.0, &base_url).unwrap();
        stale.expires_at = 1;
        save_session(&dir_a.0, &stale).unwrap();
        let me_a_after_refresh = fetch_me(&dir_a.0, &base_url).expect("me after live refresh");
        assert_eq!(me_a_after_refresh.id, me_a.id);
        let rotated_a = load_session(&dir_a.0, &base_url).unwrap();
        assert_ne!(rotated_a.access_token, sess_a.access_token);
        assert_ne!(rotated_a.refresh_token, sess_a.refresh_token);

        // Share rotated access token with PC2 folder for cloud pull testing later.
        save_session(&dir_a_pc2.0, &rotated_a).unwrap();

        // 3. Legal Jalon B/C: consents + sanctions + appeals.
        let consents0 = list_consents(&dir_a.0, &base_url).expect("GET /v1/account/consents (empty)");
        assert_eq!(consents0.current_versions, legal_versions);
        assert!(consents0.consents.is_empty());

        let c_terms = accept_consent(&dir_a.0, &base_url, "terms", &legal_versions.terms)
            .expect("POST /v1/account/consents terms");
        assert_eq!(c_terms.doc_kind, "terms");
        assert_eq!(c_terms.doc_version, legal_versions.terms);
        assert!(!c_terms.already_recorded);
        assert!(!c_terms.accepted_at.is_empty());
        assert!(!c_terms.ip_truncated.is_empty());

        let c_terms_dup = accept_consent(&dir_a.0, &base_url, "terms", &legal_versions.terms)
            .expect("POST /v1/account/consents terms (idempotent)");
        assert_eq!(c_terms_dup.id, c_terms.id);
        assert!(c_terms_dup.already_recorded);

        let c_priv = accept_consent(&dir_a.0, &base_url, "privacy", &legal_versions.privacy)
            .expect("POST /v1/account/consents privacy");
        assert_eq!(c_priv.doc_kind, "privacy");
        assert!(!c_priv.already_recorded);

        let consents1 = list_consents(&dir_a.0, &base_url).expect("GET /v1/account/consents (populated)");
        assert_eq!(consents1.consents.len(), 2);

        let sanctions0 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (empty)");
        assert!(sanctions0.is_empty());

        let sanction_id = if let Some(ref adm) = admin_token {
            let resp = raw_client
                .post(format!("{base_url}/v1/admin/sanctions"))
                .bearer_auth(adm)
                .json(&serde_json::json!({
                    "account_id": me_a.id,
                    "kind": "suspend",
                    "scope": "online",
                    "reason_code": "chat_abuse",
                    "reason_text": "Temporary moderation test notice",
                    "duration_hours": 24,
                }))
                .send()
                .expect("POST /v1/admin/sanctions");
            assert_eq!(resp.status(), StatusCode::CREATED, "admin create sanction");
            let v: serde_json::Value = resp.json().unwrap();
            v["id"].as_str().unwrap().to_string()
        } else {
            let id = format!(
                "{}-{}-{}-{}-{}",
                random_hex(4),
                random_hex(2),
                random_hex(2),
                random_hex(2),
                random_hex(6)
            );
            run_live_psql(
                pg_name,
                &pg_db,
                &format!(
                    "INSERT INTO online.sanctions (id, account_id, kind, scope, reason_code, reason_text, expires_at) \
                     VALUES ('{id}', '{}', 'suspend', 'online', 'chat_abuse', 'Temporary moderation test notice', now() + interval '24 hours');",
                    me_a.id
                ),
            );
            id
        };

        // Suspended account is blocked from online routes and can view + appeal the sanction.
        assert!(online_character_me(&dir_a.0, &base_url)
            .unwrap_err()
            .contains("online.errors.banned"));

        let sanctions1 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (populated)");
        assert_eq!(sanctions1.len(), 1);
        assert_eq!(sanctions1[0].id, sanction_id);
        assert_eq!(sanctions1[0].kind, "suspend");
        assert_eq!(sanctions1[0].scope, "online");
        assert_eq!(sanctions1[0].reason_code, "chat_abuse");
        assert_eq!(sanctions1[0].reason_text, "Temporary moderation test notice");
        assert!(sanctions1[0].active);
        assert!(sanctions1[0].expires_at.is_some());
        assert_eq!(sanctions1[0].appeal_status, "none");

        let appeal = appeal_sanction(
            &dir_a.0,
            &base_url,
            &sanction_id,
            "Requesting human review for automated test sanction",
        )
        .expect("POST /v1/account/sanctions/{id}/appeal");
        assert_eq!(appeal.id, sanction_id);
        assert_eq!(appeal.appeal_status, "pending");
        assert_eq!(appeal.appeal_text, "Requesting human review for automated test sanction");
        assert!(!appeal.appealed_at.is_empty());

        assert!(appeal_sanction(&dir_a.0, &base_url, &sanction_id, "Second appeal attempt")
            .unwrap_err()
            .contains("account.appealAlreadySubmitted"));

        let sanctions2 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (appealed)");
        assert_eq!(sanctions2[0].appeal_status, "pending");
        assert_eq!(
            sanctions2[0].appeal_text.as_deref(),
            Some("Requesting human review for automated test sanction")
        );
        assert!(sanctions2[0].appealed_at.is_some());

        // Overturn appeal so PlayerA is unbanned while keeping full DSA Art. 17 decision history.
        if let Some(ref adm) = admin_token {
            let resp = raw_client
                .post(format!("{base_url}/v1/admin/sanctions/{sanction_id}/appeal/decide"))
                .bearer_auth(adm)
                .json(&serde_json::json!({
                    "decision": "overturned",
                    "decided_note": "Overturned after automated E2E review",
                }))
                .send()
                .expect("POST /v1/admin/sanctions/{id}/appeal/decide");
            assert_eq!(resp.status(), StatusCode::OK);
        } else {
            run_live_psql(
                pg_name,
                &pg_db,
                &format!(
                    "UPDATE online.sanctions \
                     SET appeal_status = 'overturned', decided_at = now(), \
                         decided_note = 'Overturned after automated E2E review', revoked_at = now() \
                     WHERE id = '{sanction_id}';"
                ),
            );
        }
        let sanctions3 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (overturned)");
        assert_eq!(sanctions3.len(), 1);
        assert!(!sanctions3[0].active);
        assert!(sanctions3[0].revoked_at.is_some());
        assert_eq!(sanctions3[0].appeal_status, "overturned");
        assert!(sanctions3[0].decided_at.is_some());
        assert_eq!(
            sanctions3[0].decided_note.as_deref(),
            Some("Overturned after automated E2E review")
        );
        assert!(appeal_sanction(&dir_a.0, &base_url, &sanction_id, "Appeal after revoke")
            .unwrap_err()
            .contains("account.sanctionRevoked"));

        // 4. Online characters (`YEES` Spanish + `YEEF` French), queue, and WebSocket ticket.
        assert!(online_character_me(&dir_a.0, &base_url).expect("char_me before create").is_none());

        let char_name_a = format!("MarkES{}", &run_tag[..4]);
        let char_name_b = format!("AxelFR{}", &run_tag[..4]);
        let char_a = online_create_character(&dir_a.0, &base_url, "YEES", &char_name_a, "Raimon ES", Some(10), None)
            .expect("create YEES character");
        assert_eq!(char_a.game, "ie1");
        assert_eq!(char_a.cartridge, "YEES");
        assert_eq!(char_a.name, char_name_a);
        assert_eq!(char_a.team_name, "Raimon ES");
        assert_eq!(char_a.look, 10);

        let char_b = online_create_character(&dir_b.0, &base_url, "YEEF", &char_name_b, "Raimon FR", None, None)
            .expect("create YEEF character");
        assert_eq!(char_b.cartridge, "YEEF");

        assert!(online_create_character(&dir_a.0, &base_url, "YEES", "SecondOne", "Raimon", None, None)
            .unwrap_err()
            .contains("online.errors.characterExists"));

        let loaded_a = online_character_me(&dir_a.0, &base_url)
            .expect("char_me after create")
            .expect("character present");
        assert_eq!(loaded_a.id, char_a.id);
        assert_eq!(loaded_a.cartridge, "YEES");
        assert!(loaded_a.created_at.is_some());
        assert!(loaded_a.save.is_none());

        let q_join = online_queue_join(&dir_a.0, &base_url).expect("POST /v1/online/queue/join");
        assert_eq!(q_join.status, "ready");
        let q_st = online_queue_status(&dir_a.0, &base_url).expect("GET /v1/online/queue/status");
        assert_eq!(q_st.status, "ready");
        let ticket = online_request_ticket(&dir_a.0, &base_url).expect("POST /v1/online/ticket");
        assert_eq!(ticket.status, "admitted");
        assert!(ticket.ticket.as_deref().unwrap_or("").starts_with("iet_"));
        assert_eq!(ticket.ws_path.as_deref(), Some("/v1/online/ws"));
        assert!(ticket.protocol_version.unwrap_or(0) >= 1);
        online_queue_leave(&dir_a.0, &base_url).expect("DELETE /v1/online/queue");

        // 5. Friends (5.2): empty -> send -> incoming/outgoing -> accept -> both see friend -> remove.
        let fr_empty = online_friends(&dir_a.0, &base_url).expect("GET /v1/online/friends (empty)");
        assert!(fr_empty.friends.is_empty());
        assert!(fr_empty.incoming_requests.is_empty());
        assert!(fr_empty.outgoing_requests.is_empty());

        assert!(online_send_friend_request(&dir_a.0, &base_url, Some(&char_name_a), None)
            .unwrap_err()
            .contains("online.errors.cannotFriendSelf"));

        let fr_req = online_send_friend_request(&dir_a.0, &base_url, Some(&char_name_b), None)
            .expect("POST /v1/online/friends/requests");
        assert_eq!(fr_req.status, "pending");
        assert_eq!(fr_req.target_character_id, char_b.id);
        assert_eq!(fr_req.target_name, char_name_b);

        assert!(online_send_friend_request(&dir_a.0, &base_url, None, Some(&char_b.id))
            .unwrap_err()
            .contains("online.errors.friendshipExists"));

        let fr_a_out = online_friends(&dir_a.0, &base_url).expect("friends A outgoing");
        assert_eq!(fr_a_out.outgoing_requests.len(), 1);
        assert_eq!(fr_a_out.outgoing_requests[0].id, fr_req.id);
        assert_eq!(fr_a_out.outgoing_requests[0].cartridge, "YEEF");

        let fr_b_in = online_friends(&dir_b.0, &base_url).expect("friends B incoming");
        assert_eq!(fr_b_in.incoming_requests.len(), 1);
        assert_eq!(fr_b_in.incoming_requests[0].id, fr_req.id);
        assert_eq!(fr_b_in.incoming_requests[0].cartridge, "YEES");

        let fr_acc = online_accept_friend_request(&dir_b.0, &base_url, &fr_req.id)
            .expect("POST /v1/online/friends/{id}/accept");
        assert_eq!(fr_acc.id, fr_req.id);
        assert_eq!(fr_acc.status, "accepted");
        assert_eq!(fr_acc.friend_character_id, char_a.id);

        let fr_a_now = online_friends(&dir_a.0, &base_url).expect("friends A accepted");
        assert_eq!(fr_a_now.friends.len(), 1);
        assert_eq!(fr_a_now.friends[0].character_id, char_b.id);
        assert_eq!(fr_a_now.friends[0].cartridge, "YEEF");
        assert!(!fr_a_now.friends[0].online);
        assert!(!fr_a_now.friends[0].since.is_empty());

        let fr_b_now = online_friends(&dir_b.0, &base_url).expect("friends B accepted");
        assert_eq!(fr_b_now.friends.len(), 1);
        assert_eq!(fr_b_now.friends[0].character_id, char_a.id);
        assert_eq!(fr_b_now.friends[0].cartridge, "YEES");

        online_remove_friend(&dir_a.0, &base_url, &fr_req.id).expect("DELETE /v1/online/friends/{id}");
        assert!(online_friends(&dir_a.0, &base_url).unwrap().friends.is_empty());
        assert!(online_remove_friend(&dir_a.0, &base_url, &fr_req.id)
            .unwrap_err()
            .contains("online.errors.friendNotFound"));

        // 6. Clubs (5.2): None -> create -> join -> 2-member roster -> leave -> leader disband -> None.
        assert!(online_my_club(&dir_a.0, &base_url).expect("my_club before create").is_none());

        let club_name = format!("Raimon Live {}", &run_tag[..4]);
        let club_tag = format!("R{}", run_tag[..3].to_ascii_uppercase());
        let created_club = online_create_club(&dir_a.0, &base_url, &club_name, &club_tag.to_ascii_lowercase())
            .expect("POST /v1/online/clubs");
        assert_eq!(created_club.name, club_name);
        assert_eq!(created_club.tag, club_tag);
        assert_eq!(created_club.leader_character_id, char_a.id);
        assert_eq!(created_club.my_role, "leader");
        assert_eq!(created_club.members.len(), 1);

        let joined_b = online_join_club(&dir_b.0, &base_url, &created_club.id)
            .expect("POST /v1/online/clubs/join/{club_id}");
        assert_eq!(joined_b.club_id, created_club.id);
        assert_eq!(joined_b.tag, club_tag);
        assert_eq!(joined_b.role, "member");

        let club_roster = online_my_club(&dir_a.0, &base_url)
            .expect("GET /v1/online/clubs/me")
            .expect("club present");
        assert_eq!(club_roster.id, created_club.id);
        assert_eq!(club_roster.my_role, "leader");
        assert!(club_roster.created_at.is_some());
        assert_eq!(club_roster.members.len(), 2);
        assert_eq!(club_roster.members[0].character_id, char_a.id);
        assert_eq!(club_roster.members[0].cartridge, "YEES");
        assert_eq!(club_roster.members[0].role, "leader");
        assert!(club_roster.members[0].joined_at.is_some());
        assert_eq!(club_roster.members[1].character_id, char_b.id);
        assert_eq!(club_roster.members[1].cartridge, "YEEF");
        assert_eq!(club_roster.members[1].role, "member");

        let left_b = online_leave_club(&dir_b.0, &base_url).expect("POST /v1/online/clubs/leave (member)");
        assert_eq!(left_b.status, "left");
        assert_eq!(left_b.club_id, created_club.id);
        assert_eq!(left_b.new_leader_character_id, None);

        let disbanded_a = online_leave_club(&dir_a.0, &base_url).expect("POST /v1/online/clubs/leave (disband)");
        assert_eq!(disbanded_a.status, "disbanded");
        assert_eq!(disbanded_a.club_id, created_club.id);
        assert_eq!(disbanded_a.new_leader_character_id, None);

        assert!(online_my_club(&dir_a.0, &base_url).expect("my_club after disband").is_none());
        assert!(online_leave_club(&dir_a.0, &base_url)
            .unwrap_err()
            .contains("online.errors.notInClub"));

        // 7. PvP matches, leaderboard, trades, and 5.4 co-op milestones (empty + real seeded Postgres rows).
        let my_m_empty = online_my_matches(&dir_a.0, &base_url).expect("GET /v1/online/matches/me (empty)");
        assert_eq!(my_m_empty.rating.season, 1);
        assert_eq!(my_m_empty.rating.elo, 1000);
        assert!(my_m_empty.matches.is_empty());
        let my_m_lang = online_my_matches_with_lang(&base_url, &rotated_a.access_token, "de")
            .expect("online_my_matches_with_lang");
        assert_eq!(my_m_lang, my_m_empty);
        assert!(online_my_trades(&dir_a.0, &base_url).expect("empty trades").is_empty());
        assert!(online_my_coop_milestones(&dir_a.0, &base_url).expect("empty coop milestones").is_empty());

        let m_done_id = random_uuid();
        let m_act_id = random_uuid();
        let tr_id = random_uuid();
        let ms_id = random_uuid();
        let party_id = random_uuid();
        let seed_sql = format!(
            "INSERT INTO online.ratings (character_id, season, elo, wins, losses, draws) VALUES \
             ('{ca}', 1, 1042, 1, 0, 0), ('{cb}', 1, 958, 0, 1, 0); \
             INSERT INTO online.matches (id, mode, player_a_id, player_b_id, status, score_a, score_b, elo_delta_a, elo_delta_b, created_at, finished_at) VALUES \
             ('{m_done_id}', 'ranked', '{ca}', '{cb}', 'completed', 3, 1, 42, -42, now() - interval '10 minutes', now() - interval '5 minutes'), \
             ('{m_act_id}', 'friendly', '{ca}', '{cb}', 'active', NULL, NULL, 0, 0, now() - interval '1 minute', NULL); \
             INSERT INTO online.trades (id, char_a_id, char_b_id, offer_a, offer_b) VALUES \
             ('{tr_id}', '{ca}', '{cb}', '[{{\"kind\":1,\"item_id\":42,\"qty\":2}}]'::jsonb, '[{{\"kind\":2,\"item_id\":7,\"qty\":1}}]'::jsonb); \
             INSERT INTO online.party_story_milestones (id, party_id, chapter, milestone_id, leader_character_id, participant_ids) VALUES \
             ('{ms_id}', '{party_id}', 3, 105, '{ca}', ARRAY['{ca}'::uuid, '{cb}'::uuid]);",
            ca = char_a.id,
            cb = char_b.id,
        );
        run_live_psql(pg_name, &pg_db, &seed_sql);

        let lb_full = online_leaderboard_with_lang(&base_url, Some(1), "fr").expect("populated leaderboard");
        assert_eq!(lb_full.season, 1);
        let lb_a = lb_full.entries.iter().find(|e| e.character_id == char_a.id).expect("PlayerA in leaderboard");
        let lb_b = lb_full.entries.iter().find(|e| e.character_id == char_b.id).expect("PlayerB in leaderboard");
        assert!(lb_a.rank < lb_b.rank);
        assert_eq!((lb_a.cartridge.as_str(), lb_a.elo, lb_a.wins), ("YEES", 1042, 1));
        assert_eq!((lb_b.cartridge.as_str(), lb_b.elo, lb_b.losses), ("YEEF", 958, 1));
        assert!(!lb_a.updated_at.is_empty());

        let matches_a = online_my_matches(&dir_a.0, &base_url).expect("populated matches A");
        assert_eq!(matches_a.rating, OnlineRating { season: 1, elo: 1042, wins: 1, losses: 0, draws: 0 });
        assert_eq!(matches_a.matches.len(), 2);
        let active_m = matches_a.matches.iter().find(|m| m.status == "active").expect("active match");
        assert_eq!(active_m.my_score, None);
        assert_eq!(active_m.opponent_score, None);
        assert_eq!(active_m.finished_at, None);
        let done_a = matches_a.matches.iter().find(|m| m.status == "completed").expect("completed match A");
        assert_eq!(done_a.opponent_character_id, char_b.id);
        assert_eq!(done_a.opponent_cartridge, "YEEF");
        assert_eq!((done_a.my_score, done_a.opponent_score, done_a.elo_delta), (Some(3), Some(1), 42));
        assert!(done_a.finished_at.is_some());

        let matches_b = online_my_matches(&dir_b.0, &base_url).expect("populated matches B");
        let done_b = matches_b.matches.iter().find(|m| m.status == "completed").expect("completed match B");
        assert_eq!(done_b.opponent_character_id, char_a.id);
        assert_eq!(done_b.opponent_cartridge, "YEES");
        assert_eq!((done_b.my_score, done_b.opponent_score, done_b.elo_delta), (Some(1), Some(3), -42));

        let trades_a = online_my_trades(&dir_a.0, &base_url).expect("populated trades A");
        assert_eq!(trades_a.len(), 1);
        assert_eq!(trades_a[0].partner_character_id, char_b.id);
        assert_eq!(trades_a[0].partner_cartridge, "YEEF");
        assert_eq!(trades_a[0].given[0]["item_id"], 42);
        assert_eq!(trades_a[0].received[0]["item_id"], 7);
        assert!(!trades_a[0].completed_at.is_empty());

        let trades_b = online_my_trades(&dir_b.0, &base_url).expect("populated trades B");
        assert_eq!(trades_b.len(), 1);
        assert_eq!(trades_b[0].partner_cartridge, "YEES");
        assert_eq!(trades_b[0].given[0]["item_id"], 7);
        assert_eq!(trades_b[0].received[0]["item_id"], 42);

        let coop_a = online_my_coop_milestones(&dir_a.0, &base_url).expect("populated coop A");
        assert_eq!(coop_a.len(), 1);
        assert_eq!(coop_a[0].chapter, 3);
        assert_eq!(coop_a[0].milestone_id, 105);
        assert_eq!(coop_a[0].leader_character_id, char_a.id);
        assert_eq!(coop_a[0].participant_count, 2);
        assert!(!coop_a[0].recorded_at.is_empty());
        let coop_b = online_my_coop_milestones(&dir_b.0, &base_url).expect("populated coop B");
        assert_eq!(coop_b, coop_a);

        // 8. DSA Art. 16 player report (`POST /v1/reports`).
        let report = submit_report(
            &dir_a.0,
            &base_url,
            "chat",
            &me_b.id,
            "Cross-repo live verification report",
            Some(serde_json::json!({ "channel": "global", "map_id": 12 })),
        )
        .expect("POST /v1/reports");
        assert_eq!(report.target_account_id, me_b.id);
        assert_eq!(report.category, "chat");
        assert_eq!(report.status, "open");
        assert!(!report.created_at.is_empty());

        assert!(submit_report(&dir_a.0, &base_url, "abuse", &me_a.id, "Self report check", None)
            .unwrap_err()
            .contains("account.cannotReportSelf"));

        // 9. Cloud saves (5.1):
        //    - PlayerA exercises `ie2-eu` (`BEEF` + achievements + label + sticky modified mark + pull onto PC2 + delete).
        //    - PlayerB exercises `ie1-eu` (`YEES` + sync_all onto PC2 + real 3-way conflict + KeepLocal resolution + delete).
        let ov_empty = crate::cloud::cloud_overview(&dir_a.0, Some(&base_url), Some("ie2-eu"))
            .expect("empty cloud overview");
        assert!(ov_empty.configured && ov_empty.signed_in && !ov_empty.paused);
        assert_eq!(ov_empty.max_saves, 3);
        assert!(ov_empty.saves.is_empty());

        let sav_ie2 = build_live_eu_save(false, b"BEEF", 5);
        let ach_ie2 = br#"{"save":"mark-live.sav","version":1,"achievements":[{"id":"ch1","unlocked":true}]}"#;
        let lbl_ie2 = br#"{"name":"Live IE2"}"#;
        let sav_ie2_path = dir_a.0.join("saves/mark-live.sav");
        std::fs::write(&sav_ie2_path, &sav_ie2).unwrap();
        std::fs::write(sav_ie2_path.with_extension("achievements.json"), ach_ie2).unwrap();
        std::fs::write(sav_ie2_path.with_extension("label.json"), lbl_ie2).unwrap();
        crate::saves::mark_modified(&sav_ie2_path).unwrap();

        let pushed_ie2 = crate::cloud::push_save(&dir_a.0, &base_url, "ie2-eu", "mark-live.sav")
            .expect("push ie2-eu save");
        assert_eq!(pushed_ie2.status, "uploaded");
        assert!(pushed_ie2.version_id.is_some());

        let repushed_ie2 = crate::cloud::push_save(&dir_a.0, &base_url, "ie2-eu", "mark-live.sav")
            .expect("repush unchanged ie2-eu save");
        assert_eq!(repushed_ie2.status, "up_to_date");

        let remote_ie2 = crate::cloud::get_remote_save(&dir_a.0, &base_url, &pushed_ie2.save_id)
            .expect("GET /v1/cloud/saves/{id}");
        assert_eq!(remote_ie2.id, pushed_ie2.save_id);
        assert_eq!(remote_ie2.group, "ie2-eu");
        assert!(remote_ie2.modified && !remote_ie2.imported);

        let ov_ie2 = crate::cloud::cloud_overview(&dir_a.0, Some(&base_url), Some("ie2-eu"))
            .expect("populated cloud overview");
        assert_eq!(ov_ie2.saves.len(), 1);
        assert_eq!(ov_ie2.saves[0].status, "synced");
        assert!(ov_ie2.saves[0].modified && !ov_ie2.saves[0].imported);
        let sum_ie2 = ov_ie2.saves[0].summary.as_ref().expect("remote summary parsed");
        assert_eq!((sum_ie2.code.as_str(), sum_ie2.chapter, sum_ie2.player.as_str()), ("BEEF", 5, "MARK"));
        assert!(ov_ie2.usage.bytes >= crate::saves::SAVE_SIZE as i64);

        let pulled_ie2 = crate::cloud::pull_save(&dir_a_pc2.0, &base_url, "ie2-eu", &pushed_ie2.save_id)
            .expect("pull ie2-eu save onto PC2");
        assert_eq!(pulled_ie2.status, "downloaded");
        let pc2_ie2_path = dir_a_pc2.0.join("saves").join(&pulled_ie2.local_id);
        assert_eq!(std::fs::read(&pc2_ie2_path).unwrap(), sav_ie2);
        assert_eq!(std::fs::read(pc2_ie2_path.with_extension("achievements.json")).unwrap(), ach_ie2);
        assert_eq!(std::fs::read(pc2_ie2_path.with_extension("label.json")).unwrap(), lbl_ie2);
        assert_eq!(
            crate::saves::read_marks(&pc2_ie2_path),
            crate::saves::Marks { modified: true, imported: false }
        );

        crate::cloud::delete_remote_save(&dir_a.0, &base_url, &pushed_ie2.save_id)
            .expect("delete remote ie2 save");
        assert!(crate::cloud::cloud_overview(&dir_a.0, Some(&base_url), Some("ie2-eu"))
            .unwrap()
            .saves
            .is_empty());

        // PlayerB: `ie1-eu` (`YEES`) + sync_all onto PC2 + live 3-way conflict & KeepLocal resolution.
        let sav_ie1_v1 = build_live_eu_save(true, b"YEES", 3);
        std::fs::write(dir_b.0.join("saves/ie1-es-live.sav"), &sav_ie1_v1).unwrap();
        let pushed_ie1 = crate::cloud::push_save(&dir_b.0, &base_url, "ie1-eu", "ie1-es-live.sav")
            .expect("push ie1-eu YEES save");
        assert_eq!(pushed_ie1.status, "uploaded");

        let synced_ie1 = crate::cloud::sync_all(&dir_b_pc2.0, &base_url, "ie1-eu")
            .expect("sync_all ie1-eu on PC2");
        assert_eq!((synced_ie1.pushed, synced_ie1.pulled, synced_ie1.conflicts.len()), (0, 1, 0));
        let pc2_ie1_id = synced_ie1.overview.saves[0].local_id.clone().unwrap();
        assert_eq!(std::fs::read(dir_b_pc2.0.join("saves").join(&pc2_ie1_id)).unwrap(), sav_ie1_v1);

        // Diverge both devices: PC1 advances to chapter 4 and pushes, PC2 advances to chapter 5 locally.
        let sav_ie1_pc1 = build_live_eu_save(true, b"YEES", 4);
        std::fs::write(dir_b.0.join("saves/ie1-es-live.sav"), &sav_ie1_pc1).unwrap();
        assert_eq!(
            crate::cloud::push_save(&dir_b.0, &base_url, "ie1-eu", "ie1-es-live.sav")
                .expect("push diverged pc1 save")
                .status,
            "uploaded"
        );
        let sav_ie1_pc2 = build_live_eu_save(true, b"YEES", 5);
        std::fs::write(dir_b_pc2.0.join("saves").join(&pc2_ie1_id), &sav_ie1_pc2).unwrap();

        let ov_conflict = crate::cloud::cloud_overview(&dir_b_pc2.0, Some(&base_url), Some("ie1-eu"))
            .expect("conflict overview on PC2");
        assert_eq!(ov_conflict.conflicts.len(), 1);
        let resolved = crate::cloud::resolve_conflict(
            &dir_b_pc2.0,
            &base_url,
            &ov_conflict.conflicts[0],
            crate::cloud::ConflictChoice::KeepLocal,
        )
        .expect("resolve live 3-way conflict with KeepLocal");
        assert_eq!(resolved.strategy, crate::cloud::ConflictChoice::KeepLocal);
        assert!(resolved.version_id.is_some());

        crate::cloud::delete_remote_save(&dir_b.0, &base_url, &pushed_ie1.save_id)
            .expect("delete remote ie1 save");

        // 10. Account deletion & cancellation lifecycle (`DELETE /v1/account` + `POST /v1/account/deletion/cancel`) + sign-out.
        assert!(cancel_deletion(&dir_b.0, &base_url)
            .unwrap_err()
            .contains("account.errors.noDeletionPending"));
        assert!(delete_account(&dir_b.0, &base_url, None, None)
            .unwrap_err()
            .contains("account.errors.passwordRequired"));
        assert!(load_session(&dir_b.0, &base_url).is_some(), "reauth 401 must keep local session");

        let scheduled = delete_account(&dir_b.0, &base_url, Some(&pass_b), None)
            .expect("DELETE /v1/account");
        assert!(!scheduled.deletion_scheduled_for.is_empty());
        assert!(load_session(&dir_b.0, &base_url).is_none());

        let _relogin_b = login_into(&dir_b.0, &email_b, &pass_b, "Live-E2E-B-Cancel");
        let me_b_pending = fetch_me(&dir_b.0, &base_url).expect("me while deletion pending");
        assert!(me_b_pending.deletion_scheduled_for.is_some());
        cancel_deletion(&dir_b.0, &base_url).expect("POST /v1/account/deletion/cancel");
        let me_b_restored = fetch_me(&dir_b.0, &base_url).expect("me after deletion cancelled");
        assert!(me_b_restored.deletion_scheduled_for.is_none());

        logout(&dir_a.0, &base_url).expect("logout A");
        logout(&dir_b.0, &base_url).expect("logout B");
        assert!(!account_status(&dir_a.0, Some(&base_url)).signed_in);
    }

    // ---------- concurrent refresh (sign-outs reported on 2026-12-21) ----------

    /// Multi-threaded local mock (one thread per connection) so requests really overlap.
    fn spawn_mock_mt(
        handler: Arc<dyn Fn(MockReq) -> MockResp + Send + Sync>,
    ) -> (String, Arc<std::sync::atomic::AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_c = stop.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if stop_c.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let Ok(mut stream) = conn else { continue };
                let h = handler.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let req = read_http_req(&mut stream);
                    let resp = h(req);
                    let head = format!(
                        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        resp.status,
                        resp.content_type,
                        resp.body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&resp.body);
                    let _ = stream.flush();
                });
            }
        });
        (url, stop)
    }

    fn profile_json() -> serde_json::Value {
        serde_json::json!({
            "id": "acc-1", "email": "a@example.org", "email_verified": true,
            "sign_in_methods": ["discord"], "totp_enabled": true,
            "age_declared": true, "locale": "fr", "created_at": "2026-12-11T00:00:00Z",
            "device_id": "dev-1"
        })
    }

    /// A server with the real rotation rule: a refresh token works once; presenting a spent one
    /// revokes the whole device (every later refresh is `invalid_grant`).
    struct RotatingServer {
        generation: StdMutex<u32>,
        refresh_calls: std::sync::atomic::AtomicU32,
        revoked: std::sync::atomic::AtomicBool,
        /// When set, the server already considers access token N expired (`401`) although the
        /// launcher's clock still says it is valid.
        reject_current_access: bool,
    }

    impl RotatingServer {
        fn handle(&self, req: MockReq) -> MockResp {
            use std::sync::atomic::Ordering;
            match (req.method.as_str(), req.target.split('?').next().unwrap_or("")) {
                ("POST", "/oauth/token") => {
                    self.refresh_calls.fetch_add(1, Ordering::SeqCst);
                    let form = parse_query(&String::from_utf8_lossy(&req.body));
                    let sent = form.get("refresh_token").cloned().unwrap_or_default();
                    // Slow enough for the other requests to pile up behind the refresh.
                    std::thread::sleep(Duration::from_millis(150));
                    let mut gen = self.generation.lock().unwrap();
                    if self.revoked.load(Ordering::SeqCst) || sent != format!("ier_{}", *gen) {
                        self.revoked.store(true, Ordering::SeqCst);
                        return MockResp::json("400 Bad Request", serde_json::json!({ "error": "invalid_grant" }));
                    }
                    *gen += 1;
                    MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "access_token": format!("iea_{}", *gen),
                            "token_type": "Bearer",
                            "expires_in": 900,
                            "refresh_token": format!("ier_{}", *gen),
                            "device_id": "dev-1"
                        }),
                    )
                }
                (_, path) => {
                    let gen = *self.generation.lock().unwrap();
                    let auth = req.headers.get("authorization").cloned().unwrap_or_default();
                    let current = format!("Bearer iea_{gen}");
                    if self.revoked.load(Ordering::SeqCst) || auth != current || (self.reject_current_access && gen == 1) {
                        return MockResp::json("401 Unauthorized", serde_json::json!({ "error": "invalid_token" }));
                    }
                    match path {
                        "/v1/me" => MockResp::json("200 OK", profile_json()),
                        "/v1/account/devices" => MockResp::json("200 OK", serde_json::json!({ "devices": [] })),
                        _ => MockResp::json("200 OK", serde_json::json!({})),
                    }
                }
            }
        }
    }

    fn run_parallel_calls(dir: &Path, base_url: &str, threads: usize) -> Vec<Result<(), String>> {
        let barrier = Arc::new(std::sync::Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|i| {
                let (dir, base_url, barrier) = (dir.to_path_buf(), base_url.to_string(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    // Mix of the calls the account page fires at once (loadExtra) and the
                    // badge's and the cloud bar's account status.
                    if i % 2 == 0 {
                        fetch_me(&dir, &base_url).map(|_| ())
                    } else {
                        let url = format!("{base_url}/v1/account/devices");
                        authed_send(&dir, &base_url, |c| c.get(&url)).and_then(|(st, _, _)| {
                            if st.is_success() { Ok(()) } else { Err(format!("status {st}")) }
                        })
                    }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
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

    #[test]
    fn concurrent_calls_with_expired_access_token_share_one_refresh() {
        let dir = tmp_dir("concurrent-expired");
        let server = Arc::new(RotatingServer {
            generation: StdMutex::new(1),
            refresh_calls: Default::default(),
            revoked: Default::default(),
            reject_current_access: false,
        });
        let s2 = server.clone();
        let (base_url, stop) = spawn_mock_mt(Arc::new(move |req| s2.handle(req)));
        seed_session(&dir, &base_url, 1);

        let results = run_parallel_calls(&dir, &base_url, 10);
        assert!(results.iter().all(|r| r.is_ok()), "{results:?}");
        assert_eq!(server.refresh_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!server.revoked.load(std::sync::atomic::Ordering::SeqCst));
        let s = load_session(&dir, &base_url).expect("still signed in");
        assert_eq!(s.refresh_token, "ier_2");
        assert_eq!(s.cached_profile.map(|p| p.id).as_deref(), Some("acc-1"));
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_401s_from_the_server_share_one_refresh_and_keep_the_session() {
        // The launcher's clock says the access token is still valid, the server says 401: every
        // request gets a 401 at once; only the first one may rotate the refresh token.
        let dir = tmp_dir("concurrent-401");
        let server = Arc::new(RotatingServer {
            generation: StdMutex::new(1),
            refresh_calls: Default::default(),
            revoked: Default::default(),
            reject_current_access: true,
        });
        let s2 = server.clone();
        let (base_url, stop) = spawn_mock_mt(Arc::new(move |req| s2.handle(req)));
        seed_session(&dir, &base_url, now_secs() + 600);

        let results = run_parallel_calls(&dir, &base_url, 10);
        assert!(results.iter().all(|r| r.is_ok()), "{results:?}");
        assert_eq!(server.refresh_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!server.revoked.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(load_session(&dir, &base_url).expect("still signed in").refresh_token, "ier_2");
        assert!(account_status(&dir, Some(&base_url)).signed_in);
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_rounds_of_parallel_calls_never_sign_out() {
        // Several 15-minute expiries in a row, each met by a burst of parallel calls.
        let dir = tmp_dir("concurrent-rounds");
        let server = Arc::new(RotatingServer {
            generation: StdMutex::new(1),
            refresh_calls: Default::default(),
            revoked: Default::default(),
            reject_current_access: false,
        });
        let s2 = server.clone();
        let (base_url, stop) = spawn_mock_mt(Arc::new(move |req| s2.handle(req)));
        seed_session(&dir, &base_url, 1);
        for round in 0..4u32 {
            let results = run_parallel_calls(&dir, &base_url, 6);
            assert!(results.iter().all(|r| r.is_ok()), "round {round}: {results:?}");
            update_session(&dir, &base_url, |s| s.expires_at = 1); // the next expiry
        }
        assert_eq!(server.refresh_calls.load(std::sync::atomic::Ordering::SeqCst), 4);
        assert!(!server.revoked.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(load_session(&dir, &base_url).unwrap().refresh_token, "ier_5");
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transient_refresh_failures_keep_the_session_and_invalid_grant_clears_it() {
        let dir = tmp_dir("refresh-transient");
        // Server unreachable: a network error never signs out.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_url = format!("http://127.0.0.1:{}", closed.local_addr().unwrap().port());
        drop(closed);
        seed_session(&dir, &dead_url, 1);
        let err = ensure_access_token(&dir, &dead_url).unwrap_err();
        assert!(err.contains("account.errors.network"), "{err}");
        assert!(load_session(&dir, &dead_url).is_some());

        // 503, then a 400 without an error code (a proxy page), then invalid_grant.
        let (base_url, join) = spawn_mock(3, {
            let n = Arc::new(StdMutex::new(0u32));
            move |_req| {
                let mut n = n.lock().unwrap();
                *n += 1;
                match *n {
                    1 => MockResp::text("503 Service Unavailable", "busy"),
                    2 => MockResp::text("400 Bad Request", "<html>bad gateway</html>"),
                    _ => MockResp::json("400 Bad Request", serde_json::json!({ "error": "invalid_grant" })),
                }
            }
        });
        seed_session(&dir, &base_url, 1);
        assert!(ensure_access_token(&dir, &base_url).is_err());
        assert!(load_session(&dir, &base_url).is_some(), "503 must keep the session");
        assert!(ensure_access_token(&dir, &base_url).is_err());
        assert!(load_session(&dir, &base_url).is_some(), "a 400 without code must keep the session");
        let err = ensure_access_token(&dir, &base_url).unwrap_err();
        assert!(err.contains("account.errors.sessionExpired"), "{err}");
        assert!(load_session(&dir, &base_url).is_none());
        join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refused_old_refresh_token_never_clears_a_newer_sign_in() {
        let dir = tmp_dir("refresh-newer");
        let base = "http://127.0.0.1:9";
        seed_session(&dir, base, 1);
        let mut newer = load_session(&dir, base).unwrap();
        newer.refresh_token = "ier_newer".into();
        save_session(&dir, &newer).unwrap();
        assert!(!clear_session_if_refresh(&dir, base, "ier_1"));
        assert!(load_session(&dir, base).is_some());
        assert!(clear_session_if_refresh(&dir, base, "ier_newer"));
        assert!(load_session(&dir, base).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn online_save_download_and_upload_follow_the_server_contract() {
        let dir = tmp_dir("online-save");
        let (base_url, join) = spawn_mock(5, |req| match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/v1/online/saves/current") if req.headers.get("authorization").map(String::as_str) == Some("Bearer iea_1") => {
                let mut r = MockResp::text("404 Not Found", r#"{"error":"not_found"}"#);
                r.content_type = "application/json";
                r
            }
            ("GET", "/v1/online/saves/current") => MockResp {
                status: "200 OK",
                content_type: "application/octet-stream",
                body: b"SAVE".to_vec(),
                retry_after: None,
            },
            ("PUT", "/v1/online/saves/current") => {
                assert_eq!(req.headers.get("content-type").map(String::as_str), Some("application/octet-stream"));
                assert_eq!(req.headers.get("x-online-sha256").map(String::as_str), Some(sha256_hex(&req.body).as_str()));
                match req.headers.get("x-online-base-version").map(String::as_str) {
                    Some("0") => MockResp::json("201 Created", serde_json::json!({ "version": 1, "sha256": "x" })),
                    Some("1") => MockResp::json("409 Conflict", serde_json::json!({ "error": "version_mismatch" })),
                    _ => MockResp::json("422 Unprocessable Entity", serde_json::json!({ "error": "initial_chapter_too_high" })),
                }
            }
            _ => MockResp::empty("404 Not Found"),
        });
        seed_session(&dir, &base_url, now_secs() + 600);
        assert_eq!(online_save_download(&dir, &base_url).unwrap(), None);
        assert_eq!(online_save_upload(&dir, &base_url, 0, b"new game").unwrap(), 1);
        let err = online_save_upload(&dir, &base_url, 1, b"again").unwrap_err();
        assert!(err.contains("online.errors.saveConflict"), "{err}");
        let err = online_save_upload(&dir, &base_url, 7, b"solo").unwrap_err();
        assert!(err.contains("online.errors.saveRefused") && err.contains("initial_chapter_too_high"), "{err}");
        // A save without its version header is not taken.
        update_session(&dir, &base_url, |s| s.access_token = "iea_other".into());
        assert!(online_save_download(&dir, &base_url).is_err());
        join.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
