//! The saves on this computer: read, copied, checked, written; IE3 keeps a folder per edition.

use super::*;

pub(super) fn ie3_version_for_stem(stem: &str) -> Option<&'static cartridge::Version> {
    cartridge::versions()
        .iter()
        .find(|v| v.is_3ds() && v.game == "ie3" && v.stem == stem)
}

pub(super) fn ie3_preferred_filename_for_stem(stem: &str) -> Option<&'static str> {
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

pub(super) fn ie3_target_filename(folder: &Path, local_id: &str) -> &'static str {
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
pub(super) fn find_ie3_dat_file(folder: &Path, local_id: &str) -> Option<PathBuf> {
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

pub(super) fn local_save_exists(group: &str, saves_dir: &Path, local_id: &str) -> bool {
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
pub(super) fn strip_3ds_secure_values(folder: &Path) {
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

pub(super) fn backup_local_save(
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

pub(super) fn free_3ds_folder_name(saves_dir: &Path, base: &str) -> String {
    (1..)
        .map(|n| format!("{base}-{n}"))
        .find(|name| !saves_dir.join(name).exists())
        .unwrap()
}

pub(super) fn copy_regular_tree(from: &Path, to: &Path) -> std::io::Result<()> {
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
pub(super) fn duplicate_3ds_folder(saves_dir: &Path, local_id: &str) -> Result<String, String> {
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

pub(super) fn duplicate_local_save(group: &str, saves_dir: &Path, local_id: &str) -> Result<String, String> {
    if is_3ds_group(group) {
        duplicate_3ds_folder(saves_dir, local_id)
    } else {
        saves::duplicate(saves_dir, local_id)
    }
}

pub(super) fn is_3ds_edition_installed(data_dir: &Path, stem: &str) -> bool {
    let cart_dir = data_dir.join("cartridge");
    data_dir.join(format!("{stem}.ini")).is_file()
        || cart_dir.join(format!("{stem}.3ds")).is_file()
        || cart_dir.join(format!("{stem}.3ds.path")).is_file()
}

pub(super) fn choose_3ds_local_id(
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
pub(super) fn validate_ie3_cloud_container(bytes: &[u8]) -> Result<(), String> {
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

pub(super) fn read_regular_file_if_present(path: &Path) -> Option<Vec<u8>> {
    if !path.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
        return None;
    }
    std::fs::read(path).ok()
}

pub(super) struct LocalSaveBundle {
    pub(super) sav_bytes: Vec<u8>,
    pub(super) sav_sha256: String,
    pub(super) summary: saves::Summary,
    pub(super) mtime_ms: u64,
    pub(super) marks: saves::Marks,
    pub(super) achievements: Option<(Vec<u8>, String)>,
    pub(super) label: Option<(Vec<u8>, String)>,
    pub(super) label_name: Option<String>,
}

pub(super) fn read_local_bundle(group: &str, saves_dir: &Path, local_id: &str) -> Result<LocalSaveBundle, String> {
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

pub(super) fn read_local_sha_and_meta(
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

pub(super) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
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
