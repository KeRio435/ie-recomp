//! Where the launcher keeps things (decision record 0005): the player's data apart from the
//! launcher, so that a reinstall, even months later, loses none of it.
//!
//! | What                                     | Windows                   | Linux                        | macOS                                     |
//! |------------------------------------------|---------------------------|------------------------------|-------------------------------------------|
//! | settings, saves, mods, safety copies     | `%APPDATA%\IE Recomp`     | `~/.local/share/ie-recomp`    | `~/Library/Application Support/IE Recomp` |
//! | screenshots                              | `Pictures\IE Recomp`      | `~/Pictures/IE Recomp`        | `~/Pictures/IE Recomp`                    |
//! | copied cartridge, prepared game          | `%LOCALAPPDATA%\IE Recomp`| `~/.local/share/ie-recomp`    | `~/Library/Application Support/IE Recomp` |
//!
//! The development launcher (`dev_mode`: `IE_RECOMP_DEV_KIT` or `IE_RECOMP_DEV=1`) has the same
//! layout under its own names, `IE Recomp Dev` (`ie-recomp-dev` on Linux): `%APPDATA%\IE Recomp
//! Dev`, `%LOCALAPPDATA%\IE Recomp Dev`, `Pictures\IE Recomp Dev`. It never touches the player's
//! folders, and its web view keeps its own data (`webview/` in its local folder: the interface's
//! language, music, gamepad) instead of the installed launcher's.
//!
//! `IE_RECOMP_DIR` puts everything in a single folder (tests, or a throwaway development folder);
//! it wins over the rest.
//!
//! Installed by a game catalog (catalog.rs: `--data`, `RECOMPLAUNCHER_DATA`), everything is in the
//! catalog's data folder (`Paths::catalog`): settings, saves and logs at its root, `screenshots/`,
//! `cartridge/`, `game/`, `webview/`.

use std::path::{Path, PathBuf};

/// The folder name: each system's convention.
const NAME: &str = if cfg!(target_os = "linux") { "ie-recomp" } else { "IE Recomp" };
/// The development launcher's.
const DEV_NAME: &str = if cfg!(target_os = "linux") { "ie-recomp-dev" } else { "IE Recomp Dev" };
/// The pictures folder's name (the same on every system).
const PICTURES: &str = "IE Recomp";
const DEV_PICTURES: &str = "IE Recomp Dev";

/// The launcher runs for development: a kit built by hand (`IE_RECOMP_DEV_KIT`, updates.rs) or
/// `IE_RECOMP_DEV=1`. It then uses its own folders (`IE Recomp Dev`).
pub fn dev_mode() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0");
    set(crate::updates::DEV_KIT_VAR) || set("IE_RECOMP_DEV")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paths {
    /// Settings (`ie2firestorm.ini`), `saves/`, `mods/`, `savestates/`, `logs/`, `backups/`.
    pub data: PathBuf,
    /// The screenshots.
    pub shots: PathBuf,
    /// The cartridge copy (`cartridge/`) and the prepared game (`game/`).
    pub local: PathBuf,
    /// Everything in a single folder (`IE_RECOMP_DIR`): the game is at its root.
    pub single: bool,
}

impl Paths {
    /// Everything in a single folder, like the old launcher (development, tests).
    pub fn single(dir: PathBuf) -> Paths {
        Paths { shots: dir.join("screenshots"), local: dir.clone(), data: dir, single: true }
    }

    pub fn system() -> Paths {
        if let Some(dir) = std::env::var_os("IE_RECOMP_DIR") {
            return Paths::single(PathBuf::from(dir));
        }
        if let Some(dir) = crate::catalog::data_dir() {
            return Paths::catalog(dir);
        }
        let home = dirs::home_dir().unwrap_or_default();
        let data = dirs::data_dir().unwrap_or_else(|| home.clone());
        let local = dirs::data_local_dir().unwrap_or(home);
        Paths::under(&data, &local, dirs::picture_dir().as_deref(), dev_mode())
    }

    /// Everything in the data folder a game catalog gives (catalog.rs), nothing elsewhere: the
    /// same layout as the player's folders, with the local folder's content beside the data.
    pub fn catalog(dir: PathBuf) -> Paths {
        Paths { shots: dir.join("screenshots"), local: dir.clone(), data: dir, single: false }
    }

