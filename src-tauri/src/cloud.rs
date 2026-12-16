//! Cloud solo saves synchronisation engine (decision 0011; server contract: `ie-recomp-server`).
//!
//! Guarantees:
//! - Strictly solo saves (`ie2-eu`, `ie1-eu`); online multiplayer saves live in a separate schema
//!   and are never touched here.
//! - Maximum 3 synced saves per game group.
//! - Permanent `modified` and `imported` marks (`saves::read_marks` / `saves::write_marks`) are
//!   monotonic: once set locally or remotely, they are propagated and never cleared.
//! - Never silently overwrites: every local overwrite creates a safety copy via
//!   `backups::backup_save` first, and any 3-way divergence returns an explicit `SyncConflict`
//!   so the player chooses `keep_local`, `keep_remote`, or `keep_both`.

use crate::account::{
    api_err, api_err_with, authed_send, map_http_error, now_ms, parse_server_error, sha256_hex, valid_path_id,
};
use crate::{backups, cartridge, saves};
use reqwest::header::{CONTENT_TYPE, ETAG, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Maximum cloud saves per game group (decision 0011).
pub const MAX_SAVES_PER_GROUP: usize = 3;
/// Maximum `.achievements.json` blob size accepted by the server (`ie-save::ACHIEVEMENTS_MAX`).
pub const MAX_ACHIEVEMENTS_BYTES: usize = 64 * 1024;
/// Maximum `.label.json` blob size accepted by the server (`ie-save::LABEL_MAX`).
pub const MAX_LABEL_BYTES: usize = 4 * 1024;

const SYNC_STATE_FILE: &str = "cloud-sync.json";

/// Cloud save group for a cartridge version (`ie2-eu` or `ie1-eu`).
/// Japanese IE1 (`YEEJ`) and 3DS games (`ie3`) are excluded.
pub fn group_for_version(v: &cartridge::Version) -> Option<&'static str> {
    if v.is_3ds() {
        return None;
    }
    match v.saves {
        "ie2" => Some("ie2-eu"),
        "ie1" => Some("ie1-eu"),
        _ => None,
    }
}

/// Cloud save group for a save's 4-letter game code (`BEEF`, `BEBF`, `YEEF`, `YEEP`, `YEEI`…).
pub fn group_for_save_code(code: &str) -> Option<&'static str> {
    cartridge::version_of_save(code).and_then(group_for_version)
}

fn valid_group(group: &str) -> bool {
    matches!(group, "ie2-eu" | "ie1-eu")
}

// ---------- local sync state (`<data>/cloud-sync.json`) ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncState {
    #[serde(default)]
    pub etags: BTreeMap<String, String>,
    #[serde(default)]
    pub links: Vec<SyncLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncLink {
    pub group: String,
    /// Local filename inside `<data>/saves/` (e.g. `mark-1.sav`).
    pub local_id: String,
    /// Remote cloud save UUID on `ie-recomp-server`.
    pub remote_id: String,
    /// Last synchronised cloud version UUID (`base_version` for optimistic concurrency).
    #[serde(default)]
    pub last_version_id: Option<String>,
    /// SHA-256 of `.sav` bytes at the last sync point.
    #[serde(default)]
    pub last_sav_sha256: Option<String>,
    /// SHA-256 of `.achievements.json` at the last sync point.
    #[serde(default)]
    pub last_achievements_sha256: Option<String>,
    /// SHA-256 of `.label.json` at the last sync point.
    #[serde(default)]
    pub last_label_sha256: Option<String>,
    /// Timestamp of the last sync (ms since 1970).
    #[serde(default)]
    pub synced_at: u64,
}

pub fn sync_state_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SYNC_STATE_FILE)
}

pub fn load_sync_state(data_dir: &Path) -> SyncState {
    std::fs::read_to_string(sync_state_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_sync_state(data_dir: &Path, state: &SyncState) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| {
        api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not create data dir: {e}"))
    })?;
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string()))?;
    let dest = sync_state_path(data_dir);
    let tmp = data_dir.join(format!(".cloud-sync.{}.tmp", now_ms()));
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;
    match std::fs::rename(&tmp, &dest) {
        Ok(()) => Ok(()),
        Err(_) if cfg!(windows) && dest.exists() => {
            let _ = std::fs::remove_file(&dest);
            std::fs::rename(&tmp, &dest).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string()))
        }
    }
}

impl SyncState {
    pub fn link_for_local(&self, group: &str, local_id: &str) -> Option<&SyncLink> {
        self.links.iter().find(|l| l.group == group && l.local_id == local_id)
    }

    pub fn link_for_remote(&self, remote_id: &str) -> Option<&SyncLink> {
        self.links.iter().find(|l| l.remote_id == remote_id)
    }

    pub fn upsert_link(&mut self, link: SyncLink) {
        if let Some(slot) = self.links.iter_mut().find(|l| {
            l.remote_id == link.remote_id || (l.group == link.group && l.local_id == link.local_id)
        }) {
            *slot = link;
        } else {
            self.links.push(link);
        }
    }

    pub fn remove_remote(&mut self, remote_id: &str) {
        self.links.retain(|l| l.remote_id != remote_id);
    }
}

// ---------- wire & public cloud data types ----------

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
    fn from_local(s: &saves::Summary) -> Self {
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

    fn from_remote_json(v: &serde_json::Value) -> Option<Self> {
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
struct WirePlayingSession {
    device_id: String,
    device_name: String,
    until: String,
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
struct WireVersion {
    id: String,
    #[serde(default)]
    save_id: String,
    #[serde(default)]
    seq: i32,
    #[serde(default)]
    parent_version_id: Option<String>,
    #[serde(default)]
    kind: String,
    sav_sha256: String,
    #[serde(default)]
    achievements_sha256: Option<String>,
    #[serde(default)]
    label_sha256: Option<String>,
    #[serde(default)]
    summary: serde_json::Value,
    #[serde(default)]
    modified: bool,
    #[serde(default)]
    imported: bool,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    created_at: String,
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
struct WireRemoteSave {
    id: String,
    group: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    modified: bool,
    #[serde(default)]
    imported: bool,
    #[serde(default)]
    head: Option<WireVersion>,
    #[serde(default)]
    pending_conflicts: i64,
    #[serde(default)]
    playing_session: Option<WirePlayingSession>,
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
struct WireManifest {
    group: String,
    #[serde(default)]
    saves: Vec<WireRemoteSave>,
    usage: WireUsage,
    policy: WireCloudPolicy,
}

#[derive(Debug, Deserialize)]
struct WireUsage {
    #[serde(default)]
    bytes: i64,
    #[serde(default = "default_quota")]
    quota_bytes: i64,
}

fn default_quota() -> i64 {
    25_000_000
}

#[derive(Debug, Deserialize)]
struct WireCloudPolicy {
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    min_launcher_version: String,
    #[serde(default)]
    min_upload_interval_secs: u64,
    #[serde(default = "default_max_upload")]
    max_upload_bytes: usize,
    #[serde(default = "default_max_saves")]
    max_saves_per_group: usize,
    #[serde(default = "default_quota")]
    quota_bytes: i64,
}

fn default_max_upload() -> usize {
    128 * 1024
}

fn default_max_saves() -> usize {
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

// ---------- local file inspection helpers ----------

struct LocalSaveBundle {
    sav_bytes: Vec<u8>,
    sav_sha256: String,
    summary: saves::Summary,
    mtime_ms: u64,
    marks: saves::Marks,
    achievements: Option<(Vec<u8>, String)>,
    label: Option<(Vec<u8>, String)>,
    label_name: Option<String>,
}

fn read_local_bundle(saves_dir: &Path, local_id: &str) -> Result<LocalSaveBundle, String> {
    if !saves::valid_name(local_id) {
        return Err(api_err("cloud.errors.invalidLocalSave", "Invalid save file name"));
    }
    let path = saves_dir.join(local_id);
    let sav_bytes = std::fs::read(&path).map_err(|e| {
        api_err_with(
            "cloud.errors.readFailed",
            &[("detail", e.to_string())],
            &format!("Could not read local save: {e}"),
        )
    })?;
    if sav_bytes.len() != saves::SAVE_SIZE {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "bad_size".into())],
            "Only 64 KiB DS save files can be synced to the cloud",
        ));
    }
    let summary = saves::read(&sav_bytes);
    if !summary.valid || summary.empty || summary.unknown {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "invalid_save".into())],
            "This save cannot be synced (empty or invalid checksum)",
        ));
    }
    let mtime_ms = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let marks = saves::read_marks(&path);
    let sav_sha256 = sha256_hex(&sav_bytes);

    let ach_path = path.with_extension("achievements.json");
    let achievements = std::fs::read(&ach_path)
        .ok()
        .filter(|b| b.len() <= MAX_ACHIEVEMENTS_BYTES)
        .filter(|b| serde_json::from_slice::<serde_json::Value>(b).is_ok_and(|v| v.is_object()))
        .map(|b| {
            let h = sha256_hex(&b);
            (b, h)
        });

    let label_path = path.with_extension("label.json");
    let mut label_name = None;
    let label = std::fs::read(&label_path)
        .ok()
        .filter(|b| b.len() <= MAX_LABEL_BYTES)
        .and_then(|b| {
            let parsed: saves::Label = serde_json::from_slice(&b).ok()?;
            label_name = parsed.name.clone();
            let h = sha256_hex(&b);
            Some((b, h))
        });

    Ok(LocalSaveBundle {
        sav_bytes,
        sav_sha256,
        summary,
        mtime_ms,
        marks,
        achievements,
        label,
        label_name,
    })
}

