//! The file names of older launchers and games, renamed once at startup (roadmap 6.4).
//!
//! The player's files of each version are named after its English name: `ie2firestorm.*` for
//! Tempête de Feu (Fire Storm), `ie2blizzard.*` for Tempête de Glace (Blizzard). Older launchers
//! and games named them `ie2.*` and `ie2glace.*` (cartridge.rs, `Version::old_stem`). At each
//! start, before anything reads them, the launcher renames what it finds under an old name:
//!
//! | Where                    | Old name                                  | New name                       |
//! |--------------------------|-------------------------------------------|--------------------------------|
//! | data                     | `ie2.ini`                                 | `ie2firestorm.ini`             |
//! | data `saves/`            | `ie2.sav`, `ie2-1.sav`, and their `.achievements.json`, `.label.json` | `ie2firestorm.sav`, `ie2firestorm-1.sav`… |
//! | data `backups/`          | `ie2/`, `ie2-1/` (a save's safety copies)  | `ie2firestorm/`, `ie2firestorm-1/` |
//! | data `savestates/`       | `ie2-slotN.state`, `mods-*/ie2-slotN.state` | `ie2firestorm-slotN.state`…  |
//! | local `cartridge/`       | `ie2.nds`                                 | `ie2firestorm.nds`             |
//! | game folder              | `ie2.pak`                                 | `ie2firestorm.pak`             |
//! | local                    | `art/` (`art-ie2glace/`)                  | `art-ie2firestorm/` (`art-ie2blizzard/`) |
//!
//! and the same for Tempête de Glace (`ie2glace` → `ie2blizzard`). The `[game] save` of the
//! settings follows a save renamed. Nothing is deleted, and nothing is overwritten: when the new
//! name is already taken, the old file stays as it is (and the log says so). Running it again
//! changes nothing. The executable keeps its name (`ie2`, `ie2.exe`), shared by both versions;
//! the screenshots keep theirs (new ones are named after the version). What was done goes to
//! `logs/rename.log`. Both layouts (paths.rs) are covered: the system folders and the single
//! folder of `IE_RECOMP_DIR`.

use crate::cartridge::{versions, Version};
use crate::game;
use crate::paths::Paths;
use std::path::Path;

/// What one start did: "a → b" for each file renamed, and the old files left because the new
/// name was taken or the rename failed.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub renamed: Vec<String>,
    pub kept: Vec<String>,
}

impl Report {
    fn rename(&mut self, from: &Path, to: &Path) -> bool {
        if !from.exists() {
            return false;
        }
        if to.exists() {
            self.kept.push(format!("{} kept: {} already exists", from.display(), to.display()));
            return false;
        }
        match std::fs::rename(from, to) {
            Ok(()) => {
                self.renamed.push(format!("{} -> {}", from.display(), to.display()));
                true
            }
            Err(e) => {
                self.kept.push(format!("{} kept: cannot rename to {}: {e}", from.display(), to.display()));
                false
            }
        }
    }
}

/// The new name of a file named after the old stem: `<old><rest>` → `<new><rest>`, where the
/// name up to its first dot is the old stem, or the old stem, a dash and a number (`ie2-1`, the
/// next saves of a version). Others: `None` (`ie2glace.sav` is not `ie2`'s).
fn renamed(name: &str, v: &Version) -> Option<String> {
    let (base, rest) = name.split_once('.').map_or((name, ""), |(b, r)| (b, r));
    let tail = base.strip_prefix(v.old_stem)?;
    let numbered = tail.strip_prefix('-').is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
    if !tail.is_empty() && !numbered {
        return None;
    }
    Some(format!("{}{tail}{}{rest}", v.stem, if rest.is_empty() && !name.contains('.') { "" } else { "." }))
}

/// The files (or folders) of `dir` named after the version's old stem.
fn rename_in(dir: &Path, v: &Version, dirs: bool, r: &mut Report) {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() == dirs)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        if let Some(new) = renamed(&name, v) {
            r.rename(&dir.join(&name), &dir.join(new));
        }
    }
}

/// The savestates of a version: `<old>-slotN.state` (and their `.state.png` / `.state.txt`
/// companions) in `savestates/` and in each `mods-*/`.
fn rename_states(states: &Path, v: &Version, r: &mut Report) {
    let mut dirs = vec![states.to_path_buf()];
    dirs.extend(
        std::fs::read_dir(states)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir() && e.file_name().to_string_lossy().starts_with("mods-"))
            .map(|e| e.path()),
    );
    let prefix = format!("{}-slot", v.old_stem);
    for dir in dirs {
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(&prefix) && (n.ends_with(".state") || n.ends_with(".state.png") || n.ends_with(".state.txt")))
            .collect();
        names.sort();
        for name in names {
            let new = format!("{}{}", v.stem, &name[v.old_stem.len()..]);
            r.rename(&dir.join(&name), &dir.join(new));
        }
    }
}

