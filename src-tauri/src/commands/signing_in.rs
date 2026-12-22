//! The IE Recomp account.

use super::*;

pub(crate) fn cloud_group_or_current(group: Option<String>) -> Option<String> {
    group.filter(|g| !g.is_empty()).or_else(|| cloud::group_for_version(game::version()).map(String::from))
}

pub(crate) fn current_3ds_stem_for_group(group: &str) -> Option<&'static str> {
    let v = game::version();
    (group == "ie3-eu" && v.is_3ds() && v.game == "ie3").then_some(v.stem)
}

#[tauri::command]
pub(crate) async fn account_status() -> account::AccountStatus {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::server_url();
        account::account_status(&root(), base.as_deref())
    })
    .await
    .unwrap_or(account::AccountStatus {
        configured: false,
        signed_in: false,
        profile: None,
        policy: None,
        offline: false,
        server_url: None,
    })
}

#[tauri::command]
pub(crate) async fn account_sign_in(provider: String) -> Result<account::AccountProfile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::sign_in_browser(&root(), &base, &provider)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_logout() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        if let Some(base) = account::server_url() {
            account::logout(&root(), &base)
        } else {
            account::clear_session(&root());
            Ok(())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_set_age(birth_year: i32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::set_age(&root(), &base, birth_year)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_consents() -> Result<account::AccountConsents, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::list_consents(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_accept_consent(doc_kind: String, doc_version: String) -> Result<account::ConsentRecord, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::accept_consent(&root(), &base, &doc_kind, &doc_version)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_sanctions() -> Result<Vec<account::AccountSanction>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::list_sanctions(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_appeal_sanction(sanction_id: String, reason: String) -> Result<account::SanctionAppealResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::appeal_sanction(&root(), &base, &sanction_id, &reason)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_open_legal(doc_kind: String, lang: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::open_legal_doc(&root(), &base, &doc_kind, lang.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_devices() -> Result<Vec<account::DeviceInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::list_devices(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_remove_device(device_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::remove_device(&root(), &base, &device_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_delete(password: Option<String>, totp: Option<String>) -> Result<account::DeletionScheduled, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::delete_account(&root(), &base, password.as_deref(), totp.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_totp_setup(password: Option<String>) -> Result<account::TotpSetup, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::totp_setup(&root(), &base, password.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_totp_enable(code: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::totp_enable(&root(), &base, &code)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn account_cancel_deletion() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::cancel_deletion(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}
