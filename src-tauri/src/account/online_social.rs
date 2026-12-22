//! Friends, clubs, trades and the chapters played together.

use super::*;

/// One accepted friend returned by `GET /v1/online/friends`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriend {
    pub id: String,
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub online: bool,
    pub map_id: Option<u32>,
    pub channel_id: Option<u16>,
    pub since: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineFriend {
    pub(super) id: String,
    pub(super) character_id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) cartridge: String,
    #[serde(default)]
    pub(super) online: bool,
    #[serde(default)]
    pub(super) map_id: Option<u32>,
    #[serde(default)]
    pub(super) channel_id: Option<u16>,
    #[serde(default)]
    pub(super) since: String,
}

/// One pending incoming or outgoing friend request returned by `GET /v1/online/friends`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriendRequest {
    pub id: String,
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineFriendRequest {
    pub(super) id: String,
    pub(super) character_id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) cartridge: String,
    #[serde(default)]
    pub(super) created_at: String,
}

/// Complete friends list and pending requests (`GET /v1/online/friends`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriends {
    pub friends: Vec<OnlineFriend>,
    pub incoming_requests: Vec<OnlineFriendRequest>,
    pub outgoing_requests: Vec<OnlineFriendRequest>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineFriends {
    pub(super) friends: Vec<WireOnlineFriend>,
    #[serde(default)]
    pub(super) incoming_requests: Vec<WireOnlineFriendRequest>,
    #[serde(default)]
    pub(super) outgoing_requests: Vec<WireOnlineFriendRequest>,
}

/// Receipt returned by `POST /v1/online/friends/requests`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriendRequestReceipt {
    pub id: String,
    pub status: String,
    pub target_character_id: String,
    pub target_name: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineFriendRequestReceipt {
    pub(super) id: String,
    #[serde(default)]
    pub(super) status: String,
    pub(super) target_character_id: String,
    #[serde(default)]
    pub(super) target_name: String,
}

/// Result returned by `POST /v1/online/friends/{id}/accept`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineFriendAcceptResult {
    pub id: String,
    pub status: String,
    pub friend_character_id: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineFriendAcceptResult {
    pub(super) id: String,
    #[serde(default)]
    pub(super) status: String,
    pub(super) friend_character_id: String,
}

/// One member inside a player club (`GET /v1/online/clubs/me` or `POST /v1/online/clubs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClubMember {
    pub character_id: String,
    pub name: String,
    pub cartridge: String,
    pub role: String,
    pub online: bool,
    pub joined_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineClubMember {
    pub(super) character_id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) cartridge: String,
    #[serde(default)]
    pub(super) role: String,
    #[serde(default)]
    pub(super) online: bool,
    #[serde(default)]
    pub(super) joined_at: Option<String>,
}

/// Current player club details and roster (`GET /v1/online/clubs/me` and `POST /v1/online/clubs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClub {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub leader_character_id: String,
    pub my_role: String,
    pub created_at: Option<String>,
    pub members: Vec<OnlineClubMember>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineClub {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) tag: String,
    pub(super) leader_character_id: String,
    #[serde(default, alias = "role")]
    pub(super) my_role: String,
    #[serde(default)]
    pub(super) created_at: Option<String>,
    #[serde(default)]
    pub(super) members: Vec<WireOnlineClubMember>,
}

impl From<WireOnlineClub> for OnlineClub {
    fn from(w: WireOnlineClub) -> Self {
        Self {
            id: w.id,
            name: w.name,
            tag: w.tag,
            leader_character_id: w.leader_character_id,
            my_role: if w.my_role.is_empty() { "member".into() } else { w.my_role },
            created_at: w.created_at,
            members: w
                .members
                .into_iter()
                .map(|m| OnlineClubMember {
                    character_id: m.character_id,
                    name: m.name,
                    cartridge: m.cartridge,
                    role: if m.role.is_empty() { "member".into() } else { m.role },
                    online: m.online,
                    joined_at: m.joined_at,
                })
                .collect(),
        }
    }
}

/// Membership confirmation returned by `POST /v1/online/clubs/join/{club_id}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClubMembership {
    pub club_id: String,
    pub name: String,
    pub tag: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineClubMembership {
    pub(super) club_id: String,
    pub(super) name: String,
    pub(super) tag: String,
    #[serde(default)]
    pub(super) role: String,
}

/// Leave or disband receipt returned by `POST /v1/online/clubs/leave`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineClubLeaveResult {
    pub status: String,
    pub club_id: String,
    pub new_leader_character_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineClubLeaveResult {
    pub(super) status: String,
    pub(super) club_id: String,
    #[serde(default)]
    pub(super) new_leader_character_id: Option<String>,
}

