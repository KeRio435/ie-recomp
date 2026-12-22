//! The cloud saves of a game with their state.

use super::*;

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

pub(super) fn build_overview_from_manifest(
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
