//! Cloud solo saves synchronisation engine (decision 0011; server contract: `ie-recomp-server`).
//!
//! Guarantees:
//! - Strictly solo saves (`ie2-eu`, `ie1-eu`, `ie3-eu`); online multiplayer saves live in a
//!   separate schema and are never touched here.
//! - Maximum 3 synced saves per game group.
//! - Permanent `modified` and `imported` marks (`saves::read_marks` / `saves::write_marks`) are
//!   monotonic: once set locally or remotely, they are propagated and never cleared.
//! - Never silently overwrites: every local overwrite creates a safety copy via
//!   `backups::backup_save` (DS) or `backups::backup_dir` (3DS) first, and any 3-way divergence
//!   returns an explicit `SyncConflict` so the player chooses `keep_local`, `keep_remote`, or
//!   `keep_both`.

use crate::account::{
    api_err, api_err_with, authed_send, map_http_error, now_ms, parse_server_error, sha256_hex, valid_path_id,
};
use crate::{backups, cartridge, saves};
use reqwest::header::{CONTENT_TYPE, ETAG, RETRY_AFTER};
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
const IE3_EXTRA_SIZE: u32 = 0xA208;
const IE3_CANONICAL_STEMS: [&str; 6] = [
    "ie3ogre",
    "ie3bomb",
    "ie3spark",
    "ie3ogre-esit",
    "ie3bomb-esit",
    "ie3spark-esit",
];

fn is_3ds_group(group: &str) -> bool {
    group == "ie3-eu"
}

/// Cloud save group for a cartridge version (`ie2-eu`, `ie1-eu`, or `ie3-eu`).
/// Japanese builds (`YEEJ`, JP IE2/IE3) are excluded (decision 0011).
pub fn group_for_version(v: &cartridge::Version) -> Option<&'static str> {
    if v.is_3ds() {
        if v.game == "ie3" && v.region != "JP" && !v.code.ends_with('J') {
            return Some("ie3-eu");
        }
        return None;
    }
    match v.saves {
        "ie2" => Some("ie2-eu"),
        "ie1" => Some("ie1-eu"),
        _ => None,
    }
}

/// Cloud save group for a save's game code (`BEEF`, `BEBF`, `BEEP`, `BEBP`,
/// `BEES`, `BEBS`, `BEEI`, `BEBI`, `YEEF`, `YEEP`, `YEEI`, `YEES`…, EU 3DS
/// `AXGP`, `AXGZ`, `AXBP`, `AXBZ`, `AXSP`, `AXSZ`, or synthetic 3DS summary
/// code `"IE3"`).
/// Matches `ie-recomp-server`'s `ie-save`: European IE2 -> `ie2-eu`,
/// European IE1 -> `ie1-eu`, European IE3 3DS -> `ie3-eu`; Japanese (`YEEJ`,
/// `BEEJ`, `BEBJ`, `AXGJ`, `BOEJ`) and malformed codes return `None`.
pub fn group_for_save_code(code: &str) -> Option<&'static str> {
    if code == "IE3" {
        return Some("ie3-eu");
    }
    let bytes = code.as_bytes();
    if bytes.len() != 4 || !bytes.iter().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let v = cartridge::version_of_save(code)?;
    if v.is_3ds() && v.code != code {
        return None;
    }
    group_for_version(v)
}

fn valid_group(group: &str) -> bool {
    matches!(group, "ie2-eu" | "ie1-eu" | "ie3-eu")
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
    /// Local entry inside `<data>/saves/`: filename for DS (e.g. `mark-1.sav`) or edition folder
    /// stem for 3DS (e.g. `ie3ogre`).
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

// ---------- local file inspection & 3DS folder helpers ----------

fn ie3_version_for_stem(stem: &str) -> Option<&'static cartridge::Version> {
    cartridge::versions()
        .iter()
        .find(|v| v.is_3ds() && v.game == "ie3" && v.stem == stem)
}

fn ie3_preferred_filename_for_stem(stem: &str) -> Option<&'static str> {
    if let Some(v) = ie3_version_for_stem(stem) {
        return saves::ie3_save_filename(v.code);
    }
    let lower = stem.to_ascii_lowercase();
    if lower.starts_with("ie3ogre") {
        Some("ina3O_save.dat")
    } else if lower.starts_with("ie3bomb") {
        Some("ina3B_save.dat")
    } else if lower.starts_with("ie3spark") {
        Some("ina3S_save.dat")
    } else {
        None
    }
}

fn ie3_target_filename(folder: &Path, local_id: &str) -> &'static str {
    if let Some(preferred) = ie3_preferred_filename_for_stem(local_id) {
        return preferred;
    }
    for candidate in ["ina3O_save.dat", "ina3B_save.dat", "ina3S_save.dat"] {
        if folder
            .join("save")
            .join(candidate)
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file())
        {
            return candidate;
        }
    }
    "ina3O_save.dat"
}

/// Locates an IE3 3DS `ina3{O,B,S}_save.dat` inside `<folder>/save/` (preferred) or `<folder>/`.
/// Never follows symlinks.
fn find_ie3_dat_file(folder: &Path, local_id: &str) -> Option<PathBuf> {
    if !folder.symlink_metadata().is_ok_and(|m| m.file_type().is_dir()) {
        return None;
    }
    let mut names: Vec<&str> = Vec::with_capacity(3);
    if let Some(preferred) = ie3_preferred_filename_for_stem(local_id) {
        names.push(preferred);
    }
    for fallback in ["ina3O_save.dat", "ina3B_save.dat", "ina3S_save.dat"] {
        if !names.contains(&fallback) {
            names.push(fallback);
        }
    }
    for dir in [folder.join("save"), folder.to_path_buf()] {
        for name in &names {
            let p = dir.join(name);
            if p.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
                return Some(p);
            }
        }
    }
    None
}

fn local_save_exists(group: &str, saves_dir: &Path, local_id: &str) -> bool {
    if !saves::valid_name(local_id) {
        return false;
    }
    if is_3ds_group(group) {
        find_ie3_dat_file(&saves_dir.join(local_id), local_id).is_some()
    } else {
        saves_dir
            .join(local_id)
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file())
    }
}