    /// The folders under the system's data, local data and pictures folders: the player's
    /// (`IE Recomp`) or the development launcher's (`IE Recomp Dev`).
    pub fn under(data: &Path, local: &Path, pictures: Option<&Path>, dev: bool) -> Paths {
        let (name, shots_name) = if dev { (DEV_NAME, DEV_PICTURES) } else { (NAME, PICTURES) };
        let data = data.join(name);
        let shots = pictures.map(|p| p.join(shots_name)).unwrap_or_else(|| data.join("screenshots"));
        Paths { shots, local: local.join(name), data, single: false }
    }

    /// The web view's own data in development (cookies, local storage: the interface's
    /// language, music, gamepad), apart from the installed launcher's.
    pub fn webview(&self) -> PathBuf {
        self.local.join("webview")
    }

    pub fn saves(&self) -> PathBuf {
        self.data.join("saves")
    }

    pub fn mods(&self) -> PathBuf {
        self.data.join("mods")
    }

    /// The prepared game's folder: the executable, the .pak, the achievements.
    pub fn game(&self) -> PathBuf {
        if self.single { self.local.clone() } else { self.local.join("game") }
    }

    pub fn cartridge(&self) -> PathBuf {
        self.local.join("cartridge")
    }

    /// Lightweight disk cache of identified cartridge metadata (`meta.json`, cartridge.rs).
    pub fn cartridge_meta(&self) -> PathBuf {
        self.local.join("meta.json")
    }

    /// The safety copies (backups.rs).
    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }

    /// A version's illustrations and icon, read from its own cartridge (art.rs):
    /// `art-ie2firestorm/`, `art-ie2blizzard/`, `art-ie3ogre/`, ...
    pub fn art_of(&self, v: &crate::cartridge::Version) -> PathBuf {
        self.local.join(format!("art-{}", v.stem))
    }

    /// Where older launchers put a version's illustrations: `art/` for Tempête de Feu,
    /// `art-ie2glace/` for Tempête de Glace (rename.rs).
    pub fn old_art_of(&self, v: &crate::cartridge::Version) -> PathBuf {
        if v.code == crate::cartridge::versions()[0].code { self.local.join("art") } else { self.local.join(format!("art-{}", v.old_stem)) }
    }

    /// Pictures the player or the owner chose for the home page, one per version
    /// (`backgrounds/ie2blizzard.webp`): never shipped, only read (lib.rs `background`).
    pub fn backgrounds(&self) -> PathBuf {
        self.data.join("backgrounds")
    }

    /// The track of the launcher's music being played, decoded from the cartridge (music.rs).
    pub fn music(&self) -> PathBuf {
        self.local.join("music")
    }

    /// The files downloaded by updates (updates.rs).
    pub fn downloads(&self) -> PathBuf {
        self.local.join("downloads")
    }
}

/// The launcher's identifier until 2026-12-06 (now `fr.ierecomp.launcher`): its web view data
/// folder, `%LOCALAPPDATA%\fr.ie2recomp.launcher`, may be left over.
pub const OLD_IDENTIFIER: &str = "fr.ie2recomp.launcher";

/// Removes the web view data folder of the launcher's old identifier, `<local>/<OLD_IDENTIFIER>`,
/// when it holds nothing but the web view's cache (`EBWebView`); anything else in it, and it
/// stays. Returns what was done, for the log (`None`: no such folder).
pub fn remove_old_webview(local: &Path) -> Option<String> {
    let dir = local.join(OLD_IDENTIFIER);
    if !dir.is_dir() {
        return None;
    }
    let others: Vec<String> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "EBWebView")
        .collect();
    if !others.is_empty() {
        return Some(format!("{} kept: it holds more than the web view's cache ({})", dir.display(), others.join(", ")));
    }
    Some(match std::fs::remove_dir_all(&dir) {
        Ok(()) => format!("{} removed (web view cache of the old identifier)", dir.display()),
        Err(e) => format!("{} kept: {e}", dir.display()),
    })
}

