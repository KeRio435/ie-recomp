//! The online games (IE1, IE2): the server's status, the character and its save.

use super::*;

/// The online games (`?game=` of the server, roadmap 5.8).
pub const ONLINE_GAME_IE1: &str = "ie1";
pub const ONLINE_GAME_IE2: &str = "ie2";
/// The IE2 cartridges playable online (French Feu and Glace: one game, one world).
pub const ONLINE_IE2_CARTRIDGES: &[&str] = &["BEEF", "BEBF"];
/// The looks of an IE2 online character (server `ie_protocol::IE2_LOOKS`): the default only.
pub const ONLINE_IE2_LOOKS: [u16; 1] = [ONLINE_DEFAULT_LOOK];

/// The online game chosen on the Multiplayer side: account calls (`characters/me`, friends,
/// clubs...) are about this game's character.
pub(super) static ONLINE_GAME: Mutex<&'static str> = Mutex::new(ONLINE_GAME_IE1);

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
pub(super) fn online_url(base_url: &str, path: &str) -> String {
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
pub(super) struct WireOnlineGameDetails {
    #[serde(default)]
    pub(super) game: String,
    #[serde(default)]
    pub(super) cartridges: Vec<String>,
    #[serde(default)]
    pub(super) looks: Vec<u16>,
    #[serde(default)]
    pub(super) pvp: bool,
    /// Older servers do not say: only IE1 had avatars then.
    #[serde(default)]
    pub(super) avatar: Option<bool>,
    #[serde(default)]
    pub(super) min_protocol_version: u32,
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
pub(super) struct WireOnlineStatus {
    #[serde(default)]
    pub(super) enabled: bool,
    #[serde(default)]
    pub(super) protocol_version: u32,
    #[serde(default)]
    pub(super) games: Vec<String>,
    #[serde(default)]
    pub(super) cartridges: Vec<String>,
    #[serde(default)]
    pub(super) game_details: Vec<WireOnlineGameDetails>,
    #[serde(default)]
    pub(super) online_players: usize,
    #[serde(default)]
    pub(super) max_players: usize,
    #[serde(default)]
    pub(super) queue_len: usize,
    #[serde(default)]
    pub(super) reserved_slots: usize,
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

pub(super) fn default_online_look() -> u16 {
    ONLINE_DEFAULT_LOOK
}

pub(super) fn allowed_looks(from_server: Vec<u16>) -> Vec<u16> {
    if from_server.is_empty() {
        ONLINE_IE1_LOOKS.to_vec()
    } else {
        from_server
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineSaveInfo {
    pub(super) version: i32,
    pub(super) sha256: String,
    #[serde(default)]
    pub(super) summary: serde_json::Value,
    #[serde(default)]
    pub(super) saved_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineCharacter {
    pub(super) id: String,
    #[serde(default)]
    pub(super) game: String,
    pub(super) cartridge: String,
    pub(super) name: String,
    pub(super) team_name: String,
    #[serde(default)]
    pub(super) map_id: i32,
    #[serde(default)]
    pub(super) created_at: Option<String>,
    #[serde(default)]
    pub(super) save: Option<WireOnlineSaveInfo>,
    #[serde(default = "default_online_look")]
    pub(super) look: u16,
    #[serde(default)]
    pub(super) looks: Vec<u16>,
    /// Older servers send none; a value the launcher cannot read counts as none.
    #[serde(default, deserialize_with = "lenient_avatar")]
    pub(super) avatar: Option<crate::avatar::Avatar>,
}

pub(super) fn lenient_avatar<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<crate::avatar::Avatar>, D::Error> {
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
pub(super) struct WireOnlineQueueState {
    pub(super) status: String,
    #[serde(default)]
    pub(super) position: Option<usize>,
    #[serde(default)]
    pub(super) queue_len: Option<usize>,
    #[serde(default)]
    pub(super) online_players: usize,
    #[serde(default)]
    pub(super) max_players: usize,
    #[serde(default)]
    pub(super) estimated_wait_secs: Option<u64>,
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
pub(super) struct WireOnlineTicket {
    pub(super) status: String,
    #[serde(default)]
    pub(super) ticket: Option<String>,
    #[serde(default)]
    pub(super) expires_in: Option<i64>,
    #[serde(default)]
    pub(super) protocol_version: Option<u32>,
    #[serde(default)]
    pub(super) ws_path: Option<String>,
    #[serde(default)]
    pub(super) position: Option<usize>,
    #[serde(default)]
    pub(super) queue_len: Option<usize>,
    #[serde(default)]
    pub(super) online_players: Option<usize>,
    #[serde(default)]
    pub(super) max_players: Option<usize>,
    #[serde(default)]
    pub(super) estimated_wait_secs: Option<u64>,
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
