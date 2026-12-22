//! The account's own calls: policy, profile, consents, sanctions, devices, deletion, two-factor.

use super::*;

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
        pending: wire.pending,
    })
}

pub(super) fn validate_doc_version(raw: &str) -> Result<&str, String> {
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