/// A line in `logs/startup.log` (and the terminal).
pub fn startup_log(paths: &Paths, line: &str) {
    eprintln!("[startup] {line}");
    let dir = paths.data.join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("startup.log")) {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_folder() {
        let p = Paths::single(PathBuf::from("/tmp/x"));
        assert_eq!(p.saves(), PathBuf::from("/tmp/x/saves"));
        assert_eq!(p.shots, PathBuf::from("/tmp/x/screenshots"));
        assert_eq!(p.game(), PathBuf::from("/tmp/x"));
        assert_eq!(p.cartridge(), PathBuf::from("/tmp/x/cartridge"));
        assert_eq!(p.cartridge_meta(), PathBuf::from("/tmp/x/meta.json"));
    }

    /// The development launcher: the same layout, its own folders, nothing shared.
    #[test]
    fn dev_folders() {
        let (data, local, pictures) = (PathBuf::from("/r/Roaming"), PathBuf::from("/r/Local"), PathBuf::from("/r/Pictures"));
        let player = Paths::under(&data, &local, Some(&pictures), false);
        let dev = Paths::under(&data, &local, Some(&pictures), true);
        assert_eq!(player.data, data.join(NAME));
        assert_eq!(player.local, local.join(NAME));
        assert_eq!(player.shots, pictures.join("IE Recomp"));
        assert_eq!(dev.data, data.join(DEV_NAME));
        assert_eq!(dev.local, local.join(DEV_NAME));
        assert_eq!(dev.shots, pictures.join("IE Recomp Dev"));
        assert!(DEV_NAME.ends_with("Dev") || DEV_NAME.ends_with("-dev"));
        assert_eq!((dev.saves(), dev.game(), dev.cartridge()), (data.join(DEV_NAME).join("saves"), local.join(DEV_NAME).join("game"), local.join(DEV_NAME).join("cartridge")));
        assert_eq!(dev.webview(), local.join(DEV_NAME).join("webview"));
        assert!(!dev.single);
        // Nothing of the development launcher is inside the player's folders, or the reverse.
        for (a, b) in [(&dev.data, &player.data), (&dev.local, &player.local), (&dev.shots, &player.shots)] {
            assert!(!a.starts_with(b) && !b.starts_with(a), "{} {}", a.display(), b.display());
        }
        // Without a pictures folder, the screenshots go with the data.
        assert_eq!(Paths::under(&data, &local, None, true).shots, data.join(DEV_NAME).join("screenshots"));
    }

    /// A catalog's data folder holds everything, and the game is not at its root.
    #[test]
    fn catalog_folder() {
        let d = PathBuf::from("/games/IE/recompdata");
        let p = Paths::catalog(d.clone());
        assert_eq!((p.saves(), p.mods(), p.shots.clone()), (d.join("saves"), d.join("mods"), d.join("screenshots")));
        assert_eq!((p.game(), p.cartridge(), p.webview(), p.downloads()), (d.join("game"), d.join("cartridge"), d.join("webview"), d.join("downloads")));
        assert!(!p.single);
    }

    #[test]
    fn old_webview_folder() {
        let local = std::env::temp_dir().join(format!("ie-old-webview-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&local);
        assert_eq!(remove_old_webview(&local), None);
        // Only the web view's cache: removed.
        std::fs::create_dir_all(local.join(OLD_IDENTIFIER).join("EBWebView/Default")).unwrap();
        std::fs::write(local.join(OLD_IDENTIFIER).join("EBWebView/Default/Cookies"), b"x").unwrap();
        assert!(remove_old_webview(&local).unwrap().contains("removed"));
        assert!(!local.join(OLD_IDENTIFIER).exists());
        // Anything else: kept, whole.
        std::fs::create_dir_all(local.join(OLD_IDENTIFIER).join("EBWebView")).unwrap();
        std::fs::write(local.join(OLD_IDENTIFIER).join("notes.txt"), b"mine").unwrap();
        assert!(remove_old_webview(&local).unwrap().contains("kept"));
        assert!(local.join(OLD_IDENTIFIER).join("notes.txt").is_file() && local.join(OLD_IDENTIFIER).join("EBWebView").is_dir());
        // Neighbours are never touched.
        assert!(local.exists());
        std::fs::remove_dir_all(&local).unwrap();
    }

    #[test]
    fn system_folders() {
        if std::env::var_os("IE_RECOMP_DIR").is_some() {
            return;
        }
        let p = Paths::system();
        let name = if dev_mode() { DEV_NAME } else { NAME };
        assert!(p.data.ends_with(name) && p.local.ends_with(name));
        assert!(p.game().ends_with("game") && !p.single);
    }
}
