//! Safety copies (decision record 0005): before each game, a copy of the chosen save in
//! `backups/<save>/<date>.sav`, with its achievements. The space is limited (50 MB to 1 GB, or
//! unlimited): the oldest copies go first, but the last 3 of each save always stay. Optionally,
//! the quick saves (≈ 6 MB each) in `backups/states/<date>/`.

use crate::error::fail;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The copies always kept, whatever the space.
pub const KEEP: usize = 3;
pub const STATES: &str = "states";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub enabled: bool,
    /// Maximum space in MB; 0 = unlimited.
    pub max_mb: u64,
    /// Also copy the quick saves.
    pub states: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: true, max_mb: 250, states: true }
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    /// `<save>/<date>.sav`, relative to `backups/`.
    pub id: String,
    /// The original save (`mark-1.sav`).
    pub save: String,
    /// Date of the copy, in milliseconds since 1970.
    pub taken: u64,
    pub size: u64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub bytes: u64,
    pub copies: usize,
    pub max_mb: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The name of a copy: its date, sortable ("1765000000000"), unique in the folder.
fn stamp_name(dir: &Path, ext: &str) -> String {
    let mut t = now_ms();
    loop {
        let name = format!("{t}{ext}");
        if !dir.join(&name).exists() {
            return name;
        }
        t += 1;
    }
}

fn size_of(path: &Path) -> u64 {
    if path.is_dir() {
        std::fs::read_dir(path).map(|r| r.flatten().map(|e| size_of(&e.path())).sum()).unwrap_or(0)
    } else {
        path.metadata().map(|m| m.len()).unwrap_or(0)
    }
}

