//! New versions of the launcher and of the kits.

use super::*;

/// An installed version and the latest published one.
#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Versions {
    pub(crate) current: Option<String>,
    pub(crate) latest: Option<String>,
    pub(crate) notes: Option<String>,
    pub(crate) date: Option<String>,
    /// Every published version of the series, most recent first: their notes stay readable.
    pub(crate) history: Vec<PastVersion>,
    /// The kit comes from `IE_RECOMP_DEV_KIT` (development): no kit update is offered.
    pub(crate) dev: bool,
}

/// A published version and its notes.
#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PastVersion {
    pub(crate) version: String,
    pub(crate) notes: Option<String>,
    pub(crate) date: Option<String>,
}

#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateStatus {
    pub(crate) launcher: Versions,
    pub(crate) kit: Versions,
    pub(crate) error: Option<String>,
    /// Installed by a game catalog (catalog.rs): its name, or "" when it does not say it.
    pub(crate) managed: Option<String>,
    /// A portable copy (updates.rs, `portable`): it never updates itself nor asks GitHub.
    pub(crate) portable: bool,
}

/// The installed versions and the latest published ones (a single request to GitHub, no account).
/// When `local_only` is true, returns only the locally installed versions and managed/portable
/// flags without contacting GitHub (respecting `checkUpdates === false`).
#[tauri::command]
pub(crate) async fn update_status(local_only: Option<bool>) -> UpdateStatus {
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
pub(crate) fn status_of(
    kit: Option<String>,
    managed: Option<&str>,
    portable: bool,
    dev: bool,
    dev_error: Option<String>,
    releases: impl FnOnce() -> Result<Vec<updates::Release>, String>,
) -> UpdateStatus {
    status_of_mode(kit, managed, portable, dev, dev_error, false, releases)
}

pub(crate) fn status_of_mode(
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

/// Why the development kit could not be installed at startup (shown in Settings › Updates).
pub(crate) static DEV_KIT_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// At startup, with `IE_RECOMP_DEV_KIT`: installs that kit if it changed (updates.rs). Before the
/// interface asks where the game stands, so that a new kit rebuilds the game like a kit update.
pub(crate) fn sync_dev_kit() {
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
pub(crate) struct UpdateDone {
    pub(crate) target: &'static str,
    pub(crate) ok: bool,
    pub(crate) version: Option<String>,
    pub(crate) error: Option<String>,
}

/// Updates the kit (`kit`) or the launcher (`launcher`). Sends `update-step` then `update-done`.
/// The updated launcher restarts by itself.
#[tauri::command]
pub(crate) fn update(app: tauri::AppHandle, target: String) -> Result<(), String> {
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
