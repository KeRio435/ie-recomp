//! Starting the game (roadmap 2.3.e-4), like the old C++ launcher (`launcher/main.cpp`, `play`):
//! the chosen save is written to `ie2firestorm.ini` (`[game] save = <file in saves/>`, read by the game
//! at startup), then the game `ie2` (`ie2.exe` on Windows) is started from its folder.
//!
//! The same executable plays both versions of IE2 (cartridge.rs, `versions()`); the files of the
//! player depend on the version chosen (`set_version`): `ie2firestorm.ini` and `ie2firestorm.sav` for Tempête de
//! Feu, `ie2blizzard.ini` and `ie2blizzard.sav` for Tempête de Glace.

use crate::cartridge::{versions, Version};
use crate::error::fail;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The version the launcher shows and plays (an index in `versions()`).
static VERSION: AtomicUsize = AtomicUsize::new(0);

pub fn version() -> &'static Version {
    &versions()[VERSION.load(Ordering::SeqCst).min(versions().len() - 1)]
}

pub fn set_version(v: &Version) {
    if let Some(i) = versions().iter().position(|x| x.code == v.code) {
        VERSION.store(i, Ordering::SeqCst);
    }
}

/// The executable of the version played: `ie2` for IE2, `ie1` for IE1 (`.exe` on Windows).
pub fn exe(root: &Path) -> PathBuf {
    exe_of(root, version())
}

pub fn exe_of(root: &Path, v: &Version) -> PathBuf {
    let name = if v.is_3ds() { "clockwork" } else { v.game };
    root.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() })
}

/// The settings of the version played (`ie2firestorm.ini`, `ie2blizzard.ini`).
pub fn ini(root: &Path) -> PathBuf {
    ini_of(root, version())
}

pub fn ini_of(root: &Path, v: &Version) -> PathBuf {
    root.join(format!("{}.ini", v.stem))
}