/// The save chosen in the version's settings (`[game] save`) follows its file: an old name that
/// is gone, whose new name is there, is replaced.
fn follow_save(paths: &Paths, v: &Version, r: &mut Report) {
    let Some(save) = game::current_save_of(&paths.data, v) else { return };
    let Some(new) = renamed(&save, v) else { return };
    let saves = paths.saves();
    if saves.join(&save).exists() || !saves.join(&new).is_file() {
        return;
    }
    let ini = game::ini_of(&paths.data, v);
    let Ok(text) = std::fs::read_to_string(&ini) else { return };
    match std::fs::write(&ini, game::ini_set(&text, "game", "save", &new)) {
        Ok(()) => r.renamed.push(format!("{}: [game] save = {save} -> {new}", ini.display())),
        Err(e) => r.kept.push(format!("{}: [game] save = {save} kept: {e}", ini.display())),
    }
}

/// Renames the files of every version found under their old names (see the module's comment).
pub fn rename_old_files(paths: &Paths) -> Report {
    rename_old_files_for(paths, versions())
}

/// [`rename_old_files`] over an explicit version table (including kit-renamed stems).
pub(crate) fn rename_old_files_for(paths: &Paths, list: &[Version]) -> Report {
    let mut r = Report::default();
    // A version that never had another name (IE1) has nothing to rename.
    for v in list.iter().filter(|v| v.old_stem != v.stem) {
        r.rename(&paths.data.join(format!("{}.ini", v.old_stem)), &game::ini_of(&paths.data, v));
        rename_in(&paths.saves(), v, false, &mut r);
        rename_in(&paths.backups(), v, true, &mut r);
        rename_states(&paths.data.join("savestates"), v, &mut r);
        follow_save(paths, v, &mut r);
        r.rename(&paths.cartridge().join(format!("{}.nds", v.old_stem)), &crate::prepare::cartridge_copy(paths, v));
        r.rename(&paths.game().join(format!("{}.pak", v.old_stem)), &crate::prepare::pak(paths, v));
        r.rename(&paths.old_art_of(v), &paths.art_of(v));
    }
    r
}

