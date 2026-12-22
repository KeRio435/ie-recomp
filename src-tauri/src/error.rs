//! Errors shown to the player: a stable code and its parameters, translated by the interface
//! (`errors.<code>` in `src/i18n/locales/*.json`). The commands keep `Result<T, String>`: the
//! string is the JSON `{"code": "...", "params": {...}, "message": "<English text>"}`, where the
//! English message is only a fallback. Low-level details (OS or library errors) go in the
//! `detail` parameter, untranslated.
//!
//! ```ignore
//! return Err(fail("mods.otherGame").with("game", game).into());
//! std::fs::copy(a, b).map_err(|e| fail("mods.copyFailed").detail(e))?;
//! ```

use std::collections::BTreeMap;
use std::fmt;

/// Every code and its English text (`{name}`: a parameter). Kept in step with the `errors`
/// section of `en.json` by the `matches_en_json` test.
pub const MESSAGES: &[(&str, &str)] = &[
    // Files
    ("fs.createFailed", "Could not create {path}: {detail}"),
    ("fs.readFailed", "Could not read {path}: {detail}"),
    ("fs.writeFailed", "Could not write {path}: {detail}"),
    ("fs.writeDiskFull", "Could not write {path} (is the disk full?): {detail}"),
    ("folders.unknown", "Unknown folder: {name}"),
    ("folders.openFailed", "Could not open {path}: {detail}"),
    ("settings.writeFailed", "Could not save the settings: {detail}"),
    ("settings.unknown", "Unknown setting: {id}"),
    ("settings.badValue", "The setting {id} does not accept \"{value}\""),
    // Playing
    ("game.notFound", "The game cannot be found: {path}"),
    ("game.alreadyRunning", "The game is already running"),
    ("game.launchFailed", "Could not start {path}: {detail}"),
    // Saves
    ("saves.notASave", "“{id}” is not a save from the saves/ folder"),
    ("saves.notIe2", "This file is not a recognised Inazuma Eleven save"),
    ("saves.empty", "This save file is empty (no game saved yet)"),
    ("saves.corrupt", "This save file is damaged (invalid checksum)"),
    ("saves.otherGame", "This save is for {game} — {region} ({code}): switch to that version before importing it"),
    ("saves.otherVersion", "This save was made with {game} — {region} ({code}), not with the version played ({current})"),
    ("saves.copyFailed", "Could not copy the save: {detail}"),
    ("saves.exportFailed", "Could not copy to {path}: {detail}"),
    ("saves.deleteFailed", "Could not delete {id}: {detail}"),
    ("saves.labelFailed", "Could not save the name: {detail}"),
    ("saves.marksFailed", "Could not save the save marks: {detail}"),
    ("saves.closeGameToDelete", "Close the game before deleting a save"),
    ("saves.closeGameToRestore", "Close the game before putting a save back"),
    ("saves.notDeleted", "“{id}” is not a save from the saves/deleted folder"),
    ("saves.restoreFailed", "Could not put {id} back: {detail}"),
    // Quick saves
    ("states.notAState", "“{id}” is not a quick save of this version"),
    ("states.deleteFailed", "Could not delete {id}: {detail}"),
    ("states.closeGame", "Close the game before deleting a quick save"),
    // Safety copies
    ("backups.sizeRange", "Safety copies can use from 50 MB to 1 GB, or be unlimited"),
    ("backups.copyFailed", "Could not make the safety copy: {detail}"),
    ("backups.notACopy", "“{id}” is not a safety copy"),
    ("backups.restoreFailed", "Could not restore the copy: {detail}"),
    ("backups.closeGameToRestore", "Close the game before restoring a copy"),
    // Mods
    ("mods.notInFolder", "“{id}” is not a mod from the mods/ folder"),
    ("mods.builtin", "“{id}” comes with the game: it can be turned off, not uninstalled"),
    ("mods.nativeBlocked", "“{id}” is a code mod that cannot run here: {problem}"),
    ("mods.notAMod", "A mod is a folder or a .zip"),
    ("mods.noModIni", "{file} is not a mod: it has no mod.ini"),
    ("mods.otherGame", "This mod is for another game ({game})"),
    ("mods.alreadyThere", "{id} is already in the mods folder"),
    ("mods.copyFailed", "Could not copy the mod: {detail}"),
    ("mods.unreadable", "The copied mod cannot be read"),
    ("mods.removeFailed", "Could not remove {id}: {detail}"),
    ("mods.notEnabled", "“{id}” is not turned on: only mods in use have a place in the order"),
    ("mods.notDeleted", "“{id}” is not an uninstalled mod"),
    ("mods.restoreFailed", "Could not put {id} back: {detail}"),
    // Screenshots
    ("shots.notAShot", "“{id}” is not a screenshot from the screenshots folder"),
    ("shots.deleteFailed", "Could not delete {id}: {detail}"),
    ("shots.notDeleted", "“{id}” is not a deleted screenshot"),
    ("shots.restoreFailed", "Could not put {id} back: {detail}"),
    ("shots.copyFailed", "Could not copy the picture: {detail}"),
    // Old installation
    ("migrate.notAnInstall", "This folder is not a game installation: it has neither a saves folder nor ie2firestorm.ini"),
    ("migrate.sameFolder", "This is already the data folder"),
    ("migrate.settingsFailed", "Could not copy the settings: {detail}"),
    // Android game modules (android.rs, decision 0010)
    ("android.noAddon", "The Android part of game version {version} is not published: update the game, then try again"),
    ("android.addonUnreadable", "The Android part of the game is damaged ({detail}): try again"),
    ("android.licenceNotAccepted", "Read and accept the Android NDK licence first"),
    ("android.ndkDownloadFailed", "Downloading Android's NDK failed ({detail}). Check the connection, then try again."),
    ("android.ndkDamaged", "The downloaded NDK is damaged (different SHA-1): try again"),
    ("android.ndkExtractFailed", "Could not unpack Android's NDK: {detail}"),
    ("android.badKey", "The Android signing key cannot be read: {detail}"),
    ("android.gameNotReady", "Prepare the game on this PC first: the Android module is built from it"),
    ("android.packageFailed", "Could not write the Android module: {detail}"),
    ("android.alreadyRunning", "The Android module is already being built"),
    ("android.wait", "The Android module is being built: wait for the end, or cancel it"),
    // Cartridge
    ("cartridge.notNds", "This file is not a DS cartridge (.nds)"),
    ("cartridge.wrongGame", "This is neither Inazuma Eleven 2 (Fire Storm, Blizzard) nor Inazuma Eleven (cartridge “{name}”, code {code})"),
    ("cartridge.otherVersion", "This cartridge is {given}, not {wanted}. Give your {wanted} cartridge, or choose {given} in the game menu at the top."),
    ("cartridge.notSupported", "This is {title} ({region}, {language}, {code}): the launcher recognises it, but this cartridge is not supported yet"),
    ("cartridge.modified", "This cartridge is a modified version ({variant}) that is not supported yet"),
    ("cartridge.unknown", "This cartridge dump is not recognised (it may have been modified, or badly copied). SHA-1: {sha1}, expected: {expected}"),
    ("cartridge.badSha1", "Invalid SHA-1"),
    ("cartridge.copyDiskFull", "Could not copy the cartridge (is the disk full?): {detail}"),
    ("cartridge.copyFailed", "Could not copy the cartridge: {detail}"),
    ("cartridge.not3ds", "This file is not a 3DS cartridge dump."),
    ("cartridge.encrypted3ds", "This dump is encrypted. Decrypt it with GodMode9 (Decrypt file)."),
    ("cartridge.ie3NotSupported", "This version of Inazuma Eleven 3 is not supported yet."),
    ("cartridge.truncated3ds", "The dump is cut short. Dump the cartridge again."),
    // Editor
    ("editor.noCartridge", "Prepare the game first: the editor reads the copied cartridge"),
    ("editor.notIe2", "The copied cartridge has no tables of Inazuma Eleven 2"),
    // The randomizer (randomizer.rs)
    ("randomizer.badSeed", "A seed is 1 to {max} characters, on one line"),
    ("randomizer.noSpoiler", "This randomizer has no spoiler on this PC (it was made elsewhere): make it again here to see it"),
    ("randomizer.badOptions", "The randomizer's options could not be read"),
    ("editor.badName", "“{name}” does not fit: at most 31 letters of the game's font"),
    ("editor.badNameMax", "“{name}” does not fit: at most {max} letters of the game's font"),
    ("editor.badValue", "Invalid {what}: {value}"),
    ("editor.regionNotChecked", "The editor does not know the tables of this cartridge ({region}) yet"),
    ("editor.ie3Tables", "The tables of Inazuma Eleven 3 could not be read from the cartridge"),
    // Save editor
    ("saveEdit.badChecksum", "This save's checksums are wrong: it is not edited"),
    ("saveEdit.badValue", "Invalid {what}: {value}"),
    ("saveEdit.ie1", "This field is not verified for Inazuma Eleven 1 saves"),
    ("saveEdit.closeGame", "Close the game before editing a save"),
    ("saveEdit.regionNotChecked", "Saves of this cartridge cannot be edited yet: their layout has not been checked for this region"),
    // Preparing the game
    ("prepare.closeGame", "The game is still running: close it before preparing"),
    ("prepare.wait", "A cartridge is being prepared: wait for the end, or cancel it on the home page"),
    ("prepare.crashed", "The preparation stopped unexpectedly: the log says why"),
    ("prepare.noKit", "The game is not downloaded yet"),
    ("prepare.alreadyRunning", "The preparation is already running"),
    ("prepare.cancelled", "Preparation cancelled"),
    ("prepare.cartridgeMissing", "The cartridge cannot be found: drop it again"),
    ("prepare.cartridgeReadFailed", "Could not read the cartridge: {detail}"),
    ("prepare.extractFailed", "Reading the cartridge failed: the log says why"),
    ("prepare.kitIncomplete", "The kit is incomplete (manifest.tsv): {detail}"),
    ("prepare.kitTooOld", "This version of the game needs an update: update the game, then try again"),
    ("prepare.noGameKit", "This game needs its own kit, which is not available yet"),
    ("prepare.recompileFailed", "Translating the code failed: the log says why"),
    ("prepare.compileFailed", "Building the game failed: the log says why"),
    (
        "prepare.compilerMissing",
        "No C++ compiler on this computer. On macOS, install Apple’s Command Line Tools (the window that just opened, or “xcode-select --install” in Terminal); on Linux, the g++ package. Then try again.",
    ),
    ("prepare.linkFailed", "Putting the game together failed: the log says why"),
    ("prepare.replaceFailed", "Could not replace the game (is it open?): {detail}"),
    ("prepare.compilerDownloadFailed", "Downloading the compiler failed ({detail}). Check the connection, then try again."),
    ("prepare.compilerDamaged", "The downloaded compiler is damaged (different SHA-256): try again"),
    ("prepare.compilerExtractFailed", "Could not extract the compiler: {detail}"),
    ("prepare.compilerIncomplete", "The extracted compiler is incomplete"),
    // Updates
    ("updates.unknownTarget", "Unknown update: {target}"),
    ("updates.closeGame", "Close the game before updating"),
    ("updates.preparing", "Wait for the preparation to finish before updating"),
    ("updates.alreadyRunning", "An update is already running"),
    ("updates.rateLimited", "GitHub is refusing for now (too many requests): try again in a moment"),
    ("updates.repoNotFound", "The releases repository ({repo}) cannot be found"),
    ("updates.httpStatus", "GitHub answers {status}"),
    ("updates.offline", "No connection to GitHub: check the Internet connection"),
    ("updates.network", "Could not talk to GitHub: {detail}"),
    ("updates.badResponse", "Unreadable answer from GitHub: {detail}"),
    ("updates.interrupted", "Download interrupted: {detail}"),
    ("updates.incomplete", "Incomplete download ({got} bytes out of {size})"),
    ("updates.noChecksums", "The release has no sha256sums.txt: it is incomplete"),
    ("updates.notInChecksums", "{file} is not in sha256sums.txt"),
    ("updates.damaged", "{file} is damaged (different checksum): try again"),
    ("updates.kitUnreadable", "Unreadable kit: {detail}"),
    ("updates.kitIncomplete", "This kit has no version.txt: it is incomplete"),
    ("updates.oldKitInUse", "The old kit is in use: {detail}"),
    ("updates.noGameRelease", "No version of the game is published yet"),
    ("updates.noKitForSystem", "Version {version} has no kit for this system"),
    ("updates.noLauncherRelease", "No version of the launcher is published yet"),
    ("updates.noLauncherForSystem", "Version {version} has no launcher for this system"),
    ("updates.installerFailed", "The installer does not start: {detail}"),
    ("updates.openImageFailed", "The new version’s disk image does not open: {detail}"),
    ("updates.replaceFailed", "The launcher cannot be replaced: {detail}"),
    ("updates.placeFailed", "The new launcher could not be put in place: {detail}"),
    ("updates.managed", "This copy is kept up to date by the game launcher that installed it"),
    ("updates.portable", "This portable copy does not update itself: download the new version from the releases page"),
    ("updates.devKit", "A development kit is in use (IE_RECOMP_DEV_KIT): kit updates are off"),
    ("updates.devKitMissing", "The development kit cannot be found: {path}"),
    ("updates.devKitFailed", "The development kit could not be installed: {detail}"),
    // Logs and bug reports (report.rs)
    ("logs.notALog", "“{name}” is not a game log"),
    ("logs.exportFailed", "Could not copy to {path}: {detail}"),
    ("logs.copyFailed", "Could not copy the log: {detail}"),
    ("report.noTitle", "The report needs a title"),
    ("report.tooManyShots", "{max} screenshots at most"),
    ("report.badShot", "{name} is not a PNG, JPEG or WebP picture"),
    ("report.pathNotAllowed", "This file is outside the allowed folders: {path}"),
    ("report.shotTooBig", "{name} is over {max} MB"),
    ("report.notConfigured", "This version cannot send reports: save it and post it on Discord"),
    ("report.network", "Could not send the report: {detail}"),
    ("report.tooMany", "Too many reports from this computer: try again in a few minutes"),
    ("report.tooManyToday", "Too many reports from this computer today: try again tomorrow, or post on Discord"),
    ("report.refused", "The report was refused (error {status})"),
    ("report.zipFailed", "Could not write {path}: {detail}"),
    // Links
    ("links.unknown", "Unknown link: {name}"),
    ("links.openFailed", "Could not open the link: {detail}"),
    // Launcher music player (player.rs)
    ("player.audioTimeout", "The audio output did not answer"),
    ("player.audioOpenFailed", "Could not open the audio output: {detail}"),
    ("player.decodeFailed", "Could not read the music track: {detail}"),
    // Android APK archive and signing (apk.rs)
    ("apk.invalidArchive", "Invalid APK/ZIP archive"),
    ("apk.tooLarge", "The APK exceeds the 4 GiB limit"),
    // Account legal consents, DSA appeals, and player reports (account.rs, decision 0014)
    ("account.badDocKind", "Unknown legal document type"),
    ("account.badDocVersion", "Invalid legal document version"),
    ("account.badAppealText", "Write an explanation of 1 to 2,000 characters to submit an appeal"),
    ("account.appealAlreadySubmitted", "An appeal has already been submitted for this sanction"),
    ("account.sanctionRevoked", "This sanction has already been lifted"),
    ("account.badReportCategory", "Unknown report category"),
    ("account.badReportReason", "Write a valid report reason (1 to 500 characters)"),
    ("account.badReportContext", "Invalid report context"),
    ("account.cannotReportSelf", "You cannot report your own account"),
];

