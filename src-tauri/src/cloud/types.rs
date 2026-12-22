//! The cloud saves as the launcher shows them, and as the server sends them.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSummary {
    pub code: String,
    pub player: String,
    pub team: String,
    pub chapter: u8,
    pub finished: bool,
    pub level: u8,
    pub members: u8,
    pub play_frames: u32,
}

impl ConflictSummary {
    pub(super) fn from_local(s: &saves::Summary) -> Self {
        Self {
            code: s.code.clone(),
            player: s.player.clone(),
            team: s.team.clone(),
            chapter: s.chapter,
            finished: s.finished,
            level: s.level,
            members: s.members,
            play_frames: s.play_frames,
        }
    }

    pub(super) fn from_remote_json(v: &serde_json::Value) -> Option<Self> {
        let obj = v.as_object()?;
        Some(Self {
            code: obj.get("code")?.as_str()?.to_string(),
            player: obj.get("player").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            team: obj.get("team").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            chapter: obj.get("chapter").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
            finished: obj.get("finished").and_then(|x| x.as_bool()).unwrap_or(false),
            level: obj.get("level").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
            members: obj.get("members").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
            play_frames: obj.get("play_frames").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlayingSession {
    pub device_id: String,
    pub device_name: String,
    pub until: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WirePlayingSession {
    pub(super) device_id: String,
    pub(super) device_name: String,
    pub(super) until: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudVersion {
    pub id: String,
    pub save_id: String,
    pub seq: i32,
    pub parent_version_id: Option<String>,
    pub kind: String,
    pub sav_sha256: String,
    pub achievements_sha256: Option<String>,
    pub label_sha256: Option<String>,
    pub summary: Option<ConflictSummary>,
    pub modified: bool,
    pub imported: bool,
    pub pinned: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireVersion {
    pub(super) id: String,
    #[serde(default)]
    pub(super) save_id: String,
    #[serde(default)]
    pub(super) seq: i32,
    #[serde(default)]
    pub(super) parent_version_id: Option<String>,
    #[serde(default)]
    pub(super) kind: String,
    pub(super) sav_sha256: String,
    #[serde(default)]
    pub(super) achievements_sha256: Option<String>,
    #[serde(default)]
    pub(super) label_sha256: Option<String>,
    #[serde(default)]
    pub(super) summary: serde_json::Value,
    #[serde(default)]
    pub(super) modified: bool,
    #[serde(default)]
    pub(super) imported: bool,
    #[serde(default)]
    pub(super) pinned: bool,
    #[serde(default)]
    pub(super) created_at: String,
}

impl From<WireVersion> for CloudVersion {
    fn from(w: WireVersion) -> Self {
        let summary = ConflictSummary::from_remote_json(&w.summary);
        Self {
            id: w.id,
            save_id: w.save_id,
            seq: w.seq,
            parent_version_id: w.parent_version_id,
            kind: w.kind,
            sav_sha256: w.sav_sha256,
            achievements_sha256: w.achievements_sha256,
            label_sha256: w.label_sha256,
            summary,
            modified: w.modified,
            imported: w.imported,
            pinned: w.pinned,
            created_at: w.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSave {
    pub id: String,
    pub group: String,
    pub label: String,
    pub created_at: String,
    pub modified: bool,
    pub imported: bool,
    pub head: Option<CloudVersion>,
    pub pending_conflicts: i64,
    pub playing_session: Option<PlayingSession>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireRemoteSave {
    pub(super) id: String,
    pub(super) group: String,
    #[serde(default)]
    pub(super) label: String,
    #[serde(default)]
    pub(super) created_at: String,
    #[serde(default)]
    pub(super) modified: bool,
    #[serde(default)]
    pub(super) imported: bool,
    #[serde(default)]
    pub(super) head: Option<WireVersion>,
    #[serde(default)]
    pub(super) pending_conflicts: i64,
    #[serde(default)]
    pub(super) playing_session: Option<WirePlayingSession>,
}

impl From<WireRemoteSave> for RemoteSave {
    fn from(w: WireRemoteSave) -> Self {
        Self {
            id: w.id,
            group: w.group,
            label: w.label,
            created_at: w.created_at,
            modified: w.modified,
            imported: w.imported,
            head: w.head.map(Into::into),
            pending_conflicts: w.pending_conflicts,
            playing_session: w.playing_session.map(|p| PlayingSession {
                device_id: p.device_id,
                device_name: p.device_name,
                until: p.until,
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloudUsage {
    pub bytes: i64,
    pub quota_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloudPolicy {
    pub paused: bool,
    pub min_launcher_version: String,
    pub min_upload_interval_secs: u64,
    pub max_upload_bytes: usize,
    pub max_saves_per_group: usize,
    pub quota_bytes: i64,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireManifest {
    pub(super) group: String,
    #[serde(default)]
    pub(super) saves: Vec<WireRemoteSave>,
    pub(super) usage: WireUsage,
    pub(super) policy: WireCloudPolicy,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireUsage {
    #[serde(default)]
    pub(super) bytes: i64,
    #[serde(default = "default_quota")]
    pub(super) quota_bytes: i64,
}

pub(super) fn default_quota() -> i64 {
    25_000_000
}

#[derive(Debug, Deserialize)]
pub(super) struct WireCloudPolicy {
    #[serde(default)]
    pub(super) paused: bool,
    #[serde(default)]
    pub(super) min_launcher_version: String,
    #[serde(default)]
    pub(super) min_upload_interval_secs: u64,
    #[serde(default = "default_max_upload")]
    pub(super) max_upload_bytes: usize,
    #[serde(default = "default_max_saves")]
    pub(super) max_saves_per_group: usize,
    #[serde(default = "default_quota")]
    pub(super) quota_bytes: i64,
}

pub(super) fn default_max_upload() -> usize {
    128 * 1024
}

pub(super) fn default_max_saves() -> usize {
    MAX_SAVES_PER_GROUP
}

#[derive(Debug, Clone)]
pub struct CloudManifest {
    pub group: String,
    pub saves: Vec<RemoteSave>,
    pub usage: CloudUsage,
    pub policy: CloudPolicy,
    pub etag: Option<String>,
}

/// Explicit 3-way conflict surfaced to the UI so the player decides (`keep_local`, `keep_remote`, `keep_both`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncConflict {
    pub save_id: String,
    pub local_id: String,
    pub group: String,
    pub local_sha256: String,
    pub remote_sha256: String,
    pub local_modified: u64,
    pub remote_modified: String,
    pub remote_version: String,
    pub remote_seq: i32,
    pub local_marks: saves::Marks,
    pub remote_marks: saves::Marks,
    pub local_summary: Option<ConflictSummary>,
    pub remote_summary: Option<ConflictSummary>,
}

/// Explicit player choice for resolving a `SyncConflict`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictChoice {
    KeepLocal,
    KeepRemote,
    KeepBoth,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudSaveView {
    pub id: String,
    pub group: String,
    pub label: String,
    pub local_id: Option<String>,
    /// One of: `synced`, `local_ahead`, `remote_ahead`, `conflict`, `remote_only`.
    pub status: String,
    pub modified: bool,
    pub imported: bool,
    pub head_version_id: Option<String>,
    pub head_seq: i32,
    pub head_created_at: Option<String>,
    pub summary: Option<ConflictSummary>,
    pub playing_session: Option<PlayingSession>,
    pub conflict: Option<SyncConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudOverview {
    pub configured: bool,
    pub signed_in: bool,
    pub group: Option<String>,
    pub paused: bool,
    pub max_saves: usize,
    pub usage: CloudUsage,
    pub saves: Vec<CloudSaveView>,
    pub conflicts: Vec<SyncConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PushResult {
    /// `uploaded`, `up_to_date`, or `conflict`.
    pub status: String,
    pub save_id: String,
    pub local_id: String,
    pub version_id: Option<String>,
    pub conflict: Option<SyncConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PullResult {
    /// `downloaded`, `up_to_date`, or `conflict`.
    pub status: String,
    pub save_id: String,
    pub local_id: String,
    pub version_id: Option<String>,
    pub backup_id: Option<String>,
    pub conflict: Option<SyncConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolveResult {
    pub strategy: ConflictChoice,
    pub save_id: String,
    pub local_id: String,
    pub kept_copy_id: Option<String>,
    pub backup_id: Option<String>,
    pub version_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncAllResult {
    pub pushed: usize,
    pub pulled: usize,
    pub up_to_date: usize,
    pub conflicts: Vec<SyncConflict>,
    pub overview: CloudOverview,
}