fn read_local_sha_and_meta(saves_dir: &Path, local_id: &str) -> Option<(String, u64, saves::Summary, saves::Marks)> {
    if !saves::valid_name(local_id) {
        return None;
    }
    let path = saves_dir.join(local_id);
    let bytes = std::fs::read(&path).ok()?;
    let sha = sha256_hex(&bytes);
    let summary = saves::read(&bytes);
    let mtime_ms = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let marks = saves::read_marks(&path);
    Some((sha, mtime_ms, summary, marks))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
        })?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "save".into());
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", now_ms()));
    std::fs::write(&tmp, bytes).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) if cfg!(windows) && path.exists() => {
            let _ = std::fs::remove_file(path);
            std::fs::rename(&tmp, path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string()))
        }
    }
}

// ---------- server REST client ----------

/// Fetches the cloud manifest for a save group (`GET /v1/cloud/manifest?group=...`).
pub fn fetch_manifest(data_dir: &Path, base_url: &str, group: &str) -> Result<CloudManifest, String> {
    if !valid_group(group) {
        return Err(api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1 and IE2 saves"));
    }
    let url = format!("{}/v1/cloud/manifest?group={group}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let etag = headers.get(ETAG).and_then(|v| v.to_str().ok()).map(String::from);
    let wire: WireManifest = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable manifest"))?;
    Ok(CloudManifest {
        group: wire.group,
        saves: wire.saves.into_iter().map(Into::into).collect(),
        usage: CloudUsage { bytes: wire.usage.bytes, quota_bytes: wire.usage.quota_bytes },
        policy: CloudPolicy {
            paused: wire.policy.paused,
            min_launcher_version: wire.policy.min_launcher_version,
            min_upload_interval_secs: wire.policy.min_upload_interval_secs,
            max_upload_bytes: wire.policy.max_upload_bytes,
            max_saves_per_group: wire.policy.max_saves_per_group,
            quota_bytes: wire.policy.quota_bytes,
        },
        etag,
    })
}

/// Checks whether the manifest changed since `etag` (`304 Not Modified` returns `Ok(None)`).
pub fn check_manifest_if_changed(
    data_dir: &Path,
    base_url: &str,
    group: &str,
    etag: Option<&str>,
) -> Result<Option<CloudManifest>, String> {
    if !valid_group(group) {
        return Err(api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1 and IE2 saves"));
    }
    let url = format!("{}/v1/cloud/manifest?group={group}", base_url.trim_end_matches('/'));
    let etag_owned = etag.map(String::from);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| {
        let req = c.get(&url);
        if let Some(tag) = &etag_owned {
            req.header(IF_NONE_MATCH, tag.as_str())
        } else {
            req
        }
    })?;
    if status == StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let new_etag = headers.get(ETAG).and_then(|v| v.to_str().ok()).map(String::from);
    let wire: WireManifest = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable manifest"))?;
    Ok(Some(CloudManifest {
        group: wire.group,
        saves: wire.saves.into_iter().map(Into::into).collect(),
        usage: CloudUsage { bytes: wire.usage.bytes, quota_bytes: wire.usage.quota_bytes },
        policy: CloudPolicy {
            paused: wire.policy.paused,
            min_launcher_version: wire.policy.min_launcher_version,
            min_upload_interval_secs: wire.policy.min_upload_interval_secs,
            max_upload_bytes: wire.policy.max_upload_bytes,
            max_saves_per_group: wire.policy.max_saves_per_group,
            quota_bytes: wire.policy.quota_bytes,
        },
        etag: new_etag,
    }))
}

fn create_remote_save(data_dir: &Path, base_url: &str, group: &str, label: Option<&str>) -> Result<String, String> {
    let url = format!("{}/v1/cloud/saves", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "group": group,
        "label": label.unwrap_or(""),
    });
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.post(&url).json(&payload))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let v: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable create save response"))?;
    v.get("id")
        .and_then(|x| x.as_str())
        .filter(|id| valid_path_id(id))
        .map(String::from)
        .ok_or_else(|| api_err("account.errors.badResponse", "Server did not return a valid save id"))
}

pub fn get_remote_save(data_dir: &Path, base_url: &str, save_id: &str) -> Result<RemoteSave, String> {
    if !valid_path_id(save_id) {
        return Err(api_err("cloud.errors.badSaveId", "Invalid cloud save identifier"));
    }
    let url = format!("{}/v1/cloud/saves/{save_id}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    let body = String::from_utf8_lossy(&bytes);
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let w: WireRemoteSave = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable save status"))?;
    Ok(w.into())
}

/// Moves a cloud save slot to the server's 30-day bin (freeing one of the 3 slots).
/// Never deletes the player's local file.
pub fn delete_remote_save(data_dir: &Path, base_url: &str, save_id: &str) -> Result<(), String> {
    if !valid_path_id(save_id) {
        return Err(api_err("cloud.errors.badSaveId", "Invalid cloud save identifier"));
    }
    let url = format!("{}/v1/cloud/saves/{save_id}", base_url.trim_end_matches('/'));
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.delete(&url))?;
    if !status.is_success() && status != StatusCode::NOT_FOUND {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    let mut state = load_sync_state(data_dir);
    state.remove_remote(save_id);
    let _ = save_sync_state(data_dir, &state);
    Ok(())
}

fn put_blob(data_dir: &Path, base_url: &str, kind: &str, sha256: &str, data: &[u8]) -> Result<(), String> {
    let url = format!("{}/v1/cloud/blobs/{sha256}?kind={kind}", base_url.trim_end_matches('/'));
    let payload = data.to_vec();
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| {
        c.put(&url)
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(payload.clone())
    })?;
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    Ok(())
}

fn get_blob(data_dir: &Path, base_url: &str, kind: &str, expected_sha256: &str) -> Result<Vec<u8>, String> {
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(api_err("cloud.errors.badChecksum", "Invalid blob checksum from server"));
    }
    let url = format!(
        "{}/v1/cloud/blobs/{expected_sha256}?kind={kind}",
        base_url.trim_end_matches('/')
    );
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| c.get(&url))?;
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &String::from_utf8_lossy(&bytes)));
    }
    if sha256_hex(&bytes) != expected_sha256.to_ascii_lowercase() {
        return Err(api_err(
            "cloud.errors.checksumMismatch",
            "Downloaded cloud file checksum did not match; local save was left untouched",
        ));
    }
    Ok(bytes)
}

struct VersionPayload {
    base_version: Option<String>,
    sav_sha256: String,
    achievements_sha256: Option<String>,
    label_sha256: Option<String>,
    modified: bool,
    imported: bool,
    conflict: bool,
}

enum PostVersionOutcome {
    Created(CloudVersion),
    Conflict(Option<CloudVersion>),
}

