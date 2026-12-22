//! The server's REST calls: manifest, blobs, versions.

use super::*;

/// Fetches the cloud manifest for a save group (`GET /v1/cloud/manifest?group=...`).
pub fn fetch_manifest(data_dir: &Path, base_url: &str, group: &str) -> Result<CloudManifest, String> {
    if !valid_group(group) {
        return Err(api_err(
            "cloud.errors.unsupportedGame",
            "Cloud saves are available for European IE1, IE2, and IE3 saves",
        ));
    }
    let url = format!("{}/v1/cloud/manifest?group={group}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let etag = headers.get(ETAG).and_then(|v| v.to_str().ok()).map(String::from);
    let wire: WireManifest = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable manifest"))?;
    Ok(CloudManifest {
        group: wire.group,
        saves: wire.saves.into_iter().map(Into::into).collect(),
        usage: CloudUsage { bytes: wire.usage.bytes, quota_bytes: wire.usage.quota_bytes },
        policy: CloudPolicy {
            paused: wire.policy.paused,
            min_launcher_version: wire.policy.min_launcher_version,
            min_upload_interval_secs: wire.policy.min_upload_interval_secs,
            max_upload_bytes: wire.policy.max_upload_bytes,
            max_saves_per_group: wire.policy.max_saves_per_group,
            quota_bytes: wire.policy.quota_bytes,
        },
        etag,
    })
}

pub(super) fn create_remote_save(data_dir: &Path, base_url: &str, group: &str, label: Option<&str>) -> Result<String, String> {
    let url = format!("{}/v1/cloud/saves", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "group": group,
        "label": label.unwrap_or(""),
    });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let v: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable create save response"))?;
    v.get("id")
        .and_then(|x| x.as_str())
        .filter(|id| valid_path_id(id))
        .map(String::from)
        .ok_or_else(|| api_err("account.errors.badResponse", "Server did not return a valid save id"))
}

pub fn get_remote_save(data_dir: &Path, base_url: &str, save_id: &str) -> Result<RemoteSave, String> {
    if !valid_path_id(save_id) {
        return Err(api_err("cloud.errors.badSaveId", "Invalid cloud save identifier"));
    }
    let url = format!("{}/v1/cloud/saves/{save_id}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireRemoteSave = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable save status"))?;
    Ok(w.into())
}

/// Moves a cloud save slot to the server's 30-day bin (freeing one of the 3 slots).
/// Never deletes the player's local file.
pub fn delete_remote_save(data_dir: &Path, base_url: &str, save_id: &str) -> Result<(), String> {
    if !valid_path_id(save_id) {
        return Err(api_err("cloud.errors.badSaveId", "Invalid cloud save identifier"));
    }
    let url = format!("{}/v1/cloud/saves/{save_id}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url))?;
    if !status.is_success() && status != StatusCode::NOT_FOUND {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    let mut state = load_sync_state(data_dir);
    state.remove_remote(save_id);
    let _ = save_sync_state(data_dir, &state);
    Ok(())
}

pub(super) fn put_blob(data_dir: &Path, base_url: &str, kind: &str, sha256: &str, data: &[u8]) -> Result<(), String> {
    let url = format!("{}/v1/cloud/blobs/{sha256}?kind={kind}", base_url.trim_end_matches('/'));
    let payload = data.to_vec();
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| {
        c.put(&url)
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(payload.clone())
    })?;
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

pub(super) fn get_blob(data_dir: &Path, base_url: &str, kind: &str, expected_sha256: &str) -> Result<Vec<u8>, String> {
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(api_err("cloud.errors.badChecksum", "Invalid blob checksum from server"));
    }
    let url = format!(
        "{}/v1/cloud/blobs/{expected_sha256}?kind={kind}",
        base_url.trim_end_matches('/')
    );
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    if sha256_hex(&bytes) != expected_sha256.to_ascii_lowercase() {
        return Err(api_err(
            "cloud.errors.checksumMismatch",
            "Downloaded cloud file checksum did not match; local save was left untouched",
        ));
    }
    Ok(bytes)
}

pub(super) struct VersionPayload {
    pub(super) base_version: Option<String>,
    pub(super) sav_sha256: String,
    pub(super) achievements_sha256: Option<String>,
    pub(super) label_sha256: Option<String>,
    pub(super) modified: bool,
    pub(super) imported: bool,
    pub(super) conflict: bool,
}

pub(super) enum PostVersionOutcome {
    Created(CloudVersion),
    Conflict(Option<CloudVersion>),
}

pub(super) fn post_version(
    data_dir: &Path,
    base_url: &str,
    save_id: &str,
    v: &VersionPayload,
    idem_key: Option<&str>,
) -> Result<PostVersionOutcome, String> {
    let url = format!("{}/v1/cloud/saves/{save_id}/versions", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "base_version": v.base_version,
        "sav_sha256": v.sav_sha256,
        "achievements_sha256": v.achievements_sha256,
        "label_sha256": v.label_sha256,
        "modified": v.modified,
        "imported": v.imported,
        "conflict": v.conflict,
    });
    let idem = idem_key.map(String::from);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| {
        let req = c.post(&url).json(&payload);
        if let Some(k) = &idem {
            req.header("Idempotency-Key", k.as_str())
        } else {
            req
        }
    })?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::CONFLICT {
        let (code, _) = parse_server_error(&body);
        if code.as_deref() == Some("conflict") {
            let parsed: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let head = parsed
                .get("head")
                .and_then(|h| serde_json::from_value::<WireVersion>(h.clone()).ok())
                .map(Into::into);
            return Ok(PostVersionOutcome::Conflict(head));
        }
    }
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let parsed: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable version response"))?;
    let ver: WireVersion = serde_json::from_value(parsed.get("version").cloned().unwrap_or_default())
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable version object"))?;
    Ok(PostVersionOutcome::Created(ver.into()))
}

pub(super) fn idempotency_key(save_id: &str, base: Option<&str>, sav_sha: &str, marks: saves::Marks, conflict: bool) -> String {
    let raw = format!(
        "{save_id}:{}:{sav_sha}:{}:{}:{}",
        base.unwrap_or("root"),
        marks.modified as u8,
        marks.imported as u8,
        conflict as u8
    );
    sha256_hex(raw.as_bytes())
}
