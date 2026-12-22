//! Sending a local save.

use super::*;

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

pub(super) fn upload_bundle_blobs(data_dir: &Path, base_url: &str, bundle: &LocalSaveBundle) -> Result<(), String> {
    put_blob(data_dir, base_url, "sav", &bundle.sav_sha256, &bundle.sav_bytes)?;
    if let Some((bytes, sha)) = &bundle.achievements {
        put_blob(data_dir, base_url, "achievements", sha, bytes)?;
    }
    if let Some((bytes, sha)) = &bundle.label {
        put_blob(data_dir, base_url, "label", sha, bytes)?;
    }
    Ok(())
}
