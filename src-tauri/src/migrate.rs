//! Taking over an old installation (decision record 0005): the player points to the folder of an
//! installation where everything was next to the game (the old package), and the launcher copies
//! its saves, mods, screenshots and settings into the new folders. Nothing is moved or erased in
//! the old folder, and nothing is overwritten in the new one: a save already there (same
//! content) is not copied twice.

use crate::error::fail;
use crate::{game, mods, paths::Paths, saves};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub saves: usize,
    pub mods: usize,
    pub shots: usize,
    pub settings: bool,
}

/// The settings files an installation may have for the version played, newest name first:
/// `ie2firestorm.ini`, then the names of older versions (`ie2.ini`, `boej.ini`).
fn settings_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let v = game::version();
    let mut out = vec![game::ini(dir), dir.join(format!("{}.ini", v.old_stem))];
    if v.code == crate::cartridge::versions()[0].code {
        out.push(dir.join("boej.ini"));
    }
    out
}

/// The folder looks like an installation: saves or a settings file.
pub fn looks_like_install(dir: &Path) -> bool {
    dir.join("saves").is_dir() || settings_files(dir).iter().any(|p| p.is_file())
}

pub fn import(to: &Paths, from: &Path) -> Result<Report, String> {
    if !looks_like_install(from) {
        return Err(fail("migrate.notAnInstall").into());
    }
    let same_dir = from == to.data
        || std::fs::canonicalize(from)
            .ok()
            .zip(std::fs::canonicalize(&to.data).ok())
            .is_some_and(|(a, b)| a == b);
    if same_dir {
        return Err(fail("migrate.sameFolder").into());
    }
    let mut r = Report::default();

    // Game settings (keys, display, enabled mods…): only if there are none yet.
    // Before the mods, which write their list to this file.
    let ini = game::ini(&to.data);
    let old = settings_files(from).into_iter().find(|p| p.is_file());
    if let (false, Some(old)) = (ini.is_file(), old) {
        std::fs::create_dir_all(&to.data).map_err(|e| e.to_string())?;
        std::fs::copy(old, &ini).map_err(|e| fail("migrate.settingsFailed").detail(e))?;
        r.settings = true;
    }

    // Saves: the IE2 ones, unless an identical save is already there.
    let dest = to.saves();
    let present: Vec<Vec<u8>> = saves::list(&dest).iter().filter_map(|s| std::fs::read(dest.join(&s.id)).ok()).collect();
    for s in saves::list(&from.join("saves")) {
        let path = from.join("saves").join(&s.id);
        let Ok(data) = std::fs::read(&path) else { continue };
        if present.contains(&data) {
            continue;
        }
        if let Ok(name) = saves::import(&dest, &path) {
            // The name given to the save and any prior permanent marks.
            let label = Some(path.with_extension("label.json")).filter(|p| p.is_file());
            if let Some(label) = label {
                let _ = std::fs::copy(&label, dest.join(&name).with_extension("label.json"));
            }
            let marks = saves::read_marks(&path);
            if !marks.is_empty() {
                let _ = saves::write_marks(&dest.join(&name), marks);
            }
            r.saves += 1;
        }
    }

    // Mods: installed as if the player dropped them (older versions are replaced).
    for e in std::fs::read_dir(from.join("mods")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if mods::install(&to.data, &e.path()).is_ok() {
            r.mods += 1;
        }
    }

    // Screenshots: regular files only (never symlinks), those not already there.
    for e in std::fs::read_dir(from.join("screenshots")).into_iter().flatten().flatten() {
        let target = to.shots.join(e.file_name());
        if e.file_type().is_ok_and(|ft| ft.is_file()) && !target.exists() {
            std::fs::create_dir_all(&to.shots).map_err(|e| e.to_string())?;
            if std::fs::copy(e.path(), &target).is_ok() {
                r.shots += 1;
            }
        }
    }

    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_old_install() {
        let d = std::env::temp_dir().join(format!("ie-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let old = d.join("old");
        let new = Paths { data: d.join("AppData"), shots: d.join("Images"), local: d.join("Local"), single: false };
        assert!(import(&new, &old).is_err());

        std::fs::create_dir_all(old.join("saves")).unwrap();
        std::fs::create_dir_all(old.join("screenshots")).unwrap();
        std::fs::create_dir_all(old.join("mods/wide-screen")).unwrap();
        std::fs::write(old.join("mods/wide-screen/mod.ini"), "[mod]\nname = Wide screen\n").unwrap();
        std::fs::write(old.join("screenshots/ie2-1.png"), b"png").unwrap();
        std::fs::write(old.join("ie2.ini"), "[game]\nsave = mark-1.sav\n").unwrap();
        std::fs::write(old.join("saves/not-a-save.sav"), b"x").unwrap();
        // A real save, from the saves.rs tests.
        let save = saves::tests_save();
        std::fs::write(old.join("saves/mark-1.sav"), &save).unwrap();

        let r = import(&new, &old).unwrap();
        assert_eq!(r, Report { saves: 1, mods: 1, shots: 1, settings: true });
        assert!(new.saves().join("mark-1.sav").is_file());
        // The old settings (ie2.ini) under the version's name.
        assert!(game::ini(&new.data).ends_with("ie2firestorm.ini") && game::ini(&new.data).is_file());
        assert!(new.shots.join("ie2-1.png").is_file());
        assert!(old.join("saves/mark-1.sav").is_file()); // the old folder does not change

        // A second time: nothing is copied twice, the settings are not overwritten.
        let r = import(&new, &old).unwrap();
        assert_eq!((r.saves, r.shots, r.settings), (0, 0, false));
        // Pointing at the destination data folder via a non-normalized path is rejected.
        assert_eq!(crate::error::code_of(&import(&new, &new.data.join(".")).unwrap_err()).as_deref(), Some("migrate.sameFolder"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
