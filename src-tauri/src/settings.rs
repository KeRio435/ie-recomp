//! The launcher's own settings, in `launcher.json` next to the player's data (the game's
//! settings stay in `ie2firestorm.ini`, which the game reads). A damaged or missing file gives the
//! default settings; an unknown setting is ignored.

use crate::backups;
use crate::error::fail;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub backups: backups::Settings,
    /// The mods that came with the game and were enabled once, "<id>@<version stem>" (mods.rs,
    /// `sync_builtin`; a bare "<id>" from launchers up to 0.1.31 counts for every version).
    pub builtin_mods_seen: Vec<String>,
    /// The version of IE2 played last (its game code, cartridge.rs `versions()`); none: the first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// How the launcher behaves (Settings › Launcher).
    pub launcher: Launcher,
    /// A random id made for the bug reports (report.rs, `install_id`): the bot limits the
    /// reports per machine with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_id: Option<String>,
    /// When the last reports were sent (seconds since 1970, the last day): report.rs limits them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reports_sent: Vec<u64>,
    /// The safety copies were moved to the 250 MB default once (`migrate`); an older file
    /// lacks it (false), a new one starts with it.
    #[serde(default)]
    pub backups_250: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            backups: backups::Settings::default(),
            builtin_mods_seen: Vec::new(),
            version: None,
            launcher: Launcher::default(),
            install_id: None,
            reports_sent: Vec::new(),
            backups_250: true,
        }
    }
}

/// What the launcher does when the game starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnPlay {
    /// Stays as it is.
    #[default]
    Stay,
    /// Minimises its window, and shows it again when the game closes.
    Minimize,
    /// Closes (the game goes on alone).
    Close,
}

/// The launcher's two sides (owner's decision of 2026-12-21): Solo (the games, their saves, mods,
/// editor…) or Multiplayer (IE1 online only). The last one used comes back at the next start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Solo,
    Multi,
}

/// The launcher's own behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Launcher {
    pub on_play: OnPlay,
    /// Look for new versions at startup and every 30 minutes (else only when asked).
    pub check_updates: bool,
    /// Diagnostic mode (Settings › Advanced): the game writes its detailed logs (report.rs).
    pub diagnostic: bool,
    /// Ask before importing or playing a save made with another version of the game (the
    /// dialog's « Don't show this message again » turns it off; Settings › Advanced turns it on).
    pub warn_other_version: bool,
    /// The side shown: Solo or Multiplayer (the title bar's switch).
    pub mode: Mode,
    /// Settings › Accessibility: size of the whole interface in percent (90 to 150).
    pub ui_scale: u16,
    /// Settings › Accessibility: no animations nor transitions, even when the system does not
    /// ask for it (the system's « reduce motion » is always followed).
    pub reduce_motion: bool,
    /// Settings › Accessibility: opaque panels, brighter secondary text, thicker outlines.
    pub high_contrast: bool,
}

/// The interface sizes offered (Settings › Accessibility), in percent.
pub const UI_SCALES: [u16; 5] = [90, 100, 110, 125, 150];

impl Default for Launcher {
    fn default() -> Self {
        Launcher {
            on_play: OnPlay::Stay,
            check_updates: true,
            diagnostic: false,
            warn_other_version: true,
            mode: Mode::Solo,
            ui_scale: 100,
            reduce_motion: false,
            high_contrast: false,
        }
    }
}

fn file(data: &Path) -> std::path::PathBuf {
    data.join("launcher.json")
}

