//! The Android module (preview).

use super::*;

#[tauri::command]
pub(crate) async fn android_status() -> android::Status {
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
pub(crate) async fn android_licence() -> Result<String, String> {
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
pub(crate) fn android_accept_licence() -> Result<(), String> {
    android::accept_licence(&dirs())
}

/// The end of the build, sent with `android-done`: the `.iemod` module path when it succeeded.
#[derive(serde::Serialize, Clone)]
pub(crate) struct AndroidDone {
    pub(crate) ok: bool,
    pub(crate) error: Option<String>,
    pub(crate) cancelled: bool,
    pub(crate) module: Option<String>,
}

/// Builds the `.iemod` game module of the version played. Sends `android-step` at each step, then `android-done`.
#[tauri::command]
pub(crate) fn android_build(app: tauri::AppHandle) -> Result<(), String> {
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
pub(crate) fn android_cancel() -> bool {
    OPS.android.request_cancel()
}
