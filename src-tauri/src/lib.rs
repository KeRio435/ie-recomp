//! The Rust side of the launcher (roadmap 2.3.e-4): reads the installed game's files
//! (saves, screenshots, mods, then the cartridge) and starts the game.

pub mod account;
pub mod android;
pub mod apk;
pub mod art;
pub mod avatar;
pub mod backups;
pub mod cartridge;
pub mod cartridge_3ds;
pub mod catalog;
pub mod cli;
pub mod cloud;
pub mod editor;
pub mod randomizer;
pub mod randomizer_3ds;
pub mod editor_3ds;
pub mod error;
pub mod game;
pub mod host_env;
mod discord;
mod game_settings;
pub mod migrate;
pub mod mods;
pub mod music;
pub mod native_mods;
pub mod name_pictures;
pub mod nds;
pub mod online_autosave;
pub mod online_tunnel;
pub mod paths;
#[cfg(target_os = "linux")]
mod player;
pub mod prepare;
pub mod prepare_3ds;
pub mod process;
pub mod rename;
pub mod report;
pub mod save_edit;
pub mod saves;
pub mod settings;
pub mod shots;
pub mod states;
pub mod updates;
#[cfg(target_os = "linux")]
mod webview_guard;
pub mod window;

use std::path::PathBuf;
use error::fail;
use tauri::{Emitter, Manager};

/// For the `save_info` example and the tests.
pub fn list_saves_in(dir: &std::path::Path) -> Vec<saves::SaveFile> {
    saves::list(dir)
}

/// The player's folders (paths.rs, decision 0005).
fn dirs() -> paths::Paths {
    paths::Paths::system()
}

/// The player's data folder: settings, saves, mods.
fn root() -> PathBuf {
    dirs().data
}

/// Exclusive launcher operations: running game, preparation, Android export, and updates (process.rs).
static OPS: process::Ops = process::Ops::new();

/// The game is running (started by this launcher).
fn game_running() -> bool {
    OPS.game.running()
}

/// Offloads a blocking filesystem, ZIP, or ROM operation onto Tauri's blocking thread pool.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Offloads a blocking query onto Tauri's blocking thread pool, falling back to `T::default()`.
async fn blocking_or_default<T: Default + Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tauri::async_runtime::spawn_blocking(f).await.unwrap_or_default()
}

/// The game's settings kept by the launcher (`ie2firestorm.ini`: language, controls, display), `"section.key" → value`.
#[tauri::command]
fn game_settings() -> std::collections::BTreeMap<String, String> {
    game_settings::read(&root())
}

/// Changes some of the game's settings; returns them all.
#[tauri::command]
fn set_game_settings(changes: std::collections::BTreeMap<String, String>) -> Result<std::collections::BTreeMap<String, String>, String> {
    game_settings::write(&root(), &changes)
}

/// The launcher's Discord presence text, in the player's language (discord.rs), the name of the
/// version shown ("Tempête de Glace") and the labels of its two buttons (server, get the game).
#[tauri::command]
fn discord_text(text: String, game: Option<String>, buttons: Option<[String; 2]>) {
    let mut game = game.unwrap_or_default();
    // The randomizer's seed beside the version played, so friends can play the same run.
    if let Some(seed) = (!game.is_empty()).then(|| randomizer::enabled_seed(&root(), game::version())).flatten() {
        game = discord_with_seed(&game, &seed);
    }
    discord::set_text(discord::Text { details: text, game, buttons: buttons.unwrap_or_default() });
}

/// "Inazuma Eleven 2 - Tempête de Feu · Randomizer hello" (Discord cuts a state at 128 bytes).
fn discord_with_seed(game: &str, seed: &str) -> String {
    let mut out = format!("{game} · Randomizer {seed}");
    while out.len() > 128 {
        out.pop();
    }
    out
}

#[tauri::command]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The saves of the version played in the game's `saves/` folder, most recent first.
#[tauri::command]
async fn list_saves() -> Vec<saves::SaveFile> {
    blocking_or_default(|| saves::list_for(&root().join("saves"), game::version().code)).await
}

// ---------- the games and versions (cartridge.rs: IE2 Tempête de Feu, Tempête de Glace; IE1) ----------

/// A version for the game menu.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionInfo {
    code: &'static str,
    /// The interface's name: `games.<id>` (`fire`, `ice`, `ie1`, `ogre`, `bomb`, `spark`).
    id: &'static str,
    /// The game it is a version of (`ie2`, `ie1`, `ie3`).
    game: &'static str,
    /// Console platform (`nds` or `3ds`).
    platform: &'static str,
    /// Its region (FR, EU, IT, JP), its title in the cartridge's language, its files' stem.
    region: &'static str,
    title: &'static str,
    stem: &'static str,
    /// Its save and tables are known to the editors (otherwise they are read only).
    editor: bool,
    /// The kit plays it (otherwise its cartridge is kept and waits for a kit that does).
    playable: bool,
    /// Its cartridge was given: it can be played (after a preparation if needed).
    ready: bool,
    current: bool,
    /// Its cartridge's icon (DS 32 × 32 banner or 3DS 48 × 48 SMDH), once read from the cartridge (art.rs).
    icon: Option<String>,
    /// The languages of the cartridge's text (en, fr, it, ja, de).
    languages: &'static [&'static str],
    /// The launcher takes its cartridge (YEEJ is recognised only: the game menu shows it, greyed).
    supported: bool,
}

fn version_icon(d: &paths::Paths, v: &cartridge::Version) -> Option<String> {
    let art_dir = d.art_of(v);
    if v.is_3ds() && art::icon(&art_dir).is_none() {
        if let Some(dump) = cartridge_3ds::resolve_dump(d, v) {
            let _ = art::extract_icon_3ds(&dump, &art_dir);
        }
    }
    art::icon(&art_dir).map(|p| p.display().to_string())
}

#[tauri::command]
async fn versions() -> Vec<VersionInfo> {
    blocking_or_default(|| {
        let d = dirs();
        let sdk = prepare::Sdk::open(prepare::sdk_dir(&d));
        let sdk3 = prepare_3ds::Sdk3ds::open(prepare_3ds::sdk_dir(&d));
        let current = game::version().code;
        cartridge::versions()
            .iter()
            .map(|v| VersionInfo {
                code: v.code,
                id: v.id,
                game: v.game,
                platform: v.platform,
                region: v.region,
                title: v.title,
                stem: v.stem,
                editor: v.editor,
                playable: if v.is_3ds() { sdk3.as_ref().is_some_and(|s| s.supports(v)) } else { sdk.as_ref().is_some_and(|s| s.supports(v)) },
                ready: prepare::has_cartridge(&d, v),
                current: v.code == current,
                icon: version_icon(&d, v),
                languages: v.languages,
                supported: cartridge::supported(v),
            })
            .collect()
    })
    .await
}

/// Best-effort backfill of the cartridge's icon (always) and ending stills (when `want_stills`
/// is true) into `<local>/art-<stem>/`. Returns whether any art files were written.
fn backfill_version_art(d: &paths::Paths, v: &cartridge::Version, want_stills: bool) -> bool {
    let art_dir = d.art_of(v);
    let need_stills = want_stills && art::ready(&art_dir).is_none();
    let need_icon = art::icon(&art_dir).is_none();
    if !(need_stills || need_icon) {
        return false;
    }
    if v.is_3ds() {
        let Some(dump) = cartridge_3ds::resolve_dump(d, v) else {
            return false;
        };
        return if need_stills {
            art::extract_3ds(&dump, &art_dir).map(|n| n > 0 || (need_icon && art::icon(&art_dir).is_some())).unwrap_or(false)
        } else {
            art::extract_icon_3ds(&dump, &art_dir).unwrap_or(false)
        };
    }
    let rom = prepare::cartridge_copy(d, v);
    if !rom.is_file() {
        return false;
    }
    if need_stills {
        art::extract_from_path(&rom, &art_dir).map(|n| n > 0 || (need_icon && art::icon(&art_dir).is_some())).unwrap_or(false)
    } else {
        art::extract_icon_from_path(&rom, &art_dir).unwrap_or(false)
    }
}

/// Plays another version (one whose cartridge was given): its saves, settings and mods list.
#[tauri::command]
fn set_version(app: tauri::AppHandle, code: String) -> Result<(), String> {
    OPS.check_idle("game.alreadyRunning", "prepare.wait").map_err(fail)?;
    let v = cartridge::version_of(&code).ok_or_else(|| fail("cartridge.wrongGame").with("name", "").with("code", &code))?;
    let d = dirs();
    prepare::choose_version(&d, v)?;
    if art::ready(&d.art_of(v)).is_none() {
        std::thread::spawn(move || {
            if backfill_version_art(&d, v, true) {
                use tauri::Emitter;
                let _ = app.emit("art-ready", ());
            }
        });
    }
    Ok(())
}

/// The copy of the version's cartridge (another version's of the same engine game for what they
/// share, such as the tables; never another game's or region's: IE1's tables are not IE2's, the
/// European text is not the French one).
fn cartridge_file(d: &paths::Paths) -> PathBuf {
    let own = prepare::cartridge_copy(d, game::version());
    if own.is_file() {
        return own;
    }
    cartridge::same_config(game::version()).map(|v| prepare::cartridge_copy(d, v)).find(|p| p.is_file()).unwrap_or(own)
}

/// The editors read and write only the versions whose layout was checked (`Version::editor`).
fn editor_checked() -> Result<(), String> {
    let v = game::version();
    if v.editor {
        Ok(())
    } else {
        Err(fail("editor.regionNotChecked").with("version", v.id).with("region", v.region).into())
    }
}

/// The save the game will use (`[game] save` in `ie2firestorm.ini`).
#[tauri::command]
fn current_save() -> Option<String> {
    game::current_save(&root())
}

/// Only pass `NTR_RESTART_EXIT_CODE` when the launcher stays alive (`OnPlay::Stay` or
/// `OnPlay::Minimize`) so it can restart the game; never when `OnPlay::Close`.
fn configure_restart_env(cmd: &mut std::process::Command, on_play: settings::OnPlay) {
    if on_play == settings::OnPlay::Close {
        cmd.env_remove(process::RESTART_ENV);
    } else {
        cmd.env(process::RESTART_ENV, process::RESTART_CODE.to_string());
    }
}

/// Starts the game with the chosen save; none: a new game in a new save file (`game::new_save`,
/// a free name: the existing saves are never touched). Returns the save used. Sends
/// `game-exited` to the interface when it closes. A save made by another cartridge (another
/// region or the other half of IE2) is refused with `saves.otherVersion` unless `force`: the
/// player chose « Play anyway ».
#[tauri::command]
async fn play(app: tauri::AppHandle, save: Option<String>, force: Option<bool>) -> Result<String, String> {
    blocking(move || {
        if let Some(s) = &save {
            if !saves::valid_name(s) {
                return Err(fail("saves.notASave").with("id", s).into());
            }
        }
        let d = dirs();
        let root = d.data.clone();
        let v = game::version();
        // A version never chosen through the menu (the one picked at start) gets its game's controls.
        if let Err(e) = game_settings::seed_shared(&root, v) {
            eprintln!("[settings] {e}");
        }
        if v.is_3ds() {
            return play_3ds(app, d, v, force.unwrap_or(false));
        }
        let mut app_settings = settings::load(&d.data);
        // Asked in the window first (« Play anyway »), unless the player turned the warning off.
        let force = force.unwrap_or(false) || !app_settings.launcher.warn_other_version;
        if let (Some(s), false) = (&save, force) {
            if let Some(code) = saves::other_version(&d.saves(), s, v.code) {
                let of = cartridge::version_of_save(&code);
                return Err(fail("saves.otherVersion")
                    .with("game", of.map_or("Inazuma Eleven", |o| o.title))
                    .with("region", of.map_or("", |o| o.region))
                    .with("code", &code)
                    .with("version", of.map_or(code.as_str(), |o| o.code))
                    .with("current", v.code)
                    .into());
            }
        }
        let sdk = prepare::Sdk::open(prepare::sdk_dir(&d));
        let exe = prepare::exe_of(&d, sdk.as_ref(), v);
        if !exe.is_file() {
            return Err(fail("game.notFound").with("path", exe.display()).into());
        }
        // Reserved atomically against preparation, Android export, updates, and another game start.
        let reserved = OPS.reserve_game().map_err(fail)?;
        sync_builtin_mods_with(&d, &mut app_settings); // a kit update may bring new ones
        // A safety copy before playing (decision 0005); a failure does not prevent playing.
        let conf = app_settings.backups;
        if let (true, Some(save)) = (conf.enabled, &save) {
            let dir = d.backups();
            if let Err(e) = backups::backup_save(&dir, &d.saves(), save) {
                eprintln!("[backups] {e}");
            }
            if conf.states {
                let _ = backups::backup_states(&dir, &d.data.join("savestates"));
            }
            backups::recycle(&dir, &conf);
        }
        let chosen = match &save {
            Some(s) => game::choose_save(&root, s).map(|()| s.clone()),
            None => game::new_save(&root),
        };
        // A save played with a randomizer mod keeps its seed (a badge in the saves).
        if let (Ok(name), Some(seed)) = (&chosen, randomizer::enabled_seed(&root, v)) {
            if let Err(e) = saves::write_randomizer(&d.saves().join(name), &seed) {
                eprintln!("[randomizer] {e}");
            }
        }
        let (mut spawn, exe_shown) = ds_spawner(&d, v, sdk.as_ref(), &app_settings, exe, |_| Ok(()));
        let on_play = app_settings.launcher.on_play;
        let started = chosen.and_then(|name| spawn().map(|c| (c, name)).map_err(|e| fail("game.launchFailed").with("path", exe_shown.display()).detail(e).into()));
        let (child, name) = started?;
        finish_play(app, on_play, reserved, child, spawn, None);
        Ok(name)
    })
    .await
}

