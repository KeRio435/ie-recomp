//! The launcher installed by a game catalog (roadmap 2.7.b and 6.1): Quiver Launcher and
//! RecompLauncher install the portable archive (`IE-Recomp-X.Y.Z-Windows-x64.zip`,
//! `IE-Recomp-X.Y.Z-Linux-x64.tar.xz` or `.AppImage`), read `recomplauncher.json` beside the
//! program, run `--prepare` once (cli.rs), then `--play`.
//!
//! Both start the program with `RECOMPLAUNCHER=1` and `RECOMPLAUNCHER_DATA` (the game's
//! `recompdata` folder), and `recomplauncher.json` passes `--data {data}` too. When either is
//! there, the launcher is **managed**:
//!
//! - everything it writes goes in that folder (settings, saves, mods, screenshots, logs, the
//!   cartridge copy, the built game, the web view's data): paths.rs, `Paths::catalog`;
//! - it never updates itself or downloads a kit: the catalog installs every release, and the kit
//!   is the one in the archive (`sdk/` beside the program, or at the root of the AppImage);
//! - Settings › Updates says who keeps it up to date.
//!
//! Quiver's "open the game's own launcher" removes `RECOMPLAUNCHER` and `--play` but keeps the
//! data folder: the window then opens on the same files.
//!
//! **The settings on the catalog's page.** `recomplauncher.json` lists the most useful game
//! settings (`settings`), which both catalogs show on the game's page and write to one file,
//! `{data}/catalog-settings.ini` (`config`). The format has one list of settings per release,
//! while each version of each game reads its own file (`ie2firestorm.ini`, `ie2blizzard-en.ini`,
//! `ie1it.ini`...: `game::ini_of`). So `--play` carries them over: before the game starts, the
//! keys of [`SETTINGS_KEYS`] found in the catalog's file go to the played version's file
//! ([`settings_to_game`]); once it closes, that file's values, as the game reads them (changed
//! in its pause menu, say), go back to the catalog's file ([`settings_from_game`]), so the page
//! shows them and the next version played gets them too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The data folder given on the command line (`--data`), which wins over `RECOMPLAUNCHER_DATA`.
static DATA_ARG: OnceLock<PathBuf> = OnceLock::new();

/// Remembers the data folder given on the command line (cli.rs, before anything reads a path).
pub fn set_data_arg(dir: PathBuf) {
    let _ = DATA_ARG.set(dir);
}

fn env_set(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// The catalog's data folder: `--data`, else `RECOMPLAUNCHER_DATA`.
pub fn data_dir() -> Option<PathBuf> {
    DATA_ARG.get().cloned().or_else(|| env_set("RECOMPLAUNCHER_DATA").map(PathBuf::from))
}

/// The launcher was started by a game catalog: no update of its own, nothing downloaded,
/// everything written in the catalog's data folder.
pub fn managed() -> bool {
    env_set("RECOMPLAUNCHER").is_some_and(|v| v != "0") || data_dir().is_some()
}

/// The catalog's name for Settings › Updates, when it says it: RecompLauncher gives its version
/// (`RECOMPLAUNCHER_VERSION`); Quiver Launcher gives none, so the interface names both.
pub fn managed_by() -> Option<&'static str> {
    if !managed() {
        return None;
    }
    Some(if from_recomplauncher() { "RecompLauncher" } else { "" })
}

/// Started by RecompLauncher, which runs the setup step (`--prepare`) itself: it says its
/// version. Quiver Launcher does not, and never runs that step.
pub fn from_recomplauncher() -> bool {
    env_set("RECOMPLAUNCHER_VERSION").is_some()
}

/// The kit in the archive: `sdk/` beside the program (the zip, the tarball), at the root of
/// the AppImage when the program is `usr/bin/<name>` inside it, or beside the Mac app when the
/// program is `<name>.app/Contents/MacOS/<name>` (outside the app, whose signature covers it).
pub fn bundled_kit() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut places = vec![dir.join("sdk")];
    if let Some(appdir) = env_set("APPDIR") {
        places.push(PathBuf::from(appdir).join("sdk"));
    }
    if dir.ends_with("Contents/MacOS") {
        if let Some(beside) = dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            places.push(beside.join("sdk"));
        }
    }
    if dir.ends_with("usr/bin") {
        if let Some(root) = dir.parent().and_then(|p| p.parent()) {
            places.push(root.join("sdk"));
        }
    }
    places.into_iter().find(|p| p.join("version.txt").is_file())
}