pub fn load(data: &Path) -> Settings {
    let mut s: Settings =
        std::fs::read_to_string(file(data)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    migrate(&mut s);
    s
}

/// Once: a player still on the old 100 MB default moves to 250 MB with the quick saves; any
/// other choice stays, and so does a later choice of 100 MB.
fn migrate(s: &mut Settings) {
    // A size from an edited file that is not offered goes back to 100 %.
    if !UI_SCALES.contains(&s.launcher.ui_scale) {
        s.launcher.ui_scale = 100;
    }
    if s.backups_250 {
        return;
    }
    s.backups_250 = true;
    if s.backups.max_mb == 100 {
        s.backups = backups::Settings { states: true, ..s.backups };
        s.backups.max_mb = 250;
    }
}

pub fn save(data: &Path, s: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let tmp = file(data).with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s).unwrap()).map_err(|e| fail("settings.writeFailed").detail(e))?;
    std::fs::rename(&tmp, file(data)).map_err(|e| fail("settings.writeFailed").detail(e).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_default_moves_to_250_once() {
        let dir = std::env::temp_dir().join(format!("ie-settings-mig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(file(&dir), r#"{"backups":{"enabled":true,"maxMb":100,"states":false}}"#).unwrap();
        let mut s = load(&dir);
        assert_eq!(s.backups, backups::Settings { enabled: true, max_mb: 250, states: true });
        // A later choice of 100 MB is kept.
        s.backups.max_mb = 100;
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir).backups.max_mb, 100);
        // Another value is never touched.
        std::fs::write(file(&dir), r#"{"backups":{"enabled":true,"maxMb":500,"states":false}}"#).unwrap();
        assert_eq!(load(&dir).backups, backups::Settings { enabled: true, max_mb: 500, states: false });
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_save() {
        let d = std::env::temp_dir().join(format!("ie-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(load(&d), Settings::default());
        // The safety copies: 250 MB with the quick saves, by default.
        assert_eq!(Settings::default().backups, backups::Settings { enabled: true, max_mb: 250, states: true });
        let mut s = Settings::default();
        s.backups.max_mb = 0;
        s.backups.states = false;
        save(&d, &s).unwrap();
        assert_eq!(load(&d), s);
        std::fs::write(file(&d), "{\"backups\":{\"enabled\":false},\"unknown\":1}").unwrap();
        assert_eq!(load(&d).backups, backups::Settings { enabled: false, ..backups::Settings::default() });
        // The launcher's behaviour: on by default, kept, an unknown value gives the default.
        assert_eq!(load(&d).launcher, Launcher { on_play: OnPlay::Stay, check_updates: true, diagnostic: false, warn_other_version: true, mode: Mode::Solo, ..Launcher::default() });
        std::fs::write(file(&d), "{\"launcher\":{\"onPlay\":\"minimize\"}}").unwrap();
        assert_eq!(load(&d).launcher, Launcher { on_play: OnPlay::Minimize, check_updates: true, diagnostic: false, warn_other_version: true, mode: Mode::Solo, ..Launcher::default() });
        std::fs::write(file(&d), "{\"launcher\":{\"diagnostic\":true}}").unwrap();
        assert!(load(&d).launcher.diagnostic);
        std::fs::write(file(&d), "{\"launcher\":{\"checkUpdates\":false}}").unwrap();
        assert!(!load(&d).launcher.check_updates);
        // The side last used comes back; an unknown one gives Solo.
        std::fs::write(file(&d), "{\"launcher\":{\"mode\":\"multi\"}}").unwrap();
        assert_eq!(load(&d).launcher.mode, Mode::Multi);
        std::fs::write(file(&d), "{\"launcher\":{\"mode\":\"other\"}}").unwrap();
        assert_eq!(load(&d).launcher.mode, Mode::Solo);
        // Accessibility: off and 100 % by default, kept, a size not offered goes back to 100 %.
        assert_eq!((Launcher::default().ui_scale, Launcher::default().reduce_motion, Launcher::default().high_contrast), (100, false, false));
        std::fs::write(file(&d), "{\"launcher\":{\"uiScale\":125,\"reduceMotion\":true,\"highContrast\":true}}").unwrap();
        let l = load(&d).launcher;
        assert_eq!((l.ui_scale, l.reduce_motion, l.high_contrast), (125, true, true));
        std::fs::write(file(&d), "{\"launcher\":{\"uiScale\":400}}").unwrap();
        assert_eq!(load(&d).launcher.ui_scale, 100);
        std::fs::write(file(&d), "not json").unwrap();
        assert_eq!(load(&d), Settings::default());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