/// Builds the DS game's process (its data pack, folders, settings file for old kits, diagnostic
/// mode, log), for solo play and online play alike. `extra` adds what one launch needs on top
/// (online: the save path, the tunnel address and a fresh ticket); it runs again on each restart
/// asked from the pause menu.
fn ds_spawner(
    d: &paths::Paths,
    v: &'static cartridge::Version,
    sdk: Option<&prepare::Sdk>,
    app_settings: &settings::Settings,
    exe: PathBuf,
    mut extra: impl FnMut(&mut std::process::Command) -> std::io::Result<()> + Send + 'static,
) -> (impl FnMut() -> std::io::Result<std::process::Child> + Send + 'static, PathBuf) {
    // The version's data pack says which version the game plays (ie2firestorm.pak, ie2blizzard.pak).
    let pak = prepare::pak(d, v);
    // A game built from a kit older than the version's file names (ie2firestorm.ini) still
    // reads ie2.ini: it is given the version's settings file instead.
    let old_kit = sdk.is_some_and(|s| !s.version_files);
    // The game's output goes to a log for the bug reports (report.rs); with the diagnostic mode
    // (Settings › Advanced), the game writes its detailed logs too.
    let diagnostic = app_settings.launcher.diagnostic;
    let on_play = app_settings.launcher.on_play;
    let header = report::header(env!("CARGO_PKG_VERSION"), sdk.map(|s| s.version.as_str()), v, diagnostic);
    let exe_shown = exe.clone();
    let log = report::create(&report::logs_dir(&d.data), v.stem, &header).map_err(|e| eprintln!("[logs] {e}")).ok();
    // Builds and starts the game's process; used again when the game asks to be restarted
    // from its pause menu (process::RESTART_ENV), so the session goes on with the same log.
    let game_dir = d.game();
    let (data_dir, shots_dir) = (d.data.clone(), d.shots.clone());
    let spawn = move || {
        let mut cmd = std::process::Command::new(&exe);
        // The player's environment, not the AppImage's (host_env.rs).
        host_env::apply(&mut cmd);
        cmd.arg(&pak).current_dir(&game_dir).env("NTR_DATA_DIR", &data_dir).env("NTR_SHOTS_DIR", &shots_dir);
        configure_restart_env(&mut cmd, on_play);
        if old_kit {
            cmd.env("NTR_CONFIG", game::ini(&data_dir));
        }
        if diagnostic {
            cmd.envs(report::DIAGNOSTIC_ENV.iter().copied());
        }
        if let Some((file, _)) = &log {
            if let (Ok(out), Ok(err)) = (file.try_clone(), file.try_clone()) {
                cmd.stdout(out).stderr(err);
            }
        }
        extra(&mut cmd)?;
        cmd.spawn()
    };
    (spawn, exe_shown)
}

/// Starts a 3DS game (Inazuma Eleven 3): resolves the dump path, backs up `<data>/saves/<stem>/`,
/// and runs `clockwork --play <dump>` with the launcher's environment and restart handling.
/// An edition's save made by another IE3 cartridge (its origin marker, `saves.rs`) is refused with
/// `saves.otherVersion` unless `force`, as on DS; otherwise this cartridge claims the save.
fn play_3ds(app: tauri::AppHandle, d: paths::Paths, v: &'static cartridge::Version, force: bool) -> Result<String, String> {
    let app_settings = settings::load(&d.data);
    // Asked in the window first (« Play anyway »), unless the player turned the warning off.
    if !force && app_settings.launcher.warn_other_version {
        if let Some(code) = saves::other_version_3ds(&d.saves(), v) {
            let of = cartridge::version_of(&code);
            return Err(fail("saves.otherVersion")
                .with("game", of.map_or("Inazuma Eleven 3", |o| o.title))
                .with("region", of.map_or("", |o| o.region))
                .with("code", &code)
                .with("version", of.map_or(code.as_str(), |o| o.code))
                .with("current", v.code)
                .into());
        }
    }
    let exe = prepare_3ds::clockwork_exe(&d);
    if !exe.is_file() {
        return Err(fail("game.notFound").with("path", exe.display()).into());
    }
    let module = prepare_3ds::module_path(&d, v);
    if !module.is_file() {
        return Err(fail("game.notFound").with("path", module.display()).into());
    }
    let dump = cartridge_3ds::resolve_dump(&d, v).ok_or_else(|| fail("prepare.cartridgeMissing"))?;
    let reserved = OPS.reserve_game().map_err(fail)?;
    if let Err(e) = saves::claim_ie3_origin(&d.saves(), v) {
        eprintln!("[saves] {e}");
    }
    let conf = app_settings.backups;
    if conf.enabled {
        let dir = d.backups();
        if let Err(e) = backups::backup_dir(&dir, &d.saves(), v.stem) {
            eprintln!("[backups] {e}");
        }
        // The quick saves too, as on DS (Settings › Saves, « copies of the quick saves »).
        if conf.states {
            let _ = backups::backup_states(&dir, &d.data.join("savestates"));
        }
        backups::recycle(&dir, &conf);
    }
    // The save keeps the seed of the randomizer mod it is played with, as on DS.
    if let Some(seed) = randomizer::enabled_seed(&d.data, v) {
        if let Err(e) = saves::write_randomizer(&d.saves().join(v.stem), &seed) {
            eprintln!("[randomizer] {e}");
        }
    }
    let sdk3 = prepare_3ds::Sdk3ds::open(prepare_3ds::sdk_dir(&d));
    let diagnostic = app_settings.launcher.diagnostic;
    let on_play = app_settings.launcher.on_play;
    let header = report::header(env!("CARGO_PKG_VERSION"), sdk3.as_ref().map(|s| s.version.as_str()), v, diagnostic);
    let exe_shown = exe.clone();
    let log = report::create(&report::logs_dir(&d.data), v.stem, &header).map_err(|e| eprintln!("[logs] {e}")).ok();
    let game_dir = d.game();
    let mod_dir = prepare_3ds::module_dir(&d, v);
    let (data_dir, shots_dir) = (d.data.clone(), d.shots.clone());
    let config_path = game::ini_of(&data_dir, v);
    let spawn = move || {
        let mut cmd = prepare_3ds::launch_command(&exe, &dump, &data_dir, &shots_dir, &config_path, &mod_dir, &game_dir, diagnostic);
        configure_restart_env(&mut cmd, on_play);
        if let Some((file, _)) = &log {
            if let (Ok(out), Ok(err)) = (file.try_clone(), file.try_clone()) {
                cmd.stdout(out).stderr(err);
            }
        }
        cmd.spawn()
    };
    let child = spawn().map_err(|e| fail("game.launchFailed").with("path", exe_shown.display()).detail(e))?;
    finish_play(app, on_play, reserved, child, spawn, None);
    Ok(v.stem.to_string())
}

/// What runs once the game has closed (launched from the launcher).
type OnGameExit = Box<dyn FnOnce(&tauri::AppHandle) + Send>;

fn finish_play(
    app: tauri::AppHandle,
    on_play: settings::OnPlay,
    reserved: process::Starting<'_>,
    child: std::process::Child,
    spawn: impl FnMut() -> std::io::Result<std::process::Child> + Send + 'static,
    on_exit: Option<OnGameExit>,
) {
    OPS.game.started(reserved, child);
    discord::set_game_running(true); // the game shows its own presence
    // The version played and its folder: the game cannot change version while it runs.
    let (data, played) = (root(), game::version());
    let window = app.get_webview_window("main");
    match (on_play, &window) {
        (settings::OnPlay::Minimize, Some(w)) => {
            let _ = w.minimize();
        }
        (settings::OnPlay::Close, _) => {
            // The game goes on alone; the answer reaches the interface first.
            let quit = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(400));
                quit.exit(0);
            });
        }
        _ => {}
    }
    std::thread::spawn(move || {
        let code = OPS.game.follow(spawn);
        discord::set_game_running(false);
        if let Some(done) = on_exit {
            done(&app);
        }
        // Controls and button icons changed in the pause menu go to the game's other versions.
        if let Err(e) = game_settings::sync_shared(&data, played) {
            eprintln!("[settings] {e}");
        }
        if let (settings::OnPlay::Minimize, Some(w)) = (on_play, &window) {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
        let _ = app.emit("game-exited", code);
    });
}

/// Where online play keeps the character's save: `<data>/online/<code>.sav`, apart from the solo
/// saves (never listed, imported or synced as a solo save; the server holds the reference copy).
fn online_save_path(data: &std::path::Path, v: &cartridge::Version) -> PathBuf {
    data.join("online").join(format!("{}.sav", v.code))
}

/// What « Play online » did: the game started, or the server is full and the player waits.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OnlinePlayState {
    /// `started` or `queued`.
    status: String,
    position: Option<usize>,
    queue_len: Option<usize>,
    online_players: Option<usize>,
    max_players: Option<usize>,
    estimated_wait_secs: Option<u64>,
}

/// Result of sending the online save back after a session (`online-save-synced` event).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OnlineSaveSynced {
    ok: bool,
    /// Nothing changed or nothing to send (a new game quit before its first save).
    unchanged: bool,
    version: Option<i32>,
    error: Option<String>,
    /// The server asked to wait (`429`): the launcher tries again after this many seconds.
    retry_in_secs: Option<u64>,
}

/// The online save of the current (or last) online session, for the Multiplayer page.
static ONLINE_SAVE: std::sync::Mutex<Option<online_autosave::Progress>> = std::sync::Mutex::new(None);
/// The final upload of a session is not done yet (it may wait for the server after a `429`): a
/// new session must not replace the local save with the server's older copy meanwhile.
static ONLINE_SAVE_RETRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn publish_online_save(app: &tauri::AppHandle, p: &online_autosave::Progress) {
    *ONLINE_SAVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
    let _ = app.emit("online-save-progress", p);
}

