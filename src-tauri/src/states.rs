//! The quick saves (savestates) of the game, as the engine writes them (`runtime/src/savestate.cpp`):
//! `savestates/<stem>-slot<N>.state`, and `savestates/mods-<16 hex digits>/<stem>-slot<N>.state`
//! for each set of mods that changes the game's files (the engine's mods fingerprint: turning
//! mods on and off neither overwrites nor hides the states of another set; the same files give the
//! same fingerprint again). Beside each state, `.state.png` (the top screen when it was saved) and
//! `.state.txt` (the place, as Discord shows it); in a set's folder, `mods.txt` names its mods.
//!
//! The file starts with a 48-byte header: "IE3STATE", the format version (u32 at 8), the build
//! fingerprint (u64 at 16), the time it was saved (u64 at 24, seconds since 1970), the size and the
//! hash of the rest. The launcher only reads the magic and the time.
//!
//! The 3DS engine (Inazuma Eleven 3, `ie-recomp-engine-3ds` `runtime/src/savestate.cpp`) writes
//! the same files under the same names (`savestates/<stem>-slot<N>.state`, `.state.png`,
//! `.state.txt`) with a 56-byte header that starts "CTRSTATE": the time is also the u64 at 24.

use crate::cartridge::Version;
use crate::error::fail;
use serde::Serialize;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"IE3STATE";
/// The 3DS engine's states (Inazuma Eleven 3).
const MAGIC_3DS: &[u8; 8] = b"CTRSTATE";
const HEADER: usize = 48;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StateFile {
    /// Its path in `savestates/` ("ie2firestorm-slot1.state", "mods-0123…/ie2firestorm-slot1.state"),
    /// used as the identifier.
    pub id: String,
    pub slot: u32,
    /// The set of mods it was made with (the 16 hex digits of `mods-…`); none: the game's own files.
    pub mods: Option<String>,
    /// The mods of that set ("Name v1.0"), from its `mods.txt`; empty when the game did not write it.
    pub mod_names: Vec<String>,
    /// When it was saved (the header's time), in milliseconds since 1970; the file's date if the
    /// header cannot be read.
    pub saved: u64,
    pub size: u64,
    /// The header is not the engine's: the game will say it is damaged.
    pub damaged: bool,
    /// Its picture (`.state.png`), to show it.
    pub thumbnail: Option<String>,
    /// Where it was saved (`.state.txt`), if the game wrote it.
    pub place: Option<String>,
}

/// The folders that hold a version's states: `savestates/` and its `mods-*/`.
fn folders(states: &Path) -> Vec<(PathBuf, Option<String>)> {
    let mut out = vec![(states.to_path_buf(), None)];
    let mut sets: Vec<(PathBuf, Option<String>)> = std::fs::read_dir(states)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let hex = name.strip_prefix("mods-")?;
            (hex.len() == 16 && hex.bytes().all(|c| c.is_ascii_hexdigit())).then(|| (e.path(), Some(hex.to_string())))
        })
        .collect();
    sets.sort();
    out.extend(sets);
    out
}

/// The slot of a file name of the version (`<stem>-slot<N>.state`).
fn slot_of(name: &str, v: &Version) -> Option<u32> {
    name.strip_prefix(v.stem)?.strip_prefix("-slot")?.strip_suffix(".state")?.parse().ok()
}

/// The mods a set's folder names (`mods.txt`, one per line).
fn mod_names(dir: &Path) -> Vec<String> {
    let text = std::fs::read(dir.join("mods.txt")).map(|b| String::from_utf8_lossy(&b[..b.len().min(4096)]).into_owned()).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

fn read_state(path: &Path, id: String, slot: u32, mods: Option<String>, mod_names: Vec<String>) -> Option<StateFile> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut header = [0u8; HEADER];
    let read = std::fs::File::open(path).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut header));
    let damaged = read.is_err() || (&header[..8] != MAGIC && &header[..8] != MAGIC_3DS);
    let file_time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
    let saved = if damaged { file_time } else { u64::from_le_bytes(header[24..32].try_into().unwrap()) * 1000 };
    let side = |ext: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        PathBuf::from(p)
    };
    let png = side(".png");
    let place = std::fs::read(side(".txt")).ok().map(|b| String::from_utf8_lossy(&b[..b.len().min(256)]).trim().to_string()).filter(|s| !s.is_empty());
    Some(StateFile { id, slot, mods, mod_names, saved, size: meta.len(), damaged, thumbnail: png.is_file().then(|| png.display().to_string()), place })
}

/// The quick saves of version `v` in `states` (`savestates/`): first those without mods, then
/// each set of mods; by slot.
pub fn list(states: &Path, v: &Version) -> Vec<StateFile> {
    let mut out = Vec::new();
    for (dir, mods) in folders(states) {
        let names = if mods.is_some() { mod_names(&dir) } else { Vec::new() };
        let mut found: Vec<StateFile> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let slot = slot_of(&name, v)?;
                let id = match &mods {
                    Some(hex) => format!("mods-{hex}/{name}"),
                    None => name,
                };
                read_state(&e.path(), id, slot, mods.clone(), names.clone())
            })
            .collect();
        found.sort_by_key(|s| s.slot);
        out.extend(found);
    }
    out
}