/// The catalog's settings file, in the data folder (`config` of `recomplauncher.json`).
pub const SETTINGS_FILE: &str = "catalog-settings.ini";

/// The game settings on the catalog's page, `section.key` of the game's .ini (game_settings.rs
/// says the values each accepts); `recomplauncher.json` writes them as `section/key`.
pub const SETTINGS_KEYS: &[&str] = &[
    "video.fullscreen",
    "video.widescreen",
    "video.second_window",
    "video.resolution_3d",
    "video.filter",
    "video.fps_cap",
    "video.interpolate_3d",
    "video.smooth_textures",
    "video.vsync",
    "video.api",
    "video.post_aa",
    "video.upscaler",
    "audio.volume",
    "game.fast_forward_speed",
    "game.rewind_seconds",
];

fn split(id: &str) -> (&str, &str) {
    id.split_once('.').expect("section.key")
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// Before the game starts: the settings the catalog's file has go to the version's file
/// (`game_ini`); a value the game would not accept is left out. True when the file changed.
pub fn settings_to_game(data: &Path, game_ini: &Path) -> Result<bool, String> {
    settings_to_game_for(data, game_ini, false)
}

/// Version-aware [`settings_to_game`]: omits DS-only settings (`game.rewind_seconds`,
/// `video.api = d3d12`) when writing a Nintendo 3DS INI file.
pub fn settings_to_game_for(data: &Path, game_ini: &Path, is_3ds: bool) -> Result<bool, String> {
    let Ok(picked) = std::fs::read_to_string(data.join(SETTINGS_FILE)) else { return Ok(false) };
    let before = std::fs::read_to_string(game_ini).unwrap_or_default();
    let mut text = before.clone();
    for id in SETTINGS_KEYS {
        let (section, key) = split(id);
        let Some(value) = crate::game::ini_get(&picked, section, key) else { continue };
        let value = value.trim_matches('"').to_string();
        if let Ok(out) = crate::game_settings::write_text_for(&text, &BTreeMap::from([(id.to_string(), value)]), is_3ds) {
            text = out;
        }
    }
    if text == before {
        return Ok(false);
    }
    write(game_ini, &text).map(|_| true)
}

/// Once the game has closed: the version's settings, as the game reads them, go back to the
/// catalog's file (made if needed), for the catalog's page and the next version played.
pub fn settings_from_game(data: &Path, game_ini: &Path) -> Result<(), String> {
    settings_from_game_for(data, game_ini, false)
}

/// Version-aware [`settings_from_game`]: preserves DS-only keys (`game.rewind_seconds`) in the
/// shared catalog file when syncing back from a 3DS INI that has no rewind.
pub fn settings_from_game_for(data: &Path, game_ini: &Path, is_3ds: bool) -> Result<(), String> {
    let Ok(game) = std::fs::read_to_string(game_ini) else { return Ok(()) };
    let now = crate::game_settings::read_text_for(&game, is_3ds);
    let path = data.join(SETTINGS_FILE);
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    let mut text = before.clone();
    for id in SETTINGS_KEYS {
        if is_3ds && *id == "game.rewind_seconds" {
            continue;
        }
        let (section, key) = split(id);
        if let Some(value) = now.get(*id) {
            if crate::game::ini_get(&text, section, key).as_deref() != Some(value.as_str()) {
                text = crate::game::ini_set(&text, section, key, value);
            }
        }
    }
    if text == before {
        return Ok(());
    }
    write(&path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalog's picks reach the played version's file, a bad value is left out, and the
    /// game's own changes come back to the catalog's file.
    #[test]
    fn settings_round_trip() {
        let d = std::env::temp_dir().join(format!("ie-catalog-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let game = d.join("ie2blizzard-en.ini");
        // No catalog file yet: the game's file is not touched (nor made).
        assert!(!settings_to_game(&d, &game).unwrap());
        assert!(!game.exists());
        std::fs::write(d.join(SETTINGS_FILE), "[video]\nwidescreen=16:10\nsecond_window=true\nfps_cap=30\nresolution_3d=99\n[audio]\nvolume=50\n").unwrap();
        std::fs::write(&game, "; mine\n[video]\nwidescreen = off\nresolution_3d = 3\nlayout = stacked\n").unwrap();
        assert!(settings_to_game(&d, &game).unwrap());
        let text = std::fs::read_to_string(&game).unwrap();
        let read = crate::game_settings::read_text(&text);
        assert_eq!(
            (read["video.widescreen"].as_str(), read["video.second_window"].as_str(), read["video.fps_cap"].as_str(), read["video.resolution_3d"].as_str(), read["audio.volume"].as_str()),
            ("16:10", "true", "30", "3", "50")
        );
        assert!(text.starts_with("; mine\n") && text.contains("layout = stacked"));
        // Nothing new: nothing written.
        assert!(!settings_to_game(&d, &game).unwrap());
        // The pause menu changed the vsync: it comes back, with every other setting of the page.
        std::fs::write(&game, text.replace("[video]\n", "[video]\nvsync = off\n")).unwrap();
        settings_from_game(&d, &game).unwrap();
        let back = std::fs::read_to_string(d.join(SETTINGS_FILE)).unwrap();
        for id in SETTINGS_KEYS {
            let (section, key) = split(id);
            assert!(crate::game::ini_get(&back, section, key).is_some(), "{id}");
        }
        assert_eq!(crate::game::ini_get(&back, "video", "vsync").as_deref(), Some("off"));
        assert_eq!(crate::game::ini_get(&back, "video", "fps_cap").as_deref(), Some("30"));
        assert_eq!(crate::game::ini_get(&back, "video", "second_window").as_deref(), Some("true"));
        assert_eq!(crate::game::ini_get(&back, "video", "resolution_3d").as_deref(), Some("3"));
        assert_eq!(crate::game::ini_get(&back, "game", "rewind_seconds").as_deref(), Some("30"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_round_trip_3ds_omits_rewind_and_d3d12() {
        let d = std::env::temp_dir().join(format!("ie-catalog-settings-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let game = d.join("ie3ogre.ini");
        std::fs::write(
            d.join(SETTINGS_FILE),
            "[video]\nwidescreen=16:10\napi=d3d12\n[audio]\nvolume=55\n[game]\nfast_forward_speed=6\nrewind_seconds=90\n",
        )
        .unwrap();
        std::fs::write(&game, "[video]\napi = vulkan\n").unwrap();

        assert!(settings_to_game_for(&d, &game, true).unwrap());
        let raw = std::fs::read_to_string(&game).unwrap();
        assert_eq!(crate::game::ini_get(&raw, "video", "widescreen").as_deref(), Some("16:10"));
        assert_eq!(crate::game::ini_get(&raw, "video", "api").as_deref(), Some("vulkan"), "d3d12 must not overwrite 3DS api");
        assert_eq!(crate::game::ini_get(&raw, "audio", "volume").as_deref(), Some("55"));
        assert_eq!(crate::game::ini_get(&raw, "game", "fast_forward_speed").as_deref(), Some("6"));
        assert_eq!(crate::game::ini_get(&raw, "game", "rewind_seconds"), None, "3DS INI must omit DS-only rewind_seconds");

        // Closing IE3 3DS syncs supported settings back without clobbering DS rewind_seconds.
        std::fs::write(&game, raw.replace("volume = 55", "volume = 40")).unwrap();
        settings_from_game_for(&d, &game, true).unwrap();
        let back = std::fs::read_to_string(d.join(SETTINGS_FILE)).unwrap();
        assert_eq!(crate::game::ini_get(&back, "audio", "volume").as_deref(), Some("40"));
        assert_eq!(crate::game::ini_get(&back, "game", "rewind_seconds").as_deref(), Some("90"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The test process is not started by a catalog (unless the developer runs the tests from
    /// one): nothing is managed, and the folders are the usual ones.
    #[test]
    fn not_managed_by_default() {
        if std::env::var_os("RECOMPLAUNCHER").is_some() || std::env::var_os("RECOMPLAUNCHER_DATA").is_some() {
            return;
        }
        assert!(DATA_ARG.get().is_none() || data_dir().is_some());
        if DATA_ARG.get().is_none() {
            assert!(!managed());
            assert_eq!(managed_by(), None);
        }
    }
}
