//! Everything at once.

use super::*;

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
