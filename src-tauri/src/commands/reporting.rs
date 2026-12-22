//! The game's logs and the bug reports.

use super::*;

/// The game's logs (`logs/game/`), most recent first.
#[tauri::command]
pub(crate) async fn list_logs() -> Vec<report::LogFile> {
    blocking_or_default(|| report::list(&report::logs_dir(&root()))).await
}

/// A log's text: its end when it is long.
#[tauri::command]
pub(crate) async fn read_log(name: String) -> Result<report::LogText, String> {
    blocking(move || report::read(&report::logs_dir(&root()), &name, report::SHOWN_LOG_BYTES)).await
}

/// Copies a log where the player chose.
#[tauri::command]
pub(crate) async fn export_log(name: String, path: String) -> Result<(), String> {
    blocking(move || report::export(&report::logs_dir(&root()), &name, std::path::Path::new(&path))).await
}

/// Puts a log's text on the clipboard.
#[tauri::command]
pub(crate) async fn copy_log(name: String) -> Result<(), String> {
    blocking(move || report::copy(&report::logs_dir(&root()), &name)).await
}

/// What the bug report form fills in by itself.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReportInfo {
    pub(crate) launcher_version: &'static str,
    pub(crate) platform: String,
    /// Reports can be sent (the build has the bot's address); otherwise only saved.
    pub(crate) can_send: bool,
}

#[tauri::command]
pub(crate) fn report_info() -> ReportInfo {
    ReportInfo { launcher_version: env!("CARGO_PKG_VERSION"), platform: report::platform(), can_send: report::REPORT_URL.is_some_and(|u| !u.is_empty()) }
}

/// Folders from which bug-report pictures may be read: the launcher's own `shots` and `data`
/// folders plus standard OS Pictures / Desktop / Downloads folders (never `/` or `$HOME` itself).
pub(crate) fn picture_roots(d: &paths::Paths) -> Vec<PathBuf> {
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
pub(crate) async fn load_picture(path: String) -> Result<report::Shot, String> {
    blocking(move || {
        let d = dirs();
        report::load_picture_in(std::path::Path::new(&path), &picture_roots(&d))
    })
    .await
}

/// Sends a bug report to the project's Discord bot.
#[tauri::command]
pub(crate) async fn send_report(report: report::Report) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || report::send(&report, &root(), report::REPORT_URL)).await.map_err(|e| e.to_string())?
}

/// Saves a bug report as a .zip where the player chose.
#[tauri::command]
pub(crate) async fn save_report(report: report::Report, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || report::save_zip(&report, &root(), std::path::Path::new(&path))).await.map_err(|e| e.to_string())?
}
