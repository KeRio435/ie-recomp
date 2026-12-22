//! The player's online preferences, kept by the server.

use super::*;

/// The player's online preferences (`GET/PATCH /v1/online/preferences`), saved on the account.
/// The server applies `appear_offline` and `friend_requests`; the launcher passes the others to
/// the game at launch ([`OnlinePreferences::engine_env`], engine `docs/online/IE1-PREFERENCES.md`).
/// The chat filter is always strict and is not a setting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePreferences {
    pub appear_offline: bool,
    /// `everyone`, `friends_of_friends` or `nobody`.
    pub friend_requests: String,
    pub friend_online_notify: bool,
    /// `local`, `global` or `lang`.
    pub default_chat_channel: String,
    pub show_names: bool,
    pub chat_bubbles: bool,
    /// Global chat is closed under 16: the launcher does not offer it.
    pub chat_restricted_by_age: bool,
}

impl Default for OnlinePreferences {
    fn default() -> Self {
        Self {
            appear_offline: false,
            friend_requests: "everyone".into(),
            friend_online_notify: true,
            default_chat_channel: "local".into(),
            show_names: true,
            chat_bubbles: true,
            chat_restricted_by_age: false,
        }
    }
}

pub const ONLINE_FRIEND_REQUESTS: [&str; 3] = ["everyone", "friends_of_friends", "nobody"];
pub const ONLINE_CHAT_CHANNELS: [&str; 3] = ["local", "global", "lang"];

impl OnlinePreferences {
    /// The variables the game reads (engine `docs/online/IE1-PREFERENCES.md`).
    pub fn engine_env(&self) -> [(&'static str, String); 4] {
        let flag = |b: bool| if b { "1" } else { "0" }.to_string();
        let channel = if ONLINE_CHAT_CHANNELS.contains(&self.default_chat_channel.as_str())
            && !(self.chat_restricted_by_age && self.default_chat_channel == "global")
        {
            self.default_chat_channel.clone()
        } else {
            "local".into()
        };
        [
            ("NTR_ONLINE_SHOW_NAMES", flag(self.show_names)),
            ("NTR_ONLINE_CHAT_BUBBLES", flag(self.chat_bubbles)),
            ("NTR_ONLINE_FRIEND_NOTIFY", flag(self.friend_online_notify)),
            ("NTR_ONLINE_CHAT_CHANNEL", channel),
        ]
    }
}

#[derive(Deserialize)]
pub(super) struct WireOnlinePreferences {
    #[serde(default)]
    pub(super) appear_offline: bool,
    #[serde(default = "default_friend_requests")]
    pub(super) friend_requests: String,
    #[serde(default = "default_true")]
    pub(super) friend_online_notify: bool,
    #[serde(default = "default_chat_channel")]
    pub(super) default_chat_channel: String,
    #[serde(default = "default_true")]
    pub(super) show_names: bool,
    #[serde(default = "default_true")]
    pub(super) chat_bubbles: bool,
    #[serde(default)]
    pub(super) chat_restricted_by_age: bool,
}

pub(super) fn default_friend_requests() -> String {
    "everyone".into()
}
pub(super) fn default_chat_channel() -> String {
    "local".into()
}
pub(super) fn default_true() -> bool {
    true
}

impl From<WireOnlinePreferences> for OnlinePreferences {
    fn from(w: WireOnlinePreferences) -> Self {
        let friend_requests = if ONLINE_FRIEND_REQUESTS.contains(&w.friend_requests.as_str()) { w.friend_requests } else { default_friend_requests() };
        let default_chat_channel = if ONLINE_CHAT_CHANNELS.contains(&w.default_chat_channel.as_str()) { w.default_chat_channel } else { default_chat_channel() };
        Self {
            appear_offline: w.appear_offline,
            friend_requests,
            friend_online_notify: w.friend_online_notify,
            default_chat_channel,
            show_names: w.show_names,
            chat_bubbles: w.chat_bubbles,
            chat_restricted_by_age: w.chat_restricted_by_age,
        }
    }
}

/// A change to the preferences: only the fields set are sent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePreferencesPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appear_offline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_requests: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_online_notify: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_chat_channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_names: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_bubbles: Option<bool>,
}

pub(super) fn read_online_preferences(status: StatusCode, headers: &reqwest::header::HeaderMap, bytes: &[u8]) -> Result<OnlinePreferences, String> {
    let body = String::from_utf8_lossy(bytes);
    if !status.is_success() {
        let retry = headers.get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireOnlinePreferences = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable online preferences"))?;
    Ok(w.into())
}

/// Reads the account's online preferences (`GET /v1/online/preferences`).
pub fn online_preferences(data_dir: &Path, base_url: &str) -> Result<OnlinePreferences, String> {
    let url = format!("{}/v1/online/preferences", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    read_online_preferences(status, &headers, &bytes)
}

/// Changes some online preferences (`PATCH /v1/online/preferences`); returns them all as saved.
/// Values outside the server's lists are refused before any request.
pub fn online_set_preferences(data_dir: &Path, base_url: &str, patch: &OnlinePreferencesPatch) -> Result<OnlinePreferences, String> {
    if patch.friend_requests.as_deref().is_some_and(|v| !ONLINE_FRIEND_REQUESTS.contains(&v))
        || patch.default_chat_channel.as_deref().is_some_and(|v| !ONLINE_CHAT_CHANNELS.contains(&v))
    {
        return Err(api_err("online.errors.badPreference", "This choice is not available"));
    }
    let url = format!("{}/v1/online/preferences", base_url.trim_end_matches('/'));
    let payload = serde_json::to_value(OnlinePreferencesWire::from(patch)).map_err(|e| e.to_string())?;
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.patch(&url).json(&payload))?;
    read_online_preferences(status, &headers, &bytes)
}

/// The PATCH body in the server's names (snake_case).
#[derive(Serialize)]
pub(super) struct OnlinePreferencesWire<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) appear_offline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) friend_requests: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) friend_online_notify: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) default_chat_channel: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) show_names: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) chat_bubbles: Option<bool>,
}

impl<'a> From<&'a OnlinePreferencesPatch> for OnlinePreferencesWire<'a> {
    fn from(p: &'a OnlinePreferencesPatch) -> Self {
        Self {
            appear_offline: p.appear_offline,
            friend_requests: p.friend_requests.as_deref(),
            friend_online_notify: p.friend_online_notify,
            default_chat_channel: p.default_chat_channel.as_deref(),
            show_names: p.show_names,
            chat_bubbles: p.chat_bubbles,
        }
    }
}