/// An error for the player: a code from [`MESSAGES`] and its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Fail {
    pub code: &'static str,
    pub params: BTreeMap<String, String>,
}

pub fn fail(code: &'static str) -> Fail {
    debug_assert!(MESSAGES.iter().any(|(c, _)| *c == code), "unknown error code {code}");
    Fail { code, params: BTreeMap::new() }
}

impl Fail {
    pub fn with(mut self, key: &str, value: impl fmt::Display) -> Fail {
        self.params.insert(key.to_string(), value.to_string());
        self
    }

    /// The low-level cause (an OS or library error), shown as is. If `e` is already a JSON-encoded
    /// `Fail`, extracts its plain message so nested errors never leak raw JSON into the UI.
    pub fn detail(self, e: impl fmt::Display) -> Fail {
        let raw = e.to_string();
        let plain = message_of(&raw).unwrap_or(raw);
        self.with("detail", plain)
    }

    /// The English text, with its parameters.
    pub fn message(&self) -> String {
        let template = MESSAGES.iter().find(|(c, _)| *c == self.code).map_or(self.code, |(_, m)| m);
        self.params.iter().fold(template.to_string(), |text, (k, v)| text.replace(&format!("{{{k}}}"), v))
    }
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl From<Fail> for String {
    fn from(f: Fail) -> String {
        serde_json::json!({ "code": f.code, "params": f.params, "message": f.message() }).to_string()
    }
}

/// The code of an error string made by [`Fail`] (`None` for any other string).
pub fn code_of(error: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(error).ok()?;
    v.get("code")?.as_str().map(String::from)
}

/// The plain message of an error string made by [`Fail`] (`None` for any other string).
pub fn message_of(error: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(error).ok()?;
    let _ = v.get("code")?.as_str()?;
    v.get("message")?.as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_string() {
        let s: String = fail("mods.otherGame").with("game", "BOEJ").into();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["code"], "mods.otherGame");
        assert_eq!(v["params"]["game"], "BOEJ");
        assert_eq!(v["message"], "This mod is for another game (BOEJ)");
        assert_eq!(code_of(&s).as_deref(), Some("mods.otherGame"));
        assert_eq!(code_of("plain text"), None);
    }