/// The value of `key` in the `[section]` section of an .ini file (`;` comments ignored).
pub fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            inside = l.trim_matches(|c| c == '[' || c == ']').trim() == section;
        } else if inside && !l.starts_with(';') {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// The .ini text with `key = value` in `[section]`: the line is replaced if it exists, otherwise
/// added at the end of the section (and the section created if needed). The rest is unchanged.
pub fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let entry = format!("{key} = {value}");
    let start = lines.iter().position(|l| l.trim().trim_matches(|c| c == '[' || c == ']').trim() == section && l.trim().starts_with('['));
    match start {
        Some(s) => {
            let end = lines[s + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |i| s + 1 + i);
            let found = (s + 1..end).find(|&i| {
                let l = lines[i].trim();
                !l.starts_with(';') && l.split_once('=').is_some_and(|(k, _)| k.trim() == key)
            });
            match found {
                Some(i) => lines[i] = entry,
                None => {
                    // After the last non-empty line of the section.
                    let mut at = end;
                    while at > s + 1 && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, entry);
                }
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(entry);
        }
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    out
}

/// The save the game will use (the one in `ie2firestorm.ini`), if set.
pub fn current_save(root: &Path) -> Option<String> {
    current_save_of(root, version())
}

pub fn current_save_of(root: &Path, v: &Version) -> Option<String> {
    if v.is_3ds() {
        return None;
    }
    let text = std::fs::read_to_string(ini_of(root, v)).ok()?;
    ini_get(&text, "game", "save").filter(|s| !s.is_empty())
}

/// Writes the chosen save to `ie2firestorm.ini`. The name must be a file in `saves/`.
pub fn choose_save(root: &Path, save: &str) -> Result<(), String> {
    choose_save_of(root, save, version())
}

pub fn choose_save_of(root: &Path, save: &str, v: &Version) -> Result<(), String> {
    if v.is_3ds() {
        return Ok(());
    }
    if !crate::saves::valid_name(save) || !root.join("saves").join(save).is_file() {
        return Err(fail("saves.notASave").with("id", save).into());
    }
    let path = ini_of(root, v);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::write(&path, ini_set(&text, "game", "save", save)).map_err(|e| fail("fs.writeFailed").with("path", path.display()).detail(e).into())
}

/// A new game: a free file in `saves/` (`ie2firestorm.sav`, otherwise `ie2firestorm-1.sav`…; `ie2blizzard.sav` for
/// Tempête de Glace), written to `ie2firestorm.ini`. The game starts a fresh game and saves it there. A
/// file the game created without ever being saved (game quit right away) is reused, not
/// multiplied; one of the other version is never taken.
pub fn new_save(root: &Path) -> Result<String, String> {
    new_save_of(root, version())
}

pub fn new_save_of(root: &Path, v: &Version) -> Result<String, String> {
    if v.is_3ds() {
        return Ok(v.stem.to_string());
    }
    let dir = root.join("saves");
    // A file where the saves folder should be: Windows reports the slots as « not found », so refuse here.
    if dir.exists() && !dir.is_dir() {
        return Err(fail("fs.readFailed").with("path", dir.display()).into());
    }
    let free = |f: &str| -> Result<bool, String> {
        let slot = dir.join(f);
        match std::fs::read(&slot) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
            Err(e) => Err(fail("fs.readFailed").with("path", slot.display()).detail(e).into()),
            Ok(data) => {
                let s = crate::saves::read(&data);
                Ok(s.valid && s.empty && !s.unknown)
            }
        }
    };
    let stem = v.stem;
    let first = format!("{stem}.sav");
    let name = if free(&first)? {
        first
    } else {
        let mut chosen = None;
        for n in 1u32.. {
            let candidate = format!("{stem}-{n}.sav");
            if free(&candidate)? {
                chosen = Some(candidate);
                break;
            }
        }
        chosen.ok_or_else(|| fail("fs.writeFailed").with("path", dir.display()).detail("no free save slot"))?
    };
    let path = ini_of(root, v);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::create_dir_all(root).map_err(|e| fail("fs.createFailed").with("path", root.display()).detail(e))?;
    std::fs::write(&path, ini_set(&text, "game", "save", &name)).map_err(|e| fail("fs.writeFailed").with("path", path.display()).detail(e))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "[audio]\nvolume = 100\n\n[game]\n; The game's save\nsave = ie2firestorm.sav\nrewind = true\n\n[mods]\nenabled =\n";

    /// The version is named in each call: the one « played » is shared with the tests running beside.
    fn fire() -> &'static crate::cartridge::Version {
        crate::cartridge::version_of("BEEF").unwrap()
    }

    #[test]
    fn new_game() {
        let d = std::env::temp_dir().join(format!("ie-new-game-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap(), "ie2firestorm.sav");
        assert_eq!(current_save_of(&d, fire()).as_deref(), Some("ie2firestorm.sav"));
        std::fs::create_dir_all(d.join("saves")).unwrap();
        // A game never saved: the file is reused.
        let mut blank = crate::saves::tests_save();
        blank[0x40..0xC0].fill(0xFF);
        std::fs::write(d.join("saves/ie2firestorm.sav"), blank).unwrap();
        assert_eq!(new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap(), "ie2firestorm.sav");
        // A real save: left alone.
        std::fs::write(d.join("saves/ie2firestorm.sav"), crate::saves::tests_save()).unwrap();
        assert_eq!(new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap(), "ie2firestorm-1.sav");
        assert_eq!(current_save_of(&d, fire()).as_deref(), Some("ie2firestorm-1.sav"));
        // A save with a damaged summary CRC must NOT be reused/overwritten.
        let mut bad = crate::saves::tests_save();
        bad[0x40] ^= 0xFF;
        std::fs::write(d.join("saves/ie2firestorm-1.sav"), bad).unwrap();
        assert_eq!(new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap(), "ie2firestorm-2.sav");
        // A Japanese IE1 (YEEJ) save whose data is in Slot 2 (0x5580) must NOT be reused.
        let yeej = crate::cartridge::version_of("YEEJ").unwrap();
        let mut jp = vec![0xFFu8; crate::saves::SAVE_SIZE];
        jp[4..0x40].fill(0);
        jp[4..0x18].copy_from_slice(b"INAZUMA_ELEVEN\0\0YEEJ");
        jp[0x18..0x1C].copy_from_slice(&0x1915_0A04u32.to_le_bytes());
        jp[0x1C..0x20].copy_from_slice(&0x40u32.to_le_bytes());
        jp[0x25] = 1; // Slot 2 active, Slot 1 empty (0xFF)
        let hcrc = crc32fast::hash(&jp[4..0x40]);
        jp[0..4].copy_from_slice(&hcrc.to_le_bytes());
        let off = 0x5580;
        jp[off..off + 0x80].fill(0);
        jp[off + 0x10..off + 0x14].copy_from_slice(&3600u32.to_le_bytes());
        jp[off + 0x14] = 1;
        jp[off + 0x1C..off + 0x20].copy_from_slice(&[0x89, 0x7E, 0x93, 0xB0]);
        let scrc = crc32fast::hash(&jp[off + 4..off + 0x80]);
        jp[off..off + 4].copy_from_slice(&scrc.to_le_bytes());
        std::fs::write(d.join("saves/ie1jp.sav"), jp).unwrap();
        assert_eq!(new_save_of(&d, yeej).unwrap(), "ie1jp-1.sav");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A new game while saves exist: a new file, and the saves already there stay as they are.
    #[test]
    fn new_game_keeps_the_saves() {
        let d = std::env::temp_dir().join(format!("ie-new-game-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("saves")).unwrap();
        let real = crate::saves::tests_save();
        for f in ["ie2firestorm.sav", "ie2firestorm-1.sav", "mark-1.sav"] {
            std::fs::write(d.join("saves").join(f), &real).unwrap();
        }
        choose_save(&d, "mark-1.sav").unwrap();
        assert_eq!(new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap(), "ie2firestorm-2.sav");
        assert_eq!(current_save_of(&d, fire()).as_deref(), Some("ie2firestorm-2.sav"));
        assert!(!d.join("saves/ie2firestorm-2.sav").exists(), "the game writes the file, not the launcher");
        for f in ["ie2firestorm.sav", "ie2firestorm-1.sav", "mark-1.sav"] {
            assert_eq!(std::fs::read(d.join("saves").join(f)).unwrap(), real);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Tempête de Glace has its own settings and saves: a new game never takes Tempête de Feu's.
    #[test]
    fn new_game_per_version() {
        let d = std::env::temp_dir().join(format!("ie-new-game-ice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (fire, ice) = (&versions()[0], crate::cartridge::version_of("BEBF").unwrap());
        assert_eq!(new_save_of(&d, fire).unwrap(), "ie2firestorm.sav");
        std::fs::create_dir_all(d.join("saves")).unwrap();
        std::fs::write(d.join("saves/ie2firestorm.sav"), crate::saves::tests_save()).unwrap();
        assert_eq!(new_save_of(&d, ice).unwrap(), "ie2blizzard.sav");
        assert_eq!(current_save_of(&d, ice).as_deref(), Some("ie2blizzard.sav"));
        assert_eq!(current_save_of(&d, fire).as_deref(), Some("ie2firestorm.sav"));
        assert!(ini_of(&d, ice).ends_with("ie2blizzard.ini") && ini_of(&d, fire).ends_with("ie2firestorm.ini"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn get() {
        assert_eq!(ini_get(INI, "game", "save").as_deref(), Some("ie2firestorm.sav"));
        assert_eq!(ini_get(INI, "audio", "save"), None);
        assert_eq!(ini_get(INI, "mods", "enabled").as_deref(), Some(""));
    }

    #[test]
    fn replace() {
        let out = ini_set(INI, "game", "save", "mark-1.sav");
        assert_eq!(out, INI.replace("save = ie2firestorm.sav", "save = mark-1.sav"));
    }

    #[test]
    fn add_to_section() {
        let text = "[game]\nrewind = true\n\n[mods]\nenabled =\n";
        assert_eq!(ini_set(text, "game", "save", "a.sav"), "[game]\nrewind = true\nsave = a.sav\n\n[mods]\nenabled =\n");
    }

    #[test]
    fn create_section() {
        assert_eq!(ini_set("", "game", "save", "a.sav"), "[game]\nsave = a.sav\n");
        assert_eq!(ini_set("[audio]\nvolume = 1\n", "game", "save", "a.sav"), "[audio]\nvolume = 1\n\n[game]\nsave = a.sav\n");
    }

    #[test]
    fn keep_windows_line_endings() {
        let out = ini_set("[game]\r\nsave = x.sav\r\n", "game", "save", "y.sav");
        assert_eq!(out, "[game]\r\nsave = y.sav\r\n");
    }

    #[test]
    fn choose_a_save() {
        let root = std::env::temp_dir().join(format!("ie2-game-{}", std::process::id()));
        std::fs::create_dir_all(root.join("saves")).unwrap();
        std::fs::write(root.join("saves").join("mark-1.sav"), b"x").unwrap();
        assert!(choose_save_of(&root, "../ie2firestorm.ini", fire()).is_err());
        assert!(choose_save_of(&root, "missing.sav", fire()).is_err());
        choose_save_of(&root, "mark-1.sav", fire()).unwrap();
        assert_eq!(current_save_of(&root, fire()).as_deref(), Some("mark-1.sav"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn new_game_propagates_io_errors() {
        let d = std::env::temp_dir().join(format!("ie-new-game-io-err-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);

        // 1. A directory at the save slot path fails fs::read with an error other than NotFound
        //    and must be propagated instead of silently skipped or treated as free.
        std::fs::create_dir_all(d.join("saves/ie2firestorm.sav")).unwrap();
        let err = new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("fs.readFailed"), "{err}");
        assert!(current_save_of(&d, fire()).is_none());

        // 2. When `saves` itself is a regular file, probing slots fails with NotADirectory (not
        //    NotFound) and must fail fast instead of looping infinitely.
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("saves"), b"not-a-dir").unwrap();
        let err = new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("fs.readFailed"), "{err}");

        // 3. On Unix (when not running as root), a permission-denied saves/ directory propagates
        //    PermissionDenied instead of looping or treating slots as free.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::remove_dir_all(&d);
            let saves = d.join("saves");
            std::fs::create_dir_all(&saves).unwrap();
            let slot = saves.join("ie2firestorm.sav");
            std::fs::write(&slot, crate::saves::tests_save()).unwrap();
            std::fs::set_permissions(&slot, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&slot).is_err() {
                let err = new_save_of(&d, crate::cartridge::version_of("BEEF").unwrap()).unwrap_err();
                assert_eq!(crate::error::code_of(&err).as_deref(), Some("fs.readFailed"), "{err}");
            }
            let _ = std::fs::set_permissions(&slot, std::fs::Permissions::from_mode(0o644));
        }

        let _ = std::fs::remove_dir_all(&d);
    }
}