/// What the online save of the current (or last) online session did.
#[tauri::command]
fn online_save_progress() -> Option<online_autosave::Progress> {
    ONLINE_SAVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The final upload after an online session; a `429` is tried again after `Retry-After` (at most
/// six times) on its own thread, so the launcher stays usable meanwhile.
fn online_save_final(
    app: tauri::AppHandle,
    auto: std::sync::Arc<std::sync::Mutex<online_autosave::Autosave>>,
    root: PathBuf,
    base: String,
    game: &'static str,
) {
    use online_autosave::Final;
    let mut upload = |b: i32, d: &[u8]| account::online_save_upload_in(&root, &base, game, b, d);
    let mut tries = 0;
    loop {
        let (result, progress) = {
            let mut a = auto.lock().unwrap_or_else(|e| e.into_inner());
            let r = a.finish(account::now_ms(), &mut upload);
            tries += 1;
            if matches!(r, Final::RetryAfter(..)) && tries > 6 {
                a.give_up();
            }
            (r, a.progress().clone())
        };
        publish_online_save(&app, &progress);
        let synced = match result {
            Final::Done { uploaded, version } => OnlineSaveSynced { ok: true, unchanged: !uploaded, version: Some(version), error: None, retry_in_secs: None },
            Final::Failed(e) => OnlineSaveSynced { ok: false, unchanged: false, version: None, error: Some(e), retry_in_secs: None },
            Final::RetryAfter(secs, e) => {
                let last = tries > 6;
                let _ = app.emit(
                    "online-save-synced",
                    OnlineSaveSynced { ok: false, unchanged: false, version: None, error: Some(e), retry_in_secs: (!last).then_some(secs) },
                );
                if last {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(secs));
                continue;
            }
        };
        let _ = app.emit("online-save-synced", synced);
        break;
    }
    ONLINE_SAVE_RETRYING.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// « Play online » (IE1 roadmap 5.2, IE2 roadmap 5.8: the game is the launched cartridge's, and an
/// IE2 session also gets `NTR_ONLINE_IE2=1`), one step for the player: checks the cartridge and the
/// character, fetches the server's online save, asks for the one-time session ticket (which also
/// takes the place in the waiting queue: `queued` is returned with the position and the window
/// asks again a few seconds later), starts the local tunnel to the server and starts the game
/// with `NTR_SAVE`, `NTR_ONLINE_SERVER`, `NTR_ONLINE_TICKET` and `NTR_ONLINE_CHARACTER_ID`
/// (engine `docs/online/IE1-PROTOCOL.md`), plus `NTR_ONLINE_TICKET_URL` and `NTR_ONLINE_TICKET_KEY`
/// for the game to reconnect by itself after a drop (engine `docs/online/IE1-RECONNECT.md`), and the
/// player's preferences (`NTR_ONLINE_SHOW_NAMES`... engine `docs/online/IE1-PREFERENCES.md`). When the game closes, the tunnel stops and a changed
/// save is sent to the server (`online-save-synced`). A restart from the pause menu asks for a
/// fresh ticket, the first one being spent.
#[tauri::command]
async fn online_play(app: tauri::AppHandle) -> Result<OnlinePlayState, String> {
    blocking(move || {
        let base = account::require_server_url()?;
        let d = dirs();
        let root = d.data.clone();
        let v = game::version();
        // The game played online is the launched cartridge's (IE1 or IE2, roadmap 5.8).
        let Some(online_game) = account::online_game_of(v.code).filter(|_| !v.is_3ds()) else {
            return Err(account::api_err(
                "online.errors.unsupportedCartridge",
                "Online mode supports European Inazuma Eleven cartridges (YEEF, YEEP, YEEI, YEES)",
            ));
        };
        let ie2 = online_game == account::ONLINE_GAME_IE2;
        if OPS.game.running() {
            return Err(fail("game.alreadyRunning").into());
        }
        if ONLINE_SAVE_RETRYING.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(account::api_err("online.errors.savePending", "The last online save is still waiting for the server"));
        }
        let character = account::online_character_me_in(&root, &base, online_game)?
            .ok_or_else(|| account::api_err("online.errors.noCharacter", "Create your online character first"))?;
        // Feu and Glace are one game: an IE2 character plays on either (the launcher warns first).
        if !character.cartridge.eq_ignore_ascii_case(v.code) && !ie2 {
            return Err(account::api_err_with(
                "online.errors.wrongCartridge",
                &[("character", character.cartridge.clone()), ("current", v.code.to_string())],
                "Your online character belongs to another cartridge",
            ));
        }
        let sdk = prepare::Sdk::open(prepare::sdk_dir(&d));
        let exe = prepare::exe_of(&d, sdk.as_ref(), v);
        if !exe.is_file() {
            return Err(fail("game.notFound").with("path", exe.display()).into());
        }
        // The server's copy is the reference: it replaces the local file (kept once as .previous).
        let save_path = online_save_path(&root, v);
        if let Some(dir) = save_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
        }
        let base_version = match account::online_save_download_in(&root, &base, online_game)? {
            Some(copy) => {
                if std::fs::read(&save_path).ok().as_deref() != Some(copy.data.as_slice()) {
                    if save_path.is_file() {
                        let _ = std::fs::copy(&save_path, save_path.with_extension("previous.sav"));
                    }
                    std::fs::write(&save_path, &copy.data)
                        .map_err(|e| fail("fs.writeFailed").with("path", save_path.display()).detail(e))?;
                }
                copy.version
            }
            None => 0,
        };
        let before = std::fs::read(&save_path).ok();
        // The game's « saved » signal and the launcher's status (engine docs/online/IE1-ONLINE-SAVE.md):
        // a status left by an earlier session must not be shown as current.
        let signal = online_autosave::signal_path(&save_path);
        online_autosave::clear_files(&signal);
        // The ticket last: it is valid 60 s and spent by the game's first connection.
        let cartridge_code = v.code.to_string();
        let first = account::online_request_ticket_in(&root, &base, online_game, Some(&cartridge_code))?;
        if first.status != "admitted" {
            return Ok(OnlinePlayState {
                status: "queued".into(),
                position: first.position,
                queue_len: first.queue_len,
                online_players: first.online_players,
                max_players: first.max_players,
                estimated_wait_secs: first.estimated_wait_secs,
            });
        }
        let ticket = first
            .ticket
            .filter(|t| !t.is_empty())
            .ok_or_else(|| account::api_err("account.errors.badResponse", "Ticket response without ticket"))?;
        let ws_path = first.ws_path.unwrap_or_else(|| "/v1/online/ws".into());
        let upstream = online_tunnel::upstream_of(&base).map_err(|e| account::api_err_with("online.errors.tunnelFailed", &[("detail", e.to_string())], "Could not open the local online connection"))?;
        // The game's reconnection (engine docs/online/IE1-RECONNECT.md): after a drop it asks the
        // tunnel for a new ticket with this per-launch key; the launcher gets it with the account.
        let refresher = {
            let (root, base, code) = (root.clone(), base.clone(), cartridge_code.clone());
            online_tunnel::TicketRefresher::new(move || account::online_ticket_refresh_in(&root, &base, online_game, Some(&code)))
        };
        let ticket_key = refresher.key().to_string();
        let tunnel = online_tunnel::start(upstream, &ws_path, Some(refresher)).map_err(|e| account::api_err_with("online.errors.tunnelFailed", &[("detail", e.to_string())], "Could not open the local online connection"))?;
        let server_ws = tunnel.ws_url(&ws_path);
        let ticket_url = tunnel.ticket_refresh_url();
        // The player's preferences for the game (names, chat, friend notices): the defaults if the
        // server cannot be read now; playing is never blocked for them.
        let prefs_env = account::online_preferences(&root, &base).unwrap_or_default().engine_env();
        let reserved = OPS.reserve_game().map_err(fail)?;
        let app_settings = settings::load(&d.data);
        let mut pending_ticket = Some(ticket);
        let (env_root, env_base, env_save, env_signal, character_id, env_code) =
            (root.clone(), base.clone(), save_path.clone(), signal.clone(), character.id.clone(), cartridge_code.clone());
        let (mut spawn, exe_shown) = ds_spawner(&d, v, sdk.as_ref(), &app_settings, exe, move |cmd| {
            let ticket = match pending_ticket.take() {
                Some(t) => t,
                // A restart from the pause menu: the first ticket is spent, ask for another.
                None => {
                    let next = account::online_request_ticket_in(&env_root, &env_base, online_game, Some(&env_code)).map_err(std::io::Error::other)?;
                    next.ticket.filter(|_| next.status == "admitted").ok_or_else(|| std::io::Error::other("server full: waiting queue"))?
                }
            };
            cmd.env("NTR_SAVE", &env_save)
                .env("NTR_ONLINE_SAVE_SIGNAL", &env_signal)
                .env("NTR_ONLINE_SERVER", &server_ws)
                .env("NTR_ONLINE_TICKET", ticket)
                .env("NTR_ONLINE_CHARACTER_ID", &character_id)
                .env("NTR_ONLINE_TICKET_URL", &ticket_url)
                .env("NTR_ONLINE_TICKET_KEY", &ticket_key)
                .env_remove("NTR_ONLINE_RECONNECT_MATCH_ID");
            // IE2 online (engine docs/online/IE2-HOOKS.md): the engine turns its IE2 hooks on.
            if ie2 {
                cmd.env("NTR_ONLINE_IE2", "1");
            } else {
                cmd.env_remove("NTR_ONLINE_IE2");
            }
            for (name, value) in &prefs_env {
                cmd.env(name, value);
            }
            Ok(())
        });
        let child = spawn().map_err(|e| fail("game.launchFailed").with("path", exe_shown.display()).detail(e))?;
        let on_play = app_settings.launcher.on_play;
        // While the game runs, each save it writes goes to the server (at most every 3 minutes).
        let auto = std::sync::Arc::new(std::sync::Mutex::new(online_autosave::Autosave::new(save_path, signal, base_version, before)));
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        publish_online_save(&app, auto.lock().unwrap_or_else(|e| e.into_inner()).progress());
        let watcher = {
            let (auto, stop, app, root, base) = (auto.clone(), stop.clone(), app.clone(), root.clone(), base.clone());
            std::thread::spawn(move || {
                let mut upload = |b: i32, d: &[u8]| account::online_save_upload_in(&root, &base, online_game, b, d);
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    let changed = {
                        let mut a = auto.lock().unwrap_or_else(|e| e.into_inner());
                        a.tick(account::now_ms(), &mut upload).then(|| a.progress().clone())
                    };
                    if let Some(p) = changed {
                        publish_online_save(&app, &p);
                    }
                    let mut waited = std::time::Duration::ZERO;
                    while waited < online_autosave::POLL_INTERVAL && !stop.load(std::sync::atomic::Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        waited += std::time::Duration::from_millis(200);
                    }
                }
            })
        };
        let on_exit: OnGameExit = Box::new(move |app| {
            tunnel.stop();
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = watcher.join();
            // The last save at once, only if it changed since the last one sent.
            let app = app.clone();
            ONLINE_SAVE_RETRYING.store(true, std::sync::atomic::Ordering::SeqCst);
            std::thread::spawn(move || online_save_final(app, auto, root, base, online_game));
        });
        finish_play(app, on_play, reserved, child, spawn, Some(on_exit));
        Ok(OnlinePlayState {
            status: "started".into(),
            position: None,
            queue_len: None,
            online_players: first.online_players,
            max_players: first.max_players,
            estimated_wait_secs: None,
        })
    })
    .await
}

/// Imports a save chosen by the player; returns its name in saves/.
#[tauri::command]
async fn import_save(path: String, force: Option<bool>) -> Result<String, String> {
    blocking(move || {
        let v = game::version();
        let saves_dir = root().join("saves");
        if v.is_3ds() {
            let _ = backups::backup_dir(&root().join("backups"), &saves_dir, v.stem);
        }
        // A save of another version of the same game asks first (« Import anyway »), like Play.
        let warn = !force.unwrap_or(false) && settings::load(&root()).launcher.warn_other_version;
        saves::import_checked(&saves_dir, std::path::Path::new(&path), Some(v.code), warn)
    })
    .await
}

/// Copies a save under a new name; returns that name.
#[tauri::command]
async fn duplicate_save(id: String) -> Result<String, String> {
    blocking(move || saves::duplicate(&root().join("saves"), &id)).await
}

/// Names a save (empty: the original name).
#[tauri::command]
async fn rename_save(id: String, name: String) -> Result<(), String> {
    blocking(move || saves::rename(&root().join("saves"), &id, &name)).await
}

/// Copies a save where the player chose.
#[tauri::command]
async fn export_save(id: String, path: String) -> Result<(), String> {
    blocking(move || {
        let v = game::version();
        let saves_dir = root().join("saves");
        if v.is_3ds() && id == v.stem {
            return saves::export_3ds(&saves_dir, v, std::path::Path::new(&path));
        }
        saves::export(&saves_dir, &id, std::path::Path::new(&path))
    })
    .await
}

/// Sets a screenshot aside (screenshots/.deleted/).
#[tauri::command]
async fn delete_shot(id: String) -> Result<(), String> {
    blocking(move || shots::delete(&dirs().shots, &id)).await
}

/// Sets a save aside (saves/deleted/). Not while the game runs: it may be using it.
#[tauri::command]
async fn delete_save(id: String) -> Result<(), String> {
    blocking(move || {
        if game_running() {
            return Err(fail("saves.closeGameToDelete").into());
        }
        let v = game::version();
        if v.is_3ds() && id == v.stem {
            return saves::remove_3ds(&root().join("saves"), v);
        }
        saves::remove(&root().join("saves"), &id)
    })
    .await
}

/// The saves set aside in `saves/deleted/` (the version's game), most recent first.
#[tauri::command]
async fn list_deleted_saves() -> Vec<saves::SaveFile> {
    blocking_or_default(|| {
        let v = game::version();
        if v.is_3ds() {
            return saves::list_deleted_3ds(&root().join("saves"), v);
        }
        saves::list_deleted(&root().join("saves"), v.code)
    })
    .await
}

/// Puts a deleted save back in `saves/`; returns its name there.
#[tauri::command]
async fn restore_save(id: String) -> Result<String, String> {
    blocking(move || {
        let v = game::version();
        if v.is_3ds() {
            // One save per edition: the current one is set aside, so not while the game runs.
            if game_running() {
                return Err(fail("saves.closeGameToRestore").into());
            }
            return saves::restore_3ds(&root().join("saves"), v, &id);
        }
        saves::restore(&root().join("saves"), &id)
    })
    .await
}

/// The quick saves of the version played (`savestates/`, and per set of mods).
#[tauri::command]
async fn list_states() -> Vec<states::StateFile> {
    blocking_or_default(|| states::list(&root().join("savestates"), game::version())).await
}

/// Deletes a quick save for good. Not while the game runs: it may be writing it.
#[tauri::command]
async fn delete_state(id: String) -> Result<(), String> {
    blocking(move || {
        if game_running() {
            return Err(fail("states.closeGame").into());
        }
        states::delete(&root().join("savestates"), game::version(), &id)
    })
    .await
}

/// The screenshots set aside in `.deleted/`, most recent first.
#[tauri::command]
async fn list_deleted_shots() -> Vec<shots::ShotFile> {
    blocking_or_default(|| shots::list_deleted(&dirs().shots)).await
}

/// Puts a set-aside screenshot back; returns its name.
#[tauri::command]
async fn restore_shot(id: String) -> Result<String, String> {
    blocking(move || shots::restore(&dirs().shots, &id)).await
}

/// Copies a screenshot to the clipboard, as a picture.
#[tauri::command]
async fn copy_shot(id: String) -> Result<(), String> {
    blocking(move || shots::copy(&dirs().shots, &id)).await
}

