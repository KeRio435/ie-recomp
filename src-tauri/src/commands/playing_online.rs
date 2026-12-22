//! « Play online »: checks, queue, ticket, the game, then the save sent back.

use super::*;

/// Where online play keeps the character's save: `<data>/online/<code>.sav`, apart from the solo
/// saves (never listed, imported or synced as a solo save; the server holds the reference copy).
pub(crate) fn online_save_path(data: &std::path::Path, v: &cartridge::Version) -> PathBuf {
    data.join("online").join(format!("{}.sav", v.code))
}

/// What « Play online » did: the game started, or the server is full and the player waits.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnlinePlayState {
    /// `started` or `queued`.
    pub(crate) status: String,
    pub(crate) position: Option<usize>,
    pub(crate) queue_len: Option<usize>,
    pub(crate) online_players: Option<usize>,
    pub(crate) max_players: Option<usize>,
    pub(crate) estimated_wait_secs: Option<u64>,
}

/// Result of sending the online save back after a session (`online-save-synced` event).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnlineSaveSynced {
    pub(crate) ok: bool,
    /// Nothing changed or nothing to send (a new game quit before its first save).
    pub(crate) unchanged: bool,
    pub(crate) version: Option<i32>,
    pub(crate) error: Option<String>,
    /// The server asked to wait (`429`): the launcher tries again after this many seconds.
    pub(crate) retry_in_secs: Option<u64>,
}

/// The online save of the current (or last) online session, for the Multiplayer page.
pub(crate) static ONLINE_SAVE: std::sync::Mutex<Option<online_autosave::Progress>> = std::sync::Mutex::new(None);
/// The final upload of a session is not done yet (it may wait for the server after a `429`): a
/// new session must not replace the local save with the server's older copy meanwhile.
pub(crate) static ONLINE_SAVE_RETRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn publish_online_save(app: &tauri::AppHandle, p: &online_autosave::Progress) {
    *ONLINE_SAVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
    let _ = app.emit("online-save-progress", p);
}

/// What the online save of the current (or last) online session did.
#[tauri::command]
pub(crate) fn online_save_progress() -> Option<online_autosave::Progress> {
    ONLINE_SAVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The final upload after an online session; a `429` is tried again after `Retry-After` (at most
/// six times) on its own thread, so the launcher stays usable meanwhile.
pub(crate) fn online_save_final(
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
pub(crate) async fn online_play(app: tauri::AppHandle) -> Result<OnlinePlayState, String> {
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
                    crate::saves::sav_replaced(&save_path);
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
