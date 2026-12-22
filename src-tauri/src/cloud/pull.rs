//! Bringing a cloud save back.

use super::*;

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

pub(super) fn validate_downloaded_save(group: &str, sav_bytes: &[u8]) -> Result<(), String> {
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
pub(super) fn write_downloaded_save_and_sidecars(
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
    crate::saves::sav_replaced(&target);
    write_sidecar_blobs(data_dir, base_url, &target, head)?;
    // Permanent marks are monotonic: never clear existing local marks when pulling remote.
    if !remote_marks.is_empty() {
        saves::write_marks(&target, remote_marks)?;
    }
    Ok(())
}

pub(super) fn download_head_into(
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

pub(super) fn write_sidecar_blobs(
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