/// The screenshots in the game's `screenshots/` folder, most recent first.
#[tauri::command]
async fn list_shots() -> Vec<shots::ShotFile> {
    blocking_or_default(|| shots::list(&dirs().shots)).await
}

/// The mods in the game's `mods/` folder, enabled ones first.
#[tauri::command]
async fn list_mods() -> Vec<mods::ModInfo> {
    blocking_or_default(|| {
        let builtin = mods::builtin_ids(&kit_mods());
        let mut list = mods::list(&root());
        for m in &mut list {
            m.builtin = builtin.contains(&m.id);
        }
        mods::check_native_kit(&mut list, native_mods::kit_api_version(&prepare::sdk_dir(&dirs())));
        list
    })
    .await
}

/// The folders of the kit holding the mods that come with its games.
fn kit_mods() -> Vec<PathBuf> {
    mods::kit_mod_dirs(&prepare::sdk_dir(&dirs()))
}

/// Serializes built-in mod sync + `builtin_mods_seen` settings persistence across startup and play.
static BUILTIN_MODS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn sync_builtin_mods_locked(d: &paths::Paths, conf: &mut settings::Settings) {
    let kit_dirs = mods::kit_mod_dirs(&prepare::sdk_dir(d));
    match mods::sync_builtin(&d.data, &kit_dirs, game::version(), &mut conf.builtin_mods_seen) {
        Ok(true) => {
            let _ = settings::save(&d.data, conf);
        }
        Ok(false) => {}
        Err(e) => eprintln!("[mods] {e}"),
    }
}

/// Puts the kit's mods in mods/ (enabled the first time the version played gets them) using an
/// already-loaded settings struct; a failure does not stop the launcher.
pub(crate) fn sync_builtin_mods_with(d: &paths::Paths, conf: &mut settings::Settings) {
    let _guard = BUILTIN_MODS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    sync_builtin_mods_locked(d, conf);
}

/// Puts the kit's mods in mods/ (enabled the first time the version played gets them); a
/// failure does not stop the launcher.
pub(crate) fn sync_builtin_mods(d: &paths::Paths) {
    let _guard = BUILTIN_MODS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut conf = settings::load(&d.data);
    sync_builtin_mods_locked(d, &mut conf);
}

/// Enables or disables a mod (the `[mods] enabled` list in `ie2firestorm.ini`).
#[tauri::command]
async fn set_mod_enabled(id: String, on: bool) -> Result<(), String> {
    blocking(move || {
        if on {
            // A native mod made for a newer game than the kit, or a kit without native mods.
            if let Some(problem) = mods::native_problem(&root(), game::version(), &id, native_mods::kit_api_version(&prepare::sdk_dir(&dirs()))) {
                return Err(fail("mods.nativeBlocked").with("id", &id).with("problem", problem).into());
            }
        }
        mods::set_enabled(&root(), &id, on)
    })
    .await
}

/// Moves an enabled mod one place earlier (-1) or later (1) in the load order.
#[tauri::command]
async fn move_mod(id: String, step: i32) -> Result<(), String> {
    blocking(move || mods::move_enabled(&root(), &id, step)).await
}

/// The uninstalled mods (`mods/.deleted/`) of the game played.
#[tauri::command]
async fn list_deleted_mods() -> Vec<mods::ModInfo> {
    blocking_or_default(|| mods::list_deleted(&root())).await
}

/// Puts an uninstalled mod back (turned off); returns its id.
#[tauri::command]
async fn restore_mod(id: String) -> Result<String, String> {
    blocking(move || mods::restore(&root(), &id)).await
}

/// The language of the game's text: enables this translation mod and turns the others off (None: the cartridge's).
#[tauri::command]
async fn set_translation(id: Option<String>) -> Result<(), String> {
    blocking(move || mods::set_translation(&root(), id.as_deref())).await
}

/// Installs a mod (folder or .zip) by copying it into `mods/`.
#[tauri::command]
async fn install_mod(path: String) -> Result<mods::Installed, String> {
    blocking(move || mods::install(&root(), std::path::Path::new(&path))).await
}

/// Uninstalls a mod (set aside in `mods/.deleted/`).
#[tauri::command]
async fn uninstall_mod(id: String) -> Result<(), String> {
    blocking(move || {
        if mods::builtin_ids(&kit_mods()).contains(&id) {
            return Err(fail("mods.builtin").with("id", &id).into());
        }
        mods::uninstall(&root(), &id)
    })
    .await
}

/// How the launcher behaves (Settings › Launcher).
#[tauri::command]
fn launcher_settings() -> settings::Launcher {
    settings::load(&dirs().data).launcher
}

#[tauri::command]
fn set_launcher_settings(conf: settings::Launcher) -> Result<(), String> {
    let d = dirs();
    let mut s = settings::load(&d.data);
    s.launcher = conf;
    settings::save(&d.data, &s)
}

/// Prepares the game again (Settings › Launcher): its data are read again from the cartridge
/// copy when there is one, and its code rebuilt. Only marks it; the interface then shows the
/// preparation, which starts on its own (`readiness` answers `needsBuild`).
#[tauri::command]
async fn rebuild_game() -> Result<(), String> {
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

/// The safety copy settings and the space the copies take.
#[tauri::command]
async fn backup_settings() -> (backups::Settings, backups::Usage) {
    tauri::async_runtime::spawn_blocking(|| {
        let d = dirs();
        let conf = settings::load(&d.data).backups;
        (conf, backups::usage(&d.backups(), &conf))
    })
    .await
    .unwrap_or_else(|_| {
        let conf = backups::Settings::default();
        (conf, backups::Usage { bytes: 0, copies: 0, max_mb: conf.max_mb })
    })
}

/// Changes the safety copy settings; recycles right away if the space was lowered.
#[tauri::command]
async fn set_backup_settings(conf: backups::Settings) -> Result<backups::Usage, String> {
    blocking(move || {
        let d = dirs();
        if conf.max_mb != 0 && !(50..=1024).contains(&conf.max_mb) {
            return Err(fail("backups.sizeRange").into());
        }
        let mut s = settings::load(&d.data);
        s.backups = conf;
        settings::save(&d.data, &s)?;
        let dir = d.backups();
        backups::recycle(&dir, &conf);
        Ok(backups::usage(&dir, &conf))
    })
    .await
}

/// The safety copies of a save, most recent first.
#[tauri::command]
async fn list_backups(save: String) -> Vec<backups::Copy> {
    blocking_or_default(move || backups::list(&dirs().backups(), &save)).await
}

/// The 3DS version whose save folder `id` is (its stem), when the active version is a 3DS one.
fn save_3ds(id: &str) -> Option<&'static cartridge::Version> {
    let v = game::version();
    (v.is_3ds() && v.game == "ie3" && id == v.stem).then_some(v)
}

/// The save editor's view of a save (save_edit.rs): money, items, players' levels. `lang` is the
/// interface's language: an IE3 cartridge holds several, its names are read in that one if it can.
#[tauri::command]
async fn save_edit_read(id: String, lang: Option<String>) -> Result<save_edit::View, String> {
    blocking(move || {
        let d = dirs();
        if let Some(v) = save_3ds(&id) {
            // Every European IE3 cartridge shares the checked layout (docs/IE3-SAVE.md of the 3DS engine).
            let dump = cartridge_3ds::resolve_dump(&d, v);
            return save_edit::read_3ds(&d.saves(), v.stem, v.code, dump.as_deref(), lang.as_deref());
        }
        let mut view = save_edit::read(&d.saves(), &id, &cartridge_file(&d))?;
        // A save of a region whose layout is not checked is shown, never changed.
        if !save_checked(&d, &id) {
            view.editable = false;
            view.checked = false;
        }
        Ok(view)
    })
    .await
}

/// The save's version (its game code) and the version shown are both checked by the editor.
fn save_checked(d: &paths::Paths, id: &str) -> bool {
    if !saves::valid_name(id) {
        return false;
    }
    let code = std::fs::read(d.saves().join(id)).map(|data| saves::read(&data).code).unwrap_or_default();
    game::version().editor && cartridge::version_of(&code).is_some_and(|v| v.editor)
}

/// Writes the save editor's changes, after a safety copy; returns the copy's id. Not while the
/// game runs: it would write the save again.
#[tauri::command]
async fn save_edit_write(id: String, edit: save_edit::Edit, lang: Option<String>) -> Result<Option<String>, String> {
    blocking(move || {
        if game_running() {
            return Err(fail("saveEdit.closeGame").into());
        }
        let d = dirs();
        if let Some(v) = save_3ds(&id) {
            let dump = cartridge_3ds::resolve_dump(&d, v);
            return save_edit::write_3ds(&d.saves(), &d.backups(), v.stem, v.code, dump.as_deref(), lang.as_deref(), &edit);
        }
        if !save_checked(&d, &id) {
            return Err(fail("saveEdit.regionNotChecked").into());
        }
        save_edit::write(&d.saves(), &d.backups(), &id, &cartridge_file(&d), &edit)
    })
    .await
}

/// Restores a safety copy (the current save is copied first).
#[tauri::command]
async fn restore_backup(id: String) -> Result<String, String> {
    blocking(move || {
        if game_running() {
            return Err(fail("backups.closeGameToRestore").into());
        }
        let d = dirs();
        backups::restore(&d.backups(), &d.saves(), &id)
    })
    .await
}

/// The player's folders, for Settings > Folders.
#[derive(serde::Serialize)]
struct Folders {
    data: String,
    shots: String,
    game: String,
}

/// The folder of the illustrations read from the version's cartridge, once they are there.
#[tauri::command]
fn art_dir() -> Option<String> {
    art::ready(&dirs().art_of(game::version())).map(|p| p.display().to_string())
}

/// The picture chosen for the version's home page, if there is one: `backgrounds/<stem>.png`,
/// `.jpg` or `.webp` in the data folder (local only, nothing ships with the launcher).
#[tauri::command]
fn background() -> Option<String> {
    let dir = dirs().backgrounds();
    let stem = game::version().stem;
    ["png", "jpg", "webp"].iter().map(|ext| dir.join(format!("{stem}.{ext}"))).find(|p| p.is_file()).map(|p| p.display().to_string())
}

/// The cartridge copy (DS) or linked dump (3DS) of a game (`ie2`, `ie1`, `ie3`) for the launcher's
/// music: `active` when it belongs to that game and its cartridge is present, else the first
/// version of that game present.
fn game_cartridge_for(d: &paths::Paths, active: &cartridge::Version, game: &str) -> Option<PathBuf> {
    if active.game == game {
        let own = if active.is_3ds() {
            cartridge_3ds::resolve_dump(d, active)
        } else {
            Some(prepare::cartridge_copy(d, active)).filter(|p| p.is_file())
        };
        if own.is_some() {
            return own;
        }
    }
    cartridge::versions().iter().filter(|v| v.game == game).find_map(|v| {
        if v.is_3ds() {
            cartridge_3ds::resolve_dump(d, v)
        } else {
            Some(prepare::cartridge_copy(d, v)).filter(|p| p.is_file())
        }
    })
}

fn game_cartridge(d: &paths::Paths, game: &str) -> Option<PathBuf> {
    game_cartridge_for(d, game::version(), game)
}

/// The tracks of the launcher's music found on the cartridges, IE2's then IE1's then IE3's (music.rs).
#[tauri::command]
async fn music_list() -> Result<Vec<music::Entry>, String> {
    let d = dirs();
    tauri::async_runtime::spawn_blocking(move || {
        let lang = account::launcher_language(&d.data);
        music::list_with_lang(&|g| game_cartridge(&d, g), Some(lang))
    })
    .await
    .map_err(|e| e.to_string())
}

