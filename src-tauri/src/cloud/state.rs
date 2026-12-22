//! What this computer knows of the cloud: which local save is which cloud save (`cloud-sync.json`).

use super::*;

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
