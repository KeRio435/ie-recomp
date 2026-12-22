//! The account as the launcher shows it, and as the server sends it.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegalVersions {
    pub terms: String,
    pub privacy: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireLegalVersions {
    #[serde(default)]
    pub(super) terms: String,
    #[serde(default)]
    pub(super) privacy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerPolicy {
    pub paused: bool,
    pub min_launcher_version: String,
    pub version: String,
    pub online_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_versions: Option<LegalVersions>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WirePolicy {
    #[serde(default)]
    pub(super) paused: bool,
    #[serde(default)]
    pub(super) min_launcher_version: String,
    #[serde(default)]
    pub(super) version: String,
    #[serde(default)]
    pub(super) online_enabled: bool,
    #[serde(default)]
    pub(super) legal_versions: Option<WireLegalVersions>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConsentRecord {
    pub id: String,
    pub doc_kind: String,
    pub doc_version: String,
    pub accepted_at: String,
    pub ip_truncated: String,
    #[serde(default)]
    pub already_recorded: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireConsentRecord {
    pub(super) id: String,
    pub(super) doc_kind: String,
    pub(super) doc_version: String,
    #[serde(default)]
    pub(super) accepted_at: String,
    #[serde(default)]
    pub(super) ip_truncated: String,
    #[serde(default)]
    pub(super) already_recorded: bool,
}

impl From<WireConsentRecord> for ConsentRecord {
    fn from(w: WireConsentRecord) -> Self {
        Self {
            id: w.id,
            doc_kind: w.doc_kind,
            doc_version: w.doc_version,
            accepted_at: w.accepted_at,
            ip_truncated: w.ip_truncated,
            already_recorded: w.already_recorded,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountConsents {
    pub current_versions: LegalVersions,
    pub consents: Vec<ConsentRecord>,
    /// What is left to accept or to see; `None` from a server that does not say it yet.
    pub pending: Option<Vec<LegalNotice>>,
}

/// New terms to accept before going online, or a new privacy page to see, with what changed in
/// the launcher's language.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct LegalNotice {
    pub doc_kind: String,
    pub doc_version: String,
    #[serde(default)]
    pub previous_version: Option<String>,
    #[serde(default)]
    pub summary: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireAccountConsents {
    #[serde(default)]
    pub(super) current_versions: Option<WireLegalVersions>,
    #[serde(default)]
    pub(super) consents: Vec<WireConsentRecord>,
    #[serde(default)]
    pub(super) pending: Option<Vec<LegalNotice>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountSanction {
    pub id: String,
    pub kind: String,
    pub scope: String,
    pub reason_code: String,
    pub reason_text: String,
    pub issued_at: String,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
    pub active: bool,
    pub appeal_status: String,
    pub appeal_text: Option<String>,
    pub appealed_at: Option<String>,
    pub decided_at: Option<String>,
    pub decided_note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireSanctions {
    #[serde(default)]
    pub(super) sanctions: Vec<WireSanction>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireSanction {
    pub(super) id: String,
    pub(super) kind: String,
    #[serde(default)]
    pub(super) scope: String,
    #[serde(default)]
    pub(super) reason_code: String,
    #[serde(default)]
    pub(super) reason_text: String,
    #[serde(default)]
    pub(super) issued_at: String,
    #[serde(default)]
    pub(super) expires_at: Option<String>,
    #[serde(default)]
    pub(super) revoked_at: Option<String>,
    #[serde(default)]
    pub(super) active: bool,
    #[serde(default)]
    pub(super) appeal_status: String,
    #[serde(default)]
    pub(super) appeal_text: Option<String>,
    #[serde(default)]
    pub(super) appealed_at: Option<String>,
    #[serde(default)]
    pub(super) decided_at: Option<String>,
    #[serde(default)]
    pub(super) decided_note: Option<String>,
}

impl From<WireSanction> for AccountSanction {
    fn from(w: WireSanction) -> Self {
        Self {
            id: w.id,
            kind: w.kind,
            scope: w.scope,
            reason_code: w.reason_code,
            reason_text: w.reason_text,
            issued_at: w.issued_at,
            expires_at: w.expires_at,
            revoked_at: w.revoked_at,
            active: w.active,
            appeal_status: if w.appeal_status.is_empty() { "none".into() } else { w.appeal_status },
            appeal_text: w.appeal_text,
            appealed_at: w.appealed_at,
            decided_at: w.decided_at,
            decided_note: w.decided_note,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SanctionAppealResult {
    pub id: String,
    pub appeal_status: String,
    pub appeal_text: String,
    pub appealed_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireSanctionAppealResult {
    pub(super) id: String,
    #[serde(default)]
    pub(super) appeal_status: String,
    #[serde(default)]
    pub(super) appeal_text: String,
    #[serde(default)]
    pub(super) appealed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineReportReceipt {
    pub id: String,
    pub target_account_id: String,
    pub category: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireOnlineReportReceipt {
    pub(super) id: String,
    #[serde(default)]
    pub(super) target_account_id: String,
    #[serde(default)]
    pub(super) category: String,
    #[serde(default)]
    pub(super) status: String,
    #[serde(default)]
    pub(super) created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub id: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub sign_in_methods: Vec<String>,
    pub totp_enabled: bool,
    pub recovery_codes_remaining: Option<i64>,
    pub age_declared: bool,
    pub locale: String,
    pub created_at: String,
    pub deletion_scheduled_for: Option<String>,
    pub device_id: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireProfile {
    pub(super) id: String,
    #[serde(default)]
    pub(super) email: Option<String>,
    #[serde(default)]
    pub(super) email_verified: bool,
    #[serde(default)]
    pub(super) sign_in_methods: Vec<String>,
    #[serde(default)]
    pub(super) totp_enabled: bool,
    #[serde(default)]
    pub(super) recovery_codes_remaining: Option<i64>,
    #[serde(default)]
    pub(super) age_declared: bool,
    #[serde(default)]
    pub(super) locale: String,
    #[serde(default)]
    pub(super) created_at: String,
    #[serde(default)]
    pub(super) deletion_scheduled_for: Option<String>,
    #[serde(default)]
    pub(super) device_id: String,
}

impl From<WireProfile> for AccountProfile {
    fn from(w: WireProfile) -> Self {
        Self {
            id: w.id,
            email: w.email,
            email_verified: w.email_verified,
            sign_in_methods: w.sign_in_methods,
            totp_enabled: w.totp_enabled,
            recovery_codes_remaining: w.recovery_codes_remaining,
            age_declared: w.age_declared,
            locale: w.locale,
            created_at: w.created_at,
            deletion_scheduled_for: w.deletion_scheduled_for,
            device_id: w.device_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub created_at: String,
    pub last_seen_at: String,
    pub current: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireDevices {
    #[serde(default)]
    pub(super) devices: Vec<WireDevice>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireDevice {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) platform: String,
    pub(super) created_at: String,
    pub(super) last_seen_at: String,
    pub(super) current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub configured: bool,
    pub signed_in: bool,
    pub profile: Option<AccountProfile>,
    pub policy: Option<ServerPolicy>,
    pub offline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeletionScheduled {
    pub deletion_scheduled_for: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredSession {
    pub server_url: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_profile: Option<AccountProfile>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireTokens {
    pub(super) access_token: String,
    pub(super) refresh_token: String,
    pub(super) expires_in: u64,
    #[serde(default)]
    pub(super) device_id: String,
}