/// A track of the launcher's music, decoded from its game's cartridge (music.rs); `None` without one.
#[tauri::command]
async fn music_track(id: String) -> Result<Option<String>, String> {
    let d = dirs();
    tauri::async_runtime::spawn_blocking(move || {
        let lang = account::launcher_language(&d.data);
        music::track_with_lang(&|g| game_cartridge(&d, g), &d.music(), &id, Some(lang))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Whether the launcher plays its music itself (player.rs: Linux) rather than the interface.
#[tauri::command]
fn music_native() -> bool {
    cfg!(target_os = "linux")
}

/// Linux (player.rs): loads the track `id` (decoded from its cartridge, music.rs), paused, at
/// `volume`. `false` without that track.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn player_load(id: String, volume: f32) -> Result<bool, String> {
    let d = dirs();
    tauri::async_runtime::spawn_blocking(move || {
        if player::loaded().as_deref() == Some(id.as_str()) && !player::status().ended {
            return Ok(true);
        }
        let lang = account::launcher_language(&d.data);
        let Some(path) = music::track_with_lang(&|g| game_cartridge(&d, g), &d.music(), &id, Some(lang))? else { return Ok(false) };
        player::load(&id, std::path::Path::new(&path), volume).map(|_| true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Linux (player.rs): plays or pauses, the volume, the position; where the track is.
#[cfg(target_os = "linux")]
#[tauri::command]
async fn player_set(playing: Option<bool>, volume: Option<f32>) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Some(v) = volume {
            player::set_volume(v);
        }
        if let Some(on) = playing {
            player::set_playing(on);
        }
    })
    .await;
}

#[cfg(target_os = "linux")]
#[tauri::command]
async fn player_seek(seconds: f64) {
    let _ = tauri::async_runtime::spawn_blocking(move || player::seek(seconds)).await;
}

#[cfg(target_os = "linux")]
#[tauri::command]
async fn player_status() -> player::Status {
    tauri::async_runtime::spawn_blocking(player::status)
        .await
        .unwrap_or(player::Status { time: 0.0, ended: false })
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn player_load() -> Result<bool, String> {
    Err(fail("player.audioOpenFailed").detail("not available on this system").into())
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn player_set() {}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn player_seek() {}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
fn player_status() {}

/// The editor's players and special techniques (editor.rs): the game's, with the editor mod's changes.
#[tauri::command]
async fn editor_data() -> Result<editor::Data, String> {
    blocking(|| {
        editor_checked()?;
        editor::data(&cartridge_file(&dirs()), &root())
    })
    .await
}

/// Makes a randomizer mod (randomizer.rs) from the cartridge of the version played, installs it and turns it
/// on (and the version's other randomizer mods off). IE1 and IE2 versions whose tables the editor knows.
#[tauri::command]
async fn randomizer_generate(seed: String, options: serde_json::Value) -> Result<randomizer::Generated, String> {
    blocking(move || {
        let v = game::version();
        // Inazuma Eleven 3 (randomizer_3ds.rs): its own four options.
        if v.is_3ds() {
            let options: randomizer_3ds::Options = serde_json::from_value(options).map_err(|e| String::from(fail("randomizer.badOptions").detail(e)))?;
            let mut romfs = open_3ds_dump(v)?;
            let b123 = cartridge_3ds::B123Index::open(&mut romfs).ok().flatten().ok_or_else(|| fail("editor.ie3Tables"))?;
            let units = editor_3ds::Units::read(&b123, &mut romfs).ok_or_else(|| fail("editor.ie3Tables"))?;
            return randomizer_3ds::generate(&units, &root(), v, &seed, &options);
        }
        editor_checked()?;
        let options: randomizer::Options = serde_json::from_value(options).map_err(|e| String::from(fail("randomizer.badOptions").detail(e)))?;
        let tables = editor::load_tables(&cartridge_file(&dirs()))?;
        randomizer::generate(&tables, &root(), v, &seed, &options)
    })
    .await
}

/// The spoiler of a randomizer mod (what changed), read only when the player asks for it.
#[tauri::command]
async fn randomizer_spoiler(id: String) -> Result<String, String> {
    blocking(move || {
        if !id.starts_with(randomizer::ID_PREFIX) || id.contains(['/', '\\']) || id.contains("..") {
            return Err(fail("randomizer.noSpoiler").into());
        }
        std::fs::read_to_string(randomizer::spoiler_path(&root(), &id)).map_err(|_| fail("randomizer.noSpoiler").into())
    })
    .await
}

/// The editor's Inazuma Eleven 3 page (editor_3ds.rs): the 3DS cartridge's players (with the editor
/// mod's changes), techniques, items and experience curves. `lang`: the language the players'
/// names are shown in (the interface's at first), when the cartridge has it.
#[tauri::command]
async fn editor_3ds_data(lang: Option<String>) -> Result<editor_3ds::Data, String> {
    blocking(move || {
        let v = game::version();
        let mut romfs = open_3ds_dump(v)?;
        let edits = editor_3ds::read_edits(&root().join("mods").join(editor_3ds::mod_id(v)));
        editor_3ds::read(&mut romfs, lang.as_deref(), &edits)?.ok_or_else(|| fail("editor.ie3Tables").into())
    })
    .await
}

/// The IE3 cartridge of the version played, opened (editor_3ds.rs).
fn open_3ds_dump(v: &cartridge::Version) -> Result<cartridge_3ds::RomFs3ds<std::fs::File>, String> {
    if !v.is_3ds() {
        return Err(fail("editor.ie3Tables").into());
    }
    let dump = cartridge_3ds::resolve_dump(&dirs(), v).ok_or_else(|| fail("editor.noCartridge"))?;
    cartridge_3ds::RomFs3ds::open(&dump).map_err(|e| fail("fs.readFailed").with("path", dump.display()).detail(e).into())
}

/// Saves the IE3 editor's changes in its mod (`mods/editor-<stem>/`) and enables it, or turns it
/// off when nothing is changed any more; returns how many records it changes. `lang`: the
/// language of the players' names sent, `text_lang` that of the techniques' and teams' names (the
/// other languages' names are kept); `players`, `techniques`, `teams`: every record of its kind
/// the mod changes or that was changed (a list not sent keeps the mod's changes of its kind).
#[tauri::command]
async fn editor_3ds_save(lang: String, players: Vec<editor_3ds::Player>, techniques: Option<Vec<editor_3ds::Technique>>, teams: Option<Vec<editor_3ds::Team>>, text_lang: Option<String>) -> Result<usize, String> {
    blocking(move || {
        let v = game::version();
        let mut romfs = open_3ds_dump(v)?;
        let b123 = cartridge_3ds::B123Index::open(&mut romfs).ok().flatten().ok_or_else(|| fail("editor.ie3Tables"))?;
        let units = editor_3ds::Units::read(&b123, &mut romfs).ok_or_else(|| fail("editor.ie3Tables"))?;
        let id = editor_3ds::mod_id(v);
        let r = root();
        let dir = r.join("mods").join(&id);
        let text_lang = text_lang.unwrap_or_else(|| lang.clone());
        let edits = units.edits_from_all(&editor_3ds::read_edits(&dir), &lang, &text_lang, &players, techniques.as_deref(), teams.as_deref())?;
        let count = editor_3ds::write_mod(&units, v.code, &dir, &edits)?;
        // the names some screens show as pictures are drawn into them too (name_pictures.rs)
        editor_3ds::write_name_pictures(&units, &b123, &mut romfs, &dir, &editor_3ds::read_edits(&dir))?;
        mods::set_enabled_for(&r, v, &id, count > 0)?;
        Ok(count)
    })
    .await
}

/// Saves the edited players and techniques in the editor mod; returns how many it changes.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn editor_save(players: Vec<editor::Player>, techniques: Vec<editor::Technique>, teams: Vec<editor::Team>, matches: Option<Vec<editor::Match>>, items: Option<Vec<editor::Item>>, shops: Option<Vec<editor::Shop>>, rules: Option<Vec<editor::Rule>>, formations: Option<Vec<editor::Formation>>) -> Result<usize, String> {
    blocking(move || {
        editor_checked()?;
        let (matches, items, shops) = (matches.unwrap_or_default(), items.unwrap_or_default(), shops.unwrap_or_default());
        let (rules, formations) = (rules.unwrap_or_default(), formations.unwrap_or_default());
        editor::save(&cartridge_file(&dirs()), &root(), editor::Edits { players, techniques, teams, matches, items, shops, rules, formations })
    })
    .await
}

#[tauri::command]
fn folders() -> Folders {
    let d = dirs();
    Folders { data: d.data.display().to_string(), shots: d.shots.display().to_string(), game: d.local.display().to_string() }
}

/// Takes over the saves, mods, screenshots and settings of an old installation.
#[tauri::command]
async fn import_install(path: String) -> Result<migrate::Report, String> {
    blocking(move || migrate::import(&dirs(), std::path::Path::new(&path))).await
}

// ---------- preparing the game (prepare.rs) ----------

/// Where the preparation stands: the interface reads it when it opens or comes back, so it
/// shows the work in progress whatever started it (no step is lost, no second start).
#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PrepStatus {
    running: bool,
    cancelling: bool,
    /// The last step sent (`prepare-step`).
    step: Option<prepare::Step>,
    /// The game code the cartridge given was recognised as.
    detected: Option<String>,
}

/// The last step and the version recognised, kept for `prepare_status`.
static PREP_SEEN: std::sync::Mutex<(Option<prepare::Step>, Option<String>)> = std::sync::Mutex::new((None, None));

fn prep_seen() -> std::sync::MutexGuard<'static, (Option<prepare::Step>, Option<String>)> {
    PREP_SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The 3DS kit (Inazuma Eleven 3): installed, published, and whether the preparation page may
/// offer its download (updates.rs, `kit3ds_status`).
#[tauri::command]
async fn kit3ds_status() -> updates::Kit3dsStatus {
    tauri::async_runtime::spawn_blocking(|| updates::kit3ds_status(&dirs())).await.unwrap_or_default()
}

/// Where the game stands: `noSdk`, `needsCartridge`, `needsBuild` or `ready`.
#[tauri::command]
async fn readiness() -> prepare::Readiness {
    tauri::async_runtime::spawn_blocking(|| {
        let d = dirs();
        prepare::readiness(&d, prepare::Sdk::open(prepare::sdk_dir(&d)).as_ref())
    })
    .await
    .unwrap_or(prepare::Readiness::NoSdk)
}

/// The preparation in progress, if any.
#[tauri::command]
fn prepare_status() -> PrepStatus {
    let (step, detected) = prep_seen().clone();
    let running = OPS.prepare.busy();
    PrepStatus { running, cancelling: OPS.prepare.cancelling(), step: step.filter(|_| running), detected: detected.filter(|_| running) }
}

/// The result of a preparation, sent with `prepare-done`. `cancelled`: the player stopped it;
/// nothing was left half done (prepare.rs `undo`).
#[derive(serde::Serialize, Clone)]
struct Done {
    ok: bool,
    error: Option<String>,
    cancelled: bool,
}

/// Prepares the game (from the cartridge the player gave, or the copy already made). Sends
/// `prepare-step` at each step, then `prepare-done`. `any`: the cartridge was added from the game
/// menu, any version is welcome; otherwise it was given for the version shown, and once another
/// version is installed, a cartridge of the wrong version is refused.
#[tauri::command]
fn prepare_game(app: tauri::AppHandle, cartridge: Option<String>, any: Option<bool>) -> Result<(), String> {
    OPS.check_idle("prepare.closeGame", "prepare.alreadyRunning").map_err(fail)?;
    let d = dirs();
    let from = cartridge.map(PathBuf::from);
    let expected = if any.unwrap_or(false) { None } else { prepare::expected_version(&d) };
    let is_3ds = match &from {
        Some(p) => {
            cartridge::identify_cached(&d.cartridge_meta(), p)
                .map(|m| m.format == "3ds")
                .unwrap_or_else(|_| cartridge::is_3ds_file(p))
                || expected.is_some_and(|v| v.is_3ds())
        }
        None => game::version().is_3ds(),
    };
    let sdk_ds = if is_3ds { None } else { Some(prepare::Sdk::open(prepare::sdk_dir(&d)).ok_or(fail("prepare.noKit"))?) };
    let sdk_3ds = if is_3ds {
        let s = prepare_3ds::Sdk3ds::open(prepare_3ds::sdk_dir(&d));
        if from.is_none() && s.is_none() {
            return Err(fail("prepare.noGameKit").into());
        }
        s
    } else {
        None
    };
    let job = OPS.start_prepare().map_err(fail)?;
    *prep_seen() = (None, None);
    std::thread::spawn(move || {
        // Held to the end of the thread, even if the preparation panics: it is then over.
        let _job = job;
        let emitter = app.clone();
        let report = move |s: prepare::Step| {
            {
                let mut seen = prep_seen();
                if s.step == "detected" {
                    seen.1 = Some(s.detail.clone());
                } else {
                    seen.0 = Some(s.clone());
                }
            }
            let _ = emitter.emit("prepare-step", s);
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if is_3ds {
                prepare_3ds::prepare(&d, sdk_3ds.as_ref(), from.as_deref(), expected, &report, &OPS.prepare.cancel)
            } else {
                prepare::prepare(&d, sdk_ds.as_ref().unwrap(), from.as_deref(), expected, &report, &OPS.prepare.cancel)
            }
        }))
        .unwrap_or_else(|_| Err(fail("prepare.crashed").into()));
        let cancelled = result.as_ref().err().is_some_and(|e| prepare::is_cancelled(e));
        drop(_job);
        let _ = app.emit("prepare-done", Done { ok: result.is_ok(), error: result.err(), cancelled });
    });
    Ok(())
}

/// Stops the preparation: at once for a running program, else at the next step. What was being
/// added is taken away again (prepare.rs `undo`); `prepare-done` then says `cancelled`.
#[tauri::command]
fn cancel_prepare() -> bool {
    OPS.prepare.request_cancel()
}

// ---------- the Android app (android.rs, preview) ----------

#[tauri::command]
async fn android_status() -> android::Status {
    tauri::async_runtime::spawn_blocking(|| {
        let d = dirs();
        android::status(&d, prepare::Sdk::open(prepare::sdk_dir(&d)).as_ref(), OPS.android.busy())
    })
    .await
    .unwrap_or(android::Status {
        game_ready: false,
        addon: false,
        accepted: false,
        ndk_installed: false,
        ndk_size: 0,
        module: None,
        running: false,
    })
}

/// The NDK's licence, to show to the player before anything of the NDK is downloaded (the kit's
/// Android add-on is downloaded first if needed: it holds the text).
#[tauri::command]
async fn android_licence() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let d = dirs();
        let sdk = prepare::Sdk::open(prepare::sdk_dir(&d)).ok_or(fail("prepare.noKit"))?;
        android::licence(&d, &sdk)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The player pressed "I accept" under the licence's text.
#[tauri::command]
fn android_accept_licence() -> Result<(), String> {
    android::accept_licence(&dirs())
}

/// The end of the build, sent with `android-done`: the `.iemod` module path when it succeeded.
#[derive(serde::Serialize, Clone)]
struct AndroidDone {
    ok: bool,
    error: Option<String>,
    cancelled: bool,
    module: Option<String>,
}

/// Builds the `.iemod` game module of the version played. Sends `android-step` at each step, then `android-done`.
#[tauri::command]
fn android_build(app: tauri::AppHandle) -> Result<(), String> {
    OPS.check_idle("prepare.closeGame", "prepare.wait").map_err(fail)?;
    let sdk = prepare::Sdk::open(prepare::sdk_dir(&dirs())).ok_or(fail("prepare.noKit"))?;
    let job = OPS.start_android().map_err(fail)?;
    std::thread::spawn(move || {
        let _job = job;
        let emitter = app.clone();
        let report = move |s: prepare::Step| {
            let _ = emitter.emit("android-step", s);
        };
        let d = dirs();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| android::build(&d, &sdk, &report, &OPS.android.cancel)))
            .unwrap_or_else(|_| Err(fail("prepare.crashed").into()));
        let cancelled = result.as_ref().err().is_some_and(|e| prepare::is_cancelled(e));
        drop(_job);
        let (module, error) = match result {
            Ok(p) => (Some(p.display().to_string()), None),
            Err(e) => (None, Some(e)),
        };
        let _ = app.emit("android-done", AndroidDone { ok: module.is_some(), error, cancelled, module });
    });
    Ok(())
}

