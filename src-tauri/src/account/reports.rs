//! Reporting a player.

use super::*;

pub(super) fn validate_context_node(val: &serde_json::Value, depth: usize) -> bool {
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
