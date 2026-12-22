//! The saves: list, import, copy, rename, delete, edit, backups, quick saves.

use super::*;

/// The saves of the version played in the game's `saves/` folder, most recent first.
#[tauri::command]
pub(crate) async fn list_saves() -> Vec<saves::SaveFile> {
    blocking_or_default(|| saves::list_for(&root().join("saves"), game::version().code)).await
}

/// Imports a save chosen by the player; returns its name in saves/.
#[tauri::command]
pub(crate) async fn import_save(path: String, force: Option<bool>) -> Result<String, String> {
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
pub(crate) async fn duplicate_save(id: String) -> Result<String, String> {
    blocking(move || saves::duplicate(&root().join("saves"), &id)).await
}

/// Names a save (empty: the original name).
#[tauri::command]
pub(crate) async fn rename_save(id: String, name: String) -> Result<(), String> {
    blocking(move || saves::rename(&root().join("saves"), &id, &name)).await
}

/// Copies a save where the player chose.
#[tauri::command]
pub(crate) async fn export_save(id: String, path: String) -> Result<(), String> {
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

/// Sets a save aside (saves/deleted/). Not while the game runs: it may be using it.
#[tauri::command]
pub(crate) async fn delete_save(id: String) -> Result<(), String> {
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
pub(crate) async fn list_deleted_saves() -> Vec<saves::SaveFile> {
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
pub(crate) async fn restore_save(id: String) -> Result<String, String> {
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
pub(crate) async fn list_states() -> Vec<states::StateFile> {
    blocking_or_default(|| states::list(&root().join("savestates"), game::version())).await
}

/// Deletes a quick save for good. Not while the game runs: it may be writing it.
#[tauri::command]
pub(crate) async fn delete_state(id: String) -> Result<(), String> {
    blocking(move || {
        if game_running() {
            return Err(fail("states.closeGame").into());
        }
        states::delete(&root().join("savestates"), game::version(), &id)
    })
    .await
}

/// The safety copy settings and the space the copies take.
#[tauri::command]
pub(crate) async fn backup_settings() -> (backups::Settings, backups::Usage) {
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
pub(crate) async fn set_backup_settings(conf: backups::Settings) -> Result<backups::Usage, String> {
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
pub(crate) async fn list_backups(save: String) -> Vec<backups::Copy> {
    blocking_or_default(move || backups::list(&dirs().backups(), &save)).await
}

/// The 3DS version whose save folder `id` is (its stem), when the active version is a 3DS one.
pub(crate) fn save_3ds(id: &str) -> Option<&'static cartridge::Version> {
    let v = game::version();
    (v.is_3ds() && v.game == "ie3" && id == v.stem).then_some(v)
}

/// The save editor's view of a save (save_edit.rs): money, items, players' levels. `lang` is the
/// interface's language: an IE3 cartridge holds several, its names are read in that one if it can.
#[tauri::command]
pub(crate) async fn save_edit_read(id: String, lang: Option<String>) -> Result<save_edit::View, String> {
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
pub(crate) fn save_checked(d: &paths::Paths, id: &str) -> bool {
    if !saves::valid_name(id) {
        return false;
    }
    let code = std::fs::read(d.saves().join(id)).map(|data| saves::read(&data).code).unwrap_or_default();
    game::version().editor && cartridge::version_of(&code).is_some_and(|v| v.editor)
}

/// Writes the save editor's changes, after a safety copy; returns the copy's id. Not while the
/// game runs: it would write the save again.
#[tauri::command]
pub(crate) async fn save_edit_write(id: String, edit: save_edit::Edit, lang: Option<String>) -> Result<Option<String>, String> {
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
pub(crate) async fn restore_backup(id: String) -> Result<String, String> {
    blocking(move || {
        if game_running() {
            return Err(fail("backups.closeGameToRestore").into());
        }
        let d = dirs();
        backups::restore(&d.backups(), &d.saves(), &id)
    })
    .await
}