#[tauri::command]
fn android_cancel() -> bool {
    OPS.android.request_cancel()
}

// ---------- updates (updates.rs) ----------

/// An installed version and the latest published one.
#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Versions {
    current: Option<String>,
    latest: Option<String>,
    notes: Option<String>,
    date: Option<String>,
    /// Every published version of the series, most recent first: their notes stay readable.
    history: Vec<PastVersion>,
    /// The kit comes from `IE_RECOMP_DEV_KIT` (development): no kit update is offered.
    dev: bool,
}

/// A published version and its notes.
#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct PastVersion {
    version: String,
    notes: Option<String>,
    date: Option<String>,
}

#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct UpdateStatus {
    launcher: Versions,
    kit: Versions,
    error: Option<String>,
    /// Installed by a game catalog (catalog.rs): its name, or "" when it does not say it.
    managed: Option<String>,
    /// A portable copy (updates.rs, `portable`): it never updates itself nor asks GitHub.
    portable: bool,
}

/// The installed versions and the latest published ones (a single request to GitHub, no account).
/// When `local_only` is true, returns only the locally installed versions and managed/portable
/// flags without contacting GitHub (respecting `checkUpdates === false`).
#[tauri::command]
async fn update_status(local_only: Option<bool>) -> UpdateStatus {
    let local = local_only.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let kit = prepare::Sdk::open(prepare::sdk_dir(&dirs())).map(|s| s.version);
        let dev_error = DEV_KIT_ERROR.lock().ok().and_then(|e| e.clone());
        status_of_mode(kit, catalog::managed_by(), updates::portable(), updates::dev_kit_source().is_some(), dev_error, local, updates::releases)
    })
    .await
    .unwrap_or_default()
}

/// `update_status` without the system: the installed kit, who installed the launcher, a portable
/// copy, a development kit (`IE_RECOMP_DEV_KIT`) and why it failed, and the published versions.
#[cfg(test)]
fn status_of(
    kit: Option<String>,
    managed: Option<&str>,
    portable: bool,
    dev: bool,
    dev_error: Option<String>,
    releases: impl FnOnce() -> Result<Vec<updates::Release>, String>,
) -> UpdateStatus {
    status_of_mode(kit, managed, portable, dev, dev_error, false, releases)
}

fn status_of_mode(
    kit: Option<String>,
    managed: Option<&str>,
    portable: bool,
    dev: bool,
    dev_error: Option<String>,
    local_only: bool,
    releases: impl FnOnce() -> Result<Vec<updates::Release>, String>,
) -> UpdateStatus {
    let mut st = UpdateStatus::default();
    st.launcher.current = Some(env!("CARGO_PKG_VERSION").to_string());
    st.kit.current = kit;
    // A development kit is shown as such in every case, the portable copies and the catalogs'
    // included (the AppImage is a portable copy: 0.1.31's badge never showed there).
    st.kit.dev = dev;
    if dev {
        st.error = dev_error.clone();
    }
    if let Some(by) = managed {
        st.managed = Some(by.to_string());
        return st;
    }
    // A portable copy: no request at all, the player downloads new versions by hand.
    if portable {
        st.portable = true;
        return st;
    }
    if local_only {
        return st;
    }
    match releases() {
        Ok(list) => {
            for (v, kind) in [(&mut st.kit, updates::Kind::Kit), (&mut st.launcher, updates::Kind::Launcher)] {
                if let Some(r) = updates::latest_of(&list, kind) {
                    v.latest = r.version().map(|x| x.to_string());
                    v.notes = r.body.clone();
                    v.date = r.published_at.clone();
                }
                v.history = updates::history_of(&list, kind)
                    .into_iter()
                    .map(|r| PastVersion { version: r.version().map(|x| x.to_string()).unwrap_or_default(), notes: r.body.clone(), date: r.published_at.clone() })
                    .collect();
            }
        }
        Err(e) => st.error = Some(e),
    }
    // A development kit is never replaced by a published one.
    if dev {
        st.kit.latest = None;
        st.kit.notes = None;
        st.kit.date = None;
        if dev_error.is_some() {
            st.error = dev_error;
        }
    }
    st
}

#[cfg(test)]
mod status_tests {
    use super::*;

    /// The randomizer's seed goes after the version in the launcher's Discord presence, within Discord's 128 bytes.
    #[test]
    fn discord_shows_the_randomizer_seed() {
        assert_eq!(discord_with_seed("Inazuma Eleven 2 - Tempête de Feu", "hello"), "Inazuma Eleven 2 - Tempête de Feu · Randomizer hello");
        let long = discord_with_seed(&"é".repeat(70), "seed");
        assert!(long.len() <= 128 && long.starts_with('é'));
    }

    /// The "Dev kit" badge (Settings › Updates and › About) shows in a portable copy (the
    /// AppImage, the tarball) and a catalog's copy too, without any request to GitHub.
    #[test]
    fn dev_kit_shows_everywhere() {
        let asked = |_: &str| -> Result<Vec<updates::Release>, String> { panic!("no request expected") };
        for (managed, portable) in [(None, true), (Some("RecompLauncher"), false)] {
            let st = status_of(Some("0.1.61".into()), managed, portable, true, None, || asked(""));
            assert!(st.kit.dev && st.kit.current.as_deref() == Some("0.1.61"));
        }
        let st = status_of(Some("0.1.61".into()), None, true, false, None, || asked(""));
        assert!(!st.kit.dev && st.portable);
        // Installed normally: the published kit is not offered over the development kit.
        let st = status_of(Some("0.1.61".into()), None, false, true, Some("updates.devKitMissing".into()), || Ok(Vec::new()));
        assert!(st.kit.dev && st.kit.latest.is_none());
        assert_eq!(st.error.as_deref(), Some("updates.devKitMissing"));
    }