fn post_version(
    data_dir: &Path,
    base_url: &str,
    save_id: &str,
    v: &VersionPayload,
    idem_key: Option<&str>,
) -> Result<PostVersionOutcome, String> {
    let url = format!("{}/v1/cloud/saves/{save_id}/versions", base_url.trim_end_matches('/'));
    let payload = serde_json::json!({
        "base_version": v.base_version,
        "sav_sha256": v.sav_sha256,
        "achievements_sha256": v.achievements_sha256,
        "label_sha256": v.label_sha256,
        "modified": v.modified,
        "imported": v.imported,
        "conflict": v.conflict,
    });
    let idem = idem_key.map(String::from);
    let (status, headers, bytes) = authed_send(data_dir, base_url, |c| {
        let req = c.post(&url).json(&payload);
        if let Some(k) = &idem {
            req.header("Idempotency-Key", k.as_str())
        } else {
            req
        }
    })?;
    let body = String::from_utf8_lossy(&bytes);
    if status == StatusCode::CONFLICT {
        let (code, _) = parse_server_error(&body);
        if code.as_deref() == Some("conflict") {
            let parsed: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let head = parsed
                .get("head")
                .and_then(|h| serde_json::from_value::<WireVersion>(h.clone()).ok())
                .map(Into::into);
            return Ok(PostVersionOutcome::Conflict(head));
        }
    }
    if !status.is_success() {
        let retry = headers.get(RETRY_AFTER).and_then(|v| v.to_str().ok());
        return Err(map_http_error(status, retry, &body));
    }
    let parsed: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable version response"))?;
    let ver: WireVersion = serde_json::from_value(parsed.get("version").cloned().unwrap_or_default())
        .map_err(|e| api_err_with("account.errors.badResponse", &[("detail", e.to_string())], "Unreadable version object"))?;
    Ok(PostVersionOutcome::Created(ver.into()))
}

fn idempotency_key(save_id: &str, base: Option<&str>, sav_sha: &str, marks: saves::Marks, conflict: bool) -> String {
    let raw = format!(
        "{save_id}:{}:{sav_sha}:{}:{}:{}",
        base.unwrap_or("root"),
        marks.modified as u8,
        marks.imported as u8,
        conflict as u8
    );
    sha256_hex(raw.as_bytes())
}

// ---------- 3-way conflict detection ----------

fn build_conflict(
    group: &str,
    save_id: &str,
    local_id: &str,
    local_sha: String,
    local_mtime: u64,
    local_summary: Option<ConflictSummary>,
    local_marks: saves::Marks,
    remote_marks: saves::Marks,
    head: &CloudVersion,
) -> SyncConflict {
    SyncConflict {
        save_id: save_id.to_string(),
        local_id: local_id.to_string(),
        group: group.to_string(),
        local_sha256: local_sha,
        remote_sha256: head.sav_sha256.clone(),
        local_modified: local_mtime,
        remote_modified: head.created_at.clone(),
        remote_version: head.id.clone(),
        remote_seq: head.seq,
        local_marks,
        remote_marks: remote_marks.merge(saves::Marks {
            modified: head.modified,
            imported: head.imported,
        }),
        local_summary,
        remote_summary: head.summary.clone(),
    }
}

fn classify_linked_save(
    saves_dir: &Path,
    remote: &RemoteSave,
    link: &SyncLink,
) -> (&'static str, Option<SyncConflict>) {
    let Some(head) = &remote.head else {
        return ("local_ahead", None);
    };
    let Some((local_sha, local_mtime, local_summary, local_marks)) =
        read_local_sha_and_meta(saves_dir, &link.local_id)
    else {
        return ("remote_only", None);
    };
    if local_sha == head.sav_sha256 {
        return ("synced", None);
    }
    let local_changed = link.last_sav_sha256.as_deref() != Some(local_sha.as_str());
    let remote_changed = link.last_version_id.as_deref() != Some(head.id.as_str())
        && link.last_sav_sha256.as_deref() != Some(head.sav_sha256.as_str());
    match (local_changed, remote_changed) {
        (true, true) => {
            let remote_marks = saves::Marks {
                modified: remote.modified || head.modified,
                imported: remote.imported || head.imported,
            };
            let conflict = build_conflict(
                &remote.group,
                &remote.id,
                &link.local_id,
                local_sha,
                local_mtime,
                local_summary.valid.then(|| ConflictSummary::from_local(&local_summary)),
                local_marks,
                remote_marks,
                head,
            );
            ("conflict", Some(conflict))
        }
        (true, false) => ("local_ahead", None),
        (false, true) => ("remote_ahead", None),
        (false, false) => ("synced", None),
    }
}

// ---------- high-level sync operations ----------

/// Returns the complete cloud sync overview for a game group (`ie2-eu`, `ie1-eu`), or an empty
/// unconfigured status with ZERO network calls when `base_url` is `None`.
pub fn cloud_overview(
    data_dir: &Path,
    base_url: Option<&str>,
    group: Option<&str>,
) -> Result<CloudOverview, String> {
    let Some(base_url) = base_url else {
        return Ok(CloudOverview {
            configured: false,
            signed_in: false,
            group: group.map(String::from),
            paused: false,
            max_saves: MAX_SAVES_PER_GROUP,
            usage: CloudUsage { bytes: 0, quota_bytes: 25_000_000 },
            saves: Vec::new(),
            conflicts: Vec::new(),
        });
    };
    if crate::account::load_session(data_dir, base_url).is_none() {
        return Ok(CloudOverview {
            configured: true,
            signed_in: false,
            group: group.map(String::from),
            paused: false,
            max_saves: MAX_SAVES_PER_GROUP,
            usage: CloudUsage { bytes: 0, quota_bytes: 25_000_000 },
            saves: Vec::new(),
            conflicts: Vec::new(),
        });
    }
    let Some(group) = group.filter(|g| valid_group(g)) else {
        return Ok(CloudOverview {
            configured: true,
            signed_in: true,
            group: None,
            paused: false,
            max_saves: MAX_SAVES_PER_GROUP,
            usage: CloudUsage { bytes: 0, quota_bytes: 25_000_000 },
            saves: Vec::new(),
            conflicts: Vec::new(),
        });
    };
    let manifest = fetch_manifest(data_dir, base_url, group)?;
    let mut state = load_sync_state(data_dir);
    if let Some(etag) = &manifest.etag {
        state.etags.insert(group.to_string(), etag.clone());
        let _ = save_sync_state(data_dir, &state);
    }
    let saves_dir = data_dir.join("saves");
    Ok(build_overview_from_manifest(&saves_dir, &state, &manifest))
}

fn build_overview_from_manifest(
    saves_dir: &Path,
    state: &SyncState,
    manifest: &CloudManifest,
) -> CloudOverview {
    let mut views = Vec::with_capacity(manifest.saves.len());
    let mut conflicts = Vec::new();
    for remote in &manifest.saves {
        let link = state.link_for_remote(&remote.id).filter(|l| saves_dir.join(&l.local_id).is_file());
        let (status, conflict) = match link {
            Some(l) => classify_linked_save(saves_dir, remote, l),
            None => ("remote_only", None),
        };
        if let Some(c) = &conflict {
            conflicts.push(c.clone());
        }
        views.push(CloudSaveView {
            id: remote.id.clone(),
            group: remote.group.clone(),
            label: remote.label.clone(),
            local_id: link.map(|l| l.local_id.clone()),
            status: status.to_string(),
            modified: remote.modified || remote.head.as_ref().is_some_and(|h| h.modified),
            imported: remote.imported || remote.head.as_ref().is_some_and(|h| h.imported),
            head_version_id: remote.head.as_ref().map(|h| h.id.clone()),
            head_seq: remote.head.as_ref().map(|h| h.seq).unwrap_or(0),
            head_created_at: remote.head.as_ref().map(|h| h.created_at.clone()),
            summary: remote.head.as_ref().and_then(|h| h.summary.clone()),
            playing_session: remote.playing_session.clone(),
            conflict,
        });
    }
    CloudOverview {
        configured: true,
        signed_in: true,
        group: Some(manifest.group.clone()),
        paused: manifest.policy.paused,
        max_saves: manifest.policy.max_saves_per_group,
        usage: manifest.usage.clone(),
        saves: views,
        conflicts,
    }
}

