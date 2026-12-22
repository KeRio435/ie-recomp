//! Which side changed since the last sync.

use super::*;

/// The local side of a conflict: which save, its hash, time, summary and marks.
pub(super) struct LocalSide<'a> {
    pub(super) id: &'a str,
    pub(super) sha: String,
    pub(super) mtime: u64,
    pub(super) summary: Option<ConflictSummary>,
    pub(super) marks: saves::Marks,
}

pub(super) fn build_conflict(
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

pub(super) fn classify_linked_save(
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