/// Copies the save before a game. Nothing if it has not changed since the last copy.
/// Returns the name of the copy made.
pub fn backup_save(root: &Path, saves: &Path, save: &str) -> Result<Option<String>, String> {
    if !crate::saves::valid_name(save) {
        return Err(fail("saves.notASave").with("id", save).into());
    }
    let from = saves.join(save);
    let Ok(data) = std::fs::read(&from) else { return Ok(None) }; // new game: nothing to copy
    let stem = Path::new(save).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = root.join(&stem);
    if let Some(last) = list_of(&dir, save).last() {
        if std::fs::read(root.join(&last.id)).ok().as_deref() == Some(&data[..]) {
            return Ok(None);
        }
    }
    std::fs::create_dir_all(&dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    let name = stamp_name(&dir, ".sav");
    std::fs::write(dir.join(&name), &data).map_err(|e| fail("backups.copyFailed").detail(e))?;
    let ach = from.with_extension("achievements.json");
    if ach.is_file() {
        let _ = std::fs::copy(&ach, dir.join(&name).with_extension("achievements.json"));
    }
    Ok(Some(format!("{stem}/{name}")))
}

/// The quick saves under `states`: `ie2-slotN.state`, and those of each set of mods in its
/// own folder (`mods-<fingerprint>/ie2-slotN.state`), as paths relative to `states`.
fn state_files(states: &Path) -> Vec<PathBuf> {
    let is_state = |p: &Path| p.is_file() && p.extension().is_some_and(|x| x == "state");
    let mut out = Vec::new();
    for e in std::fs::read_dir(states).into_iter().flatten().flatten() {
        let p = e.path();
        if is_state(&p) {
            out.push(PathBuf::from(e.file_name()));
        } else if p.is_dir() {
            for f in std::fs::read_dir(&p).into_iter().flatten().flatten() {
                if is_state(&f.path()) {
                    out.push(PathBuf::from(e.file_name()).join(f.file_name()));
                }
            }
        }
    }
    out
}

/// Copies the quick saves that changed since the last copy.
pub fn backup_states(root: &Path, states: &Path) -> Result<bool, String> {
    if !states.is_dir() {
        return Ok(false);
    }
    let base = root.join(STATES);
    // A copy holds only what changed, so each file is compared with its latest copy.
    let mut copies: Vec<PathBuf> =
        std::fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    copies.sort();
    let changed: Vec<PathBuf> = state_files(states)
        .into_iter()
        .filter(|rel| match copies.iter().rev().find(|c| c.join(rel).is_file()) {
            Some(c) => std::fs::read(c.join(rel)).ok() != std::fs::read(states.join(rel)).ok(),
            None => true,
        })
        .collect();
    if changed.is_empty() {
        return Ok(false);
    }
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let dir = base.join(stamp_name(&base, ""));
    for rel in changed {
        let to = dir.join(&rel);
        std::fs::create_dir_all(to.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
        std::fs::copy(states.join(&rel), &to).map_err(|e| fail("backups.copyFailed").detail(e))?;
    }
    Ok(true)
}

fn list_of(dir: &Path, save: &str) -> Vec<Copy> {
    let stem = dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out: Vec<Copy> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let taken = name.strip_suffix(".sav")?.parse().ok()?;
                    let size = size_of(&e.path()) + size_of(&e.path().with_extension("achievements.json"));
                    Some(Copy { id: format!("{stem}/{name}"), save: save.to_string(), taken, size })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|c| c.taken);
    out
}

/// The copies of a save, most recent first.
pub fn list(root: &Path, save: &str) -> Vec<Copy> {
    if !crate::saves::valid_name(save) {
        return Vec::new();
    }
    let stem = Path::new(save).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut l = list_of(&root.join(stem), save);
    l.reverse();
    l
}

pub fn usage(root: &Path, settings: &Settings) -> Usage {
    let count = std::fs::read_dir(root)
        .map(|r| r.flatten().map(|e| std::fs::read_dir(e.path()).map(|d| d.flatten().filter(|f| !f.file_name().to_string_lossy().ends_with(".json")).count()).unwrap_or(0)).sum())
        .unwrap_or(0);
    Usage { bytes: size_of(root), copies: count, max_mb: settings.max_mb }
}

/// Removes the oldest copies while the space is over the limit; keeps the last KEEP of each save
/// (quick saves have no such guarantee). Returns how many were removed.
pub fn recycle(root: &Path, settings: &Settings) -> usize {
    if settings.max_mb == 0 {
        return 0;
    }
    let max = settings.max_mb * 1024 * 1024;
    let mut total = size_of(root);
    // (date, path, size) of the copies that may be removed.
    let mut removable: Vec<(u64, PathBuf, u64)> = Vec::new();
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == STATES {
            for s in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                if let Ok(t) = s.file_name().to_string_lossy().parse::<u64>() {
                    removable.push((t, s.path(), size_of(&s.path())));
                }
            }
        } else {
            let l = list_of(&e.path(), "");
            let n = l.len().saturating_sub(KEEP);
            for c in l.into_iter().take(n) {
                removable.push((c.taken, root.join(&c.id), c.size));
            }
        }
    }
    removable.sort_by_key(|r| r.0);
    let mut removed = 0;
    for (_, path, size) in removable {
        if total <= max {
            break;
        }
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(path.with_extension("achievements.json"));
        }
        total = total.saturating_sub(size);
        removed += 1;
    }
    removed
}