/// Uploads a local solo save (with its achievements, label, and permanent `modified`/`imported`
/// marks) to the cloud, enforcing the 3-save-per-game cap and optimistic 3-way conflict checks.
pub fn push_save(
    data_dir: &Path,
    base_url: &str,
    group: &str,
    local_id: &str,
) -> Result<PushResult, String> {
    if !valid_group(group) {
        return Err(api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1 and IE2 saves"));
    }
    let saves_dir = data_dir.join("saves");
    let bundle = read_local_bundle(&saves_dir, local_id)?;
    if group_for_save_code(&bundle.summary.code) != Some(group) {
        return Err(api_err("cloud.errors.wrongGroup", "This save belongs to another game group"));
    }

    let manifest = fetch_manifest(data_dir, base_url, group)?;
    if manifest.policy.paused {
        return Err(api_err("cloud.errors.paused", "Cloud saves are temporarily paused by the server"));
    }
    let mut state = load_sync_state(data_dir);
    let existing_link = state.link_for_local(group, local_id).cloned();
    let existing_remote = existing_link
        .as_ref()
        .and_then(|l| manifest.saves.iter().find(|s| s.id == l.remote_id));

    let (remote_id, base_version, remote_marks) = if let (Some(link), Some(remote)) = (&existing_link, existing_remote) {
        let remote_marks = saves::Marks {
            modified: remote.modified || remote.head.as_ref().is_some_and(|h| h.modified),
            imported: remote.imported || remote.head.as_ref().is_some_and(|h| h.imported),
        };
        if let Some(head) = &remote.head {
            let local_changed = link.last_sav_sha256.as_deref() != Some(bundle.sav_sha256.as_str());
            let remote_changed = link.last_version_id.as_deref() != Some(head.id.as_str())
                && link.last_sav_sha256.as_deref() != Some(head.sav_sha256.as_str());
            if local_changed && remote_changed && bundle.sav_sha256 != head.sav_sha256 {
                let conflict = build_conflict(
                    group,
                    &remote.id,
                    local_id,
                    bundle.sav_sha256,
                    bundle.mtime_ms,
                    Some(ConflictSummary::from_local(&bundle.summary)),
                    bundle.marks,
                    remote_marks,
                    head,
                );
                return Ok(PushResult {
                    status: "conflict".into(),
                    save_id: remote.id.clone(),
                    local_id: local_id.to_string(),
                    version_id: Some(head.id.clone()),
                    conflict: Some(conflict),
                });
            }
            let same_sav = bundle.sav_sha256 == head.sav_sha256;
            let same_ach = bundle.achievements.as_ref().map(|(_, h)| h.as_str()) == head.achievements_sha256.as_deref();
            let same_lbl = bundle.label.as_ref().map(|(_, h)| h.as_str()) == head.label_sha256.as_deref();
            let marks_newly_added = (bundle.marks.modified && !remote_marks.modified)
                || (bundle.marks.imported && !remote_marks.imported);
            if same_sav && same_ach && same_lbl && !marks_newly_added {
                // Propagate sticky marks back locally if remote had marks local lacked.
                if !remote_marks.is_empty() {
                    let _ = saves::write_marks(&saves_dir.join(local_id), remote_marks);
                }
                state.upsert_link(SyncLink {
                    group: group.to_string(),
                    local_id: local_id.to_string(),
                    remote_id: remote.id.clone(),
                    last_version_id: Some(head.id.clone()),
                    last_sav_sha256: Some(head.sav_sha256.clone()),
                    last_achievements_sha256: head.achievements_sha256.clone(),
                    last_label_sha256: head.label_sha256.clone(),
                    synced_at: now_ms(),
                });
                let _ = save_sync_state(data_dir, &state);
                return Ok(PushResult {
                    status: "up_to_date".into(),
                    save_id: remote.id.clone(),
                    local_id: local_id.to_string(),
                    version_id: Some(head.id.clone()),
                    conflict: None,
                });
            }
        }
        (
            remote.id.clone(),
            link.last_version_id.clone().or_else(|| remote.head.as_ref().map(|h| h.id.clone())),
            remote_marks,
        )
    } else {
        if manifest.saves.len() >= manifest.policy.max_saves_per_group {
            return Err(api_err(
                "cloud.errors.saveLimit",
                "This game already has the maximum of 3 cloud saves",
            ));
        }
        let default_label = bundle
            .label_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| (!bundle.summary.player.is_empty()).then_some(bundle.summary.player.as_str()));
        let created_id = create_remote_save(data_dir, base_url, group, default_label)?;
        (created_id, None, saves::Marks::default())
    };

    upload_bundle_blobs(data_dir, base_url, &bundle)?;
    let merged_marks = bundle.marks.merge(remote_marks);
    let idem = idempotency_key(&remote_id, base_version.as_deref(), &bundle.sav_sha256, merged_marks, false);
    let outcome = post_version(
        data_dir,
        base_url,
        &remote_id,
        &VersionPayload {
            base_version,
            sav_sha256: bundle.sav_sha256.clone(),
            achievements_sha256: bundle.achievements.as_ref().map(|(_, h)| h.clone()),
            label_sha256: bundle.label.as_ref().map(|(_, h)| h.clone()),
            modified: merged_marks.modified,
            imported: merged_marks.imported,
            conflict: false,
        },
        Some(&idem),
    )?;

    match outcome {
        PostVersionOutcome::Created(ver) => {
            let final_marks = merged_marks.merge(saves::Marks {
                modified: ver.modified,
                imported: ver.imported,
            });
            if !final_marks.is_empty() {
                let _ = saves::write_marks(&saves_dir.join(local_id), final_marks);
            }
            state.upsert_link(SyncLink {
                group: group.to_string(),
                local_id: local_id.to_string(),
                remote_id: remote_id.clone(),
                last_version_id: Some(ver.id.clone()),
                last_sav_sha256: Some(ver.sav_sha256.clone()),
                last_achievements_sha256: ver.achievements_sha256.clone(),
                last_label_sha256: ver.label_sha256.clone(),
                synced_at: now_ms(),
            });
            save_sync_state(data_dir, &state)?;
            Ok(PushResult {
                status: "uploaded".into(),
                save_id: remote_id,
                local_id: local_id.to_string(),
                version_id: Some(ver.id),
                conflict: None,
            })
        }
        PostVersionOutcome::Conflict(Some(head)) => {
            let conflict = build_conflict(
                group,
                &remote_id,
                local_id,
                bundle.sav_sha256,
                bundle.mtime_ms,
                Some(ConflictSummary::from_local(&bundle.summary)),
                bundle.marks,
                remote_marks,
                &head,
            );
            Ok(PushResult {
                status: "conflict".into(),
                save_id: remote_id,
                local_id: local_id.to_string(),
                version_id: Some(head.id),
                conflict: Some(conflict),
            })
        }
        PostVersionOutcome::Conflict(None) => {
            Err(api_err("cloud.errors.conflict", "The cloud save changed on another device"))
        }
    }
}

fn upload_bundle_blobs(data_dir: &Path, base_url: &str, bundle: &LocalSaveBundle) -> Result<(), String> {
    put_blob(data_dir, base_url, "sav", &bundle.sav_sha256, &bundle.sav_bytes)?;
    if let Some((bytes, sha)) = &bundle.achievements {
        put_blob(data_dir, base_url, "achievements", sha, bytes)?;
    }
    if let Some((bytes, sha)) = &bundle.label {
        put_blob(data_dir, base_url, "label", sha, bytes)?;
    }
    Ok(())
}

