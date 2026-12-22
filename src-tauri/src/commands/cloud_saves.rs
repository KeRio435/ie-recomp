//! The cloud saves of the Solo side.

use super::*;

#[tauri::command]
pub(crate) async fn cloud_overview(group: Option<String>) -> Result<cloud::CloudOverview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::server_url();
        let grp = cloud_group_or_current(group);
        cloud::cloud_overview(&root(), base.as_deref(), grp.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn cloud_push(local_id: String, group: Option<String>) -> Result<cloud::PushResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let grp = cloud_group_or_current(group)
            .ok_or_else(|| account::api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1, IE2, and IE3 saves"))?;
        cloud::push_save(&root(), &base, &grp, &local_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn cloud_pull(remote_id: String, group: Option<String>) -> Result<cloud::PullResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let grp = cloud_group_or_current(group)
            .ok_or_else(|| account::api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1, IE2, and IE3 saves"))?;
        cloud::pull_save_for(&root(), &base, &grp, &remote_id, current_3ds_stem_for_group(&grp))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn cloud_resolve_conflict(conflict: cloud::SyncConflict, choice: cloud::ConflictChoice) -> Result<cloud::ResolveResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        cloud::resolve_conflict(&root(), &base, &conflict, choice)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn cloud_delete_remote(remote_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        cloud::delete_remote_save(&root(), &base, &remote_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn cloud_sync_all(group: Option<String>) -> Result<cloud::SyncAllResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let grp = cloud_group_or_current(group)
            .ok_or_else(|| account::api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1, IE2, and IE3 saves"))?;
        cloud::sync_all_for(&root(), &base, &grp, current_3ds_stem_for_group(&grp))
    })
    .await
    .map_err(|e| e.to_string())?
}