/// Removes console secure-value anti-tamper markers so the 3DS engine loads cloud-synced saves cleanly.
fn strip_3ds_secure_values(folder: &Path) {
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("save_secure_value_")
                && entry.file_type().is_ok_and(|ft| ft.is_file())
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn backup_local_save(
    group: &str,
    backups_dir: &Path,
    saves_dir: &Path,
    local_id: &str,
) -> Result<Option<String>, String> {
    if !saves::valid_name(local_id) {
        return Err(api_err("cloud.errors.invalidLocalSave", "Invalid save file name"));
    }
    if is_3ds_group(group) {
        backups::backup_dir(backups_dir, saves_dir, local_id)
    } else {
        backups::backup_save(backups_dir, saves_dir, local_id)
    }
}

fn free_3ds_folder_name(saves_dir: &Path, base: &str) -> String {
    (1..)
        .map(|n| format!("{base}-{n}"))
        .find(|name| !saves_dir.join(name).exists())
        .unwrap()
}

fn copy_regular_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let cur = if rel.as_os_str().is_empty() {
            from.to_path_buf()
        } else {
            from.join(&rel)
        };
        for entry in std::fs::read_dir(&cur)? {
            let entry = entry?;
            let ft = entry.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            let child_rel = rel.join(entry.file_name());
            if ft.is_dir() {
                std::fs::create_dir_all(to.join(&child_rel))?;
                stack.push(child_rel);
            } else if ft.is_file() {
                let dst = to.join(&child_rel);
                if let Some(parent) = dst.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(entry.path(), dst)?;
            }
        }
    }
    Ok(())
}

/// Duplicates a 3DS save folder (`saves/<stem>/` plus sibling marks and label) for `keep_both`.
fn duplicate_3ds_folder(saves_dir: &Path, local_id: &str) -> Result<String, String> {
    if !saves::valid_name(local_id) {
        return Err(api_err("cloud.errors.invalidLocalSave", "Invalid save file name"));
    }
    let from = saves_dir.join(local_id);
    if !from.symlink_metadata().is_ok_and(|m| m.file_type().is_dir()) {
        return Err(api_err("cloud.errors.invalidLocalSave", "Local 3DS save folder does not exist"));
    }
    let copy_id = free_3ds_folder_name(saves_dir, local_id);
    let to = saves_dir.join(&copy_id);
    copy_regular_tree(&from, &to).map_err(|e| {
        let _ = std::fs::remove_dir_all(&to);
        api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;
    let marks = saves::read_marks(&from);
    if !marks.is_empty() {
        let _ = saves::write_marks(&to, marks);
    }
    let lbl = from.with_extension("label.json");
    if lbl.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
        let _ = std::fs::copy(&lbl, to.with_extension("label.json"));
    }
    Ok(copy_id)
}

fn duplicate_local_save(group: &str, saves_dir: &Path, local_id: &str) -> Result<String, String> {
    if is_3ds_group(group) {
        duplicate_3ds_folder(saves_dir, local_id)
    } else {
        saves::duplicate(saves_dir, local_id)
    }
}

fn is_3ds_edition_installed(data_dir: &Path, stem: &str) -> bool {
    let cart_dir = data_dir.join("cartridge");
    data_dir.join(format!("{stem}.ini")).is_file()
        || cart_dir.join(format!("{stem}.3ds")).is_file()
        || cart_dir.join(format!("{stem}.3ds.path")).is_file()
}

fn choose_3ds_local_id(
    data_dir: &Path,
    saves_dir: &Path,
    state: &SyncState,
    remote: &RemoteSave,
    preferred: Option<&str>,
) -> String {
    let is_unlinked = |stem: &str| {
        state
            .link_for_local(&remote.group, stem)
            .is_none_or(|l| l.remote_id == remote.id)
    };
    if let Some(stem) = preferred.filter(|s| saves::valid_name(s) && ie3_version_for_stem(s).is_some()) {
        if is_unlinked(stem) {
            return stem.to_string();
        }
    }
    let trimmed_label = remote.label.trim();
    if ie3_version_for_stem(trimmed_label).is_some() && is_unlinked(trimmed_label) {
        return trimmed_label.to_string();
    }
    if let Some(&stem) = IE3_CANONICAL_STEMS
        .iter()
        .find(|&&s| is_3ds_edition_installed(data_dir, s) && is_unlinked(s))
    {
        return stem.to_string();
    }
    if let Some(&stem) = IE3_CANONICAL_STEMS.iter().find(|&&s| is_unlinked(s)) {
        return stem.to_string();
    }
    free_3ds_folder_name(saves_dir, preferred.unwrap_or("ie3ogre"))
}

/// Validates IE3 3DS container flags and extra block size to match `ie-recomp-server`'s `ie-save::ie3`.
fn validate_ie3_cloud_container(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() != saves::SAVE_SIZE {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "bad_size".into())],
            "Only 64 KiB save files can be synced to the cloud",
        ));
    }
    let has_extra = bytes[0x25];
    if has_extra > 1 {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "bad_container".into())],
            "This save cannot be synced (invalid container flags)",
        ));
    }
    if has_extra == 1 {
        let extra_size = u32::from_le_bytes([bytes[0x98], bytes[0x99], bytes[0x9A], bytes[0x9B]]);
        if extra_size != 0 && extra_size != IE3_EXTRA_SIZE {
            return Err(api_err_with(
                "cloud.errors.invalidFile",
                &[("detail", "bad_container".into())],
                "This save cannot be synced (invalid extra block size)",
            ));
        }
    }
    Ok(())
}

fn read_regular_file_if_present(path: &Path) -> Option<Vec<u8>> {
    if !path.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
        return None;
    }
    std::fs::read(path).ok()
}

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