    #[test]
    fn save_checked_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!("ie-lib-sec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = paths::Paths::single(dir.clone());
        std::fs::create_dir_all(p.saves()).unwrap();
        // Put valid save bytes at ../launcher.json outside saves/ to prove traversal is blocked.
        std::fs::write(p.data.join("launcher.json"), saves::tests_save()).unwrap();
        std::fs::write(p.saves().join("mark-1.sav"), saves::tests_save()).unwrap();
        assert!(!save_checked(&p, "../launcher.json"));
        assert!(!save_checked(&p, "."));
        assert!(!save_checked(&p, ""));
        assert!(save_checked(&p, "mark-1.sav"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tauri_csp_is_strict_and_non_null() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().expect("app.security.csp must be a non-null string");
        for required in [
            "default-src 'self'",
            "script-src 'self'",
            "object-src 'none'",
            "frame-src 'none'",
            "frame-ancestors 'none'",
            "asset:",
            "http://asset.localhost",
            "https://asset.localhost",
            "ipc:",
            "http://ipc.localhost",
            "https://ipc.localhost",
        ] {
            assert!(csp.contains(required), "CSP missing {required:?}: {csp}");
        }
        for forbidden in ["unsafe-eval", " *;", " * ", "http://*", "https://*"] {
            assert!(!csp.contains(forbidden), "CSP must not contain {forbidden:?}: {csp}");
        }
    }

    #[test]
    fn picture_roots_includes_launcher_dirs_and_excludes_home_and_root() {
        let dir = std::env::temp_dir().join(format!("ie-pic-roots-{}", std::process::id()));
        let p = paths::Paths::single(dir.clone());
        let roots = picture_roots(&p);
        assert!(roots.contains(&p.shots));
        assert!(roots.contains(&p.data));
        let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok());
        for r in &roots {
            assert!(r.parent().is_some(), "filesystem root must never be allowed: {}", r.display());
            if let (Some(h), Ok(c)) = (&home, std::fs::canonicalize(r)) {
                assert_ne!(&c, h, "home directory root must never be allowed directly");
            }
        }
    }

    #[test]
    fn restart_env_only_passed_when_launcher_stays_open() {
        for mode in [settings::OnPlay::Stay, settings::OnPlay::Minimize] {
            let mut cmd = std::process::Command::new("true");
            configure_restart_env(&mut cmd, mode);
            let env = cmd.get_envs().find(|(k, _)| *k == process::RESTART_ENV);
            assert_eq!(env.and_then(|(_, v)| v.and_then(|s| s.to_str())), Some("75"), "{mode:?}");
        }
        let mut cmd = std::process::Command::new("true");
        cmd.env(process::RESTART_ENV, "75");
        configure_restart_env(&mut cmd, settings::OnPlay::Close);
        let env = cmd.get_envs().find(|(k, _)| *k == process::RESTART_ENV);
        assert_eq!(env, Some((std::ffi::OsStr::new(process::RESTART_ENV), None)), "OnPlay::Close must remove RESTART_ENV");
    }

    #[test]
    fn local_only_update_status_skips_github() {
        let st = status_of_mode(Some("0.1.63".into()), None, false, false, None, true, || {
            panic!("local_only must never contact GitHub")
        });
        assert_eq!(st.launcher.current.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(st.kit.current.as_deref(), Some("0.1.63"));
        assert!(st.launcher.latest.is_none() && st.kit.latest.is_none());
    }

    #[test]
    fn blocking_helpers_offload_and_preserve_errors() {
        let caller = std::thread::current().id();
        let worker = tauri::async_runtime::block_on(blocking(|| Ok(std::thread::current().id()))).unwrap();
        assert_ne!(worker, caller, "blocking() must execute on a background worker thread");
        let err: Result<(), String> = tauri::async_runtime::block_on(blocking(|| Err(fail("saves.notASave").with("id", "bad").into())));
        assert_eq!(err.unwrap_err(), String::from(fail("saves.notASave").with("id", "bad")));
        let items: Vec<u32> = tauri::async_runtime::block_on(blocking_or_default(|| vec![1, 2, 3]));
        assert_eq!(items, vec![1, 2, 3]);
    }

    #[test]
    fn play_reuses_single_loaded_settings() {
        let dir = std::env::temp_dir().join(format!("ie-lib-settings-reuse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = paths::Paths::single(dir.clone());
        let ice = cartridge::version_of("BEBF").unwrap();
        std::fs::create_dir_all(p.cartridge()).unwrap();
        std::fs::write(prepare::cartridge_copy(&p, ice), b"stub").unwrap();
        let mut conf = settings::load(&p.data);
        assert_eq!(prepare::pick_version_with(&p, conf.version.as_deref()).code, "BEBF");
        prepare::choose_version_with(&p, ice, &mut conf).unwrap();
        assert_eq!(conf.version.as_deref(), Some("BEBF"));
        // Second call with the same version must not rewrite settings.
        let mtime = std::fs::metadata(p.data.join("launcher.json")).unwrap().modified().unwrap();
        prepare::choose_version_with(&p, ice, &mut conf).unwrap();
        assert_eq!(std::fs::metadata(p.data.join("launcher.json")).unwrap().modified().unwrap(), mtime);
        assert_eq!(settings::load(&p.data).version.as_deref(), Some("BEBF"));
        // Guard against regressions introducing duplicate settings::load calls in lib.rs play() or play_3ds().
        let src = include_str!("lib.rs");
        let play_body = src.split("async fn play(").nth(1).unwrap().split("fn play_3ds(").next().unwrap();
        assert_eq!(play_body.matches("settings::load(").count(), 1, "lib.rs::play() must call settings::load once");
        let play_3ds_body = src.split("fn play_3ds(").nth(1).unwrap().split("fn finish_play(").next().unwrap();
        assert_eq!(play_3ds_body.matches("settings::load(").count(), 1, "lib.rs::play_3ds() must call settings::load once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_icon_backfills_all_six_3ds_editions() {
        let dir = std::env::temp_dir().join(format!("ie-lib-3ds-icons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = paths::Paths::single(dir.clone());
        let smdh = cartridge_3ds::tests::synthetic_smdh_landmarks();
        let mut icon_paths = std::collections::HashSet::new();

        for &(pid, prod, code, _) in cartridge_3ds::KNOWN_3DS {
            let v = cartridge::version_of(code).unwrap_or_else(|| panic!("unknown 3DS code {code}"));
            assert!(v.is_3ds());
            assert!(version_icon(&p, v).is_none(), "{code}: no dump yet -> None");

            let dump = dir.join(format!("{code}.3ds"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&dump, cartridge_3ds::tests::synthetic_3ds_with_icon(pid, prod, true, Some(&smdh))).unwrap();
            cartridge_3ds::save_dump_path(&p.data, v, &dump).unwrap();

            // Lazy backfill extracts <local>/art-<stem>/icon.png on first lookup.
            let got = version_icon(&p, v).unwrap_or_else(|| panic!("{code}: expected backfilled icon"));
            let expected = p.art_of(v).join(art::ICON);
            assert_eq!(PathBuf::from(&got), expected);
            assert!(expected.is_file());
            assert!(icon_paths.insert(expected), "{code}: duplicate art_of icon path");
        }
        assert_eq!(icon_paths.len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backfill_version_art_populates_3ds_stills_and_icon_for_existing_dumps() {
        let dir = std::env::temp_dir().join(format!("ie-lib-3ds-art-backfill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = paths::Paths::single(dir.clone());
        let smdh = cartridge_3ds::tests::synthetic_smdh_landmarks();
        let still = art::tests::synthetic_sszl_ctpk_rgba5551(16, 16, 12, 8, (31u16 << 11) | 1);
        let fa = cartridge_3ds::tests::synthetic_b123(&[
            ("en/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu00f.arc", &still),
            ("en/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu05.arc", &still),
        ]);
        let ogre = cartridge::version_of("AXGP").unwrap();
        let dump = dir.join("ogre.3ds");
        std::fs::write(
            &dump,
            cartridge_3ds::tests::synthetic_3ds_with_icon_and_romfs(
                0x0004_0000_000F_7F00,
                "CTR-P-AXGP",
                Some(&smdh),
                &[("archive_op.fa", &fa)],
            ),
        )
        .unwrap();
        cartridge_3ds::save_dump_path(&p.data, ogre, &dump).unwrap();

        // 1. Non-active edition (want_stills = false): backfills only icon.png.
        assert!(backfill_version_art(&p, ogre, false));
        assert!(art::icon(&p.art_of(ogre)).is_some());
        assert!(art::ready(&p.art_of(ogre)).is_none());
        assert!(!backfill_version_art(&p, ogre, false), "icon already present -> no-op");

        // 2. Active edition (want_stills = true): upgrades icon-only dir with a00/a05 while keeping icon.png.
        assert!(backfill_version_art(&p, ogre, true));
        assert!(art::ready(&p.art_of(ogre)).is_some());
        assert!(p.art_of(ogre).join("a05.png").is_file());
        assert!(art::icon(&p.art_of(ogre)).is_some());
        assert!(!backfill_version_art(&p, ogre, true), "stills and icon already present -> no-op");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn game_cartridge_for_resolves_3ds_dumps_and_prefers_active_edition() {
        let dir = std::env::temp_dir().join(format!("ie-lib-3ds-music-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = paths::Paths::single(dir.clone());
        let ie2 = cartridge::version_of("BEEF").unwrap();
        let ogre = cartridge::version_of("AXGP").unwrap();
        let bomb = cartridge::version_of("AXBP").unwrap();

        assert!(game_cartridge_for(&p, ie2, "ie3").is_none());

        let ogre_dump = dir.join("ogre.3ds");
        let bomb_dump = dir.join("bomb.3ds");
        std::fs::write(&ogre_dump, b"ogre").unwrap();
        std::fs::write(&bomb_dump, b"bomb").unwrap();
        cartridge_3ds::save_dump_path(&p.data, ogre, &ogre_dump).unwrap();
        cartridge_3ds::save_dump_path(&p.data, bomb, &bomb_dump).unwrap();

        // Active DS game falls back to the first installed IE3 edition (AXGP).
        assert_eq!(game_cartridge_for(&p, ie2, "ie3").unwrap(), std::fs::canonicalize(&ogre_dump).unwrap());
        // Active Bomb Blast (AXBP) prefers its own dump over Ogre.
        assert_eq!(game_cartridge_for(&p, bomb, "ie3").unwrap(), std::fs::canonicalize(&bomb_dump).unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Why the development kit could not be installed at startup (shown in Settings › Updates).
static DEV_KIT_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// At startup, with `IE_RECOMP_DEV_KIT`: installs that kit if it changed (updates.rs). Before the
/// interface asks where the game stands, so that a new kit rebuilds the game like a kit update.
fn sync_dev_kit() {
    let Some(src) = updates::dev_kit_source() else { return };
    match updates::sync_dev_kit(&dirs(), &src) {
        Ok(Some(v)) => eprintln!("[dev kit] {} installed (version {v})", src.display()),
        Ok(None) => {}
        Err(e) => {
            eprintln!("[dev kit] {}: {e}", src.display());
            if let Ok(mut slot) = DEV_KIT_ERROR.lock() {
                *slot = Some(e);
            }
        }
    }
}

#[derive(serde::Serialize, Clone)]
struct UpdateDone {
    target: &'static str,
    ok: bool,
    version: Option<String>,
    error: Option<String>,
}

/// Updates the kit (`kit`) or the launcher (`launcher`). Sends `update-step` then `update-done`.
/// The updated launcher restarts by itself.
#[tauri::command]
fn update(app: tauri::AppHandle, target: String) -> Result<(), String> {
    let target: &'static str = match target.as_str() {
        "kit" => "kit",
        "kit3ds" => "kit3ds",
        "launcher" => "launcher",
        _ => return Err(fail("updates.unknownTarget").with("target", target).into()),
    };
    let job = OPS.start_update().map_err(fail)?;
    std::thread::spawn(move || {
        // RAII guard ensures `OPS.update` is always cleared when the thread exits, even on panic.
        let _job = job;
        let emitter = app.clone();
        let report = move |s: updates::Step| {
            let _ = emitter.emit("update-step", s);
        };
        let d = dirs();
        let mut placed = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if target == "kit" {
                updates::update_kit(&d, &report)
            } else if target == "kit3ds" {
                updates::update_kit_3ds(&d, &report)
            } else {
                updates::update_launcher(&d, &report).map(|(v, p)| {
                    placed = Some(p);
                    v
                })
            }
        }))
        .unwrap_or_else(|_| Err(fail("updates.network").detail("update interrupted unexpectedly").into()));
        drop(_job);
        let ok = result.is_ok();
        let (version, error) = match result {
            Ok(v) => (Some(v), None),
            Err(e) => (None, Some(e)),
        };
        let _ = app.emit("update-done", UpdateDone { target, ok, version, error });
        if ok && target == "launcher" {
            std::thread::sleep(std::time::Duration::from_millis(800));
            match placed {
                // The installer waits for the launcher to close, then restarts it.
                Some(updates::Placed::Installer) => app.exit(0),
                // macOS: the new disk image is open; the player puts the new app in place.
                Some(updates::Placed::DiskImage) => {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    app.exit(0)
                }
                _ => app.restart(),
            }
        }
    });
    Ok(())
}

/// Opens one of the player's folders in the file explorer: `shots`, `saves`, `mods`, `backups`,
/// `logs`, `data` or `game` (the local folder: cartridge, kit, prepared game).
#[tauri::command]
fn open_folder(name: String) -> Result<(), String> {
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

// ---------- the game's logs and the bug reports (report.rs, decision 0008) ----------

/// The game's logs (`logs/game/`), most recent first.
#[tauri::command]
async fn list_logs() -> Vec<report::LogFile> {
    blocking_or_default(|| report::list(&report::logs_dir(&root()))).await
}

/// A log's text: its end when it is long.
#[tauri::command]
async fn read_log(name: String) -> Result<report::LogText, String> {
    blocking(move || report::read(&report::logs_dir(&root()), &name, report::SHOWN_LOG_BYTES)).await
}

/// Copies a log where the player chose.
#[tauri::command]
async fn export_log(name: String, path: String) -> Result<(), String> {
    blocking(move || report::export(&report::logs_dir(&root()), &name, std::path::Path::new(&path))).await
}

/// Puts a log's text on the clipboard.
#[tauri::command]
async fn copy_log(name: String) -> Result<(), String> {
    blocking(move || report::copy(&report::logs_dir(&root()), &name)).await
}

/// What the bug report form fills in by itself.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportInfo {
    launcher_version: &'static str,
    platform: String,
    /// Reports can be sent (the build has the bot's address); otherwise only saved.
    can_send: bool,
}

#[tauri::command]
fn report_info() -> ReportInfo {
    ReportInfo { launcher_version: env!("CARGO_PKG_VERSION"), platform: report::platform(), can_send: report::REPORT_URL.is_some_and(|u| !u.is_empty()) }
}

/// Folders from which bug-report pictures may be read: the launcher's own `shots` and `data`
/// folders plus standard OS Pictures / Desktop / Downloads folders (never `/` or `$HOME` itself).
fn picture_roots(d: &paths::Paths) -> Vec<PathBuf> {
    let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok());
    let mut roots = vec![d.shots.clone(), d.data.clone()];
    for dir in [dirs::picture_dir(), dirs::desktop_dir(), dirs::download_dir()].into_iter().flatten() {
        if dir.parent().is_none() {
            continue;
        }
        if let (Some(h), Ok(c)) = (&home, std::fs::canonicalize(&dir)) {
            if &c == h {
                continue;
            }
        }
        if !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    roots
}

/// A picture chosen or dropped on the bug report form, read for it (PNG, JPEG, WebP; 8 MB at most;
/// canonical path restricted to launcher screenshots/data and standard user picture folders).
#[tauri::command]
async fn load_picture(path: String) -> Result<report::Shot, String> {
    blocking(move || {
        let d = dirs();
        report::load_picture_in(std::path::Path::new(&path), &picture_roots(&d))
    })
    .await
}

/// Sends a bug report to the project's Discord bot.
#[tauri::command]
async fn send_report(report: report::Report) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || report::send(&report, &root(), report::REPORT_URL)).await.map_err(|e| e.to_string())?
}

/// Saves a bug report as a .zip where the player chose.
#[tauri::command]
async fn save_report(report: report::Report, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || report::save_zip(&report, &root(), std::path::Path::new(&path))).await.map_err(|e| e.to_string())?
}

/// Opens one of the project's pages in the browser: `discord` (the community server) or
/// `releases` (the published versions, for the portable copies). Only known names, so the
/// interface cannot open any address.
#[tauri::command]
fn open_link(name: String) -> Result<(), String> {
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

// ---------- IE Recomp Account, Cloud Saves, and Online IE1 (account.rs, cloud.rs) ----------

fn cloud_group_or_current(group: Option<String>) -> Option<String> {
    group.filter(|g| !g.is_empty()).or_else(|| cloud::group_for_version(game::version()).map(String::from))
}

fn current_3ds_stem_for_group(group: &str) -> Option<&'static str> {
    let v = game::version();
    (group == "ie3-eu" && v.is_3ds() && v.game == "ie3").then_some(v.stem)
}

#[tauri::command]
async fn account_status() -> account::AccountStatus {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::server_url();
        account::account_status(&root(), base.as_deref())
    })
    .await
    .unwrap_or(account::AccountStatus {
        configured: false,
        signed_in: false,
        profile: None,
        policy: None,
        offline: false,
        server_url: None,
    })
}

#[tauri::command]
async fn account_sign_in(provider: String) -> Result<account::AccountProfile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::sign_in_browser(&root(), &base, &provider)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_logout() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        if let Some(base) = account::server_url() {
            account::logout(&root(), &base)
        } else {
            account::clear_session(&root());
            Ok(())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_set_age(birth_year: i32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::set_age(&root(), &base, birth_year)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_consents() -> Result<account::AccountConsents, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::list_consents(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_accept_consent(doc_kind: String, doc_version: String) -> Result<account::ConsentRecord, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::accept_consent(&root(), &base, &doc_kind, &doc_version)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_sanctions() -> Result<Vec<account::AccountSanction>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::list_sanctions(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_appeal_sanction(sanction_id: String, reason: String) -> Result<account::SanctionAppealResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::appeal_sanction(&root(), &base, &sanction_id, &reason)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_open_legal(doc_kind: String, lang: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::open_legal_doc(&root(), &base, &doc_kind, lang.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_devices() -> Result<Vec<account::DeviceInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::list_devices(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_remove_device(device_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::remove_device(&root(), &base, &device_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_delete(password: Option<String>, totp: Option<String>) -> Result<account::DeletionScheduled, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::delete_account(&root(), &base, password.as_deref(), totp.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_totp_setup(password: Option<String>) -> Result<account::TotpSetup, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::totp_setup(&root(), &base, password.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_totp_enable(code: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::totp_enable(&root(), &base, &code)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn account_cancel_deletion() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::cancel_deletion(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cloud_overview(group: Option<String>) -> Result<cloud::CloudOverview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::server_url();
        let grp = cloud_group_or_current(group);
        cloud::cloud_overview(&root(), base.as_deref(), grp.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cloud_push(local_id: String, group: Option<String>) -> Result<cloud::PushResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let grp = cloud_group_or_current(group)
            .ok_or_else(|| account::api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1, IE2, and IE3 saves"))?;
        cloud::push_save(&root(), &base, &grp, &local_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cloud_pull(remote_id: String, group: Option<String>) -> Result<cloud::PullResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let grp = cloud_group_or_current(group)
            .ok_or_else(|| account::api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1, IE2, and IE3 saves"))?;
        cloud::pull_save_for(&root(), &base, &grp, &remote_id, current_3ds_stem_for_group(&grp))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cloud_resolve_conflict(conflict: cloud::SyncConflict, choice: cloud::ConflictChoice) -> Result<cloud::ResolveResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        cloud::resolve_conflict(&root(), &base, &conflict, choice)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cloud_delete_remote(remote_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        cloud::delete_remote_save(&root(), &base, &remote_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cloud_sync_all(group: Option<String>) -> Result<cloud::SyncAllResult, String> {
    if game_running() {
        return Err(account::api_err("cloud.errors.closeGame", "Close the game before syncing cloud saves"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let grp = cloud_group_or_current(group)
            .ok_or_else(|| account::api_err("cloud.errors.unsupportedGame", "Cloud saves are available for European IE1, IE2, and IE3 saves"))?;
        cloud::sync_all_for(&root(), &base, &grp, current_3ds_stem_for_group(&grp))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Chooses the online game of the Multiplayer side (`ie1`, `ie2`): the account calls that follow
/// are about this game's character (`?game=`).
#[tauri::command]
fn online_set_game(game: String) -> Result<String, String> {
    account::set_online_game(&game).map(str::to_string)
}

#[tauri::command]
async fn online_status() -> Result<account::OnlineServerStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        let lang = account::launcher_language(&root());
        account::online_status_with_lang(&base, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_live_matches() -> Result<account::OnlineLiveMatches, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        let lang = account::launcher_language(&root());
        account::online_live_matches_with_lang(&base, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_leaderboard(season: Option<i32>) -> Result<account::OnlineLeaderboard, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        let lang = account::launcher_language(&root());
        account::online_leaderboard_with_lang(&base, season, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_my_matches() -> Result<account::OnlineMyMatches, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_matches(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_friends() -> Result<account::OnlineFriends, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_friends(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_send_friend_request(
    target_name: Option<String>,
    target_character_id: Option<String>,
) -> Result<account::OnlineFriendRequestReceipt, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_send_friend_request(
            &root(),
            &base,
            target_name.as_deref(),
            target_character_id.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_accept_friend_request(friendship_id: String) -> Result<account::OnlineFriendAcceptResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_accept_friend_request(&root(), &base, &friendship_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_remove_friend(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_remove_friend(&root(), &base, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_my_club() -> Result<Option<account::OnlineClub>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_club(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_create_club(name: String, tag: String) -> Result<account::OnlineClub, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_create_club(&root(), &base, &name, &tag)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_join_club(club_id: String) -> Result<account::OnlineClubMembership, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_join_club(&root(), &base, &club_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_leave_club() -> Result<account::OnlineClubLeaveResult, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_leave_club(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_my_trades() -> Result<Vec<account::OnlineTradeReceipt>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_trades(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_my_coop_milestones() -> Result<Vec<account::OnlineCoopMilestone>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_my_coop_milestones(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_character_me() -> Result<Option<account::OnlineCharacter>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_character_me(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_create_character(cartridge: String, name: String, team_name: String, look: Option<u16>, avatar: Option<avatar::Avatar>) -> Result<account::OnlineCharacter, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_create_character(&root(), &base, &cartridge, &name, &team_name, look, avatar)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The account's online preferences (Multiplayer › Settings).
#[tauri::command]
async fn online_preferences() -> Result<account::OnlinePreferences, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_preferences(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Changes some online preferences; returns them all as the server saved them. The game gets the
/// new ones at its next launch.
#[tauri::command]
async fn online_set_preferences(patch: account::OnlinePreferencesPatch) -> Result<account::OnlinePreferences, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_set_preferences(&root(), &base, &patch)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Changes the online character's look; returns the look kept by the server.
#[tauri::command]
async fn online_set_look(look: u16) -> Result<u16, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_set_look(&root(), &base, look)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Changes (or with `null` removes) the online character's avatar; returns the one kept.
#[tauri::command]
async fn online_set_avatar(avatar: Option<avatar::Avatar>) -> Result<Option<avatar::Avatar>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::online_set_avatar(&root(), &base, avatar)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The prepared copy of a European IE1 cartridge (`YEEF`, `YEEP`, `YEEI`, `YEES`): `code`'s own
/// first, else any other (the sprites are the same in every European cartridge).
fn ie1_cartridge_copy(code: &str) -> Option<PathBuf> {
    let d = dirs();
    let eu = ["YEEF", "YEEP", "YEEI", "YEES"];
    let wanted = code.trim().to_ascii_uppercase();
    let mut found: Vec<(bool, PathBuf)> = cartridge::versions()
        .iter()
        .filter(|v| eu.contains(&v.code))
        .map(|v| (v.code != wanted, prepare::cartridge_copy(&d, v)))
        .filter(|(_, p)| p.is_file())
        .collect();
    found.sort_by_key(|(other, _)| *other);
    found.into_iter().next().map(|(_, p)| p)
}

/// The avatar editor's choices, drawn from the player's own cartridge (avatar.rs); `null`
/// without a prepared European IE1 cartridge (the editor shows a silhouette).
#[tauri::command]
async fn avatar_catalog(cartridge: String) -> Result<Option<avatar::Catalog>, String> {
    blocking(move || match ie1_cartridge_copy(&cartridge) {
        Some(rom) => avatar::catalog(&rom, &cartridge),
        None => Ok(None),
    })
    .await
}

/// An avatar drawn from the player's own cartridge; `null` when it cannot be drawn.
#[tauri::command]
async fn avatar_preview(cartridge: String, avatar: avatar::Avatar) -> Result<Option<avatar::Preview>, String> {
    blocking(move || match ie1_cartridge_copy(&cartridge) {
        Some(rom) => avatar::preview(&rom, &avatar),
        None => Ok(None),
    })
    .await
}

#[tauri::command]
async fn online_queue_join() -> Result<account::OnlineQueueState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_queue_join(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_queue_status() -> Result<account::OnlineQueueState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_queue_status(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_queue_leave() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_queue_leave(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_request_ticket() -> Result<account::OnlineTicketResult, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let base = account::require_server_url()?;
        account::online_request_ticket(&root(), &base)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn online_submit_report(
    category: String,
    target_id: String,
    reason: String,
    context: Option<serde_json::Value>,
) -> Result<account::OnlineReportReceipt, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = account::require_server_url()?;
        account::submit_report(&root(), &base, &category, &target_id, &reason, context)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // The window (tauri.conf.json, "create": false): the development launcher's web view
            // keeps its data apart from the installed one's (paths.rs), and a catalog's in its
            // data folder (catalog.rs).
            let config = &app.config().app.windows[0];
            let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), config)?;
            // Its size: a share of the screen (window.rs); Tauri centres it on the work area.
            if let Some((w, h)) = window::initial_size(app.handle(), config) {
                window = window.inner_size(w, h);
            }
            if paths::dev_mode() || catalog::managed() {
                window = window.data_directory(dirs().webview());
            } else if let Some(line) = dirs::data_local_dir().and_then(|l| paths::remove_old_webview(&l)) {
                paths::startup_log(&dirs(), &line);
            }
            let _window = window.build()?;
            // Linux: a web process that ends on its own reloads the page (webview_guard.rs).
            #[cfg(target_os = "linux")]
            let _ = _window.with_webview(|w| webview_guard::watch(&w.inner()));
            let d = dirs();
            updates::cleanup_old_exe(&d);
            // A portable copy says so in the log at startup (it never updates itself).
            let _ = updates::portable();
            // Sync any dev kit and load kit version metadata before renaming old files or picking
            // the active version, so stems renamed by the kit are recognised at startup.
            sync_dev_kit();
            let _ = prepare::Sdk::open(prepare::sdk_dir(&d));
            // The files of older versions get their version's name (rename.rs), before anything
            // reads them.
            rename::at_startup(&d);
            // The version shown: the one played last (before anything reads the player's files).
            game::set_version(prepare::pick_version(&d));
            let join = app.handle().clone();
            discord::start(move || {
                let _ = join.emit("discord-join", ());
            });
            // The interface may show the game's screenshots (and only them) through the asset: protocol.
            let _ = app.asset_protocol_scope().allow_directory(dirs().shots, false);
            let _ = app.asset_protocol_scope().allow_directory(dirs().shots.join(".deleted"), false);
            // And the illustrations read from the cartridge (art.rs). A cartridge prepared by an
            // older launcher, without them: they are read now, in the background.
            for v in cartridge::versions() {
                let _ = app.asset_protocol_scope().allow_directory(dirs().art_of(v), false);
            }
            // And the quick saves' pictures (`.state.png`, in `savestates/` and its `mods-*/`).
            let _ = app.asset_protocol_scope().allow_directory(dirs().data.join("savestates"), true);
            // And the track of music being played, decoded from the cartridge (music.rs).
            let _ = app.asset_protocol_scope().allow_directory(dirs().music(), false);
            // And the home page's pictures chosen by the player (`background`).
            let _ = app.asset_protocol_scope().allow_directory(dirs().backgrounds(), false);
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let d = dirs();
                sync_builtin_mods(&d);
                let current = game::version();
                // The stills of the version shown, and the icon of every version whose
                // cartridge was given (the game menu shows them all).
                let meta_cache = d.cartridge_meta();
                let mut written = false;
                for v in cartridge::versions() {
                    if v.is_3ds() {
                        if let Some(dump) = cartridge_3ds::resolve_dump(&d, v) {
                            let _ = cartridge::identify_cached(&meta_cache, &dump);
                        }
                    } else {
                        let rom = prepare::cartridge_copy(&d, v);
                        if rom.is_file() {
                            let _ = cartridge::identify_cached(&meta_cache, &rom);
                        }
                    }
                    written |= backfill_version_art(&d, v, v.code == current.code);
                }
                if written {
                    use tauri::Emitter;
                    let _ = handle.emit("art-ready", ());
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![version, list_saves, current_save, play, list_shots, delete_shot, list_deleted_shots, restore_shot, copy_shot, open_folder, open_link, list_mods, set_mod_enabled, move_mod, list_deleted_mods, restore_mod, import_save, duplicate_save, rename_save, export_save, delete_save, list_deleted_saves, restore_save, list_states, delete_state, install_mod, uninstall_mod, backup_settings, set_backup_settings, launcher_settings, set_launcher_settings, rebuild_game, list_backups, restore_backup, import_install, folders, readiness, kit3ds_status, prepare_status, prepare_game, cancel_prepare, update_status, update, game_settings, set_game_settings, art_dir, background, music_list, music_track, music_native, player_load, player_set, player_seek, player_status, discord_text, editor_data, randomizer_generate, randomizer_spoiler, editor_3ds_data, editor_3ds_save, editor_save, save_edit_read, save_edit_write, set_translation, versions, set_version, list_logs, read_log, export_log, copy_log, report_info, load_picture, send_report, save_report, android_status, android_licence, android_accept_licence, android_build, android_cancel, account_status, account_sign_in, account_logout, account_set_age, account_consents, account_accept_consent, account_sanctions, account_appeal_sanction, account_open_legal, account_devices, account_remove_device, account_delete, account_cancel_deletion, account_totp_setup, account_totp_enable, cloud_overview, cloud_push, cloud_pull, cloud_resolve_conflict, cloud_delete_remote, cloud_sync_all, online_set_game, online_status, online_live_matches, online_leaderboard, online_my_matches, online_friends, online_send_friend_request, online_accept_friend_request, online_remove_friend, online_my_club, online_create_club, online_join_club, online_leave_club, online_my_trades, online_my_coop_milestones, online_character_me, online_create_character, online_set_look, online_set_avatar, avatar_catalog, avatar_preview, online_preferences, online_set_preferences, online_queue_join, online_queue_status, online_queue_leave, online_request_ticket, online_play, online_save_progress, online_submit_report])
        .run(tauri::generate_context!())
        .expect("could not start the launcher");
}