    #[test]
    fn detail_unwraps_nested_fail_json() {
        let inner: String = fail("updates.incomplete").with("got", 10).with("size", 20).into();
        let outer: String = fail("android.ndkDownloadFailed").detail(&inner).into();
        let v: serde_json::Value = serde_json::from_str(&outer).unwrap();
        assert_eq!(v["code"], "android.ndkDownloadFailed");
        let detail = v["params"]["detail"].as_str().unwrap();
        assert!(!detail.contains("\"code\""), "nested detail must not contain raw JSON: {detail}");
        assert!(detail.contains("10") && detail.contains("20"));
    }

    /// Every code in MESSAGES matches en.json, and every errors.* key in en.json is in MESSAGES.
    #[test]
    fn matches_en_json() {
        let en: serde_json::Value = serde_json::from_str(include_str!("../../src/i18n/locales/en.json")).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for (code, text) in MESSAGES {
            assert!(seen.insert(*code), "duplicate error code {code} in MESSAGES");
            let (group, key) = code.split_once('.').unwrap();
            let want = text.replace('{', "{{").replace('}', "}}");
            assert_eq!(en["errors"][group][key].as_str(), Some(want.as_str()), "errors.{code} in en.json");
        }
        for (group, entries) in en["errors"].as_object().unwrap() {
            for (key, _) in entries.as_object().unwrap() {
                let code = format!("{group}.{key}");
                assert!(seen.contains(code.as_str()), "errors.{code} in en.json missing from MESSAGES");
            }
        }
    }
}