/// One completed trade receipt returned by `GET /v1/online/trades/me`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineTradeReceipt {
    pub id: String,
    pub partner_character_id: String,
    pub partner_name: String,
    pub partner_cartridge: String,
    pub given: serde_json::Value,
    pub received: serde_json::Value,
    pub completed_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineTradeReceipt {
    pub(super) id: String,
    pub(super) partner_character_id: String,
    pub(super) partner_name: String,
    #[serde(default)]
    pub(super) partner_cartridge: String,
    #[serde(default)]
    pub(super) given: serde_json::Value,
    #[serde(default)]
    pub(super) received: serde_json::Value,
    #[serde(default)]
    pub(super) completed_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineMyTrades {
    pub(super) trades: Vec<WireOnlineTradeReceipt>,
}

/// One recorded co-op story milestone returned by `GET /v1/online/coop/milestones/me` (roadmap 5.4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineCoopMilestone {
    pub id: String,
    pub party_id: String,
    pub chapter: i16,
    pub milestone_id: i32,
    pub leader_character_id: String,
    pub participant_count: i32,
    pub recorded_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineCoopMilestone {
    pub(super) id: String,
    pub(super) party_id: String,
    pub(super) chapter: i16,
    pub(super) milestone_id: i32,
    pub(super) leader_character_id: String,
    pub(super) participant_count: i32,
    #[serde(default)]
    pub(super) recorded_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineMyCoopMilestones {
    pub(super) milestones: Vec<WireOnlineCoopMilestone>,
}

/// Lists accepted friends and pending incoming/outgoing requests (`GET /v1/online/friends`).
pub fn online_friends(data_dir: &Path, base_url: &str) -> Result<OnlineFriends, String> {
    let url = online_url(base_url, "/v1/online/friends");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineFriends = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable friends response"))?;
    Ok(OnlineFriends {
        friends: w
            .friends
            .into_iter()
            .map(|f| OnlineFriend {
                id: f.id,
                character_id: f.character_id,
                name: f.name,
                cartridge: f.cartridge,
                online: f.online,
                map_id: f.map_id,
                channel_id: f.channel_id,
                since: f.since,
            })
            .collect(),
        incoming_requests: w
            .incoming_requests
            .into_iter()
            .map(|r| OnlineFriendRequest {
                id: r.id,
                character_id: r.character_id,
                name: r.name,
                cartridge: r.cartridge,
                created_at: r.created_at,
            })
            .collect(),
        outgoing_requests: w
            .outgoing_requests
            .into_iter()
            .map(|r| OnlineFriendRequest {
                id: r.id,
                character_id: r.character_id,
                name: r.name,
                cartridge: r.cartridge,
                created_at: r.created_at,
            })
            .collect(),
    })
}

/// Sends a friend request by character name or character ID (`POST /v1/online/friends/requests`).
pub fn online_send_friend_request(
    data_dir: &Path,
    base_url: &str,
    target_name: Option<&str>,
    target_character_id: Option<&str>,
) -> Result<OnlineFriendRequestReceipt, String> {
    let payload = if let Some(raw_id) = target_character_id.map(str::trim).filter(|s| !s.is_empty()) {
        if !valid_path_id(raw_id) {
            return Err(api_err("online.errors.badId", "Invalid online identifier"));
        }
        serde_json::json!({ "target_character_id": raw_id })
    } else if let Some(raw_name) = target_name.map(str::trim).filter(|s| !s.is_empty()) {
        if raw_name.chars().count() > 64 || raw_name.chars().any(|c| c.is_control()) {
            return Err(api_err("online.errors.badName", "That name is not allowed; choose another name"));
        }
        serde_json::json!({ "target_name": raw_name })
    } else {
        return Err(api_err("online.errors.missingTarget", "Enter a player name first"));
    };

    let url = online_url(base_url, "/v1/online/friends/requests");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.playerNotFound", "No online player matches that name"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineFriendRequestReceipt = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable friend request response"))?;
    Ok(OnlineFriendRequestReceipt {
        id: w.id,
        status: w.status,
        target_character_id: w.target_character_id,
        target_name: w.target_name,
    })
}

/// Accepts an incoming friend request (`POST /v1/online/friends/{id}/accept`).
pub fn online_accept_friend_request(
    data_dir: &Path,
    base_url: &str,
    friendship_id: &str,
) -> Result<OnlineFriendAcceptResult, String> {
    let id = friendship_id.trim();
    if !valid_path_id(id) {
        return Err(api_err("online.errors.badId", "Invalid online identifier"));
    }
    let url = online_url(base_url, &format!("/v1/online/friends/{id}/accept"));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.friendNotFound", "That friend request no longer exists"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineFriendAcceptResult = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable accept friend response"))?;
    Ok(OnlineFriendAcceptResult {
        id: w.id,
        status: w.status,
        friend_character_id: w.friend_character_id,
    })
}

