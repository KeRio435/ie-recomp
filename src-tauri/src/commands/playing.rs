//! Starting the game, on this computer.

use super::*;

/// The save the game will use (`[game] save` in `ie2firestorm.ini`).
#[tauri::command]
pub(crate) fn current_save() -> Option<String> {
    game::current_save(&root())
}

/// Only pass `NTR_RESTART_EXIT_CODE` when the launcher stays alive (`OnPlay::Stay` or
/// `OnPlay::Minimize`) so it can restart the game; never when `OnPlay::Close`.
pub(crate) fn configure_restart_env(cmd: &mut std::process::Command, on_play: settings::OnPlay) {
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
pub(crate) async fn play(app: tauri::AppHandle, save: Option<String>, force: Option<bool>) -> Result<String, String> {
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
            let _ = backups::backup_states(&dir, &d.data.join("savestates"));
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
pub(crate) fn ds_spawner(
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
pub(crate) fn play_3ds(app: tauri::AppHandle, d: paths::Paths, v: &'static cartridge::Version, force: bool) -> Result<String, String> {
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
        let _ = backups::backup_states(&dir, &d.data.join("savestates"));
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
pub(crate) type OnGameExit = Box<dyn FnOnce(&tauri::AppHandle) + Send>;

pub(crate) fn finish_play(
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
