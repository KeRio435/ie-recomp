//! The online character: made, read, its look and its made-to-measure avatar.

use super::*;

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

pub(super) fn bad_look_err() -> String {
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

pub(super) fn bad_avatar_err() -> String {
    api_err("online.errors.badAvatar", "This avatar cannot be chosen")
}

pub(super) fn avatar_unsupported_err() -> String {
    api_err("online.errors.avatarUnsupported", "Made-to-measure characters are not available for this game yet")
}

pub(super) fn cartridge_mismatch_err() -> String {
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
