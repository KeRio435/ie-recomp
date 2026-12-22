//! Settling a conflict: keep this one, the other, or both.

use super::*;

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
pub(super) fn preserve_local_conflict_snapshot(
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
