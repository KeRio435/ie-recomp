//! The Multiplayer side's calls.

use super::*;

/// Chooses the online game of the Multiplayer side (`ie1`, `ie2`): the account calls that follow
/// are about this game's character (`?game=`).
#[tauri::command]
pub(crate) fn online_set_game(game: String) -> Result<String, String> {
    account::set_online_game(&game).map(str::to_string)
}

#[tauri::command]
pub(crate) async fn online_status() -> Result<account::OnlineServerStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        let lang = account::launcher_language(&root());
        account::online_status_with_lang(&base, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_live_matches() -> Result<account::OnlineLiveMatches, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        let lang = account::launcher_language(&root());
        account::online_live_matches_with_lang(&base, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_leaderboard(season: Option<i32>) -> Result<account::OnlineLeaderboard, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let lang = account::launcher_language(&root());
        account::online_leaderboard_with_lang(&base, season, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_my_matches() -> Result<account::OnlineMyMatches, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_matches(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_friends() -> Result<account::OnlineFriends, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_friends(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_send_friend_request(
    target_name: Option<String>,
    target_character_id: Option<String>,
) -> Result<account::OnlineFriendRequestReceipt, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_send_friend_request(
            &root(),
            &base,
            target_name.as_deref(),
            target_character_id.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_accept_friend_request(friendship_id: String) -> Result<account::OnlineFriendAcceptResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_accept_friend_request(&root(), &base, &friendship_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_remove_friend(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_remove_friend(&root(), &base, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_my_club() -> Result<Option<account::OnlineClub>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_club(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_create_club(name: String, tag: String) -> Result<account::OnlineClub, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_create_club(&root(), &base, &name, &tag)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_join_club(club_id: String) -> Result<account::OnlineClubMembership, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_join_club(&root(), &base, &club_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_leave_club() -> Result<account::OnlineClubLeaveResult, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_leave_club(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_my_trades() -> Result<Vec<account::OnlineTradeReceipt>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_trades(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_my_coop_milestones() -> Result<Vec<account::OnlineCoopMilestone>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_coop_milestones(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_character_me() -> Result<Option<account::OnlineCharacter>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_character_me(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_create_character(cartridge: String, name: String, team_name: String, look: Option<u16>, avatar: Option<avatar::Avatar>) -> Result<account::OnlineCharacter, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_create_character(&root(), &base, &cartridge, &name, &team_name, look, avatar)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The account's online preferences (Multiplayer › Settings).
#[tauri::command]
pub(crate) async fn online_preferences() -> Result<account::OnlinePreferences, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_preferences(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Changes some online preferences; returns them all as the server saved them. The game gets the
/// new ones at its next launch.
#[tauri::command]
pub(crate) async fn online_set_preferences(patch: account::OnlinePreferencesPatch) -> Result<account::OnlinePreferences, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_set_preferences(&root(), &base, &patch)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Changes the online character's look; returns the look kept by the server.
#[tauri::command]
pub(crate) async fn online_set_look(look: u16) -> Result<u16, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_set_look(&root(), &base, look)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Changes (or with `null` removes) the online character's avatar; returns the one kept.
#[tauri::command]
pub(crate) async fn online_set_avatar(avatar: Option<avatar::Avatar>) -> Result<Option<avatar::Avatar>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_set_avatar(&root(), &base, avatar)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The prepared copy of a European IE1 cartridge (`YEEF`, `YEEP`, `YEEI`, `YEES`): `code`'s own
/// first, else any other (the sprites are the same in every European cartridge).
pub(crate) fn ie1_cartridge_copy(code: &str) -> Option<PathBuf> {
    let d = dirs();
    let eu = ["YEEF", "YEEP", "YEEI", "YEES"];
    let wanted = code.trim().to_ascii_uppercase();
    let mut found: Vec<(bool, PathBuf)> = cartridge::versions()
        .iter()
        .filter(|v| eu.contains(&v.code))
        .map(|v| (v.code != wanted, prepare::cartridge_copy(&d, v)))
        .filter(|(_, p)| p.is_file())
        .collect();
    found.sort_by_key(|(other, _)| *other);
    found.into_iter().next().map(|(_, p)| p)
}

/// The avatar editor's choices, drawn from the player's own cartridge (avatar.rs); `null`
/// without a prepared European IE1 cartridge (the editor shows a silhouette).
#[tauri::command]
pub(crate) async fn avatar_catalog(cartridge: String) -> Result<Option<avatar::Catalog>, String> {
    blocking(move || match ie1_cartridge_copy(&cartridge) {
        Some(rom) => avatar::catalog(&rom, &cartridge),
        None => Ok(None),
    })
    .await
}

/// An avatar drawn from the player's own cartridge; `null` when it cannot be drawn.
#[tauri::command]
pub(crate) async fn avatar_preview(cartridge: String, avatar: avatar::Avatar) -> Result<Option<avatar::Preview>, String> {
    blocking(move || match ie1_cartridge_copy(&cartridge) {
        Some(rom) => avatar::preview(&rom, &avatar),
        None => Ok(None),
    })
    .await
}

#[tauri::command]
pub(crate) async fn online_queue_join() -> Result<account::OnlineQueueState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_queue_join(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_queue_status() -> Result<account::OnlineQueueState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_queue_status(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_queue_leave() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_queue_leave(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_request_ticket() -> Result<account::OnlineTicketResult, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_request_ticket(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn online_submit_report(
    category: String,
    target_id: String,
    reason: String,
    context: Option<serde_json::Value>,
) -> Result<account::OnlineReportReceipt, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::submit_report(&root(), &base, &category, &target_id, &reason, context)
    })
    .await
    .map_err(|e| e.to_string())?
}