/// `rename_old_files`, with what it did written to `logs/rename.log` (and the terminal).
pub fn at_startup(paths: &Paths) {
    let r = rename_old_files(paths);
    if r.renamed.is_empty() && r.kept.is_empty() {
        return;
    }
    let mut text = String::from("--- file names of older versions\n");
    for line in r.renamed.iter().chain(&r.kept) {
        eprintln!("[rename] {line}");
        text.push_str(line);
        text.push('\n');
    }
    let dir = paths.data.join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("rename.log")) {
        use std::io::Write;
        let _ = f.write_all(text.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn write(path: &Path, data: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }

    fn fresh(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ie-rename-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn new_names() {
        let (fire, ice) = (&versions()[0], &versions()[1]);
        assert_eq!(renamed("ie2.sav", fire).as_deref(), Some("ie2firestorm.sav"));
        assert_eq!(renamed("ie2-12.sav", fire).as_deref(), Some("ie2firestorm-12.sav"));
        assert_eq!(renamed("ie2.achievements.json", fire).as_deref(), Some("ie2firestorm.achievements.json"));
        assert_eq!(renamed("ie2", fire).as_deref(), Some("ie2firestorm"));
        assert_eq!(renamed("ie2-3", fire).as_deref(), Some("ie2firestorm-3"));
        assert_eq!(renamed("ie2glace.sav", fire), None);
        assert_eq!(renamed("ie2glace.sav", ice).as_deref(), Some("ie2blizzard.sav"));
        assert_eq!(renamed("ie2-x.sav", fire), None);
        assert_eq!(renamed("ie2-.sav", fire), None);
        assert_eq!(renamed("mark-1.sav", fire), None);
        assert_eq!(renamed("ie2firestorm.sav", fire), None);
    }

    /// Every kind of file, in the system layout: renamed, the save of the settings followed.
    fn old_install(p: &Paths) {
        write(&p.data.join("ie2.ini"), b"[game]\nsave = ie2-1.sav\n");
        write(&p.data.join("ie2glace.ini"), b"[game]\nsave = ie2glace.sav\n");
        write(&p.saves().join("ie2.sav"), b"fire");
        write(&p.saves().join("ie2.achievements.json"), b"{}");
        write(&p.saves().join("ie2.label.json"), b"{}");
        write(&p.saves().join("ie2-1.sav"), b"fire 1");
        write(&p.saves().join("ie2glace.sav"), b"ice");
        write(&p.saves().join("mark-1.sav"), b"mark");
        write(&p.saves().join("deleted/ie2.sav"), b"bin");
        write(&p.backups().join("ie2/1765000000000.sav"), b"copy");
        write(&p.backups().join("ie2glace/1765000000001.sav"), b"copy");
        write(&p.backups().join("mark-1/1765000000002.sav"), b"copy");
        write(&p.data.join("savestates/ie2-slot1.state"), b"s1");
        write(&p.data.join("savestates/ie2-slot1.state.png"), b"png1");
        write(&p.data.join("savestates/ie2-slot1.state.txt"), b"txt1");
        write(&p.data.join("savestates/ie2glace-slot2.state"), b"s2");
        write(&p.data.join("savestates/mods-0123456789abcdef/ie2-slot3.state"), b"s3");
        write(&p.data.join("savestates/mods-0123456789abcdef/ie2-slot3.state.png"), b"png3");
        write(&p.cartridge().join("ie2.nds"), b"rom");
        write(&p.cartridge().join("ie2glace.nds"), b"rom");
        write(&p.game().join("ie2.pak"), b"pak");
        write(&p.game().join(if cfg!(windows) { "ie2.exe" } else { "ie2" }), b"exe");
        write(&p.local.join("art/ready"), b"");
        write(&p.local.join("art-ie2glace/ready"), b"");
        write(&p.shots.join("ie2-20261206-101500.png"), b"png");
    }

    fn check_renamed(p: &Paths) {
        let (fire, ice) = (&versions()[0], &versions()[1]);
        assert_eq!(std::fs::read(game::ini_of(&p.data, fire)).unwrap(), b"[game]\nsave = ie2firestorm-1.sav\n");
        assert_eq!(game::current_save_of(&p.data, ice).as_deref(), Some("ie2blizzard.sav"));
        for f in ["ie2firestorm.sav", "ie2firestorm.achievements.json", "ie2firestorm.label.json", "ie2firestorm-1.sav", "ie2blizzard.sav", "mark-1.sav", "deleted/ie2.sav"] {
            assert!(p.saves().join(f).is_file(), "{f}");
        }
        for f in ["ie2.sav", "ie2-1.sav", "ie2glace.sav", "ie2.achievements.json"] {
            assert!(!p.saves().join(f).exists(), "{f}");
        }
        assert!(p.backups().join("ie2firestorm/1765000000000.sav").is_file());
        assert!(p.backups().join("ie2blizzard/1765000000001.sav").is_file());
        assert!(p.backups().join("mark-1/1765000000002.sav").is_file());
        let states = p.data.join("savestates");
        assert!(states.join("ie2firestorm-slot1.state").is_file() && states.join("ie2blizzard-slot2.state").is_file());
        assert!(states.join("ie2firestorm-slot1.state.png").is_file() && states.join("ie2firestorm-slot1.state.txt").is_file());
        assert!(states.join("mods-0123456789abcdef/ie2firestorm-slot3.state").is_file());
        assert!(states.join("mods-0123456789abcdef/ie2firestorm-slot3.state.png").is_file());
        assert!(crate::prepare::cartridge_copy(p, fire).is_file() && crate::prepare::cartridge_copy(p, ice).is_file());
        assert!(p.cartridge().join("ie2firestorm.nds").is_file());
        assert!(p.game().join("ie2firestorm.pak").is_file() && !p.game().join("ie2.pak").exists());
        assert!(game::exe_of(&p.game(), fire).is_file()); // the executable keeps its name
        assert!(p.art_of(fire).join("ready").is_file() && p.art_of(ice).join("ready").is_file());
        assert!(p.local.join("art-ie2firestorm").is_dir() && !p.local.join("art").exists());
        assert!(p.shots.join("ie2-20261206-101500.png").is_file()); // screenshots keep their names
    }

    #[test]
    fn system_layout() {
        let d = fresh("system");
        let p = Paths { data: d.join("Roaming"), shots: d.join("Pictures"), local: d.join("Local"), single: false };
        old_install(&p);
        let r = rename_old_files(&p);
        assert!(r.kept.is_empty(), "{:?}", r.kept);
        assert_eq!(r.renamed.len(), 22, "{:#?}", r.renamed);
        check_renamed(&p);
        // Once is enough: a second start changes nothing.
        assert_eq!(rename_old_files(&p), Report::default());
        check_renamed(&p);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn single_folder() {
        let d = fresh("single");
        let p = Paths::single(d.clone());
        old_install(&p);
        let r = rename_old_files(&p);
        assert!(r.kept.is_empty(), "{:?}", r.kept);
        check_renamed(&p);
        assert_eq!(rename_old_files(&p), Report::default());
        at_startup(&p); // nothing to do: no log
        assert!(!p.data.join("logs/rename.log").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A new name already taken: the old file stays, nothing is overwritten, the log says so.
    #[test]
    fn never_overwrites() {
        let d = fresh("taken");
        let p = Paths::single(d.clone());
        write(&p.saves().join("ie2.sav"), b"old");
        write(&p.saves().join("ie2firestorm.sav"), b"new");
        write(&p.data.join("ie2.ini"), b"[game]\nsave = ie2.sav\n");
        write(&p.data.join("ie2firestorm.ini"), b"[game]\nsave = ie2firestorm.sav\n");
        write(&p.backups().join("ie2/1.sav"), b"old copy");
        write(&p.backups().join("ie2firestorm/2.sav"), b"new copy");
        at_startup(&p);
        assert_eq!(std::fs::read(p.saves().join("ie2.sav")).unwrap(), b"old");
        assert_eq!(std::fs::read(p.saves().join("ie2firestorm.sav")).unwrap(), b"new");
        assert_eq!(std::fs::read(p.data.join("ie2.ini")).unwrap(), b"[game]\nsave = ie2.sav\n");
        assert_eq!(std::fs::read(p.data.join("ie2firestorm.ini")).unwrap(), b"[game]\nsave = ie2firestorm.sav\n");
        assert!(p.backups().join("ie2/1.sav").is_file() && !p.backups().join("ie2firestorm/1.sav").exists());
        let log = std::fs::read_to_string(p.data.join("logs/rename.log")).unwrap();
        assert_eq!(log.matches("already exists").count(), 3, "{log}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The settings name a save that is not the version's own (`mark-1.sav`): left alone.
    #[test]
    fn other_save_kept_in_settings() {
        let d = fresh("other");
        let p = Paths::single(d.clone());
        write(&p.data.join("ie2.ini"), b"[game]\nsave = mark-1.sav\n");
        write(&p.saves().join("mark-1.sav"), b"m");
        write(&p.saves().join("ie2.sav"), b"f");
        rename_old_files(&p);
        assert_eq!(game::current_save_of(&p.data, &versions()[0]).as_deref(), Some("mark-1.sav"));
        assert!(p.saves().join("ie2firestorm.sav").is_file());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Savestate companions (.state.png / .state.txt) and stems renamed by a kit are renamed together.
    #[test]
    fn kit_renamed_stem_and_state_companions() {
        let d = fresh("kit-stem");
        let p = Paths::single(d.clone());
        let mut kit_ver = versions()[2].clone(); // BEEP
        kit_ver.old_stem = "ie2firestorm-en";
        kit_ver.stem = "ie2fs-en";
        let states = p.data.join("savestates");
        write(&states.join("ie2firestorm-en-slot4.state"), b"st");
        write(&states.join("ie2firestorm-en-slot4.state.png"), b"png");
        write(&states.join("ie2firestorm-en-slot4.state.txt"), b"txt");
        write(&states.join("mods-abcdef0123456789/ie2firestorm-en-slot5.state.txt"), b"mtxt");
        write(&p.data.join("ie2firestorm-en.ini"), b"[game]\nsave = ie2firestorm-en.sav\n");
        write(&p.saves().join("ie2firestorm-en.sav"), b"sav");

        let r = rename_old_files_for(&p, &[kit_ver]);
        assert!(r.kept.is_empty(), "{:?}", r.kept);
        assert!(states.join("ie2fs-en-slot4.state").is_file());
        assert!(states.join("ie2fs-en-slot4.state.png").is_file());
        assert!(states.join("ie2fs-en-slot4.state.txt").is_file());
        assert!(states.join("mods-abcdef0123456789/ie2fs-en-slot5.state.txt").is_file());
        assert!(!states.join("ie2firestorm-en-slot4.state.png").exists());
        assert!(!states.join("ie2firestorm-en-slot4.state.txt").exists());
        assert!(p.data.join("ie2fs-en.ini").is_file() && p.saves().join("ie2fs-en.sav").is_file());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