/// Deletes a quick save of version `v` for good, with its picture and place. A set of mods left
/// without any file loses its folder.
pub fn delete(states: &Path, v: &Version, id: &str) -> Result<(), String> {
    if !list(states, v).iter().any(|s| s.id == id) || id.contains('\\') || id.contains("..") {
        return Err(fail("states.notAState").with("id", id).into());
    }
    let path = states.join(id);
    std::fs::remove_file(&path).map_err(|e| fail("states.deleteFailed").with("id", id).detail(e))?;
    for ext in [".png", ".txt"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(PathBuf::from(p));
    }
    if let Some(parent) = path.parent().filter(|p| *p != states) {
        // Its list of mods goes with the last state of the set (of any version).
        let any_state = std::fs::read_dir(parent).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".state"));
        if !any_state {
            let _ = std::fs::remove_file(parent.join("mods.txt"));
        }
        let _ = std::fs::remove_dir(parent); // only if empty
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cartridge::{version_of, versions};
    use crate::error::code_of;

    fn state(path: &Path, time: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut d = vec![0u8; HEADER + 16];
        d[..8].copy_from_slice(MAGIC);
        d[24..32].copy_from_slice(&time.to_le_bytes());
        std::fs::write(path, d).unwrap();
    }

    #[test]
    fn list_and_delete() {
        let s = std::env::temp_dir().join(format!("ie2-states-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&s);
        let (fire, ice) = (&versions()[0], version_of("BEBF").unwrap());
        state(&s.join("ie2firestorm-slot2.state"), 1_700_000_000);
        state(&s.join("ie2firestorm-slot1.state"), 1_700_000_100);
        std::fs::write(s.join("ie2firestorm-slot1.state.png"), b"png").unwrap();
        std::fs::write(s.join("ie2firestorm-slot1.state.txt"), b"Inazuma Town\n").unwrap();
        state(&s.join("ie2blizzard-slot1.state"), 1);
        state(&s.join("mods-0123456789abcdef/ie2firestorm-slot3.state"), 5);
        std::fs::write(s.join("mods-0123456789abcdef/mods.txt"), b"Elite v1.2\nEditor v1\n").unwrap();
        std::fs::write(s.join("ie2firestorm-slot4.state"), b"short").unwrap();
        std::fs::write(s.join("ie2firestorm-slot1.state.tmp"), b"x").unwrap();
        std::fs::create_dir_all(s.join("mods-nothex")).unwrap();

        let l = list(&s, fire);
        let ids: Vec<&str> = l.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["ie2firestorm-slot1.state", "ie2firestorm-slot2.state", "ie2firestorm-slot4.state", "mods-0123456789abcdef/ie2firestorm-slot3.state"]);
        assert_eq!(l[0].saved, 1_700_000_100_000);
        assert_eq!(l[0].place.as_deref(), Some("Inazuma Town"));
        assert!(l[0].thumbnail.as_deref().is_some_and(|t| t.ends_with("ie2firestorm-slot1.state.png")));
        assert!(l[2].damaged && !l[0].damaged);
        assert_eq!(l[3].mods.as_deref(), Some("0123456789abcdef"));
        assert_eq!(l[3].mod_names, ["Elite v1.2", "Editor v1"]);
        assert!(l[0].mod_names.is_empty());
        assert_eq!(list(&s, ice).len(), 1);

        delete(&s, fire, "ie2firestorm-slot1.state").unwrap();
        assert!(!s.join("ie2firestorm-slot1.state.png").exists() && !s.join("ie2firestorm-slot1.state.txt").exists());
        delete(&s, fire, "mods-0123456789abcdef/ie2firestorm-slot3.state").unwrap();
        assert!(!s.join("mods-0123456789abcdef").exists());
        assert_eq!(code_of(&delete(&s, fire, "ie2blizzard-slot1.state").unwrap_err()).as_deref(), Some("states.notAState"));
        assert!(delete(&s, fire, "../x.state").is_err());
        assert_eq!(list(&s, fire).len(), 2);
        std::fs::remove_dir_all(&s).unwrap();
    }

    /// Inazuma Eleven 3's states (3DS engine): "CTRSTATE", 56-byte header, the time at 24.
    #[test]
    fn states_of_the_3ds_engine() {
        let s = std::env::temp_dir().join(format!("ie3-states-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&s);
        let (ogre, esit) = (version_of("AXGP").unwrap(), version_of("AXGZ").unwrap());
        let write = |name: &str, magic: &[u8; 8], time: u64| {
            std::fs::create_dir_all(&s).unwrap();
            let mut d = vec![0u8; 56 + 16];
            d[..8].copy_from_slice(magic);
            d[24..32].copy_from_slice(&time.to_le_bytes());
            std::fs::write(s.join(name), d).unwrap();
        };
        write("ie3ogre-slot1.state", MAGIC_3DS, 1_766_000_000);
        write("ie3ogre-esit-slot2.state", MAGIC_3DS, 1_766_000_100);
        write("ie3ogre-slot3.state", b"NOTSTATE", 7);
        std::fs::write(s.join("ie3ogre-slot1.state.txt"), b"Raimon Gate\n").unwrap();

        let l = list(&s, ogre);
        let ids: Vec<&str> = l.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["ie3ogre-slot1.state", "ie3ogre-slot3.state"], "the En/Es/It edition's states stay apart");
        assert!(!l[0].damaged && l[1].damaged);
        assert_eq!(l[0].saved, 1_766_000_000_000);
        assert_eq!(l[0].place.as_deref(), Some("Raimon Gate"));
        assert_eq!(list(&s, esit).len(), 1);
        delete(&s, ogre, "ie3ogre-slot1.state").unwrap();
        assert!(!s.join("ie3ogre-slot1.state.txt").exists());
        std::fs::remove_dir_all(&s).unwrap();
    }
}