/// Puts a copy back in place of the save. The current save is copied first, so this can be
/// undone.
pub fn restore(root: &Path, saves: &Path, id: &str) -> Result<String, String> {
    let (stem, name) = id.split_once('/').ok_or_else(|| fail("backups.notACopy").with("id", id))?;
    if !crate::saves::valid_name(stem) || !crate::saves::valid_name(name) || stem == STATES {
        return Err(fail("backups.notACopy").with("id", id).into());
    }
    let from = root.join(stem).join(name);
    if !from.is_file() {
        return Err(fail("backups.notACopy").with("id", id).into());
    }
    let save = format!("{stem}.sav");
    backup_save(root, saves, &save)?;
    std::fs::create_dir_all(saves).map_err(|e| e.to_string())?;
    std::fs::copy(&from, saves.join(&save)).map_err(|e| fail("backups.restoreFailed").detail(e))?;
    let ach = from.with_extension("achievements.json");
    if ach.is_file() {
        let _ = std::fs::copy(&ach, saves.join(&save).with_extension("achievements.json"));
    }
    Ok(save)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ie-backups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("saves")).unwrap();
        d
    }

    #[test]
    fn backup_recycle_restore() {
        let d = dir("base");
        let (saves, backups) = (d.join("saves"), d.join("backups"));
        std::fs::write(saves.join("mark-1.sav"), vec![1u8; 300 * 1024]).unwrap();
        std::fs::write(saves.join("mark-1.achievements.json"), b"{}").unwrap();

        // No copy for a save that does not exist, nor twice the same one.
        assert_eq!(backup_save(&backups, &saves, "none.sav").unwrap(), None);
        assert!(backup_save(&backups, &saves, "mark-1.sav").unwrap().is_some());
        assert_eq!(backup_save(&backups, &saves, "mark-1.sav").unwrap(), None);

        // Six different versions of 300 KiB.
        for i in 2..=6u8 {
            std::fs::write(saves.join("mark-1.sav"), vec![i; 300 * 1024]).unwrap();
            backup_save(&backups, &saves, "mark-1.sav").unwrap();
        }
        assert_eq!(list(&backups, "mark-1.sav").len(), 6);
        assert_eq!(usage(&backups, &Settings::default()).copies, 6);

        // Unlimited: nothing goes. 1 MB: only the last 3 (guaranteed) remain.
        assert_eq!(recycle(&backups, &Settings { max_mb: 0, ..Settings::default() }), 0);
        assert_eq!(recycle(&backups, &Settings { max_mb: 1, ..Settings::default() }), 3);
        let left = list(&backups, "mark-1.sav");
        assert_eq!(left.len(), 3);
        assert_eq!(std::fs::read(backups.join(&left[0].id)).unwrap()[0], 6); // most recent first

        // Restore the oldest remaining one (version 4): the current version (6) is already copied.
        let oldest = &left[2].id;
        assert_eq!(restore(&backups, &saves, oldest).unwrap(), "mark-1.sav");
        assert_eq!(std::fs::read(saves.join("mark-1.sav")).unwrap()[0], 4);
        assert!(restore(&backups, &saves, "../saves/mark-1.sav").is_err());
        assert!(restore(&backups, &saves, "states/1").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn save_states() {
        let d = dir("states");
        let (states, backups) = (d.join("savestates"), d.join("backups"));
        assert!(!backup_states(&backups, &states).unwrap());
        std::fs::create_dir_all(&states).unwrap();
        std::fs::write(states.join("ie2-slot1.state"), b"a").unwrap();
        assert!(backup_states(&backups, &states).unwrap());
        assert!(!backup_states(&backups, &states).unwrap()); // nothing changed
        std::fs::write(states.join("ie2-slot1.state"), b"b").unwrap();
        assert!(backup_states(&backups, &states).unwrap());
        assert_eq!(std::fs::read_dir(backups.join(STATES)).unwrap().count(), 2);
        // the slots of a set of mods, in their own folder
        std::fs::create_dir_all(states.join("mods-0123456789abcdef")).unwrap();
        std::fs::write(states.join("mods-0123456789abcdef/ie2-slot2.state"), b"c").unwrap();
        assert!(backup_states(&backups, &states).unwrap());
        let newest = std::fs::read_dir(backups.join(STATES)).unwrap().flatten().map(|e| e.path()).max().unwrap();
        assert_eq!(std::fs::read(newest.join("mods-0123456789abcdef/ie2-slot2.state")).unwrap(), b"c");
        assert!(!backup_states(&backups, &states).unwrap());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn rejects_traversal_and_allows_dotted_save() {
        let d = dir("sec");
        let (saves, backups) = (d.join("saves"), d.join("backups"));
        std::fs::write(d.join("launcher.json"), b"{\"secret\":true}").unwrap();
        assert!(backup_save(&backups, &saves, "../launcher.json").is_err());
        assert!(backup_save(&backups, &saves, ".").is_err());
        assert!(backup_save(&backups, &saves, "..").is_err());
        assert!(backup_save(&backups, &saves, "").is_err());
        assert!(list(&backups, "../launcher.json").is_empty());
        // Single dot in save filename is backed up and restored cleanly.
        std::fs::write(saves.join("mark.1.sav"), b"v1").unwrap();
        let copy = backup_save(&backups, &saves, "mark.1.sav").unwrap().unwrap();
        std::fs::write(saves.join("mark.1.sav"), b"v2").unwrap();
        assert_eq!(restore(&backups, &saves, &copy).unwrap(), "mark.1.sav");
        assert_eq!(std::fs::read(saves.join("mark.1.sav")).unwrap(), b"v1");
        assert!(restore(&backups, &saves, "mark..1/1.sav").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
