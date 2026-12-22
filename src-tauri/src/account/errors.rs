//! The server's errors, as the launcher's translated codes (`account.errors.*`, `cloud.errors.*`, `online.errors.*`).

use super::*;

pub(crate) fn api_err(code: &str, message: &str) -> String {
    serde_json::json!({ "code": code, "params": {}, "message": message }).to_string()
}

pub(crate) fn api_err_with(code: &str, params: &[(&str, String)], message: &str) -> String {
    let mut map = serde_json::Map::new();
    for (k, v) in params {
        map.insert((*k).to_string(), serde_json::Value::String(v.clone()));
    }
    serde_json::json!({ "code": code, "params": map, "message": message }).to_string()
}

/// Parses an API error body (`{"error": "<code>", ...}`) returned by `ie-recomp-server`.
pub(crate) fn parse_server_error(body: &str) -> (Option<String>, Option<String>) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, None);
    };
    let code = v.get("error").and_then(|e| e.as_str()).map(String::from);
    let reason = v.get("reason").and_then(|r| r.as_str()).map(String::from);
    (code, reason)
}

/// Maps an HTTP status and server error payload to a stable translatable error string.
pub(crate) fn map_http_error(status: StatusCode, retry_after: Option<&str>, body: &str) -> String {
    let (code, reason) = parse_server_error(body);
    match (status, code.as_deref()) {
        (StatusCode::TOO_MANY_REQUESTS, _) => {
            let secs = retry_after.unwrap_or("60").trim().to_string();
            api_err_with(
                "account.errors.rateLimited",
                &[("seconds", secs.clone())],
                &format!("Too many requests: try again in {secs} s"),
            )
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("cloud_paused")) => {
            api_err("cloud.errors.paused", "Cloud saves are temporarily paused by the server")
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("online_disabled")) => {
            api_err("online.errors.disabled", "Online multiplayer is currently disabled on this server")
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("provider_not_configured")) => {
            api_err("account.errors.providerUnavailable", "This sign-in provider is not configured on the server")
        }
        (StatusCode::SERVICE_UNAVAILABLE, Some("waiting_list")) => {
            api_err("account.errors.waitingList", "New accounts are on a waiting list while capacity is full")
        }
        (StatusCode::FORBIDDEN, Some("email_not_verified")) => {
            api_err("account.errors.emailNotVerified", "Confirm your e-mail address before using cloud or online services")
        }
        (StatusCode::FORBIDDEN, Some("account_pending_deletion")) => {
            api_err("account.errors.pendingDeletion", "This account is scheduled for deletion; cancel deletion first")
        }
        (StatusCode::FORBIDDEN, Some("age_not_declared")) => {
            api_err("online.errors.ageRequired", "Declare your birth year on your account before playing online")
        }
        (StatusCode::FORBIDDEN, Some("account_banned")) => {
            api_err("online.errors.banned", "This account is currently restricted from online play")
        }
        (StatusCode::FORBIDDEN, Some("terms_not_accepted")) => {
            api_err("online.errors.termsNotAccepted", "Accept the terms on your account before playing online")
        }
        (StatusCode::FORBIDDEN, Some("too_young")) => {
            api_err("account.errors.tooYoung", "You must be at least 13 years old to use online services")
        }
        (StatusCode::FORBIDDEN, Some("blocked")) => {
            api_err("online.errors.blocked", "This action is blocked between these accounts")
        }
        (StatusCode::FORBIDDEN, Some("friend_requests_closed")) => {
            api_err("online.errors.friendRequestsClosed", "This player does not accept friend requests")
        }
        (StatusCode::FORBIDDEN, Some("friend_requests_friends_of_friends")) => {
            api_err("online.errors.friendRequestsFriendsOfFriends", "This player only accepts requests from friends of their friends")
        }
        (StatusCode::FORBIDDEN, Some("chat_restricted_by_age")) => {
            api_err("online.errors.globalChatAge", "Global chat opens at 16")
        }
        (_, Some("muted")) => api_err(
            "online.errors.muted",
            "Your chat is muted for now; see Settings > Account for the sanction and how to appeal it",
        ),
        (_, Some("profanity_blocked")) => {
            api_err("online.errors.profanityBlocked", "The chat filter blocked this text")
        }
        (_, Some("links_not_allowed")) => {
            api_err("online.errors.linksNotAllowed", "Links and invitations to other apps are not allowed")
        }
        (StatusCode::UNAUTHORIZED, Some("password_required")) => {
            api_err("account.errors.passwordRequired", "Enter your account password to confirm")
        }
        (StatusCode::UNAUTHORIZED, Some("totp_required")) => {
            api_err("account.errors.totpRequired", "Enter your two-factor authentication code")
        }
        (StatusCode::UNAUTHORIZED, Some("bad_totp")) => {
            api_err("account.errors.badTotp", "Wrong two-factor authentication code")
        }
        (StatusCode::UNAUTHORIZED, Some("recent_sign_in_required")) => {
            api_err("account.errors.recentSignInRequired", "Sign in again to confirm this sensitive action")
        }
        (StatusCode::UNAUTHORIZED, _) => {
            api_err("account.errors.sessionExpired", "Your session expired: sign in again")
        }
        (StatusCode::CONFLICT, Some("save_limit")) => {
            api_err("cloud.errors.saveLimit", "This game already has the maximum of 3 cloud saves")
        }
        (StatusCode::CONFLICT, Some("character_name_taken")) => {
            api_err("online.errors.nameTaken", "That online character name is already taken")
        }
        (StatusCode::CONFLICT, Some("character_already_exists")) => {
            api_err("online.errors.characterExists", "You already have an online character for Inazuma Eleven")
        }
        (StatusCode::CONFLICT, Some("friend_limit")) => {
            api_err("online.errors.friendLimit", "You have reached the maximum number of friends (100)")
        }
        (StatusCode::CONFLICT, Some("friendship_already_exists")) => {
            api_err("online.errors.friendshipExists", "A friendship or pending request already exists with this player")
        }
        (StatusCode::CONFLICT, Some("already_in_club")) => {
            api_err("online.errors.alreadyInClub", "You are already a member of a club")
        }
        (StatusCode::CONFLICT, Some("club_name_taken")) => {
            api_err("online.errors.clubNameTaken", "That club name is already taken")
        }
        (StatusCode::CONFLICT, Some("club_tag_taken")) => {
            api_err("online.errors.clubTagTaken", "That club tag is already taken")
        }
        (StatusCode::CONFLICT, Some("club_full")) => {
            api_err("online.errors.clubFull", "This club is already full (50 members)")
        }
        (StatusCode::CONFLICT, Some("age_already_declared")) => {
            api_err("account.errors.ageAlreadyDeclared", "Your birth year is already set on this account")
        }
        (StatusCode::CONFLICT, Some("no_deletion_pending")) => {
            api_err("account.errors.noDeletionPending", "No account deletion is scheduled")
        }
        (StatusCode::CONFLICT, Some("appeal_already_submitted")) => {
            crate::error::fail("account.appealAlreadySubmitted").into()
        }
        (StatusCode::CONFLICT, Some("sanction_revoked")) => {
            crate::error::fail("account.sanctionRevoked").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_character_name" | "bad_team_name")) => {
            api_err("online.errors.badName", "That name is not allowed; choose another name")
        }
        (StatusCode::BAD_REQUEST, Some("bad_look")) => bad_look_err(),
        (StatusCode::BAD_REQUEST, Some("bad_avatar")) => bad_avatar_err(),
        (StatusCode::BAD_REQUEST, Some("missing_target")) => {
            api_err("online.errors.missingTarget", "Enter a player name first")
        }
        (StatusCode::BAD_REQUEST, Some("cannot_friend_self")) => {
            api_err("online.errors.cannotFriendSelf", "You cannot add yourself as a friend")
        }
        (StatusCode::BAD_REQUEST, Some("bad_club_name")) => {
            api_err("online.errors.badClubName", "Club name must be 3 to 20 allowed characters")
        }
        (StatusCode::BAD_REQUEST, Some("bad_club_tag")) => {
            api_err("online.errors.badClubTag", "Club tag must be 2 to 5 letters or digits")
        }
        (StatusCode::BAD_REQUEST, Some("unsupported_cartridge")) if reason.as_deref() == Some("game_not_enabled") => {
            api_err("online.errors.gameNotEnabled", "This game is not open online on this server yet")
        }
        (_, Some("game_not_enabled")) => {
            api_err("online.errors.gameNotEnabled", "This game is not open online on this server yet")
        }
        (_, Some("unsupported_game")) => {
            api_err("online.errors.unsupportedGame", "This game does not play online")
        }
        (_, Some("wrong_game")) => {
            api_err("online.errors.wrongGame", "This player is in another game")
        }
        (_, Some("pvp_unavailable")) => {
            api_err("online.errors.pvpUnavailable", "Online matches are not available for this game yet")
        }
        (_, Some("ie2_online_only")) => {
            api_err("online.errors.ie2OnlineOnly", "This character takes Inazuma Eleven 2 saves only")
        }
        (_, Some("ie1_online_only")) => {
            api_err("online.errors.ie1OnlineOnly", "This character takes Inazuma Eleven saves only")
        }
        (_, Some("cartridge_mismatch")) => cartridge_mismatch_err(),
        (StatusCode::BAD_REQUEST, Some("avatar_unsupported")) => avatar_unsupported_err(),
        (StatusCode::BAD_REQUEST, Some("unsupported_cartridge")) => {
            api_err("online.errors.unsupportedCartridge", "Online mode supports European Inazuma Eleven cartridges (FR, EN, IT, ES)")
        }
        (StatusCode::BAD_REQUEST, Some("bad_birth_year")) => {
            api_err("account.errors.badBirthYear", "Enter a valid birth year")
        }
        (StatusCode::BAD_REQUEST, Some("bad_doc_kind")) => {
            crate::error::fail("account.badDocKind").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_doc_version")) => {
            crate::error::fail("account.badDocVersion").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_appeal_text")) => {
            crate::error::fail("account.badAppealText").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_report_category" | "bad_report_kind")) => {
            crate::error::fail("account.badReportCategory").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_reason")) => {
            crate::error::fail("account.badReportReason").into()
        }
        (StatusCode::BAD_REQUEST, Some("bad_report_context")) => {
            crate::error::fail("account.badReportContext").into()
        }
        (StatusCode::BAD_REQUEST, Some("cannot_report_self")) => {
            crate::error::fail("account.cannotReportSelf").into()
        }
        (StatusCode::PAYLOAD_TOO_LARGE, _) => {
            api_err("cloud.errors.tooLarge", "The save file exceeds the server size limit")
        }
        (StatusCode::INSUFFICIENT_STORAGE, _) => {
            api_err("cloud.errors.quotaFull", "Cloud storage quota (25 MB) is full")
        }
        (StatusCode::UNPROCESSABLE_ENTITY, _) => {
            let detail = reason.or(code).unwrap_or_else(|| "invalid_file".into());
            api_err_with(
                "cloud.errors.invalidFile",
                &[("detail", detail.clone())],
                &format!("The server rejected the save file ({detail})"),
            )
        }
        _ => {
            let detail = code.unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
            api_err_with(
                "account.errors.httpStatus",
                &[("status", status.as_u16().to_string()), ("detail", detail.clone())],
                &format!("Server answered {} ({detail})", status.as_u16()),
            )
        }
    }
}