/// Removes an accepted friend or cancels/declines a pending request (`DELETE /v1/online/friends/{id}`).
pub fn online_remove_friend(data_dir: &Path, base_url: &str, id: &str) -> Result<(), String> {
    let clean = id.trim();
    if !valid_path_id(clean) {
        return Err(api_err("online.errors.badId", "Invalid online identifier"));
    }
    let url = online_url(base_url, &format!("/v1/online/friends/{clean}"));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url))?;
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.friendNotFound", "That friend or request no longer exists"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

/// Fetches the signed-in character's current club and member roster (`GET /v1/online/clubs/me`);
/// returns `Ok(None)` when the character is not in any club (`404` or `null`).
pub fn online_my_club(data_dir: &Path, base_url: &str) -> Result<Option<OnlineClub>, String> {
    let url = online_url(base_url, "/v1/online/clubs/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    if body.trim() == "null" {
        return Ok(None);
    }
    let w: WireOnlineClub = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable club response"))?;
    Ok(Some(w.into()))
}

/// Creates a new player club (`POST /v1/online/clubs`).
pub fn online_create_club(
    data_dir: &Path,
    base_url: &str,
    name: &str,
    tag: &str,
) -> Result<OnlineClub, String> {
    let trimmed_name = name.trim();
    let name_len = trimmed_name.chars().count();
    if !(3..=20).contains(&name_len) || trimmed_name.chars().any(|c| c.is_control()) {
        return Err(api_err("online.errors.badClubName", "Club name must be 3 to 20 allowed characters"));
    }
    let upper_tag = tag.trim().to_ascii_uppercase();
    if upper_tag.len() < 2 || upper_tag.len() > 5 || !upper_tag.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(api_err("online.errors.badClubTag", "Club tag must be 2 to 5 letters or digits"));
    }
    let url = online_url(base_url, "/v1/online/clubs");
    let payload = serde_json::json!({
        "name": trimmed_name,
        "tag": upper_tag,
    });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineClub = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable create club response"))?;
    Ok(w.into())
}

/// Joins an existing club by its identifier (`POST /v1/online/clubs/join/{club_id}`).
pub fn online_join_club(
    data_dir: &Path,
    base_url: &str,
    club_id: &str,
) -> Result<OnlineClubMembership, String> {
    let id = club_id.trim();
    if !valid_path_id(id) {
        return Err(api_err("online.errors.badId", "Invalid online identifier"));
    }
    let url = online_url(base_url, &format!("/v1/online/clubs/join/{id}"));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.clubNotFound", "No club matches that identifier"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineClubMembership = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable join club response"))?;
    Ok(OnlineClubMembership {
        club_id: w.club_id,
        name: w.name,
        tag: w.tag,
        role: if w.role.is_empty() { "member".into() } else { w.role },
    })
}

/// Leaves the current club (`POST /v1/online/clubs/leave`), transferring leadership or disbanding if empty.
pub fn online_leave_club(data_dir: &Path, base_url: &str) -> Result<OnlineClubLeaveResult, String> {
    let url = online_url(base_url, "/v1/online/clubs/leave");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::NOT_FOUND {
        return Err(api_err("online.errors.notInClub", "You are not currently in a club"));
    }
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineClubLeaveResult = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable leave club response"))?;
    Ok(OnlineClubLeaveResult {
        status: w.status,
        club_id: w.club_id,
        new_leader_character_id: w.new_leader_character_id,
    })
}

/// Fetches the recent 20 completed trade receipts for the signed-in character (`GET /v1/online/trades/me`).
pub fn online_my_trades(data_dir: &Path, base_url: &str) -> Result<Vec<OnlineTradeReceipt>, String> {
    let url = online_url(base_url, "/v1/online/trades/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineMyTrades = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable trade history response"))?;
    Ok(w.trades
        .into_iter()
        .map(|tr| OnlineTradeReceipt {
            id: tr.id,
            partner_character_id: tr.partner_character_id,
            partner_name: tr.partner_name,
            partner_cartridge: tr.partner_cartridge,
            given: tr.given,
            received: tr.received,
            completed_at: tr.completed_at,
        })
        .collect())
}

/// Fetches the recent 20 co-op story milestones where the signed-in character participated
/// (`GET /v1/online/coop/milestones/me`, roadmap 5.4).
pub fn online_my_coop_milestones(data_dir: &Path, base_url: &str) -> Result<Vec<OnlineCoopMilestone>, String> {
    let url = online_url(base_url, "/v1/online/coop/milestones/me");
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlineMyCoopMilestones = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable co-op milestones response"))?;
    Ok(w.milestones
        .into_iter()
        .map(|m| OnlineCoopMilestone {
            id: m.id,
            party_id: m.party_id,
            chapter: m.chapter,
            milestone_id: m.milestone_id,
            leader_character_id: m.leader_character_id,
            participant_count: m.participant_count,
            recorded_at: m.recorded_at,
        })
        .collect())
}