/// Downloads a remote cloud save into `<data>/saves/`, backing up any existing local file first
/// and returning an explicit `SyncConflict` if both sides diverged.
pub fn pull_save(
    data_dir: &Path,
    base_url: &str,
    group: &str,
    remote_id: &str,
) -> Result<PullResult, String> {
    if !valid_group(group) {
        return Err(api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1 and IE2 saves"));
    }
    let remote = get_remote_save(data_dir, base_url, remote_id)?;
    let Some(head) = &remote.head else {
        return Err(api_err("cloud.errors.emptyRemote", "This cloud save has no uploaded version yet"));
    };
    let saves_dir = data_dir.join("saves");
    let backups_dir = data_dir.join("backups");
    let mut state = load_sync_state(data_dir);
    let remote_marks = saves::Marks {
        modified: remote.modified || head.modified,
        imported: remote.imported || head.imported,
    };

    if let Some(link) = state.link_for_remote(remote_id).cloned() {
        let local_path = saves_dir.join(&link.local_id);
        if local_path.is_file() {
            if let Some((local_sha, local_mtime, local_summary, local_marks)) =
                read_local_sha_and_meta(&saves_dir, &link.local_id)
            {
                if local_sha == head.sav_sha256 {
                    if !remote_marks.is_empty() {
                        saves::write_marks(&local_path, remote_marks)?;
                    }
                    state.upsert_link(SyncLink {
                        group: remote.group.clone(),
                        local_id: link.local_id.clone(),
                        remote_id: remote.id.clone(),
                        last_version_id: Some(head.id.clone()),
                        last_sav_sha256: Some(head.sav_sha256.clone()),
                        last_achievements_sha256: head.achievements_sha256.clone(),
                        last_label_sha256: head.label_sha256.clone(),
                        synced_at: now_ms(),
                    });
                    save_sync_state(data_dir, &state)?;
                    return Ok(PullResult {
                        status: "up_to_date".into(),
                        save_id: remote.id,
                        local_id: link.local_id,
                        version_id: Some(head.id.clone()),
                        backup_id: None,
                        conflict: None,
                    });
                }
                let local_changed = link.last_sav_sha256.as_deref() != Some(local_sha.as_str());
                let remote_changed = link.last_version_id.as_deref() != Some(head.id.as_str());
                if local_changed && remote_changed {
                    let conflict = build_conflict(
                        &remote.group,
                        &remote.id,
                        &link.local_id,
                        local_sha,
                        local_mtime,
                        local_summary.valid.then(|| ConflictSummary::from_local(&local_summary)),
                        local_marks,
                        remote_marks,
                        head,
                    );
                    return Ok(PullResult {
                        status: "conflict".into(),
                        save_id: remote.id,
                        local_id: link.local_id,
                        version_id: Some(head.id.clone()),
                        backup_id: None,
                        conflict: Some(conflict),
                    });
                }
            }
            let backup_id = backups::backup_save(&backups_dir, &saves_dir, &link.local_id)?;
            download_head_into(data_dir, base_url, &saves_dir, &link.local_id, head, remote_marks)?;
            state.upsert_link(SyncLink {
                group: remote.group.clone(),
                local_id: link.local_id.clone(),
                remote_id: remote.id.clone(),
                last_version_id: Some(head.id.clone()),
                last_sav_sha256: Some(head.sav_sha256.clone()),
                last_achievements_sha256: head.achievements_sha256.clone(),
                last_label_sha256: head.label_sha256.clone(),
                synced_at: now_ms(),
            });
            save_sync_state(data_dir, &state)?;
            return Ok(PullResult {
                status: "downloaded".into(),
                save_id: remote.id,
                local_id: link.local_id,
                version_id: Some(head.id.clone()),
                backup_id,
                conflict: None,
            });
        }
    }

    // Fresh download onto this device: download & verify first, then choose a free local name.
    let sav_bytes = get_blob(data_dir, base_url, "sav", &head.sav_sha256)?;
    if sav_bytes.len() != saves::SAVE_SIZE {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "bad_size".into())],
            "Downloaded cloud save has unexpected size",
        ));
    }
    let summary = saves::read(&sav_bytes);
    let base_hint = if !summary.player.is_empty() {
        saves::file_name_for(&summary.player)
    } else if !remote.label.is_empty() {
        saves::file_name_for(&remote.label)
    } else {
        "cloud".to_string()
    };
    std::fs::create_dir_all(&saves_dir).map_err(|e| {
        api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;
    let local_id = saves::free_name(&saves_dir, &base_hint);
    let target = saves_dir.join(&local_id);
    atomic_write(&target, &sav_bytes)?;
    write_sidecar_blobs(data_dir, base_url, &target, head)?;
    if !remote_marks.is_empty() {
        saves::write_marks(&target, remote_marks)?;
    }
    state.upsert_link(SyncLink {
        group: remote.group.clone(),
        local_id: local_id.clone(),
        remote_id: remote.id.clone(),
        last_version_id: Some(head.id.clone()),
        last_sav_sha256: Some(head.sav_sha256.clone()),
        last_achievements_sha256: head.achievements_sha256.clone(),
        last_label_sha256: head.label_sha256.clone(),
        synced_at: now_ms(),
    });
    save_sync_state(data_dir, &state)?;
    Ok(PullResult {
        status: "downloaded".into(),
        save_id: remote.id,
        local_id,
        version_id: Some(head.id.clone()),
        backup_id: None,
        conflict: None,
    })
}

fn download_head_into(
    data_dir: &Path,
    base_url: &str,
    saves_dir: &Path,
    local_id: &str,
    head: &CloudVersion,
    remote_marks: saves::Marks,
) -> Result<(), String> {
    let sav_bytes = get_blob(data_dir, base_url, "sav", &head.sav_sha256)?;
    if sav_bytes.len() != saves::SAVE_SIZE {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "bad_size".into())],
            "Downloaded cloud save has unexpected size",
        ));
    }
    let target = saves_dir.join(local_id);
    atomic_write(&target, &sav_bytes)?;
    write_sidecar_blobs(data_dir, base_url, &target, head)?;
    // Permanent marks are monotonic: never clear existing local marks when pulling remote.
    if !remote_marks.is_empty() {
        saves::write_marks(&target, remote_marks)?;
    }
    Ok(())
}

fn write_sidecar_blobs(
    data_dir: &Path,
    base_url: &str,
    target_sav: &Path,
    head: &CloudVersion,
) -> Result<(), String> {
    if let Some(ach_sha) = &head.achievements_sha256 {
        let bytes = get_blob(data_dir, base_url, "achievements", ach_sha)?;
        atomic_write(&target_sav.with_extension("achievements.json"), &bytes)?;
    }
    if let Some(lbl_sha) = &head.label_sha256 {
        let bytes = get_blob(data_dir, base_url, "label", lbl_sha)?;
        atomic_write(&target_sav.with_extension("label.json"), &bytes)?;
    }
    Ok(())
}

/// Explicitly resolves a 3-way conflict (`keep_local`, `keep_remote`, or `keep_both`), preserving
/// backups and permanent origin marks in every branch.
pub fn resolve_conflict(
    data_dir: &Path,
    base_url: &str,
    conflict: &SyncConflict,
    choice: ConflictChoice,
) -> Result<ResolveResult, String> {
    if !valid_path_id(&conflict.save_id) {
        return Err(api_err("cloud.errors.badSaveId", "Invalid cloud save identifier"));
    }
    if !saves::valid_name(&conflict.local_id) {
        return Err(api_err("cloud.errors.invalidLocalSave", "Invalid local save file name"));
    }
    let saves_dir = data_dir.join("saves");
    let backups_dir = data_dir.join("backups");
    let local_path = saves_dir.join(&conflict.local_id);
    let mut state = load_sync_state(data_dir);

    match choice {
        ConflictChoice::KeepLocal => {
            let bundle = read_local_bundle(&saves_dir, &conflict.local_id)?;
            let merged_marks = bundle.marks.merge(conflict.remote_marks);
            if !merged_marks.is_empty() {
                saves::write_marks(&local_path, merged_marks)?;
            }
            upload_bundle_blobs(data_dir, base_url, &bundle)?;
            let idem = idempotency_key(
                &conflict.save_id,
                Some(&conflict.remote_version),
                &bundle.sav_sha256,
                merged_marks,
                false,
            );
            let outcome = post_version(
                data_dir,
                base_url,
                &conflict.save_id,
                &VersionPayload {
                    base_version: Some(conflict.remote_version.clone()),
                    sav_sha256: bundle.sav_sha256.clone(),
                    achievements_sha256: bundle.achievements.as_ref().map(|(_, h)| h.clone()),
                    label_sha256: bundle.label.as_ref().map(|(_, h)| h.clone()),
                    modified: merged_marks.modified,
                    imported: merged_marks.imported,
                    conflict: false,
                },
                Some(&idem),
            )?;
            let PostVersionOutcome::Created(ver) = outcome else {
                return Err(api_err("cloud.errors.conflict", "The cloud save changed again while resolving"));
            };
            state.upsert_link(SyncLink {
                group: conflict.group.clone(),
                local_id: conflict.local_id.clone(),
                remote_id: conflict.save_id.clone(),
                last_version_id: Some(ver.id.clone()),
                last_sav_sha256: Some(ver.sav_sha256.clone()),
                last_achievements_sha256: ver.achievements_sha256.clone(),
                last_label_sha256: ver.label_sha256.clone(),
                synced_at: now_ms(),
            });
            save_sync_state(data_dir, &state)?;
            Ok(ResolveResult {
                strategy: ConflictChoice::KeepLocal,
                save_id: conflict.save_id.clone(),
                local_id: conflict.local_id.clone(),
                kept_copy_id: None,
                backup_id: None,
                version_id: Some(ver.id),
            })
        }
        ConflictChoice::KeepRemote => {
            // Preserve local version in cloud history (best-effort) AND in local backups/ first.
            preserve_local_conflict_snapshot(data_dir, base_url, &saves_dir, &state, conflict);
            let backup_id = backups::backup_save(&backups_dir, &saves_dir, &conflict.local_id)?;
            let remote = get_remote_save(data_dir, base_url, &conflict.save_id)?;
            let head = remote
                .head
                .as_ref()
                .ok_or_else(|| api_err("cloud.errors.emptyRemote", "This cloud save has no uploaded version"))?;
            let merged_marks = conflict.local_marks.merge(saves::Marks {
                modified: remote.modified || head.modified,
                imported: remote.imported || head.imported,
            });
            download_head_into(data_dir, base_url, &saves_dir, &conflict.local_id, head, merged_marks)?;
            state.upsert_link(SyncLink {
                group: remote.group.clone(),
                local_id: conflict.local_id.clone(),
                remote_id: remote.id.clone(),
                last_version_id: Some(head.id.clone()),
                last_sav_sha256: Some(head.sav_sha256.clone()),
                last_achievements_sha256: head.achievements_sha256.clone(),
                last_label_sha256: head.label_sha256.clone(),
                synced_at: now_ms(),
            });
            save_sync_state(data_dir, &state)?;
            Ok(ResolveResult {
                strategy: ConflictChoice::KeepRemote,
                save_id: conflict.save_id.clone(),
                local_id: conflict.local_id.clone(),
                kept_copy_id: None,
                backup_id,
                version_id: Some(head.id.clone()),
            })
        }
        ConflictChoice::KeepBoth => {
            // 1. Keep local save as an independent local duplicate (with achievements, label, marks).
            let kept_copy_id = saves::duplicate(&saves_dir, &conflict.local_id)?;
            // 2. Preserve local snapshot in cloud history (best-effort) and create local safety backup.
            preserve_local_conflict_snapshot(data_dir, base_url, &saves_dir, &state, conflict);
            let backup_id = backups::backup_save(&backups_dir, &saves_dir, &conflict.local_id)?;
            // 3. Pull remote head into the linked local slot, preserving sticky marks monotonically.
            let remote = get_remote_save(data_dir, base_url, &conflict.save_id)?;
            let head = remote
                .head
                .as_ref()
                .ok_or_else(|| api_err("cloud.errors.emptyRemote", "This cloud save has no uploaded version"))?;
            let remote_marks = saves::Marks {
                modified: remote.modified || head.modified,
                imported: remote.imported || head.imported,
            };
            download_head_into(data_dir, base_url, &saves_dir, &conflict.local_id, head, remote_marks)?;
            state.upsert_link(SyncLink {
                group: remote.group.clone(),
                local_id: conflict.local_id.clone(),
                remote_id: remote.id.clone(),
                last_version_id: Some(head.id.clone()),
                last_sav_sha256: Some(head.sav_sha256.clone()),
                last_achievements_sha256: head.achievements_sha256.clone(),
                last_label_sha256: head.label_sha256.clone(),
                synced_at: now_ms(),
            });
            save_sync_state(data_dir, &state)?;
            Ok(ResolveResult {
                strategy: ConflictChoice::KeepBoth,
                save_id: conflict.save_id.clone(),
                local_id: conflict.local_id.clone(),
                kept_copy_id: Some(kept_copy_id),
                backup_id,
                version_id: Some(head.id.clone()),
            })
        }
    }
}

