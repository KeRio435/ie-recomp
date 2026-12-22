//! The game's music in the launcher.

use super::*;

/// The folder of the illustrations read from the version's cartridge, once they are there.
#[tauri::command]
pub(crate) fn art_dir() -> Option<String> {
    art::ready(&dirs().art_of(game::version())).map(|p| p.display().to_string())
}

/// An illustration of the version's cartridge redrawn large, and how to frame it (art_large.rs).
#[tauri::command]
pub(crate) async fn art_large(id: String) -> Option<art_large::Large> {
    blocking_or_default(move || {
        let v = game::version();
        art_large::get(&dirs().art_of(v), &id, v.game)
    })
    .await
}

/// The picture chosen for the version's home page, if there is one: `backgrounds/<stem>.png`,
/// `.jpg` or `.webp` in the data folder (local only, nothing ships with the launcher).
#[tauri::command]
pub(crate) fn background() -> Option<String> {
    let dir = dirs().backgrounds();
    let stem = game::version().stem;
    ["png", "jpg", "webp"].iter().map(|ext| dir.join(format!("{stem}.{ext}"))).find(|p| p.is_file()).map(|p| p.display().to_string())
}

/// The cartridge copy (DS) or linked dump (3DS) of a game (`ie2`, `ie1`, `ie3`) for the launcher's
/// music: `active` when it belongs to that game and its cartridge is present, else the first
/// version of that game present.
pub(crate) fn game_cartridge_for(d: &paths::Paths, active: &cartridge::Version, game: &str) -> Option<PathBuf> {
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

pub(crate) fn game_cartridge(d: &paths::Paths, game: &str) -> Option<PathBuf> {
    game_cartridge_for(d, game::version(), game)
}

/// The tracks of the launcher's music found on the cartridges, IE2's then IE1's then IE3's (music.rs).
#[tauri::command]
pub(crate) async fn music_list() -> Result<Vec<music::Entry>, String> {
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
pub(crate) async fn music_track(id: String) -> Result<Option<String>, String> {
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
pub(crate) fn music_native() -> bool {
    cfg!(target_os = "linux")
}

/// Linux (player.rs): loads the track `id` (decoded from its cartridge, music.rs), paused, at
/// `volume`. `false` without that track.
#[cfg(target_os = "linux")]
#[tauri::command]
pub(crate) async fn player_load(id: String, volume: f32) -> Result<bool, String> {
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
pub(crate) async fn player_set(playing: Option<bool>, volume: Option<f32>) {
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
pub(crate) async fn player_seek(seconds: f64) {
    let _ = tauri::async_runtime::spawn_blocking(move || player::seek(seconds)).await;
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub(crate) async fn player_status() -> player::Status {
    tauri::async_runtime::spawn_blocking(player::status)
        .await
        .unwrap_or(player::Status { time: 0.0, ended: false })
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(crate) fn player_load() -> Result<bool, String> {
    Err(fail("player.audioOpenFailed").detail("not available on this system").into())
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(crate) fn player_set() {}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(crate) fn player_seek() {}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(crate) fn player_status() {}
