//! The signed-in session on disk (`account.json`, private to the user) and its locks.

use super::*;

pub fn session_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ACCOUNT_FILE)
}

/// Persists account tokens atomically with owner-only (`0o600`) permissions on Unix.
pub fn save_session(data_dir: &Path, session: &StoredSession) -> Result<(), String> {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_session_unlocked(data_dir, session)
}

pub(super) fn save_session_unlocked(data_dir: &Path, session: &StoredSession) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| {
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not create account folder: {e}"))
    })?;
    let json = serde_json::to_string_pretty(session).map_err(|e| {
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &e.to_string())
    })?;
    let dest = session_path(data_dir);
    let tmp = data_dir.join(format!(".account.{}.tmp", now_ms()));
    write_private_file(&tmp, json.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not write session file: {e}"))
    })?;
    replace_file(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        api_err_with("account.errors.storageFailed", &[("detail", e.to_string())], &format!("Could not save session file: {e}"))
    })?;
    enforce_private_perms(&dest);
    Ok(())
}

pub(super) fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
    #[cfg(not(unix))]
    {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
}

/// Moves the new file over the old one. The old file is never deleted first: on Windows an
/// antivirus or indexer often holds a just-written file for a moment, and deleting `account.json`
/// before a failed move signed the player out and lost the rotated refresh token. The move is
/// retried for about two seconds, then the bytes are written in place as a last resort.
pub(super) fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for attempt in 0..12u64 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(20 * (attempt + 1)));
    }
    let bytes = std::fs::read(from)?;
    match write_private_file(to, &bytes) {
        Ok(()) => {
            let _ = std::fs::remove_file(from);
            Ok(())
        }
        Err(_) => Err(last.unwrap_or_else(|| std::io::Error::other("rename failed"))),
    }
}

pub(super) fn enforce_private_perms(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Loads stored tokens only if they belong to the exact configured `base_url`.
pub fn load_session(data_dir: &Path, base_url: &str) -> Option<StoredSession> {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_session_unlocked(data_dir, base_url)
}

/// Reads `account.json`. A file that exists but cannot be read right now (held by another
/// program for a moment on Windows) is retried briefly instead of being taken for « signed out ».
pub(super) fn read_session_file(path: &Path) -> Option<String> {
    for attempt in 0..6u64 {
        match std::fs::read_to_string(path) {
            Ok(text) => return Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => std::thread::sleep(Duration::from_millis(15 * (attempt + 1))),
        }
    }
    None
}

pub(super) fn load_session_unlocked(data_dir: &Path, base_url: &str) -> Option<StoredSession> {
    let text = read_session_file(&session_path(data_dir))?;
    let session: StoredSession = serde_json::from_str(&text).ok()?;
    let normalized = base_url.trim_end_matches('/');
    if session.server_url.trim_end_matches('/') != normalized
        || session.access_token.is_empty()
        || session.refresh_token.is_empty()
    {
        return None;
    }
    Some(session)
}

pub fn clear_session(data_dir: &Path) {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_file(session_path(data_dir));
}

/// Changes the stored session in place (read, change, write under the file lock), so a field
/// update such as the cached profile never puts back a refresh token that was already rotated.
pub(super) fn update_session(data_dir: &Path, base_url: &str, change: impl FnOnce(&mut StoredSession)) {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut s) = load_session_unlocked(data_dir, base_url) {
        change(&mut s);
        let _ = save_session_unlocked(data_dir, &s);
    }
}

/// Removes the stored session only if it still holds `refresh_token`: a sign-in finished in the
/// meantime is never thrown away because an older token was refused.
pub(super) fn clear_session_if_refresh(data_dir: &Path, base_url: &str, refresh_token: &str) -> bool {
    let _io = SESSION_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match load_session_unlocked(data_dir, base_url) {
        Some(s) if s.refresh_token == refresh_token => {
            let _ = std::fs::remove_file(session_path(data_dir));
            true
        }
        _ => false,
    }
}

/// Cross-process advisory lock on `<data>/account.lock`, held while the refresh token is rotated:
/// two launchers sharing a data folder (an installed one and a development build) would otherwise
/// both spend the same refresh token, and the server revokes the device on reuse.
pub(super) struct ProcessLock(pub(super) Option<std::fs::File>);

impl ProcessLock {
    pub(super) fn acquire(data_dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(data_dir);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(data_dir.join(ACCOUNT_LOCK_FILE))
            .ok();
        // A file system without locks only loses the cross-process guard, never the sign-in.
        let file = file.filter(|f| f.lock().is_ok());
        ProcessLock(file)
    }
}

impl Drop for ProcessLock {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = f.unlock();
        }
    }
}
