//! Which server, in which language, and how it is reached.

use super::*;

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
