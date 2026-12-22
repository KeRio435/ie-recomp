//! The gallery.

use super::*;

/// Sets a screenshot aside (screenshots/.deleted/).
#[tauri::command]
pub(crate) async fn delete_shot(id: String) -> Result<(), String> {
    blocking(move || shots::delete(&dirs().shots, &id)).await
}

/// The screenshots set aside in `.deleted/`, most recent first.
#[tauri::command]
pub(crate) async fn list_deleted_shots() -> Vec<shots::ShotFile> {
    blocking_or_default(|| shots::list_deleted(&dirs().shots)).await
}

/// Puts a set-aside screenshot back; returns its name.
#[tauri::command]
pub(crate) async fn restore_shot(id: String) -> Result<String, String> {
    blocking(move || shots::restore(&dirs().shots, &id)).await
}

/// Copies a screenshot to the clipboard, as a picture.
#[tauri::command]
pub(crate) async fn copy_shot(id: String) -> Result<(), String> {
    blocking(move || shots::copy(&dirs().shots, &id)).await
}

/// The screenshots in the game's `screenshots/` folder, most recent first.
#[tauri::command]
pub(crate) async fn list_shots() -> Vec<shots::ShotFile> {
    blocking_or_default(|| shots::list(&dirs().shots)).await
}
