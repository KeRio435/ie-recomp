//! The game's screenshots (roadmap 2.3.e-4): the PNGs in the `screenshots/` folder, taken with
//! the screenshot key (F12 by default), and the BMPs put there, like the old Gallery
//! (`launcher/gallery.cpp`). Their name is the date: they are not tied to any save.

use crate::error::fail;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotFile {
    /// The file name, used as the identifier.
    pub id: String,
    /// The full path, to show it (Tauri's `asset:` protocol).
    pub path: String,
    /// Date of the last change, in milliseconds since 1970.
    pub modified: u64,
}

/// The screenshots of a folder, most recent first (regular files only, never symlinks).
pub fn list(dir: &Path) -> Vec<ShotFile> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<ShotFile> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("png") || x.eq_ignore_ascii_case("bmp")))
        .filter_map(|e| {
            let ft = e.file_type().ok()?;
            if !ft.is_file() {
                return None;
            }
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
            Some(ShotFile { id: e.file_name().to_string_lossy().into_owned(), path: e.path().to_string_lossy().into_owned(), modified })
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.id.cmp(&a.id)));
    out
}

/// Checks that `id` is a plain non-symlink file canonically located directly inside `dir`.
fn checked_shot(dir: &Path, id: &str) -> Option<std::path::PathBuf> {
    if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') || id.contains("..") {
        return None;
    }
    let path = dir.join(id);
    if path.symlink_metadata().ok()?.file_type().is_symlink() {
        return None;
    }
    let canon_dir = std::fs::canonicalize(dir).ok()?;
    let canon_path = std::fs::canonicalize(&path).ok()?;
    if canon_path.parent() != Some(canon_dir.as_path()) || !canon_path.is_file() {
        return None;
    }
    list(dir).iter().any(|s| s.id == id).then_some(path)
}

/// Sets a screenshot aside in `.deleted/` of its folder (nothing is erased for good; the list
/// does not look into folders).
pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    let Some(from) = checked_shot(dir, id) else {
        return Err(fail("shots.notAShot").with("id", id).into());
    };
    let bin = dir.join(".deleted");
    std::fs::create_dir_all(&bin).map_err(|e| fail("fs.createFailed").with("path", bin.display()).detail(e))?;
    let to = (0..).map(|n| if n == 0 { bin.join(id) } else { bin.join(format!("{n}-{id}")) }).find(|p| !p.exists()).unwrap();
    std::fs::rename(&from, &to).map_err(|e| fail("shots.deleteFailed").with("id", id).detail(e).into())
}

/// The screenshots set aside in `.deleted/` of the folder, most recent first (their id is their
/// name there).
pub fn list_deleted(dir: &Path) -> Vec<ShotFile> {
    list(&dir.join(".deleted"))
}

/// The name a set-aside screenshot had: `delete` adds "<n>-" when the name was taken.
fn first_name(name: &str) -> &str {
    match name.split_once('-') {
        Some((n, rest)) if !n.is_empty() && !rest.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => rest,
        _ => name,
    }
}

/// Puts a set-aside screenshot back in the folder, under its first name when it is free, else
/// "<n>-<name>" (never over another file); returns its name.
pub fn restore(dir: &Path, id: &str) -> Result<String, String> {
    let bin = dir.join(".deleted");
    let Some(from) = checked_shot(&bin, id) else {
        return Err(fail("shots.notDeleted").with("id", id).into());
    };
    let first = first_name(id);
    let name = (0..).map(|n| if n == 0 { first.to_string() } else { format!("{n}-{first}") }).find(|n| !dir.join(n).exists()).unwrap();
    std::fs::rename(from, dir.join(&name)).map_err(|e| fail("shots.restoreFailed").with("id", id).detail(e))?;
    Ok(name)
}

/// The clipboard, kept open: on Linux (X11), what was copied stays only while it is.
static CLIPBOARD: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);

