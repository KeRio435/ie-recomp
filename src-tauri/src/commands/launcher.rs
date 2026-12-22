//! The launcher itself: its settings, its folders, the game's settings file, the Discord text.

use super::*;

/// The game's settings kept by the launcher (`ie2firestorm.ini`: language, controls, display), `"section.key" → value`.
#[tauri::command]
pub(crate) fn game_settings() -> std::collections::BTreeMap<String, String> {
    game_settings::read(&root())
}

/// Changes some of the game's settings; returns them all.
#[tauri::command]
pub(crate) fn set_game_settings(changes: std::collections::BTreeMap<String, String>) -> Result<std::collections::BTreeMap<String, String>, String> {
    game_settings::write(&root(), &changes)
}

/// The launcher's Discord presence text, in the player's language (discord.rs), the name of the
/// version shown ("Tempête de Glace") and the labels of its two buttons (server, get the game).
#[tauri::command]
pub(crate) fn discord_text(text: String, game: Option<String>, buttons: Option<[String; 2]>) {
    let mut game = game.unwrap_or_default();
    // The randomizer's seed beside the version played, so friends can play the same run.
    if let Some(seed) = (!game.is_empty()).then(|| randomizer::enabled_seed(&root(), game::version())).flatten() {
        game = discord_with_seed(&game, &seed);
    }
    discord::set_text(discord::Text { details: text, game, buttons: buttons.unwrap_or_default() });
}

/// "Inazuma Eleven 2 - Tempête de Feu · Randomizer hello" (Discord cuts a state at 128 bytes).
pub(crate) fn discord_with_seed(game: &str, seed: &str) -> String {
    let mut out = format!("{game} · Randomizer {seed}");
    while out.len() > 128 {
        out.pop();
    }
    out
}

#[tauri::command]
pub(crate) fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// How the launcher behaves (Settings › Launcher).
#[tauri::command]
pub(crate) fn launcher_settings() -> settings::Launcher {
    settings::load(&dirs().data).launcher
}

#[tauri::command]
pub(crate) fn set_launcher_settings(conf: settings::Launcher) -> Result<(), String> {
    let d = dirs();
    let mut s = settings::load(&d.data);
    s.launcher = conf;
    settings::save(&d.data, &s)
}

/// Prepares the game again (Settings › Launcher): its data are read again from the cartridge
/// copy when there is one, and its code rebuilt. Only marks it; the interface then shows the
/// preparation, which starts on its own (`readiness` answers `needsBuild`).
#[tauri::command]
pub(crate) async fn rebuild_game() -> Result<(), String> {
    blocking(|| {
        OPS.check_idle("prepare.closeGame", "prepare.alreadyRunning").map_err(fail)?;
        let d = dirs();
        let v = game::version();
        if v.is_3ds() {
            prepare_3ds::Sdk3ds::open(prepare_3ds::sdk_dir(&d)).ok_or(fail("prepare.noGameKit"))?;
            let _ = std::fs::remove_file(prepare_3ds::stamp_file(&d, v));
            return Ok(());
        }
        prepare::Sdk::open(prepare::sdk_dir(&d)).ok_or(fail("prepare.noKit"))?;
        // The data pack is made again from the copy; without the copy, it is kept.
        if prepare::cartridge_copy(&d, v).is_file() {
            let _ = std::fs::remove_file(prepare::pak(&d, v));
        }
        prepare::forget_build(&d);
        Ok(())
    })
    .await
}

/// The player's folders, for Settings > Folders.
#[derive(serde::Serialize)]
pub(crate) struct Folders {
    pub(crate) data: String,
    pub(crate) shots: String,
    pub(crate) game: String,
}

#[tauri::command]
pub(crate) fn folders() -> Folders {
    let d = dirs();
    Folders { data: d.data.display().to_string(), shots: d.shots.display().to_string(), game: d.local.display().to_string() }
}

/// Takes over the saves, mods, screenshots and settings of an old installation.
#[tauri::command]
pub(crate) async fn import_install(path: String) -> Result<migrate::Report, String> {
    blocking(move || migrate::import(&dirs(), std::path::Path::new(&path))).await
}

/// Opens one of the player's folders in the file explorer: `shots`, `saves`, `mods`, `backups`,
/// `logs`, `data` or `game` (the local folder: cartridge, kit, prepared game).
#[tauri::command]
pub(crate) fn open_folder(name: String) -> Result<(), String> {
    match name.as_str() {
        "shots" => shots::open_folder(&dirs().shots),
        "saves" | "mods" | "backups" | "logs" => shots::open_folder(&root().join(name)),
        "data" => shots::open_folder(&dirs().data),
        "game" => shots::open_folder(&dirs().local),
        "android" => {
            let dir = android::output_dir(&dirs());
            let _ = std::fs::create_dir_all(&dir);
            shots::open_folder(&dir)
        }
        _ => Err(fail("folders.unknown").with("name", name).into()),
    }
}

/// Opens one of the project's pages in the browser: `discord` (the community server) or
/// `releases` (the published versions, for the portable copies). Only known names, so the
/// interface cannot open any address.
#[tauri::command]
pub(crate) fn open_link(name: String) -> Result<(), String> {
    let url = match name.as_str() {
        "discord" => discord::INVITE,
        "releases" => updates::RELEASES_PAGE,
        _ => return Err(fail("links.unknown").with("name", name).into()),
    };
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url);
    process::spawn_reaped(&mut cmd).map_err(|e| fail("links.openFailed").detail(e).into())
}