/// Records the superseded local copy in cloud history with `conflict: true` (non-head, nothing lost).
fn preserve_local_conflict_snapshot(
    data_dir: &Path,
    base_url: &str,
    saves_dir: &Path,
    state: &SyncState,
    conflict: &SyncConflict,
) {
    let Ok(bundle) = read_local_bundle(saves_dir, &conflict.local_id) else {
        return;
    };
    if upload_bundle_blobs(data_dir, base_url, &bundle).is_err() {
        return;
    }
    let base_version = state
        .link_for_remote(&conflict.save_id)
        .and_then(|l| l.last_version_id.clone());
    let marks = bundle.marks.merge(conflict.remote_marks);
    let idem = idempotency_key(&conflict.save_id, base_version.as_deref(), &bundle.sav_sha256, marks, true);
    let _ = post_version(
        data_dir,
        base_url,
        &conflict.save_id,
        &VersionPayload {
            base_version,
            sav_sha256: bundle.sav_sha256,
            achievements_sha256: bundle.achievements.map(|(_, h)| h),
            label_sha256: bundle.label.map(|(_, h)| h),
            modified: marks.modified,
            imported: marks.imported,
            conflict: true,
        },
        Some(&idem),
    );
}

/// Synchronises all linked saves (and pulls remote-only saves) for `group`, collecting any
/// 3-way conflicts without ever silently overwriting.
pub fn sync_all(data_dir: &Path, base_url: &str, group: &str) -> Result<SyncAllResult, String> {
    let overview_before = cloud_overview(data_dir, Some(base_url), Some(group))?;
    let mut pushed = 0usize;
    let mut pulled = 0usize;
    let mut up_to_date = 0usize;
    let mut conflicts = Vec::new();

    for item in &overview_before.saves {
        match item.status.as_str() {
            "synced" => up_to_date += 1,
            "conflict" => {
                if let Some(c) = &item.conflict {
                    conflicts.push(c.clone());
                }
            }
            "local_ahead" => {
                if let Some(local_id) = &item.local_id {
                    let res = push_save(data_dir, base_url, group, local_id)?;
                    match res.status.as_str() {
                        "uploaded" => pushed += 1,
                        "up_to_date" => up_to_date += 1,
                        "conflict" => {
                            if let Some(c) = res.conflict {
                                conflicts.push(c);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "remote_ahead" | "remote_only" => {
                if item.head_version_id.is_some() {
                    let res = pull_save(data_dir, base_url, group, &item.id)?;
                    match res.status.as_str() {
                        "downloaded" => pulled += 1,
                        "up_to_date" => up_to_date += 1,
                        "conflict" => {
                            if let Some(c) = res.conflict {
                                conflicts.push(c);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let overview = cloud_overview(data_dir, Some(base_url), Some(group))?;
    Ok(SyncAllResult { pushed, pulled, up_to_date, conflicts, overview })
}

// ---------- unit & mock-HTTP integration tests (zero external network) ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{save_session, StoredSession};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ie-cloud-{name}-{}-{}", std::process::id(), now_ms()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("saves")).unwrap();
        d
    }

    fn make_save(chapter: u8, player_ascii: &str) -> Vec<u8> {
        let mut d = saves::tests_save();
        d[0x54] = chapter;
        d[0x5C..0x5C + 24].fill(0);
        let b = player_ascii.as_bytes();
        let n = b.len().min(24);
        d[0x5C..0x5C + n].copy_from_slice(&b[..n]);
        let crc = crc32fast::hash(&d[0x44..0xC0]);
        d[0x40..0x44].copy_from_slice(&crc.to_le_bytes());
        d
    }

    #[derive(Clone)]
    struct MockVersion {
        id: String,
        save_id: String,
        seq: i32,
        kind: String,
        sav_sha256: String,
        achievements_sha256: Option<String>,
        label_sha256: Option<String>,
        modified: bool,
        imported: bool,
        created_at: String,
    }

    #[derive(Clone)]
    struct MockSave {
        id: String,
        group: String,
        label: String,
        modified: bool,
        imported: bool,
        head: Option<MockVersion>,
        versions: Vec<MockVersion>,
    }

    #[derive(Default)]
    struct MockCloudDb {
        saves: Vec<MockSave>,
        blobs: BTreeMap<(String, String), Vec<u8>>, // (kind, sha256) -> raw bytes
        next_save: usize,
        next_ver: usize,
        paused: bool,
    }

    impl MockCloudDb {
        fn save_json(s: &MockSave) -> serde_json::Value {
            serde_json::json!({
                "id": s.id,
                "group": s.group,
                "label": s.label,
                "created_at": "2026-12-15T10:00:00Z",
                "modified": s.modified,
                "imported": s.imported,
                "head": s.head.as_ref().map(Self::ver_json),
                "pending_conflicts": s.versions.iter().filter(|v| v.kind == "conflict").count(),
                "playing_session": null
            })
        }

        fn ver_json(v: &MockVersion) -> serde_json::Value {
            serde_json::json!({
                "id": v.id,
                "save_id": v.save_id,
                "seq": v.seq,
                "parent_version_id": null,
                "kind": v.kind,
                "sav_sha256": v.sav_sha256,
                "achievements_sha256": v.achievements_sha256,
                "label_sha256": v.label_sha256,
                "summary": {
                    "group": "ie2-eu",
                    "code": "BEEF",
                    "play_frames": 266922,
                    "chapter": 5,
                    "finished": false,
                    "level": 7,
                    "members": 9,
                    "player": "MARK",
                    "team": "Raimon"
                },
                "modified": v.modified,
                "imported": v.imported,
                "pinned": false,
                "created_at": v.created_at
            })
        }
    }

    struct MockCloudServer {
        url: String,
        db: Arc<Mutex<MockCloudDb>>,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl MockCloudServer {
        fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            listener.set_nonblocking(true).unwrap();
            let db = Arc::new(Mutex::new(MockCloudDb::default()));
            let stop = Arc::new(AtomicBool::new(false));
            let db_bg = db.clone();
            let stop_bg = stop.clone();
            let handle = std::thread::spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                            handle_cloud_conn(&mut stream, &db_bg);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url: format!("http://127.0.0.1:{port}"),
                db,
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockCloudServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn handle_cloud_conn(stream: &mut TcpStream, db: &Arc<Mutex<MockCloudDb>>) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let mut content_len = 0usize;
        let mut auth = String::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                let kl = k.trim().to_ascii_lowercase();
                let vt = v.trim().to_string();
                if kl == "content-length" {
                    content_len = vt.parse().unwrap_or(0);
                } else if kl == "authorization" {
                    auth = vt;
                }
            }
        }
        let mut body = vec![0u8; content_len];
        if content_len > 0 {
            let _ = reader.read_exact(&mut body);
        }
        if auth != "Bearer iea_test" {
            write_resp(stream, "401 Unauthorized", "application/json", br#"{"error":"invalid_token"}"#);
            return;
        }

        let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        let mut state = db.lock().unwrap();

        if method == "GET" && path == "/v1/cloud/manifest" {
            let group = query.strip_prefix("group=").unwrap_or("ie2-eu");
            let list: Vec<_> = state
                .saves
                .iter()
                .filter(|s| s.group == group)
                .map(MockCloudDb::save_json)
                .collect();
            let used: usize = state.blobs.values().map(|b| b.len()).sum();
            let resp = serde_json::json!({
                "group": group,
                "saves": list,
                "usage": { "bytes": used, "quota_bytes": 25_000_000 },
                "policy": {
                    "paused": state.paused,
                    "min_launcher_version": "0.1.32",
                    "min_upload_interval_secs": 120,
                    "max_upload_bytes": 131072,
                    "max_saves_per_group": 3,
                    "quota_bytes": 25_000_000
                }
            });
            write_resp(stream, "200 OK", "application/json", resp.to_string().as_bytes());
        } else if method == "POST" && path == "/v1/cloud/saves" {
            let req: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let group = req["group"].as_str().unwrap_or("ie2-eu").to_string();
            let count = state.saves.iter().filter(|s| s.group == group).count();
            if count >= 3 {
                write_resp(stream, "409 Conflict", "application/json", br#"{"error":"save_limit","max":3}"#);
                return;
            }
            state.next_save += 1;
            let id = format!("save-{}", state.next_save);
            let label = req["label"].as_str().unwrap_or("").to_string();
            state.saves.push(MockSave {
                id: id.clone(),
                group: group.clone(),
                label: label.clone(),
                modified: false,
                imported: false,
                head: None,
                versions: Vec::new(),
            });
            let resp = serde_json::json!({ "id": id, "group": group, "label": label });
            write_resp(stream, "201 Created", "application/json", resp.to_string().as_bytes());
        } else if let Some(sha) = path.strip_prefix("/v1/cloud/blobs/") {
            let kind = query.strip_prefix("kind=").unwrap_or("sav").to_string();
            if method == "PUT" {
                if sha256_hex(&body) != sha {
                    write_resp(stream, "422 Unprocessable Entity", "application/json", br#"{"error":"sha256_mismatch"}"#);
                    return;
                }
                state.blobs.insert((kind, sha.to_string()), body);
                write_resp(stream, "201 Created", "application/json", br#"{"status":"stored"}"#);
            } else if method == "GET" {
                if let Some(raw) = state.blobs.get(&(kind, sha.to_string())) {
                    write_resp(stream, "200 OK", "application/octet-stream", raw);
                } else {
                    write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
                }
            }
        } else if let Some(rest) = path.strip_prefix("/v1/cloud/saves/") {
            if let Some(save_id) = rest.strip_suffix("/versions") {
                if method == "POST" {
                    let req: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let next_ver = state.next_ver + 1;
                    let Some(save) = state.saves.iter_mut().find(|s| s.id == save_id) else {
                        write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
                        return;
                    };
                    let base = req["base_version"].as_str().map(String::from);
                    let cur_head_id = save.head.as_ref().map(|h| h.id.clone());
                    let is_conflict = base != cur_head_id;
                    let allow_conflict = req["conflict"].as_bool().unwrap_or(false);
                    if is_conflict && !allow_conflict {
                        let resp = serde_json::json!({
                            "error": "conflict",
                            "head": save.head.as_ref().map(MockCloudDb::ver_json),
                        });
                        write_resp(stream, "409 Conflict", "application/json", resp.to_string().as_bytes());
                        return;
                    }
                    let modified = req["modified"].as_bool().unwrap_or(false) || save.modified;
                    let imported = req["imported"].as_bool().unwrap_or(false) || save.imported;
                    save.modified = modified;
                    save.imported = imported;
                    let seq = save.versions.len() as i32 + 1;
                    let ver = MockVersion {
                        id: format!("ver-{next_ver}"),
                        save_id: save.id.clone(),
                        seq,
                        kind: if is_conflict { "conflict".into() } else { "normal".into() },
                        sav_sha256: req["sav_sha256"].as_str().unwrap().to_string(),
                        achievements_sha256: req["achievements_sha256"].as_str().map(String::from),
                        label_sha256: req["label_sha256"].as_str().map(String::from),
                        modified,
                        imported,
                        created_at: format!("2026-12-15T10:{seq:02}:00Z"),
                    };
                    save.versions.push(ver.clone());
                    if !is_conflict {
                        save.head = Some(ver.clone());
                    }
                    state.next_ver = next_ver;
                    let resp = serde_json::json!({
                        "version": MockCloudDb::ver_json(&ver),
                        "is_head": !is_conflict
                    });
                    write_resp(stream, "201 Created", "application/json", resp.to_string().as_bytes());
                }
            } else if method == "GET" {
                if let Some(save) = state.saves.iter().find(|s| s.id == rest) {
                    write_resp(stream, "200 OK", "application/json", MockCloudDb::save_json(save).to_string().as_bytes());
                } else {
                    write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
                }
            } else if method == "DELETE" {
                state.saves.retain(|s| s.id != rest);
                write_resp(stream, "204 No Content", "text/plain", b"");
            }
        } else {
            write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
        }
    }

    fn write_resp(stream: &mut TcpStream, status: &str, ct: &str, body: &[u8]) {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body);
        let _ = stream.flush();
    }

    fn seed_session(dir: &Path, url: &str) {
        save_session(
            dir,
            &StoredSession {
                server_url: url.to_string(),
                access_token: "iea_test".into(),
                refresh_token: "ier_test".into(),
                expires_at: crate::account::now_secs() + 3600,
                device_id: "dev-1".into(),
                cached_profile: None,
            },
        )
        .unwrap();
    }

    #[test]
    fn unconfigured_overview_does_zero_network() {
        let dir = tmp_dir("unconfigured");
        let ov = cloud_overview(&dir, None, Some("ie2-eu")).unwrap();
        assert!(!ov.configured && !ov.signed_in && ov.saves.is_empty());
        assert!(!sync_state_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_download_three_save_limit_and_sticky_marks() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("pc1");
        let pc2 = tmp_dir("pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        // Create 4 local saves on PC1; mark save 1 as modified + imported.
        for i in 1..=4u8 {
            let p = pc1.join("saves").join(format!("mark-{i}.sav"));
            std::fs::write(&p, make_save(i + 1, &format!("MARK{i}"))).unwrap();
        }
        std::fs::write(pc1.join("saves/mark-1.achievements.json"), br#"{"ch1":true}"#).unwrap();
        saves::mark_modified(&pc1.join("saves/mark-1.sav")).unwrap();
        saves::mark_imported(&pc1.join("saves/mark-1.sav")).unwrap();

        // First 3 saves upload cleanly; 4th hits the 3-save-per-game cap.
        let r1 = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
        assert_eq!(r1.status, "uploaded");
        // Pushing unchanged save again is a no-op ("up_to_date").
        let r1_again = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
        assert_eq!(r1_again.status, "up_to_date");

        assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-2.sav").unwrap().status, "uploaded");
        assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-3.sav").unwrap().status, "uploaded");
        let err4 = push_save(&pc1, &srv.url, "ie2-eu", "mark-4.sav").unwrap_err();
        assert!(err4.contains("cloud.errors.saveLimit"));

        // Pull save 1 onto PC2: permanent modified + imported marks and achievements MUST arrive!
        let pulled = pull_save(&pc2, &srv.url, "ie2-eu", &r1.save_id).unwrap();
        assert_eq!(pulled.status, "downloaded");
        let pc2_sav = pc2.join("saves").join(&pulled.local_id);
        assert!(pc2_sav.is_file());
        assert_eq!(
            std::fs::read(pc2_sav.with_extension("achievements.json")).unwrap(),
            br#"{"ch1":true}"#
        );
        assert_eq!(
            saves::read_marks(&pc2_sav),
            saves::Marks { modified: true, imported: true }
        );

        // Deleting one remote slot frees a slot without deleting PC1's local file.
        delete_remote_save(&pc1, &srv.url, &r1.save_id).unwrap();
        assert!(pc1.join("saves/mark-1.sav").is_file());
        assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-4.sav").unwrap().status, "uploaded");

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }

    #[test]
    fn three_way_conflict_detection_and_all_three_resolutions_with_backups() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("conf-pc1");
        let pc2 = tmp_dir("conf-pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        // Base save v1 synced across PC1 and PC2.
        let v1 = make_save(3, "MARK");
        std::fs::write(pc1.join("saves/mark-1.sav"), &v1).unwrap();
        let up1 = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
        let pulled = pull_save(&pc2, &srv.url, "ie2-eu", &up1.save_id).unwrap();
        let pc2_id = pulled.local_id;

        // Diverge BOTH PCs: PC1 advances to ch 6 and pushes (with modified mark); PC2 advances to ch 7 locally.
        let v_pc1 = make_save(6, "MARK");
        std::fs::write(pc1.join("saves/mark-1.sav"), &v_pc1).unwrap();
        saves::mark_modified(&pc1.join("saves/mark-1.sav")).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap().status, "uploaded");

        let v_pc2 = make_save(7, "MARK");
        std::fs::write(pc2.join("saves").join(&pc2_id), &v_pc2).unwrap();

        // PC2 detects explicit 3-way conflict on both overview and push/pull — NEVER silently overwrites!
        let ov = cloud_overview(&pc2, Some(&srv.url), Some("ie2-eu")).unwrap();
        assert_eq!(ov.conflicts.len(), 1);
        let conflict = ov.conflicts[0].clone();
        assert_eq!(conflict.local_sha256, sha256_hex(&v_pc2));
        assert_eq!(conflict.remote_sha256, sha256_hex(&v_pc1));
        assert!(conflict.remote_marks.modified);
        assert_eq!(push_save(&pc2, &srv.url, "ie2-eu", &pc2_id).unwrap().status, "conflict");
        assert_eq!(pull_save(&pc2, &srv.url, "ie2-eu", &up1.save_id).unwrap().status, "conflict");
        assert_eq!(std::fs::read(pc2.join("saves").join(&pc2_id)).unwrap(), v_pc2);

        // Resolution A: keep_both -> duplicates local save, backs up local, downloads remote, preserves sticky marks!
        let res_both = resolve_conflict(&pc2, &srv.url, &conflict, ConflictChoice::KeepBoth).unwrap();
        let copy_id = res_both.kept_copy_id.expect("keep_both must keep local copy");
        assert!(res_both.backup_id.is_some(), "keep_both must create safety backup before overwrite");
        assert_eq!(std::fs::read(pc2.join("saves").join(&copy_id)).unwrap(), v_pc2);
        assert_eq!(std::fs::read(pc2.join("saves").join(&pc2_id)).unwrap(), v_pc1);
        assert!(saves::read_marks(&pc2.join("saves").join(&pc2_id)).modified);

        // Diverge again to test Resolution B: keep_local -> pushes local on top of remote head while preserving sticky marks.
        let v_pc1_b = make_save(8, "MARK");
        std::fs::write(pc1.join("saves/mark-1.sav"), &v_pc1_b).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap().status, "uploaded");
        let v_pc2_b = make_save(9, "MARK");
        std::fs::write(pc2.join("saves").join(&pc2_id), &v_pc2_b).unwrap();
        let c2 = cloud_overview(&pc2, Some(&srv.url), Some("ie2-eu")).unwrap().conflicts[0].clone();
        let res_local = resolve_conflict(&pc2, &srv.url, &c2, ConflictChoice::KeepLocal).unwrap();
        assert_eq!(res_local.strategy, ConflictChoice::KeepLocal);
        assert!(cloud_overview(&pc2, Some(&srv.url), Some("ie2-eu")).unwrap().conflicts.is_empty());

        // Diverge again on PC1 to test Resolution C: keep_remote -> backs up local and pulls PC2's v_pc2_b.
        let v_pc1_c = make_save(10, "MARK");
        std::fs::write(pc1.join("saves/mark-1.sav"), &v_pc1_c).unwrap();
        let c3 = cloud_overview(&pc1, Some(&srv.url), Some("ie2-eu")).unwrap().conflicts[0].clone();
        let res_remote = resolve_conflict(&pc1, &srv.url, &c3, ConflictChoice::KeepRemote).unwrap();
        assert_eq!(res_remote.strategy, ConflictChoice::KeepRemote);
        assert!(res_remote.backup_id.is_some(), "keep_remote must create safety backup before overwrite");
        assert_eq!(std::fs::read(pc1.join("saves/mark-1.sav")).unwrap(), v_pc2_b);
        assert!(!backups::list(&pc1.join("backups"), "mark-1.sav").is_empty());
        // Verify conflict snapshot was preserved in cloud history too.
        assert!(srv.db.lock().unwrap().saves[0].versions.iter().any(|v| v.kind == "conflict"));

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }

    #[test]
    fn group_mapping_excludes_jp_and_3ds() {
        assert_eq!(group_for_save_code("BEEF"), Some("ie2-eu"));
        assert_eq!(group_for_save_code("BEBF"), Some("ie2-eu"));
        assert_eq!(group_for_save_code("BEEP"), Some("ie2-eu"));
        assert_eq!(group_for_save_code("BEBP"), Some("ie2-eu"));
        assert_eq!(group_for_save_code("YEEF"), Some("ie1-eu"));
        assert_eq!(group_for_save_code("YEEP"), Some("ie1-eu"));
        assert_eq!(group_for_save_code("YEEI"), Some("ie1-eu"));
        assert_eq!(group_for_save_code("YEEJ"), None);
        assert_eq!(group_for_version(cartridge::version_of("AXGP").unwrap()), None);
    }

    #[test]
    fn sync_all_pulls_pushes_and_keeps_conflicts_untouched() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("syncall-pc1");
        let pc2 = tmp_dir("syncall-pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        // Save A on PC1 -> upload -> sync_all on PC2 pulls it cleanly.
        std::fs::write(pc1.join("saves/mark-1.sav"), make_save(2, "MARK")).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap().status, "uploaded");

        let s1 = sync_all(&pc2, &srv.url, "ie2-eu").unwrap();
        assert_eq!((s1.pushed, s1.pulled, s1.conflicts.len()), (0, 1, 0));
        let pc2_id = s1.overview.saves[0].local_id.clone().unwrap();

        // Advance locally on PC2 only -> sync_all pushes it cleanly.
        let v2 = make_save(4, "MARK");
        std::fs::write(pc2.join("saves").join(&pc2_id), &v2).unwrap();
        let s2 = sync_all(&pc2, &srv.url, "ie2-eu").unwrap();
        assert_eq!((s2.pushed, s2.pulled, s2.conflicts.len()), (1, 0, 0));

        // Now modify locally on PC1 too (without pulling v2 first) -> sync_all surfaces conflict without overwriting.
        let v_conflict = make_save(5, "MARK");
        std::fs::write(pc1.join("saves/mark-1.sav"), &v_conflict).unwrap();
        let s3 = sync_all(&pc1, &srv.url, "ie2-eu").unwrap();
        assert_eq!((s3.pushed, s3.pulled, s3.conflicts.len()), (0, 0, 1));
        assert_eq!(std::fs::read(pc1.join("saves/mark-1.sav")).unwrap(), v_conflict);

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }

    #[test]
    fn rejects_bad_checksum_and_traversal() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("sec-pc1");
        let pc2 = tmp_dir("sec-pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        assert!(push_save(&pc1, &srv.url, "ie2-eu", "../account.json").is_err());
        assert!(delete_remote_save(&pc1, &srv.url, "../evil").is_err());

        // Upload valid save, then corrupt the stored blob bytes on the mock server to verify client SHA-256 check.
        let original = make_save(3, "MARK");
        std::fs::write(pc1.join("saves/mark-1.sav"), &original).unwrap();
        let up = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
        let sha = sha256_hex(&original);
        {
            let mut db = srv.db.lock().unwrap();
            let blob = db.blobs.get_mut(&("sav".to_string(), sha)).unwrap();
            blob[0] ^= 0xFF;
        }
        let err = pull_save(&pc2, &srv.url, "ie2-eu", &up.save_id).unwrap_err();
        assert!(err.contains("cloud.errors.checksumMismatch"));
        assert!(saves::list(&pc2.join("saves")).is_empty());

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }
}