fn read_local_bundle(group: &str, saves_dir: &Path, local_id: &str) -> Result<LocalSaveBundle, String> {
    if !saves::valid_name(local_id) {
        return Err(api_err("cloud.errors.invalidLocalSave", "Invalid save file name"));
    }
    let (dat_path, marks_target, ach_path, label_path) = if is_3ds_group(group) {
        let folder = saves_dir.join(local_id);
        let dat = find_ie3_dat_file(&folder, local_id).ok_or_else(|| {
            api_err_with(
                "cloud.errors.readFailed",
                &[("detail", "not_found".into())],
                "Could not find an IE3 3DS save file in this edition folder",
            )
        })?;
        let ach = folder.join("achievements.json");
        let lbl = folder.with_extension("label.json");
        (dat, folder, ach, lbl)
    } else {
        let path = saves_dir.join(local_id);
        if !path.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
            return Err(api_err_with(
                "cloud.errors.readFailed",
                &[("detail", "not_found".into())],
                "Could not read local save file",
            ));
        }
        let ach = path.with_extension("achievements.json");
        let lbl = path.with_extension("label.json");
        (path.clone(), path, ach, lbl)
    };

    let sav_bytes = std::fs::read(&dat_path).map_err(|e| {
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
            "Only 64 KiB save files can be synced to the cloud",
        ));
    }
    if is_3ds_group(group) && sav_bytes.iter().all(|&b| b == 0) {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "never_saved".into())],
            "This save cannot be synced (empty or invalid checksum)",
        ));
    }
    let summary = saves::read(&sav_bytes);
    if !summary.valid || summary.empty || summary.unknown {
        let detail = if summary.valid && summary.empty && !summary.unknown {
            "never_saved"
        } else {
            "invalid_save"
        };
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", detail.into())],
            "This save cannot be synced (empty or invalid checksum)",
        ));
    }
    if summary.code == "IE3" {
        validate_ie3_cloud_container(&sav_bytes)?;
    }
    let mtime_ms = std::fs::metadata(&dat_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let marks = saves::read_marks(&marks_target);
    let sav_sha256 = sha256_hex(&sav_bytes);

    let achievements = read_regular_file_if_present(&ach_path)
        .filter(|b| !b.is_empty() && b.len() <= MAX_ACHIEVEMENTS_BYTES)
        .filter(|b| serde_json::from_slice::<serde_json::Value>(b).is_ok_and(|v| v.is_object()))
        .map(|b| {
            let h = sha256_hex(&b);
            (b, h)
        });

    let mut label_name = None;
    let label = read_regular_file_if_present(&label_path)
        .filter(|b| !b.is_empty() && b.len() <= MAX_LABEL_BYTES)
        .and_then(|b| {
            let parsed: saves::Label = serde_json::from_slice(&b).ok()?;
            if let Some(ref name) = parsed.name {
                if name.chars().count() > 40 || name.chars().any(char::is_control) {
                    return None;
                }
            }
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

fn read_local_sha_and_meta(
    group: &str,
    saves_dir: &Path,
    local_id: &str,
) -> Option<(String, u64, saves::Summary, saves::Marks)> {
    if !saves::valid_name(local_id) {
        return None;
    }
    let (dat_path, marks_target) = if is_3ds_group(group) {
        let folder = saves_dir.join(local_id);
        let dat = find_ie3_dat_file(&folder, local_id)?;
        (dat, folder)
    } else {
        let path = saves_dir.join(local_id);
        if !path.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
            return None;
        }
        (path.clone(), path)
    };
    let bytes = std::fs::read(&dat_path).ok()?;
    let sha = sha256_hex(&bytes);
    let summary = saves::read(&bytes);
    let mtime_ms = std::fs::metadata(&dat_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let marks = saves::read_marks(&marks_target);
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
        return Err(api_err(
            "cloud.errors.unsupportedGame",
            "Cloud saves are available for European IE1, IE2, and IE3 saves",
        ));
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

/// The local side of a conflict: which save, its hash, time, summary and marks.
struct LocalSide<'a> {
    id: &'a str,
    sha: String,
    mtime: u64,
    summary: Option<ConflictSummary>,
    marks: saves::Marks,
}

fn build_conflict(
    group: &str,
    save_id: &str,
    local: LocalSide<'_>,
    remote_marks: saves::Marks,
    head: &CloudVersion,
) -> SyncConflict {
    let LocalSide { id: local_id, sha: local_sha, mtime: local_mtime, summary: local_summary, marks: local_marks } = local;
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
        read_local_sha_and_meta(&remote.group, saves_dir, &link.local_id)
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
                LocalSide {
                    id: &link.local_id,
                    sha: local_sha,
                    mtime: local_mtime,
                    summary: (local_summary.valid && !local_summary.empty && !local_summary.unknown)
                        .then(|| ConflictSummary::from_local(&local_summary)),
                    marks: local_marks,
                },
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

/// Returns the complete cloud sync overview for a game group (`ie2-eu`, `ie1-eu`, `ie3-eu`),
/// or an empty unconfigured status with ZERO network calls when `base_url` is `None`.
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
        let link = state
            .link_for_remote(&remote.id)
            .filter(|l| local_save_exists(&remote.group, saves_dir, &l.local_id));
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
        return Err(api_err(
            "cloud.errors.unsupportedGame",
            "Cloud saves are available for European IE1, IE2, and IE3 saves",
        ));
    }
    let saves_dir = data_dir.join("saves");
    let bundle = read_local_bundle(group, &saves_dir, local_id)?;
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
                    LocalSide {
                        id: local_id,
                        sha: bundle.sav_sha256,
                        mtime: bundle.mtime_ms,
                        summary: Some(ConflictSummary::from_local(&bundle.summary)),
                        marks: bundle.marks,
                    },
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
            .or_else(|| (!bundle.summary.player.is_empty()).then_some(bundle.summary.player.as_str()))
            .or_else(|| is_3ds_group(group).then_some(local_id));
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
                LocalSide {
                    id: local_id,
                    sha: bundle.sav_sha256,
                    mtime: bundle.mtime_ms,
                    summary: Some(ConflictSummary::from_local(&bundle.summary)),
                    marks: bundle.marks,
                },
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

/// Downloads a remote cloud save into `<data>/saves/`, backing up any existing local save first
/// and returning an explicit `SyncConflict` if both sides diverged.
pub fn pull_save(
    data_dir: &Path,
    base_url: &str,
    group: &str,
    remote_id: &str,
) -> Result<PullResult, String> {
    pull_save_for(data_dir, base_url, group, remote_id, None)
}

/// Same as [`pull_save`], optionally targeting a specific 3DS edition folder stem (e.g. `"ie3bomb"`)
/// when pulling an unlinked `"ie3-eu"` cloud save onto a device.
pub fn pull_save_for(
    data_dir: &Path,
    base_url: &str,
    group: &str,
    remote_id: &str,
    preferred_local_id: Option<&str>,
) -> Result<PullResult, String> {
    if !valid_group(group) {
        return Err(api_err(
            "cloud.errors.unsupportedGame",
            "Cloud saves are available for European IE1, IE2, and IE3 saves",
        ));
    }
    let remote = get_remote_save(data_dir, base_url, remote_id)?;
    if remote.group != group {
        return Err(api_err("cloud.errors.wrongGroup", "This save belongs to another game group"));
    }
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
        if local_save_exists(group, &saves_dir, &link.local_id) {
            if let Some((local_sha, local_mtime, local_summary, local_marks)) =
                read_local_sha_and_meta(group, &saves_dir, &link.local_id)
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
                        LocalSide {
                            id: &link.local_id,
                            sha: local_sha,
                            mtime: local_mtime,
                            summary: (local_summary.valid && !local_summary.empty && !local_summary.unknown)
                                .then(|| ConflictSummary::from_local(&local_summary)),
                            marks: local_marks,
                        },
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
            let backup_id = backup_local_save(group, &backups_dir, &saves_dir, &link.local_id)?;
            download_head_into(group, data_dir, base_url, &saves_dir, &link.local_id, head, remote_marks)?;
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

    // Fresh download onto this device: download & verify first, then choose a local slot/folder.
    let sav_bytes = get_blob(data_dir, base_url, "sav", &head.sav_sha256)?;
    validate_downloaded_save(group, &sav_bytes)?;
    std::fs::create_dir_all(&saves_dir).map_err(|e| {
        api_err_with("cloud.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;

    let (local_id, backup_id) = if is_3ds_group(group) {
        let local_id = choose_3ds_local_id(data_dir, &saves_dir, &state, &remote, preferred_local_id);
        let backup_id = if saves_dir.join(&local_id).is_dir() {
            backups::backup_dir(&backups_dir, &saves_dir, &local_id)?
        } else {
            None
        };
        (local_id, backup_id)
    } else {
        let summary = saves::read(&sav_bytes);
        let base_hint = if !summary.player.is_empty() {
            saves::file_name_for(&summary.player)
        } else if !remote.label.is_empty() {
            saves::file_name_for(&remote.label)
        } else {
            "cloud".to_string()
        };
        (saves::free_name(&saves_dir, &base_hint), None)
    };

    write_downloaded_save_and_sidecars(
        group,
        data_dir,
        base_url,
        &saves_dir,
        &local_id,
        &sav_bytes,
        head,
        remote_marks,
    )?;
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
        backup_id,
        conflict: None,
    })
}

fn validate_downloaded_save(group: &str, sav_bytes: &[u8]) -> Result<(), String> {
    if sav_bytes.len() != saves::SAVE_SIZE {
        return Err(api_err_with(
            "cloud.errors.invalidFile",
            &[("detail", "bad_size".into())],
            "Downloaded cloud save has unexpected size",
        ));
    }
    if is_3ds_group(group) {
        let summary = saves::read_ie3(sav_bytes);
        if !summary.valid || summary.empty || summary.unknown {
            return Err(api_err_with(
                "cloud.errors.invalidFile",
                &[("detail", "invalid_save".into())],
                "Downloaded IE3 3DS cloud save is empty or invalid",
            ));
        }
        validate_ie3_cloud_container(sav_bytes)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_downloaded_save_and_sidecars(
    group: &str,
    data_dir: &Path,
    base_url: &str,
    saves_dir: &Path,
    local_id: &str,
    sav_bytes: &[u8],
    head: &CloudVersion,
    remote_marks: saves::Marks,
) -> Result<(), String> {
    if is_3ds_group(group) {
        let folder = saves_dir.join(local_id);
        let filename = ie3_target_filename(&folder, local_id);
        let target_dat = folder.join("save").join(filename);
        atomic_write(&target_dat, sav_bytes)?;
        // Strip stale 3DS secure values so the engine loads the cloud-synced save without rejection.
        strip_3ds_secure_values(&folder);
        if let Some(ach_sha) = &head.achievements_sha256 {
            let bytes = get_blob(data_dir, base_url, "achievements", ach_sha)?;
            atomic_write(&folder.join("achievements.json"), &bytes)?;
        }
        if let Some(lbl_sha) = &head.label_sha256 {
            let bytes = get_blob(data_dir, base_url, "label", lbl_sha)?;
            atomic_write(&folder.with_extension("label.json"), &bytes)?;
        }
        // Permanent marks are monotonic: never clear existing local marks when pulling remote.
        if !remote_marks.is_empty() {
            saves::write_marks(&folder, remote_marks)?;
        }
        return Ok(());
    }
    let target = saves_dir.join(local_id);
    atomic_write(&target, sav_bytes)?;
    write_sidecar_blobs(data_dir, base_url, &target, head)?;
    // Permanent marks are monotonic: never clear existing local marks when pulling remote.
    if !remote_marks.is_empty() {
        saves::write_marks(&target, remote_marks)?;
    }
    Ok(())
}

fn download_head_into(
    group: &str,
    data_dir: &Path,
    base_url: &str,
    saves_dir: &Path,
    local_id: &str,
    head: &CloudVersion,
    remote_marks: saves::Marks,
) -> Result<(), String> {
    let sav_bytes = get_blob(data_dir, base_url, "sav", &head.sav_sha256)?;
    validate_downloaded_save(group, &sav_bytes)?;
    write_downloaded_save_and_sidecars(
        group,
        data_dir,
        base_url,
        saves_dir,
        local_id,
        &sav_bytes,
        head,
        remote_marks,
    )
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
    if !valid_group(&conflict.group) {
        return Err(api_err(
            "cloud.errors.unsupportedGame",
            "Cloud saves are available for European IE1, IE2, and IE3 saves",
        ));
    }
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
            let bundle = read_local_bundle(&conflict.group, &saves_dir, &conflict.local_id)?;
            if group_for_save_code(&bundle.summary.code) != Some(conflict.group.as_str()) {
                return Err(api_err("cloud.errors.wrongGroup", "This save belongs to another game group"));
            }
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
            let backup_id = backup_local_save(&conflict.group, &backups_dir, &saves_dir, &conflict.local_id)?;
            let remote = get_remote_save(data_dir, base_url, &conflict.save_id)?;
            let head = remote
                .head
                .as_ref()
                .ok_or_else(|| api_err("cloud.errors.emptyRemote", "This cloud save has no uploaded version"))?;
            let merged_marks = conflict.local_marks.merge(saves::Marks {
                modified: remote.modified || head.modified,
                imported: remote.imported || head.imported,
            });
            download_head_into(&conflict.group, data_dir, base_url, &saves_dir, &conflict.local_id, head, merged_marks)?;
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
            let kept_copy_id = duplicate_local_save(&conflict.group, &saves_dir, &conflict.local_id)?;
            // 2. Preserve local snapshot in cloud history (best-effort) and create local safety backup.
            preserve_local_conflict_snapshot(data_dir, base_url, &saves_dir, &state, conflict);
            let backup_id = backup_local_save(&conflict.group, &backups_dir, &saves_dir, &conflict.local_id)?;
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
            download_head_into(&conflict.group, data_dir, base_url, &saves_dir, &conflict.local_id, head, remote_marks)?;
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
    let Ok(bundle) = read_local_bundle(&conflict.group, saves_dir, &conflict.local_id) else {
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
    sync_all_for(data_dir, base_url, group, None)
}

/// Same as [`sync_all`], optionally preferring a 3DS edition folder stem when pulling unlinked
/// `"ie3-eu"` cloud saves.
pub fn sync_all_for(
    data_dir: &Path,
    base_url: &str,
    group: &str,
    preferred_local_id: Option<&str>,
) -> Result<SyncAllResult, String> {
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
            "remote_ahead" | "remote_only"
                if item.head_version_id.is_some() => {
                    let res = pull_save_for(data_dir, base_url, group, &item.id, preferred_local_id)?;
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

    fn make_ie3_save(slot_active: u8, has_extra: bool, chapter: u8, player_ascii: &str) -> Vec<u8> {
        let mut d = vec![0u8; saves::SAVE_SIZE];
        d[0x04..0x14].copy_from_slice(b"INAZUMA_ELEVEN3\0");
        d[0x14..0x18].copy_from_slice(&1u32.to_le_bytes()); // save_counter
        d[0x18..0x1C].copy_from_slice(&0x24u32.to_le_bytes()); // schema_version
        d[0x1C..0x20].copy_from_slice(&0x40u32.to_le_bytes()); // record_offset
        d[0x24] = slot_active;
        d[0x25] = u8::from(has_extra);
        let hcrc = crc32fast::hash(&d[0x04..0x40]);
        d[0x00..0x04].copy_from_slice(&hcrc.to_le_bytes());
        if slot_active == 0 {
            return d;
        }
        // Synthetic non-zero body bytes (container test pattern, zero game data).
        d[0x0568..0x056C].copy_from_slice(&2u32.to_le_bytes());
        d[0x0608..0x060A].copy_from_slice(&1u16.to_le_bytes());
        d[0x4D8C..0x4D97].copy_from_slice(b"Raimon Gate");
        if has_extra {
            d[0x98..0x9C].copy_from_slice(&IE3_EXTRA_SIZE.to_le_bytes());
            d[0x5A68] = chapter.wrapping_add(0x41);
            let ecrc = crc32fast::hash(&d[0x5A68..0xFC70]);
            d[0x94..0x98].copy_from_slice(&ecrc.to_le_bytes());
        }
        let bcrc = crc32fast::hash(&d[0xC8..0x5A68]);
        d[0x44..0x48].copy_from_slice(&bcrc.to_le_bytes());
        d[0x48..0x4C].copy_from_slice(&0x1915_0A04u32.to_le_bytes());
        d[0x4C..0x50].copy_from_slice(&0x5A28u32.to_le_bytes());
        d[0x50..0x54].copy_from_slice(&360_000u32.to_le_bytes());
        d[0x54] = chapter;
        d[0x55] = 20 + chapter;
        d[0x56] = 11;
        d[0x57] = 16;
        let b = player_ascii.as_bytes();
        let n = b.len().min(24);
        d[0x5C..0x5C + n].copy_from_slice(&b[..n]);
        d[0x74..0x81].copy_from_slice(b"Inazuma Japan");
        let scrc = crc32fast::hash(&d[0x44..0xC8]);
        d[0x40..0x44].copy_from_slice(&scrc.to_le_bytes());
        d
    }

    #[derive(Clone)]
    struct MockVersion {
        id: String,
        save_id: String,
        group: String,
        seq: i32,
        kind: String,
        sav_sha256: String,
        achievements_sha256: Option<String>,
        label_sha256: Option<String>,
        summary: serde_json::Value,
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
                "group": v.group,
                "seq": v.seq,
                "parent_version_id": null,
                "kind": v.kind,
                "sav_sha256": v.sav_sha256,
                "achievements_sha256": v.achievements_sha256,
                "label_sha256": v.label_sha256,
                "summary": v.summary,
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
                    let sav_sha = req["sav_sha256"].as_str().unwrap().to_string();
                    let Some(raw_sav) = state.blobs.get(&("sav".to_string(), sav_sha.clone())).cloned() else {
                        write_resp(stream, "422 Unprocessable Entity", "application/json", br#"{"error":"missing_blob"}"#);
                        return;
                    };
                    let parsed_summary = saves::read(&raw_sav);
                    let next_ver = state.next_ver + 1;
                    let Some(save) = state.saves.iter_mut().find(|s| s.id == save_id) else {
                        write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
                        return;
                    };
                    if group_for_save_code(&parsed_summary.code) != Some(save.group.as_str()) {
                        write_resp(stream, "422 Unprocessable Entity", "application/json", br#"{"error":"wrong_group"}"#);
                        return;
                    }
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
                        group: save.group.clone(),
                        seq,
                        kind: if is_conflict { "conflict".into() } else { "normal".into() },
                        sav_sha256: sav_sha,
                        achievements_sha256: req["achievements_sha256"].as_str().map(String::from),
                        label_sha256: req["label_sha256"].as_str().map(String::from),
                        summary: serde_json::json!({
                            "group": save.group,
                            "code": parsed_summary.code,
                            "play_frames": parsed_summary.play_frames,
                            "chapter": parsed_summary.chapter,
                            "finished": parsed_summary.finished,
                            "level": parsed_summary.level,
                            "members": parsed_summary.members,
                            "player": parsed_summary.player,
                            "team": parsed_summary.team
                        }),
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
    fn group_mapping_covers_eu_ds_and_3ds_and_excludes_jp() {
        // All 8 European IE2 DS retail codes map to ie2-eu.
        for code in ["BEEF", "BEBF", "BEEP", "BEBP", "BEES", "BEBS", "BEEI", "BEBI"] {
            assert_eq!(group_for_save_code(code), Some("ie2-eu"), "save code {code}");
            assert_eq!(group_for_version(cartridge::version_of(code).unwrap()), Some("ie2-eu"), "version {code}");
        }
        // All 4 European IE1 DS retail codes map to ie1-eu.
        for code in ["YEEF", "YEEP", "YEEI", "YEES"] {
            assert_eq!(group_for_save_code(code), Some("ie1-eu"), "save code {code}");
            assert_eq!(group_for_version(cartridge::version_of(code).unwrap()), Some("ie1-eu"), "version {code}");
        }
        // Other European DS region codes (e.g. German) match ie-save::group_of fallback.
        assert_eq!(group_for_save_code("BEED"), Some("ie2-eu"));
        assert_eq!(group_for_save_code("BEBD"), Some("ie2-eu"));
        assert_eq!(group_for_save_code("YEED"), Some("ie1-eu"));

        // All 6 European Nintendo 3DS IE3 editions + synthetic "IE3" summary code map to ie3-eu.
        assert_eq!(group_for_save_code("IE3"), Some("ie3-eu"));
        for code in ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"] {
            assert_eq!(group_for_save_code(code), Some("ie3-eu"), "3DS save code {code}");
            assert_eq!(group_for_version(cartridge::version_of(code).unwrap()), Some("ie3-eu"), "3DS version {code}");
        }
        assert!(valid_group("ie1-eu"));
        assert!(valid_group("ie2-eu"));
        assert!(valid_group("ie3-eu"));
        assert!(!valid_group("ie3-jp"));
        assert!(!valid_group("ie1-jp"));

        // Japanese DS (13th DS code YEEJ plus JP IE2/IE3) and malformed codes stay strictly excluded.
        assert_eq!(group_for_save_code("YEEJ"), None);
        assert_eq!(group_for_version(cartridge::version_of("YEEJ").unwrap()), None);
        for bad in [
            "BEEJ", "BEBJ", "AXGJ", "BOEJ", "AXGX", "IE3J", "ie3", "", "BEE", "BEE1", "beef", "BEEFX", "XXXX",
        ] {
            assert_eq!(group_for_save_code(bad), None, "rejected code {bad}");
        }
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
        assert!(push_save(&pc1, &srv.url, "ie3-eu", "../account.json").is_err());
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

    #[test]
    fn ie3_3ds_upload_download_editions_limit_sticky_marks_and_secure_value_strip() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("ie3-pc1");
        let pc2 = tmp_dir("ie3-pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        // Seed 4 EU IE3 3DS edition folders on PC1 (Ogre, Bomb, Spark, Ogre ES/IT).
        let ogre_sav = make_ie3_save(1, true, 4, "Mark");
        let bomb_sav = make_ie3_save(1, true, 6, "Axel");
        let spark_sav = make_ie3_save(1, true, 8, "Jude");
        let ogre_esit_sav = make_ie3_save(1, true, 2, "Arion");

        for (stem, fname, bytes) in [
            ("ie3ogre", "ina3O_save.dat", &ogre_sav),
            ("ie3bomb", "ina3B_save.dat", &bomb_sav),
            ("ie3spark", "ina3S_save.dat", &spark_sav),
            ("ie3ogre-esit", "ina3O_save.dat", &ogre_esit_sav),
        ] {
            let dir = pc1.join("saves").join(stem).join("save");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(fname), bytes).unwrap();
        }
        let ach_json = br#"{"version":1,"achievements":[{"id":"first_launch","unlocked":true},{"id":"photographer","unlocked":true}]}"#;
        std::fs::write(pc1.join("saves/ie3ogre/achievements.json"), ach_json).unwrap();
        std::fs::write(pc1.join("saves/ie3ogre.label.json"), br#"{"name":"Ogre Main"}"#).unwrap();
        saves::mark_modified(&pc1.join("saves/ie3ogre")).unwrap();
        saves::mark_imported(&pc1.join("saves/ie3ogre")).unwrap();

        // First 3 IE3 3DS editions upload cleanly; 4th hits the 3-save-per-group cap.
        let r_ogre = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap();
        assert_eq!(r_ogre.status, "uploaded");
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "up_to_date");

        let r_bomb = push_save(&pc1, &srv.url, "ie3-eu", "ie3bomb").unwrap();
        assert_eq!(r_bomb.status, "uploaded");
        let r_spark = push_save(&pc1, &srv.url, "ie3-eu", "ie3spark").unwrap();
        assert_eq!(r_spark.status, "uploaded");

        let err4 = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre-esit").unwrap_err();
        assert!(err4.contains("cloud.errors.saveLimit"), "expected saveLimit, got {err4}");

        // On PC2, seed an older unlinked local Ogre save + stale save_secure_value_*.bin files.
        std::fs::create_dir_all(pc2.join("saves/ie3ogre/save")).unwrap();
        let old_pc2_ogre = make_ie3_save(1, true, 1, "Old");
        std::fs::write(pc2.join("saves/ie3ogre/save/ina3O_save.dat"), &old_pc2_ogre).unwrap();
        std::fs::write(pc2.join("saves/ie3ogre/save_secure_value_0.bin"), b"stale-0").unwrap();
        std::fs::write(pc2.join("saves/ie3ogre/save_secure_value_1.bin"), b"stale-1").unwrap();

        // Pull Ogre onto PC2: safety backup taken, .dat updated, secure values stripped, sidecars + sticky marks restored!
        let pulled_ogre = pull_save_for(&pc2, &srv.url, "ie3-eu", &r_ogre.save_id, Some("ie3ogre")).unwrap();
        assert_eq!(pulled_ogre.status, "downloaded");
        assert_eq!(pulled_ogre.local_id, "ie3ogre");
        assert!(pulled_ogre.backup_id.is_some(), "unlinked existing 3DS folder must be backed up before pull");
        assert!(!backups::list(&pc2.join("backups"), "ie3ogre").is_empty());
        assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), ogre_sav);
        assert!(!pc2.join("saves/ie3ogre/save_secure_value_0.bin").exists());
        assert!(!pc2.join("saves/ie3ogre/save_secure_value_1.bin").exists());
        assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/achievements.json")).unwrap(), ach_json);
        assert_eq!(std::fs::read(pc2.join("saves/ie3ogre.label.json")).unwrap(), br#"{"name":"Ogre Main"}"#);
        assert_eq!(
            saves::read_marks(&pc2.join("saves/ie3ogre")),
            saves::Marks { modified: true, imported: true }
        );

        // Launcher save listing reads the pulled 3DS save with real metadata, marks, and achievements.
        let listed = saves::list_for(&pc2.join("saves"), "AXGP");
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].id.as_str(), listed[0].summary.chapter, listed[0].summary.player.as_str()), ("ie3ogre", 4, "Mark"));
        assert_eq!(listed[0].marks, saves::Marks { modified: true, imported: true });
        assert!(listed[0].unlocked_achievements.contains(&"photographer".to_string()));

        // Pull Bomb Blast and Lightning Bolt onto PC2 with their edition-specific filenames.
        let pulled_bomb = pull_save_for(&pc2, &srv.url, "ie3-eu", &r_bomb.save_id, Some("ie3bomb")).unwrap();
        assert_eq!(pulled_bomb.local_id, "ie3bomb");
        assert_eq!(std::fs::read(pc2.join("saves/ie3bomb/save/ina3B_save.dat")).unwrap(), bomb_sav);

        let pulled_spark = pull_save_for(&pc2, &srv.url, "ie3-eu", &r_spark.save_id, Some("ie3spark")).unwrap();
        assert_eq!(pulled_spark.local_id, "ie3spark");
        assert_eq!(std::fs::read(pc2.join("saves/ie3spark/save/ina3S_save.dat")).unwrap(), spark_sav);

        // Overview on PC2 shows all 3 editions synced cleanly.
        let ov = cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap();
        assert_eq!(ov.saves.len(), 3);
        assert!(ov.saves.iter().all(|s| s.status == "synced"));
        assert!(ov.conflicts.is_empty());

        // Deleting one remote slot frees a slot without deleting PC1's local 3DS folder.
        delete_remote_save(&pc1, &srv.url, &r_ogre.save_id).unwrap();
        assert!(pc1.join("saves/ie3ogre/save/ina3O_save.dat").is_file());
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre-esit").unwrap().status, "uploaded");

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }

    #[test]
    fn ie3_3ds_rejects_empty_zeroed_corrupt_and_wrong_group_before_hitting_server() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("ie3-reject");
        seed_session(&pc1, &srv.url);

        let save_dir = pc1.join("saves/ie3ogre/save");
        std::fs::create_dir_all(&save_dir).unwrap();
        let dat = save_dir.join("ina3O_save.dat");

        // 1. Pre-allocated 64 KiB all-zero save file (first boot before saving).
        std::fs::write(&dat, vec![0u8; saves::SAVE_SIZE]).unwrap();
        let err = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err();
        assert!(err.contains("cloud.errors.invalidFile"), "zeroed: {err}");

        // 2. Formatted empty slot (`slot_active == 0` with valid header CRC).
        std::fs::write(&dat, make_ie3_save(0, true, 0, "")).unwrap();
        let err = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err();
        assert!(err.contains("cloud.errors.invalidFile") && err.contains("never_saved"), "empty slot: {err}");

        // 3. Invalid `slot_active == 2`.
        std::fs::write(&dat, make_ie3_save(2, true, 1, "Mark")).unwrap();
        assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

        // 4. Corrupt header, summary, body, and extra CRC32s.
        let valid = make_ie3_save(1, true, 3, "Mark");
        for offset in [0x14usize, 0x55, 0x0568, 0x5A68] {
            let mut bad = valid.clone();
            bad[offset] ^= 0x01;
            std::fs::write(&dat, &bad).unwrap();
            let err = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err();
            assert!(err.contains("cloud.errors.invalidFile"), "corrupt at 0x{offset:x}: {err}");
        }

        // 5. Invalid `has_extra == 2` (re-signed header CRC) & mismatched `extra_size`.
        let mut bad_has_extra = valid.clone();
        bad_has_extra[0x25] = 2;
        let hcrc = crc32fast::hash(&bad_has_extra[0x04..0x40]);
        bad_has_extra[0x00..0x04].copy_from_slice(&hcrc.to_le_bytes());
        std::fs::write(&dat, &bad_has_extra).unwrap();
        assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

        let mut bad_extra_size = valid.clone();
        bad_extra_size[0x98..0x9C].copy_from_slice(&0x1000u32.to_le_bytes());
        let scrc = crc32fast::hash(&bad_extra_size[0x44..0xC8]);
        bad_extra_size[0x40..0x44].copy_from_slice(&scrc.to_le_bytes());
        std::fs::write(&dat, &bad_extra_size).unwrap();
        assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

        // 6. Truncated save file.
        std::fs::write(&dat, &valid[..0x8000]).unwrap();
        assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

        // 7. Cross-group misuse: DS IE2 save inside 3DS folder, or IE3 save pushed under ie2-eu.
        std::fs::write(&dat, make_save(3, "MARK")).unwrap();
        assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.wrongGroup"));
        std::fs::write(pc1.join("saves/wrong-ie3.sav"), &valid).unwrap();
        assert!(push_save(&pc1, &srv.url, "ie2-eu", "wrong-ie3.sav").unwrap_err().contains("cloud.errors.wrongGroup"));

        // All invalid saves were rejected locally BEFORE touching the server!
        {
            let db = srv.db.lock().unwrap();
            assert!(db.saves.is_empty(), "server must not have created any save slot");
            assert!(db.blobs.is_empty(), "server must not have stored any blob");
        }

        // Valid 3-CRC32 save (`has_extra == 0` with arbitrary extra region bytes) uploads cleanly!
        let mut no_extra = make_ie3_save(1, false, 2, "Mark");
        no_extra[0x5A68 + 16] ^= 0xA5;
        std::fs::write(&dat, &no_extra).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "uploaded");

        let _ = std::fs::remove_dir_all(&pc1);
    }

    #[test]
    fn ie3_3ds_three_way_conflict_resolutions_backups_and_secure_value_strip() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("ie3-conf-pc1");
        let pc2 = tmp_dir("ie3-conf-pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        // Base v1 synced across PC1 and PC2 (`ie3ogre`).
        let v1 = make_ie3_save(1, true, 3, "Mark");
        std::fs::create_dir_all(pc1.join("saves/ie3ogre/save")).unwrap();
        std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v1).unwrap();
        let up1 = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap();
        let pulled = pull_save_for(&pc2, &srv.url, "ie3-eu", &up1.save_id, Some("ie3ogre")).unwrap();
        assert_eq!(pulled.local_id, "ie3ogre");

        // Diverge BOTH PCs: PC1 advances to ch 6 (+ modified mark + achievements) and pushes;
        // PC2 advances to ch 7 locally (+ imported mark + achievements + stale secure value).
        let v_pc1 = make_ie3_save(1, true, 6, "Mark");
        std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc1).unwrap();
        std::fs::write(pc1.join("saves/ie3ogre/achievements.json"), br#"{"version":1,"achievements":[{"id":"chapter_06","unlocked":true}]}"#).unwrap();
        saves::mark_modified(&pc1.join("saves/ie3ogre")).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "uploaded");

        let v_pc2 = make_ie3_save(1, true, 7, "Mark");
        std::fs::write(pc2.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc2).unwrap();
        std::fs::write(pc2.join("saves/ie3ogre/achievements.json"), br#"{"version":1,"achievements":[{"id":"chapter_07","unlocked":true}]}"#).unwrap();
        std::fs::write(pc2.join("saves/ie3ogre/save_secure_value_0.bin"), b"pc2-stale").unwrap();
        saves::mark_imported(&pc2.join("saves/ie3ogre")).unwrap();

        // PC2 detects explicit 3-way conflict on overview, push, and pull — never silently overwrites!
        let ov = cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap();
        assert_eq!(ov.conflicts.len(), 1);
        let conflict = ov.conflicts[0].clone();
        assert_eq!(conflict.local_id, "ie3ogre");
        assert_eq!(conflict.local_sha256, sha256_hex(&v_pc2));
        assert_eq!(conflict.remote_sha256, sha256_hex(&v_pc1));
        assert!(conflict.local_marks.imported);
        assert!(conflict.remote_marks.modified);
        assert_eq!(push_save(&pc2, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "conflict");
        assert_eq!(pull_save(&pc2, &srv.url, "ie3-eu", &up1.save_id).unwrap().status, "conflict");
        assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), v_pc2);

        // Resolution A: KeepBoth -> duplicates folder to ie3ogre-1, backs up via backup_dir, strips secure value, keeps marks!
        let res_both = resolve_conflict(&pc2, &srv.url, &conflict, ConflictChoice::KeepBoth).unwrap();
        let copy_id = res_both.kept_copy_id.expect("keep_both must keep local 3DS folder copy");
        assert_eq!(copy_id, "ie3ogre-1");
        assert!(res_both.backup_id.is_some(), "keep_both must create 3DS safety backup");
        assert!(!backups::list(&pc2.join("backups"), "ie3ogre").is_empty());
        assert_eq!(std::fs::read(pc2.join("saves/ie3ogre-1/save/ina3O_save.dat")).unwrap(), v_pc2);
        assert!(saves::read_marks(&pc2.join("saves/ie3ogre-1")).imported);
        assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), v_pc1);
        assert!(!pc2.join("saves/ie3ogre/save_secure_value_0.bin").exists());
        assert_eq!(
            saves::read_marks(&pc2.join("saves/ie3ogre")),
            saves::Marks { modified: true, imported: true }
        );

        // Diverge again -> Resolution B: KeepLocal uploads PC2's ch 9 on top of remote head while preserving sticky marks.
        let v_pc1_b = make_ie3_save(1, true, 8, "Mark");
        std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc1_b).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "uploaded");
        let v_pc2_b = make_ie3_save(1, true, 9, "Mark");
        std::fs::write(pc2.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc2_b).unwrap();
        let c2 = cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap().conflicts[0].clone();
        let res_local = resolve_conflict(&pc2, &srv.url, &c2, ConflictChoice::KeepLocal).unwrap();
        assert_eq!(res_local.strategy, ConflictChoice::KeepLocal);
        assert!(cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap().conflicts.is_empty());

        // Diverge again on PC1 -> Resolution C: KeepRemote backs up PC1 via backup_dir, strips secure value, pulls v_pc2_b.
        let v_pc1_c = make_ie3_save(1, true, 10, "Mark");
        std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc1_c).unwrap();
        std::fs::write(pc1.join("saves/ie3ogre/save_secure_value_0.bin"), b"pc1-stale").unwrap();
        let c3 = cloud_overview(&pc1, Some(&srv.url), Some("ie3-eu")).unwrap().conflicts[0].clone();
        let res_remote = resolve_conflict(&pc1, &srv.url, &c3, ConflictChoice::KeepRemote).unwrap();
        assert_eq!(res_remote.strategy, ConflictChoice::KeepRemote);
        assert!(res_remote.backup_id.is_some(), "keep_remote must create 3DS safety backup");
        assert_eq!(std::fs::read(pc1.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), v_pc2_b);
        assert!(!pc1.join("saves/ie3ogre/save_secure_value_0.bin").exists());
        assert!(!backups::list(&pc1.join("backups"), "ie3ogre").is_empty());
        assert_eq!(
            saves::read_marks(&pc1.join("saves/ie3ogre")),
            saves::Marks { modified: true, imported: true }
        );
        assert!(srv.db.lock().unwrap().saves[0].versions.iter().any(|v| v.kind == "conflict"));

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }

    #[test]
    fn ie3_3ds_sync_all_across_devices_and_editions() {
        let srv = MockCloudServer::start();
        let pc1 = tmp_dir("ie3-syncall-pc1");
        let pc2 = tmp_dir("ie3-syncall-pc2");
        seed_session(&pc1, &srv.url);
        seed_session(&pc2, &srv.url);

        // PC1 uploads Bomb Blast and Lightning Bolt saves.
        let bomb_v1 = make_ie3_save(1, true, 2, "Mark");
        let spark_v1 = make_ie3_save(1, true, 3, "Axel");
        std::fs::create_dir_all(pc1.join("saves/ie3bomb/save")).unwrap();
        std::fs::create_dir_all(pc1.join("saves/ie3spark/save")).unwrap();
        std::fs::write(pc1.join("saves/ie3bomb/save/ina3B_save.dat"), &bomb_v1).unwrap();
        std::fs::write(pc1.join("saves/ie3spark/save/ina3S_save.dat"), &spark_v1).unwrap();
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3bomb").unwrap().status, "uploaded");
        assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3spark").unwrap().status, "uploaded");

        // PC2 has ie3bomb.ini and ie3spark.ini installed -> sync_all pulls both cleanly without colliding!
        std::fs::write(pc2.join("ie3bomb.ini"), b"[video]\n").unwrap();
        std::fs::write(pc2.join("ie3spark.ini"), b"[video]\n").unwrap();
        let s1 = sync_all_for(&pc2, &srv.url, "ie3-eu", Some("ie3bomb")).unwrap();
        assert_eq!((s1.pushed, s1.pulled, s1.conflicts.len()), (0, 2, 0));
        assert_eq!(std::fs::read(pc2.join("saves/ie3bomb/save/ina3B_save.dat")).unwrap(), bomb_v1);
        assert_eq!(std::fs::read(pc2.join("saves/ie3spark/save/ina3S_save.dat")).unwrap(), spark_v1);

        // PC2 advances Bomb Blast locally -> sync_all pushes 1 and leaves Spark up_to_date.
        let bomb_v2 = make_ie3_save(1, true, 5, "Mark");
        std::fs::write(pc2.join("saves/ie3bomb/save/ina3B_save.dat"), &bomb_v2).unwrap();
        let s2 = sync_all_for(&pc2, &srv.url, "ie3-eu", Some("ie3bomb")).unwrap();
        assert_eq!((s2.pushed, s2.pulled, s2.up_to_date, s2.conflicts.len()), (1, 0, 1, 0));

        // PC1 advances its linked Bomb Blast locally without pulling v2 -> sync_all reports conflict without overwriting.
        let bomb_conflict = make_ie3_save(1, true, 6, "Mark");
        std::fs::write(pc1.join("saves/ie3bomb/save/ina3B_save.dat"), &bomb_conflict).unwrap();
        let s3 = sync_all(&pc1, &srv.url, "ie3-eu").unwrap();
        assert_eq!((s3.pushed, s3.pulled, s3.conflicts.len()), (0, 0, 1));
        assert_eq!(std::fs::read(pc1.join("saves/ie3bomb/save/ina3B_save.dat")).unwrap(), bomb_conflict);

        let _ = std::fs::remove_dir_all(&pc1);
        let _ = std::fs::remove_dir_all(&pc2);
    }
}
