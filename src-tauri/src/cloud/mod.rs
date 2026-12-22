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

mod conflict;
mod local;
mod overview;
mod pull;
mod push;
mod remote;
mod resolve;
mod state;
mod sync;
mod types;
use conflict::*;
use local::*;
pub use overview::*;
pub use pull::*;
pub use push::*;
pub use remote::*;
pub use resolve::*;
pub use state::*;
pub use sync::*;
pub use types::*;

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

#[cfg(test)]
mod tests;