/// Runs `f` with the shared system clipboard (kept open so Linux X11 keeps what was copied).
/// If an operation fails (e.g. a broken display connection), the cached handle is dropped so the
/// next attempt opens a fresh clipboard connection.
pub(crate) fn with_clipboard<T>(err_code: &'static str, f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
    let mut slot = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new().map_err(|e| fail(err_code).detail(e))?);
    }
    match f(slot.as_mut().unwrap()) {
        Ok(v) => Ok(v),
        Err(e) => {
            *slot = None;
            Err(fail(err_code).detail(e).into())
        }
    }
}

/// Copies a screenshot (PNG or BMP) to the system's clipboard, as a picture.
pub fn copy(dir: &Path, id: &str) -> Result<(), String> {
    let Some(path) = checked_shot(dir, id) else {
        return Err(fail("shots.notAShot").with("id", id).into());
    };
    let picture = image::open(path).map_err(|e| fail("shots.copyFailed").detail(e))?.into_rgba8();
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let data = arboard::ImageData { width, height, bytes: picture.into_raw().into() };
    with_clipboard("shots.copyFailed", |c| c.set_image(data))
}

/// Opens a folder in the system's file explorer (created if it does not exist yet).
pub fn open_folder(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut cmd = std::process::Command::new(program);
    cmd.arg(dir);
    crate::process::spawn_reaped(&mut cmd).map_err(|e| fail("folders.openFailed").with("path", dir.display()).detail(e).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder() {
        let dir = std::env::temp_dir().join(format!("ie2-shots-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("subfolder.png")).unwrap();
        std::fs::write(dir.join("ie2-20261206-101500.png"), b"x").unwrap();
        std::fs::write(dir.join("old.BMP"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        let mut ids: Vec<String> = list(&dir).into_iter().map(|s| s.id).collect();
        ids.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(ids, ["ie2-20261206-101500.png", "old.BMP"]);
    }

    #[test]
    fn delete_sets_aside() {
        let dir = std::env::temp_dir().join(format!("ie2-shots-del-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"1").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        delete(&dir, "a.png").unwrap();
        std::fs::write(dir.join("a.png"), b"2").unwrap();
        delete(&dir, "a.png").unwrap();
        assert!(delete(&dir, "notes.txt").is_err());
        assert!(delete(&dir, "../a.png").is_err());
        assert!(delete(&dir, "a.png").is_err());
        assert!(list(&dir).is_empty());
        assert_eq!(std::fs::read_dir(dir.join(".deleted")).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restore_deleted() {
        let dir = std::env::temp_dir().join(format!("ie2-shots-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ie1-20261206-101500.png"), b"1").unwrap();
        delete(&dir, "ie1-20261206-101500.png").unwrap();
        std::fs::write(dir.join("ie1-20261206-101500.png"), b"2").unwrap();
        delete(&dir, "ie1-20261206-101500.png").unwrap();
        let mut ids: Vec<String> = list_deleted(&dir).into_iter().map(|s| s.id).collect();
        ids.sort();
        assert_eq!(ids, ["1-ie1-20261206-101500.png", "ie1-20261206-101500.png"]);
        assert_eq!(restore(&dir, "1-ie1-20261206-101500.png").unwrap(), "ie1-20261206-101500.png");
        assert_eq!(std::fs::read(dir.join("ie1-20261206-101500.png")).unwrap(), b"2");
        // Its name is taken: it keeps the one it had aside.
        assert_eq!(restore(&dir, "ie1-20261206-101500.png").unwrap(), "1-ie1-20261206-101500.png");
        assert!(list_deleted(&dir).is_empty());
        assert!(restore(&dir, "ie1-20261206-101500.png").is_err() && restore(&dir, "../x.png").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_folder() {
        assert!(list(Path::new("/nowhere/ie2")).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_rejected() {
        let dir = std::env::temp_dir().join(format!("ie2-shots-sym-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let shots = dir.join("shots");
        std::fs::create_dir_all(&shots).unwrap();
        let outside = dir.join("outside.png");
        std::fs::write(&outside, b"x").unwrap();
        std::os::unix::fs::symlink(&outside, shots.join("link.png")).unwrap();
        assert!(list(&shots).is_empty(), "symlinks must not be listed");
        assert!(delete(&shots, "link.png").is_err(), "symlinks must not be deleted");
        assert!(copy(&shots, "link.png").is_err(), "symlinks must not be copied");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
