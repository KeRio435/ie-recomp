//! Live matches, the season's ranking and the player's own matches.

use super::*;

/// Public, privacy-safe summary of one participant in a live PvP match (`GET /v1/online/matches/live`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLiveMatchPlayer {
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineLiveMatchPlayer {
    #[serde(default)]
    pub(super) character_id: String,
    #[serde(default)]
    pub(super) name: String,
    #[serde(default)]
    pub(super) cartridge: String,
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
pub(super) struct WireOnlineLiveMatch {
    pub(super) match_id: String,
    #[serde(default)]
    pub(super) mode: String,
    #[serde(default)]
    pub(super) rated: bool,
    #[serde(default)]
    pub(super) phase: String,
    pub(super) home: WireOnlineLiveMatchPlayer,
    pub(super) away: WireOnlineLiveMatchPlayer,
    #[serde(default)]
    pub(super) score_home: u8,
    #[serde(default)]
    pub(super) score_away: u8,
    #[serde(default)]
    pub(super) tick: u32,
    #[serde(default)]
    pub(super) spectator_count: usize,
    #[serde(default)]
    pub(super) max_spectators: usize,
    #[serde(default)]
    pub(super) spectatable: bool,
    #[serde(default)]
    pub(super) started_at_ms: i64,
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
pub(super) struct WireOnlineLiveMatches {
    #[serde(default)]
    pub(super) active_count: usize,
    #[serde(default)]
    pub(super) total_spectators: usize,
    #[serde(default)]
    pub(super) matches: Vec<WireOnlineLiveMatch>,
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
pub(super) struct WireOnlineLeaderboardEntry {
    #[serde(default)]
    pub(super) rank: usize,
    pub(super) character_id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) cartridge: String,
    #[serde(default)]
    pub(super) elo: i32,
    #[serde(default)]
    pub(super) wins: i32,
    #[serde(default)]
    pub(super) losses: i32,
    #[serde(default)]
    pub(super) draws: i32,
    #[serde(default)]
    pub(super) updated_at: String,
}

/// Response payload from `GET /v1/online/leaderboard`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLeaderboard {
    pub season: i32,
    pub entries: Vec<OnlineLeaderboardEntry>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineLeaderboard {
    pub(super) season: i32,
    #[serde(default)]
    pub(super) entries: Vec<WireOnlineLeaderboardEntry>,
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
pub(super) struct WireOnlineRating {
    pub(super) season: i32,
    pub(super) elo: i32,
    #[serde(default)]
    pub(super) wins: i32,
    #[serde(default)]
    pub(super) losses: i32,
    #[serde(default)]
    pub(super) draws: i32,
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
pub(super) struct WireOnlineMatchHistoryEntry {
    pub(super) id: String,
    #[serde(default)]
    pub(super) mode: String,
    #[serde(default)]
    pub(super) status: String,
    #[serde(default)]
    pub(super) opponent_character_id: String,
    #[serde(default)]
    pub(super) opponent_name: String,
    #[serde(default)]
    pub(super) opponent_cartridge: String,
    #[serde(default)]
    pub(super) my_score: Option<i16>,
    #[serde(default)]
    pub(super) opponent_score: Option<i16>,
    #[serde(default)]
    pub(super) elo_delta: i32,
    #[serde(default)]
    pub(super) created_at: String,
    #[serde(default)]
    pub(super) finished_at: Option<String>,
}

/// Personal seasonal rating and recent match history (`GET /v1/online/matches/me`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineMyMatches {
    pub rating: OnlineRating,
    pub matches: Vec<OnlineMatchHistoryEntry>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineMyMatches {
    pub(super) rating: WireOnlineRating,
    #[serde(default)]
    pub(super) matches: Vec<WireOnlineMatchHistoryEntry>,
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

pub(super) fn parse_online_my_matches(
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
