//! Bug reports and the game's logs (decision record 0008, roadmap 2.3.h).
//!
//! Every game started from the window writes its output (stdout and stderr) to
//! `logs/game/<stem>-<YYYY-MM-DD_HH-MM-SS>.log` in the data folder, UTC, the last 10 kept per
//! game. With the diagnostic mode (Settings › Advanced), the game is also asked for its detailed
//! logs ([`DIAGNOSTIC_ENV`]), which change nothing in the game itself.
//!
//! A bug report is sent to the project's Discord bot (`NassCT/ie-recomp-bot`): a multipart POST to
//! `{REPORT_URL}/report` with the fields title, description, game, game_version,
//! launcher_version, platform, discord_user (optional) and the files (`files[]`: screenshots, then
//! the log). The address is given at build time (`IE_REPORT_URL`); without it, or when sending
//! fails, the report can be saved as a .zip (report.json and its files) to send by hand.

use crate::error::fail;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The project's bot, set by the CI (`IE_REPORT_URL`, its public base address): reports go to
/// `{url}/report`, where the bot limits them and picks the forum tags; none: reports are saved
/// only. Never a Discord webhook: its address would be readable in the launcher, and anyone could
/// post through it (the build stops, below).
pub const REPORT_URL: Option<&str> = option_env!("IE_REPORT_URL");

/// `needle` is in `hay` (a `const fn`, for the build-time check).
const fn contains(hay: &[u8], needle: &[u8]) -> bool {
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        let mut j = 0;
        while j < needle.len() && hay[i + j] == needle[j] {
            j += 1;
        }
        if j == needle.len() {
            return true;
        }
        i += 1;
    }
    false
}

/// A Discord webhook address (`discord.com/api/webhooks/…`, `discordapp.com`, `canary.`, `ptb.`).
const fn is_webhook(url: &str) -> bool {
    let u = url.as_bytes();
    (contains(u, b"discord.com") || contains(u, b"discordapp.com")) && contains(u, b"/webhooks")
}

// The build refuses a webhook in IE_REPORT_URL: reports go through the bot only.
const _: () = if let Some(url) = REPORT_URL {
    assert!(!is_webhook(url), "IE_REPORT_URL must be the bot's address, never a Discord webhook");
};

/// Reports sent from one install: at most 3 in 10 minutes and 10 in a day (the bot has its own
/// limits too).
const RATE_LIMITS: &[(u64, usize)] = &[(600, 3), (86_400, 10)];
/// Screenshots in a report: how many, and the size of each.
pub const MAX_SHOTS: usize = 3;
pub const MAX_SHOT_BYTES: usize = 8 * 1024 * 1024;
/// The logs kept per game.
const KEPT_LOGS: usize = 10;
/// A log sent with a report: its end, at most.
const MAX_LOG_BYTES: usize = 4 * 1024 * 1024;
/// The log shown in the logs window: its end, at most.
pub const SHOWN_LOG_BYTES: usize = 512 * 1024;
/// Bounded read chunk size used when streaming and redacting exported logs.
const EXPORT_CHUNK_BYTES: usize = 64 * 1024;
static EXPORT_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The engine's detailed logs asked in diagnostic mode (runtime: `getenv("NTR_...")`). Only logs:
/// frame pacing and the audio queue every second, the 3D counters once a second, the wireless
/// state changes. Nothing that changes how the game plays.
pub const DIAGNOSTIC_ENV: &[(&str, &str)] = &[("NTR_PACING_LOG", "1"), ("NTR_LOG_3D", "1"), ("NTR_LOG_WM", "1")];

/// The 3DS engine's diagnostic log variable (`runtime/src/log.cpp`: `getenv("NTR_DIAGNOSTIC")`).
pub const DIAGNOSTIC_ENV_3DS: &[(&str, &str)] = &[("NTR_DIAGNOSTIC", "1")];

/// The game logs' folder.
pub fn logs_dir(data: &Path) -> PathBuf {
    data.join("logs").join("game")
}

// ---------- dates ----------

/// `YYYY-MM-DD_HH-MM-SS` (UTC) of a time.
pub fn stamp(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days since 1970 to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

// ---------- the game's logs ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    /// The file name, used as the identifier.
    pub name: String,
    /// The game's files stem (`ie2firestorm`, `ie2blizzard`, `ie1`…).
    pub game: String,
    /// When it was started, `YYYY-MM-DD_HH-MM-SS` UTC (from its name).
    pub started: String,
    /// Date of the last change, in milliseconds since 1970.
    pub modified: u64,
    pub size: u64,
}

/// The game and the start of a log's name (`ie2firestorm-2026-12-10_14-03-22.log`).
fn parse_name(name: &str) -> Option<(&str, &str)> {
    let base = name.strip_suffix(".log")?;
    let cut = base.len().checked_sub(20)?;
    let (game, date) = (base.get(..cut)?, base.get(cut + 1..)?);
    let ok = base.as_bytes()[cut] == b'-' && !game.is_empty() && date.len() == 19 && date.bytes().enumerate().all(|(i, c)| match i {
        4 | 7 | 13 | 16 => c == b'-',
        10 => c == b'_',
        _ => c.is_ascii_digit(),
    });
    ok.then_some((game, date))
}

/// The logs, most recent first.
pub fn list(dir: &Path) -> Vec<LogFile> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<LogFile> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (game, started) = parse_name(&name)?;
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
            Some(LogFile { game: game.to_string(), started: started.to_string(), name, modified, size: meta.len() })
        })
        .collect();
    out.sort_by(|a, b| b.started.cmp(&a.started).then_with(|| b.name.cmp(&a.name)));
    out
}

/// A log of the folder, by its name (nothing else: no path).
fn log_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let path = dir.join(name);
    if name.contains(['/', '\\']) || parse_name(name).is_none() || !path.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
        return Err(fail("logs.notALog").with("name", name).into());
    }
    Ok(path)
}

/// A new log for a game started now, with what a bug report needs first; the oldest beyond the
/// last 10 of that game are removed.
pub fn create(dir: &Path, stem: &str, header: &str) -> Result<(std::fs::File, PathBuf), String> {
    std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    let path = dir.join(format!("{stem}-{}.log", stamp(SystemTime::now())));
    let mut file = std::fs::File::create(&path).map_err(|e| fail("fs.writeFailed").with("path", path.display()).detail(e))?;
    let _ = file.write_all(header.as_bytes());
    let _ = file.flush();
    prune(dir, stem);
    Ok((file, path))
}

/// Keeps the last [`KEPT_LOGS`] logs of a game.
fn prune(dir: &Path, stem: &str) {
    for old in list(dir).into_iter().filter(|l| l.game == stem).skip(KEPT_LOGS) {
        let _ = std::fs::remove_file(dir.join(old.name));
    }
}

/// The first lines of a game's log: versions, platform, mode.
pub fn header(launcher: &str, kit: Option<&str>, v: &crate::cartridge::Version, diagnostic: bool) -> String {
    let vars = if v.is_3ds() { DIAGNOSTIC_ENV_3DS } else { DIAGNOSTIC_ENV };
    let env = if diagnostic { vars.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ") } else { "-".into() };
    format!(
        "IE Recomp launcher {launcher}, kit {}\nGame: {} ({}, {})\nPlatform: {}\nStarted: {} UTC\nDiagnostic mode: {}\nEnvironment: {env}\n----\n",
        kit.unwrap_or("-"),
        v.title,
        v.code,
        v.stem,
        platform(),
        stamp(SystemTime::now()).replacen('_', " ", 1),
        if diagnostic { "on" } else { "off" },
    )
}

fn is_path_boundary(b: u8) -> bool {
    b == b'/'
        || b == b'\\'
        || b.is_ascii_whitespace()
        || b.is_ascii_control()
        || matches!(b, b'"' | b'\'' | b')' | b']' | b'}' | b',' | b';' | b':' | b'>' | b'<')
}

fn windows_sep_prefix(s: &str) -> Option<&'static str> {
    if s.starts_with("\\\\") {
        Some("\\\\")
    } else if s.starts_with('\\') {
        Some("\\")
    } else if s.starts_with('/') {
        Some("/")
    } else {
        None
    }
}

/// Replaces occurrences of `needle` in `text` (at path boundaries) with `replacement`.
fn replace_home(text: &str, needle: &str, replacement: &str, case_insensitive: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();
    let nlen = needle.len();
    while i < text.len() {
        let matched = text.get(i..i + nlen).is_some_and(|slice| {
            let eq = if case_insensitive { slice.eq_ignore_ascii_case(needle) } else { slice == needle };
            eq && bytes.get(i + nlen).is_none_or(|&b| is_path_boundary(b))
        });
        if matched {
            out.push_str(replacement);
            i += nlen;
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn prepare_homes(env_homes: &[&str]) -> Vec<(String, &'static str, bool)> {
    let mut homes: Vec<(String, &'static str, bool)> = Vec::new();
    let mut push = |candidate: String, repl: &'static str, ci: bool| {
        if !homes.iter().any(|(h, _, _)| if ci { h.eq_ignore_ascii_case(&candidate) } else { h == &candidate }) {
            homes.push((candidate, repl, ci));
        }
    };
    for raw in env_homes {
        let trimmed = raw.trim_end_matches(['/', '\\']);
        if trimmed.len() < 2 {
            continue;
        }
        let is_win = trimmed.as_bytes().len() >= 2 && trimmed.as_bytes()[0].is_ascii_alphabetic() && trimmed.as_bytes()[1] == b':';
        if is_win && !trimmed[2..].contains(['/', '\\']) {
            // Never treat a bare drive root (e.g. `C:\` -> `C:`) as a user profile path.
            continue;
        }
        let repl = if is_win { "%USERPROFILE%" } else { "~" };
        push(trimmed.to_string(), repl, is_win);
        if is_win {
            let backslash = trimmed.replace('/', "\\");
            let slash = backslash.replace('\\', "/");
            let escaped = backslash.replace('\\', "\\\\");
            push(backslash, repl, true);
            push(slash, repl, true);
            push(escaped, repl, true);
        }
    }
    homes.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    homes
}

fn env_home_values() -> Vec<String> {
    let mut env_vals = Vec::new();
    for key in ["HOME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(key) {
            if !v.is_empty() {
                env_vals.push(v);
            }
        }
    }
    env_vals
}

fn redact_with_homes(text: &str, homes: &[(String, &'static str, bool)]) -> String {
    let mut current = text.to_string();
    for (home, repl, ci) in homes {
        current = replace_home(&current, home, repl, *ci);
    }

    // Generic fallback for paths from any user profile (/home/<name>, /Users/<name>,
    // <Drive>:\Users\<name>, <Drive>:/Users/<name>, including JSON-escaped and mixed slashes).
    let bytes = current.as_bytes();
    let mut out = String::with_capacity(current.len());
    let mut i = 0;
    while i < current.len() {
        let rest = &current[i..];
        let unix_prefix = if rest.starts_with("/home/") {
            Some("/home/")
        } else if rest.starts_with("/Users/") {
            Some("/Users/")
        } else {
            None
        };
        if let Some(prefix) = unix_prefix {
            let name_start = i + prefix.len();
            let mut end = name_start;
            while end < bytes.len() && !is_path_boundary(bytes[end]) {
                end += 1;
            }
            if end > name_start && &current[name_start..end] != "<user>" {
                out.push_str(prefix);
                out.push_str("<user>");
                i = end;
                continue;
            }
        }
        if bytes[i].is_ascii_alphabetic() && bytes.get(i + 1) == Some(&b':') && (i == 0 || !bytes[i - 1].is_ascii_alphabetic()) {
            let after_colon = &current[i + 2..];
            if let Some(sep1) = windows_sep_prefix(after_colon) {
                let u = i + 2 + sep1.len();
                if current.get(u..u + 5).is_some_and(|s| s.eq_ignore_ascii_case("users")) {
                    if let Some(sep2) = windows_sep_prefix(&current[u + 5..]) {
                        let name_start = u + 5 + sep2.len();
                        let mut end = name_start;
                        while end < bytes.len() && !is_path_boundary(bytes[end]) {
                            end += 1;
                        }
                        if end > name_start && &current[name_start..end] != "<user>" {
                            out.push_str(&current[i..name_start]);
                            out.push_str("<user>");
                            i = end;
                            continue;
                        }
                    }
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Redacts user home/profile paths (`$HOME`, `%USERPROFILE%`, `/home/<name>`, `/Users/<name>`,
/// `<Drive>:\Users\<name>`, `<Drive>:/Users/<name>`) so personal usernames are not exposed in logs
/// or bug reports.
fn redact_paths_with(text: &str, env_homes: &[&str]) -> String {
    let homes = prepare_homes(env_homes);
    redact_with_homes(text, &homes)
}

pub fn redact_paths(text: &str) -> String {
    let env_vals = env_home_values();
    let refs: Vec<&str> = env_vals.iter().map(String::as_str).collect();
    redact_paths_with(text, &refs)
}

/// Streams a log through path redaction line-by-line (in bounded chunks for huge single lines),
/// preserving all content and line endings without loading the whole file into memory.
fn redact_stream<R: BufRead, W: Write>(reader: &mut R, writer: &mut W, homes: &[(String, &'static str, bool)]) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let min_tail = homes.iter().map(|(h, _, _)| h.len()).max().unwrap_or(0).clamp(256, 4096);
    loop {
        let read = reader.by_ref().take(EXPORT_CHUNK_BYTES as u64).read_until(b'\n', &mut buf)?;
        if read == 0 {
            if !buf.is_empty() {
                let redacted = redact_with_homes(&String::from_utf8_lossy(&buf), homes);
                writer.write_all(redacted.as_bytes())?;
                buf.clear();
            }
            break;
        }
        if buf.ends_with(b"\n") {
            let redacted = redact_with_homes(&String::from_utf8_lossy(&buf), homes);
            writer.write_all(redacted.as_bytes())?;
            buf.clear();
        } else if buf.len() >= EXPORT_CHUNK_BYTES {
            let max_cut = buf.len().saturating_sub(min_tail);
            if max_cut > 0 {
                let cut = buf[..max_cut]
                    .iter()
                    .rposition(|b| b.is_ascii_whitespace())
                    .map(|p| p + 1)
                    .filter(|&c| buf.len() - c <= 8192)
                    .unwrap_or_else(|| {
                        let mut c = max_cut;
                        while c > 0 && (buf[c] & 0xC0) == 0x80 {
                            c -= 1;
                        }
                        if c == 0 { max_cut } else { c }
                    });
                let redacted = redact_with_homes(&String::from_utf8_lossy(&buf[..cut]), homes);
                writer.write_all(redacted.as_bytes())?;
                buf.drain(..cut);
            }
        }
    }
    writer.flush()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogText {
    pub text: String,
    /// Only the end is shown (the file is longer).
    pub truncated: bool,
    pub size: u64,
}

/// A log's text (its end if it is long), with user home paths redacted.
pub fn read(dir: &Path, name: &str, max: usize) -> Result<LogText, String> {
    let path = log_path(dir, name)?;
    let read_err = |e: std::io::Error| -> String { fail("fs.readFailed").with("path", path.display()).detail(e).into() };
    let mut file = std::fs::File::open(&path).map_err(read_err)?;
    let size = file.metadata().map_err(read_err)?.len();
    let mut buf = Vec::new();
    let truncated = if size > max as u64 {
        let offset = i64::try_from(max).unwrap_or(i64::MAX);
        file.seek(SeekFrom::End(-offset)).map_err(read_err)?;
        file.take(max as u64).read_to_end(&mut buf).map_err(read_err)?;
        true
    } else {
        file.take(max as u64).read_to_end(&mut buf).map_err(read_err)?;
        false
    };
    let slice = if truncated {
        match buf.iter().position(|&b| b == b'\n') {
            Some(nl) => &buf[nl + 1..],
            None => &buf[..],
        }
    } else {
        &buf[..]
    };
    let text = redact_paths(&String::from_utf8_lossy(slice));
    Ok(LogText { text, truncated, size })
}

/// Rejects unsafe export destinations (path traversal, symlink targets, directories, or wrong file extensions).
fn check_export_target(to: &Path, allowed_exts: &[&str]) -> Result<(), &'static str> {
    if to.as_os_str().is_empty() || to.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err("invalid export path");
    }
    let ext_ok = to.extension().and_then(|e| e.to_str()).is_some_and(|e| allowed_exts.iter().any(|ok| e.eq_ignore_ascii_case(ok)));
    if !ext_ok {
        return Err("unexpected file extension");
    }
    if let Ok(meta) = to.symlink_metadata() {
        if meta.file_type().is_symlink() || meta.is_dir() {
            return Err("refusing to write to symlink or directory");
        }
    }
    Ok(())
}

fn export_with_homes(dir: &Path, name: &str, to: &Path, env_homes: &[&str]) -> Result<(), String> {
    let path = log_path(dir, name)?;
    let export_err = |detail: &dyn std::fmt::Display| -> String { fail("logs.exportFailed").with("path", to.display()).detail(detail).into() };
    if let Err(reason) = check_export_target(to, &["log", "txt"]) {
        return Err(export_err(&reason));
    }
    let homes = prepare_homes(env_homes);
    let src = std::fs::File::open(&path).map_err(|e| export_err(&e))?;
    let mut reader = BufReader::new(src);
    let seq = EXPORT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = to.with_file_name(format!(".ie-log-export.{}.{seq}.tmp", std::process::id()));
    let dst = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| export_err(&e))?;
    let write_res = {
        let mut writer = BufWriter::new(dst);
        redact_stream(&mut reader, &mut writer, &homes)
    };
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(export_err(&e));
    }
    if let Err(reason) = check_export_target(to, &["log", "txt"]) {
        let _ = std::fs::remove_file(&tmp);
        return Err(export_err(&reason));
    }
    match std::fs::rename(&tmp, to) {
        Ok(()) => Ok(()),
        Err(_) if cfg!(windows) && to.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) => {
            let _ = std::fs::remove_file(to);
            std::fs::rename(&tmp, to).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                export_err(&e)
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(export_err(&e))
        }
    }
}

/// Exports a log where the player chose (`.log` or `.txt` only), redacting user home paths.
pub fn export(dir: &Path, name: &str, to: &Path) -> Result<(), String> {
    let env_vals = env_home_values();
    let refs: Vec<&str> = env_vals.iter().map(String::as_str).collect();
    export_with_homes(dir, name, to, &refs)
}

/// Puts a log's text on the clipboard.
pub fn copy(dir: &Path, name: &str) -> Result<(), String> {
    let text = read(dir, name, MAX_LOG_BYTES)?.text;
    crate::shots::with_clipboard("logs.copyFailed", |c| c.set_text(text))
}

// ---------- the platform and the install ----------

/// The system, its version when it is easy to read, and the processor: `Linux (Fedora Linux
/// 41) x86_64`, `Windows x86_64`, `macOS 15.1 aarch64`.
pub fn platform() -> String {
    let arch = std::env::consts::ARCH;
    match std::env::consts::OS {
        "linux" => {
            let pretty = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| {
                t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_string())
            });
            match pretty {
                Some(p) => format!("Linux ({p}) {arch}"),
                None => format!("Linux {arch}"),
            }
        }
        "macos" => {
            let v = std::process::Command::new("sw_vers").arg("-productVersion").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
            format!("macOS {} {arch}", v.unwrap_or_default()).replace("  ", " ")
        }
        "windows" => format!("Windows {arch}"),
        os => format!("{os} {arch}"),
    }
}

/// A random id for this install (the bot limits the reports per machine), made once and kept
/// in the launcher's settings. Nothing about the player or the computer is in it.
pub fn install_id(data: &Path) -> String {
    let mut s = crate::settings::load(data);
    if let Some(id) = s.install_id.as_ref().filter(|id| id.len() == 32) {
        return id.clone();
    }
    let id = random_id();
    s.install_id = Some(id.clone());
    let _ = crate::settings::save(data, &s);
    id
}

fn random_id() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    h.update(now.as_nanos().to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    // The addresses the system gave this run (randomised), and the hasher's random keys.
    let local = 0u8;
    h.update((&local as *const u8 as usize).to_le_bytes());
    use std::hash::{BuildHasher, Hasher};
    let mut k = std::collections::hash_map::RandomState::new().build_hasher();
    k.write_u128(now.as_nanos());
    h.update(k.finish().to_le_bytes());
    h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

// ---------- the report ----------

/// A screenshot from the form: its name and its bytes in base64.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shot {
    pub name: String,
    pub data: String,
}

/// The report written in the form.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub title: String,
    pub description: String,
    pub game: String,
    pub game_version: String,
    pub launcher_version: String,
    pub platform: String,
    #[serde(default)]
    pub discord_user: Option<String>,
    /// The game code of the version the report is about (BEEF, BEBP…); none: the version played.
    #[serde(default)]
    pub game_code: Option<String>,
    #[serde(default)]
    pub shots: Vec<Shot>,
    /// The log joined (its name in `logs/game/`).
    #[serde(default)]
    pub log: Option<String>,
}

/// A file joined to the report.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The base64 of the browser (`FileReader`), standard alphabet, padding optional.
fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let clean: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let v: Vec<u8> = chunk.iter().map(|&c| value(c)).collect::<Option<_>>()?;
        let n = v.iter().enumerate().fold(0u32, |n, (i, &x)| n | (u32::from(x) << (18 - 6 * i)));
        if v.len() == 1 {
            return None;
        }
        out.extend_from_slice(&n.to_be_bytes()[1..v.len()]);
    }
    Some(out)
}

/// Base64, standard alphabet with padding (what `data:` addresses read).
fn to_base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Whether `canon` (already canonicalized) lies inside at least one canonicalized root of `allowed`.
pub fn is_within_roots(canon: &Path, allowed: &[PathBuf]) -> bool {
    allowed.iter().filter_map(|r| std::fs::canonicalize(r).ok()).any(|root| canon.starts_with(&root))
}

/// A picture chosen or dropped on the form, validated to stay inside `allowed_roots` (canonical
/// prefix check after resolving symlinks), checked for size and magic bytes, and read as base64.
pub fn load_picture_in(path: &Path, allowed_roots: &[PathBuf]) -> Result<Shot, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let canon = std::fs::canonicalize(path).map_err(|e| fail("fs.readFailed").with("path", path.display()).detail(e))?;
    if !is_within_roots(&canon, allowed_roots) {
        return Err(fail("report.pathNotAllowed").with("path", path.display()).into());
    }
    let meta = std::fs::metadata(&canon).map_err(|e| fail("fs.readFailed").with("path", path.display()).detail(e))?;
    if !meta.is_file() {
        return Err(fail("report.badShot").with("name", &name).into());
    }
    if meta.len() > MAX_SHOT_BYTES as u64 {
        return Err(fail("report.shotTooBig").with("name", &name).with("max", MAX_SHOT_BYTES / 1024 / 1024).into());
    }
    let bytes = std::fs::read(&canon).map_err(|e| fail("fs.readFailed").with("path", path.display()).detail(e))?;
    picture_type(&bytes).ok_or_else(|| fail("report.badShot").with("name", &name))?;
    Ok(Shot { name, data: to_base64(&bytes) })
}

/// The picture's type, from its first bytes: PNG, JPEG or WebP only.
fn picture_type(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("image/png", "png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

/// A name safe for a file in a .zip or a form: letters, digits, `-_.`, 60 characters at most.
fn safe_name(name: &str) -> String {
    let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let s: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(60).collect();
    if s.trim_matches('_').is_empty() { "screenshot".into() } else { s }
}

/// The report checked, and its files: the screenshots, then the log (its end).
pub fn files(r: &Report, logs: &Path) -> Result<Vec<File>, String> {
    if r.title.trim().is_empty() {
        return Err(fail("report.noTitle").into());
    }
    if r.shots.len() > MAX_SHOTS {
        return Err(fail("report.tooManyShots").with("max", MAX_SHOTS).into());
    }
    let mut out = Vec::new();
    for (i, s) in r.shots.iter().enumerate() {
        let bytes = base64(&s.data).ok_or_else(|| fail("report.badShot").with("name", &s.name))?;
        if bytes.len() > MAX_SHOT_BYTES {
            return Err(fail("report.shotTooBig").with("name", &s.name).with("max", MAX_SHOT_BYTES / 1024 / 1024).into());
        }
        let (mime, ext) = picture_type(&bytes).ok_or_else(|| fail("report.badShot").with("name", &s.name))?;
        out.push(File { name: format!("{}-{}.{ext}", i + 1, safe_name(&s.name)), mime, bytes });
    }
    if let Some(name) = &r.log {
        let log = read(logs, name, MAX_LOG_BYTES)?;
        out.push(File { name: name.clone(), mime: "text/plain", bytes: log.text.into_bytes() });
    }
    Ok(out)
}

/// What the bot reads to pick the forum tags, beside the texts the player can change.
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    /// `ie1`, `ie2-firestorm` or `ie2-blizzard`.
    pub game_id: &'static str,
    /// The cartridge's game code (BEEF, BEBP, YEEI…).
    pub region: &'static str,
    /// The language of the cartridge's text (fr, en, it, ja).
    pub language: &'static str,
    /// `windows`, `linux` or `macos`.
    pub os: &'static str,
    pub diagnostic: bool,
}

/// The machine fields of a version.
pub fn machine_of(v: &crate::cartridge::Version, diagnostic: bool) -> Machine {
    let game_id = if v.game == "ie1" {
        "ie1"
    } else if v.game == "ie3" {
        "ie3"
    } else if v.stem.starts_with("ie2blizzard") {
        "ie2-blizzard"
    } else {
        "ie2-firestorm"
    };
    Machine { game_id, region: v.code, language: v.languages.first().copied().unwrap_or(""), os: std::env::consts::OS, diagnostic }
}

/// The machine fields of a report: its version (else the one played), the diagnostic mode.
fn machine(r: &Report, data: &Path) -> Machine {
    let v = r.game_code.as_deref().and_then(crate::cartridge::version_of).unwrap_or_else(crate::game::version);
    machine_of(v, crate::settings::load(data).launcher.diagnostic)
}

/// The text fields, in the bot's names; long texts are cut (Discord's limits).
fn fields(r: &Report, m: &Machine) -> Vec<(&'static str, String)> {
    let cut = |s: &str, n: usize| s.trim().chars().take(n).collect::<String>();
    let mut out = vec![
        ("title", cut(&r.title, 100)),
        ("description", cut(&r.description, 3500)),
        ("game", cut(&r.game, 100)),
        ("game_version", cut(&r.game_version, 100)),
        ("launcher_version", cut(&r.launcher_version, 40)),
        ("platform", cut(&r.platform, 100)),
    ];
    if let Some(u) = r.discord_user.as_deref().map(|u| cut(u, 40)).filter(|u| !u.is_empty()) {
        out.push(("discord_user", u));
    }
    out.extend([("game_id", m.game_id.to_string()), ("region", m.region.to_string()), ("language", m.language.to_string()), ("os", m.os.to_string())]);
    if m.diagnostic {
        out.push(("diagnostic", "1".into()));
    }
    out
}

/// A multipart/form-data body; returns it with its boundary.
fn multipart(fields: &[(&str, String)], files: &[File]) -> (Vec<u8>, String) {
    let boundary = format!("----ie-recomp-{}", random_id());
    let mut body = Vec::new();
    for (k, v) in fields {
        let _ = write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n");
    }
    for f in files {
        let _ = write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n", f.name, f.mime);
        body.extend_from_slice(&f.bytes);
        body.extend_from_slice(b"\r\n");
    }
    let _ = write!(body, "--{boundary}--\r\n");
    (body, boundary)
}

// ---------- sending ----------

/// The reports sent from this install in the last day allow one more (`RATE_LIMITS`).
fn check_rate(sent: &[u64], now: u64) -> Result<(), String> {
    for &(window, max) in RATE_LIMITS {
        if sent.iter().filter(|&&t| t + window > now).count() >= max {
            return Err(fail(if window > 600 { "report.tooManyToday" } else { "report.tooMany" }).into());
        }
    }
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Sends the report to the bot (`{url}/report`). At most 3 reports in 10 minutes and 10 a day
/// from one install; a Discord webhook is refused.
pub fn send(r: &Report, data: &Path, url: Option<&str>) -> Result<(), String> {
    let url = url.map(|u| u.trim().trim_end_matches('/')).filter(|u| !u.is_empty() && !is_webhook(u)).ok_or_else(|| fail("report.notConfigured"))?;
    let now = now_secs();
    let mut conf = crate::settings::load(data);
    conf.reports_sent.retain(|&t| t + 86_400 > now && t <= now);
    check_rate(&conf.reports_sent, now)?;
    let result = send_bot(r, data, url);
    if result.is_ok() {
        let mut conf = crate::settings::load(data);
        conf.reports_sent.retain(|&t| t + 86_400 > now && t <= now);
        conf.reports_sent.push(now);
        let _ = crate::settings::save(data, &conf);
    }
    result
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("IE-Recomp-launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| fail("report.network").detail(e).into())
}

/// The answer's status as the player's error.
fn status_error(status: reqwest::StatusCode) -> Result<(), String> {
    if status.is_success() {
        Ok(())
    } else if status.as_u16() == 429 {
        Err(fail("report.tooMany").into())
    } else {
        Err(fail("report.refused").with("status", status.as_u16()).into())
    }
}

/// The project's bot (`{url}/report`).
fn send_bot(r: &Report, data: &Path, url: &str) -> Result<(), String> {
    let files = files(r, &logs_dir(data))?;
    let (body, boundary) = multipart(&fields(r, &machine(r, data)), &files);
    let answer = client()?
        .post(format!("{url}/report"))
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .header("X-Install-Id", install_id(data))
        .body(body)
        .send()
        .map_err(|e| fail("report.network").detail(e))?;
    status_error(answer.status())
}

/// Saves the report as a .zip: `report.json` (the fields and the files' names) and its files.
pub fn save_zip(r: &Report, data: &Path, to: &Path) -> Result<(), String> {
    if let Err(reason) = check_export_target(to, &["zip"]) {
        return Err(fail("report.zipFailed").with("path", to.display()).detail(reason).into());
    }
    let files = files(r, &logs_dir(data))?;
    let mut json = serde_json::Map::new();
    for (k, v) in fields(r, &machine(r, data)) {
        json.insert(k.into(), v.into());
    }
    json.insert("files".into(), files.iter().map(|f| f.name.clone()).collect::<Vec<_>>().into());
    json.insert("created".into(), format!("{} UTC", stamp(SystemTime::now()).replacen('_', " ", 1)).into());
    let failed = |e: &dyn std::fmt::Display| -> String { fail("report.zipFailed").with("path", to.display()).detail(e).into() };
    let out = std::fs::File::create(to).map_err(|e| failed(&e))?;
    let mut zip = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("report.json", opts).map_err(|e| failed(&e))?;
    zip.write_all(serde_json::to_string_pretty(&json).unwrap().as_bytes()).map_err(|e| failed(&e))?;
    for f in &files {
        zip.start_file(f.name.as_str(), opts).map_err(|e| failed(&e))?;
        zip.write_all(&f.bytes).map_err(|e| failed(&e))?;
    }
    zip.finish().map(|_| ()).map_err(|e| failed(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ie-report-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn report() -> Report {
        Report {
            title: "Crash at the match".into(),
            description: "It closes.".into(),
            game: "IE2 Fire".into(),
            game_version: "kit 0.1.60".into(),
            launcher_version: "0.1.31".into(),
            platform: "Linux x86_64".into(),
            discord_user: Some(" mark ".into()),
            game_code: None,
            shots: vec![],
            log: None,
        }
    }

    #[test]
    fn dates() {
        assert_eq!(stamp(UNIX_EPOCH), "1970-01-01_00-00-00");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(1_765_375_402)), "2025-12-10_14-03-22");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29_00-00-00");
    }

    #[test]
    fn names() {
        assert_eq!(parse_name("ie2firestorm-2026-12-10_14-03-22.log"), Some(("ie2firestorm", "2026-12-10_14-03-22")));
        assert_eq!(parse_name("ie2firestorm-en-2026-12-10_14-03-22.log"), Some(("ie2firestorm-en", "2026-12-10_14-03-22")));
        assert_eq!(parse_name("ie3ogre-esit-2026-12-17_10-00-00.log"), Some(("ie3ogre-esit", "2026-12-17_10-00-00")));
        assert_eq!(parse_name("ie3bomb-esit-2026-12-17_10-00-00.log"), Some(("ie3bomb-esit", "2026-12-17_10-00-00")));
        assert_eq!(parse_name("ie3spark-esit-2026-12-17_10-00-00.log"), Some(("ie3spark-esit", "2026-12-17_10-00-00")));
        assert_eq!(parse_name("preparation.log"), None);
        assert_eq!(parse_name("-2026-12-10_14-03-22.log"), None);
        assert_eq!(parse_name("x-2026-12-10 14-03-22.log"), None);
    }

    #[test]
    fn logs_kept_and_read() {
        let d = temp("logs");
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..12 {
            std::fs::write(d.join(format!("ie2firestorm-2025-12-{:02}_10-00-00.log", i + 1)), "x").unwrap();
        }
        std::fs::write(d.join("ie1-2026-01-01_10-00-00.log"), "ie1").unwrap();
        std::fs::write(d.join("notes.txt"), "no").unwrap();
        let (_, path) = create(&d, "ie2firestorm", "header\n").unwrap();
        let all = list(&d);
        assert_eq!(all.iter().filter(|l| l.game == "ie2firestorm").count(), KEPT_LOGS);
        assert!(all.iter().any(|l| l.game == "ie1"), "another game's logs stay");
        assert_eq!(all[0].name, path.file_name().unwrap().to_string_lossy(), "the newest first");
        assert!(!d.join("ie2firestorm-2025-12-03_10-00-00.log").exists());
        assert!(d.join("ie2firestorm-2025-12-04_10-00-00.log").exists());
        assert_eq!(read(&d, &all[0].name, 100).unwrap().text, "header\n");
        assert!(read(&d, "../launcher.json", 100).is_err());
        assert!(read(&d, "notes.txt", 100).is_err());
        std::fs::write(d.join("ie1-2026-01-01_10-00-00.log"), "first line\nsecond line\nthird\n").unwrap();
        let t = read(&d, "ie1-2026-01-01_10-00-00.log", 14).unwrap();
        assert!(t.truncated);
        assert_eq!(t.text, "third\n");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn base64_decoding() {
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64("aGVsbG8").unwrap(), b"hello");
        assert_eq!(base64("aGk=").unwrap(), b"hi");
        assert_eq!(base64("").unwrap(), b"");
        assert!(base64("a").is_none());
        assert!(base64("a*bc").is_none());
        for b in [&b""[..], b"h", b"hi", b"hello", b"\x89PNG\r\n\x1a\nx"] {
            assert_eq!(base64(&to_base64(b)).unwrap(), b);
        }
        assert_eq!(to_base64(b"hello"), "aGVsbG8=");
    }

    #[test]
    fn checked_files() {
        let d = temp("files");
        let logs = logs_dir(&d);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("ie2firestorm-2026-12-10_14-03-22.log"), "log\n").unwrap();
        let mut r = report();
        // "\x89PNG\r\n\x1a\n" + "x"
        r.shots = vec![Shot { name: "my shot (1).png".into(), data: "iVBORw0KGgp4".into() }];
        r.log = Some("ie2firestorm-2026-12-10_14-03-22.log".into());
        let f = files(&r, &logs).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].name.as_str(), f[0].mime), ("1-my_shot__1_.png", "image/png"));
        assert_eq!((f[1].name.as_str(), f[1].bytes.as_slice()), ("ie2firestorm-2026-12-10_14-03-22.log", b"log\n".as_slice()));
        r.shots[0].data = "aGVsbG8=".into();
        assert!(files(&r, &logs).unwrap_err().contains("report.badShot"));
        r.shots = vec![Shot { name: "a.png".into(), data: "iVBORw0KGgp4".into() }; 4];
        assert!(files(&r, &logs).unwrap_err().contains("report.tooManyShots"));
        r.shots.clear();
        r.title = "  ".into();
        assert!(files(&r, &logs).unwrap_err().contains("report.noTitle"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn form_body() {
        let m = Machine { game_id: "ie2-blizzard", region: "BEBP", language: "en", os: "windows", diagnostic: true };
        let (body, boundary) = multipart(&fields(&report(), &m), &[File { name: "a.png".into(), mime: "image/png", bytes: vec![1, 2] }]);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"discord_user\"\r\n\r\nmark\r\n"));
        assert!(text.contains("name=\"files[]\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n\u{1}\u{2}\r\n"));
        assert!(text.ends_with(&format!("--{boundary}--\r\n")));
        for (k, v) in [("game_id", "ie2-blizzard"), ("region", "BEBP"), ("language", "en"), ("os", "windows"), ("diagnostic", "1")] {
            assert!(text.contains(&format!("name=\"{k}\"\r\n\r\n{v}\r\n")), "{k}");
        }
        assert!(!String::from_utf8_lossy(&multipart(&fields(&report(), &Machine { diagnostic: false, ..m }), &[]).0).contains("diagnostic"));
        assert!(send(&report(), &temp("unset"), None).unwrap_err().contains("report.notConfigured"));
        // A Discord webhook is refused, whatever its form.
        for url in ["https://discord.com/api/webhooks/1/abc", "https://discordapp.com/api/webhooks/1/abc", "https://ptb.discord.com/api/v10/webhooks/1/x"] {
            assert!(is_webhook(url), "{url}");
            assert!(send(&report(), &temp("hook"), Some(url)).unwrap_err().contains("report.notConfigured"));
        }
        assert!(!is_webhook("https://bot.example.org"));
    }

    #[test]
    fn machine_fields() {
        let v = |code| machine_of(crate::cartridge::version_of(code).unwrap(), false);
        assert_eq!((v("BEEF").game_id, v("BEEF").region, v("BEEF").language), ("ie2-firestorm", "BEEF", "fr"));
        assert_eq!((v("BEBP").game_id, v("BEBP").language), ("ie2-blizzard", "en"));
        assert_eq!((v("YEEI").game_id, v("YEEI").language), ("ie1", "it"));
        for code in ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"] {
            assert_eq!((v(code).game_id, v(code).region, v(code).language), ("ie3", code, "en"), "{code}");
        }
        assert!(["windows", "linux", "macos"].contains(&v("BEEF").os));
        let ds_hdr = header("0.1.32", Some("0.1.63"), crate::cartridge::version_of("BEEF").unwrap(), true);
        assert!(ds_hdr.contains("Environment: NTR_PACING_LOG=1 NTR_LOG_3D=1 NTR_LOG_WM=1\n"));
        let ctr_hdr = header("0.1.32", Some("0.1.0"), crate::cartridge::version_of("AXGP").unwrap(), true);
        assert!(ctr_hdr.contains("Environment: NTR_DIAGNOSTIC=1\n"));
        let off_hdr = header("0.1.32", Some("0.1.0"), crate::cartridge::version_of("AXGP").unwrap(), false);
        assert!(off_hdr.contains("Environment: -\n"));
    }

    #[test]
    fn rate_limit() {
        let now = 1_000_000;
        assert!(check_rate(&[now - 10, now - 20], now).is_ok());
        assert!(check_rate(&[now - 10, now - 20, now - 30], now).unwrap_err().contains("report.tooMany"));
        assert!(check_rate(&[now - 700, now - 800, now - 900], now).is_ok());
        let day: Vec<u64> = (1..=10).map(|i| now - i * 1000).collect();
        assert!(check_rate(&day, now).unwrap_err().contains("report.tooManyToday"));
        assert!(check_rate(&day.iter().map(|t| t - 86_400).collect::<Vec<_>>(), now).is_ok());
    }

    #[test]
    fn zip_report() {
        let d = temp("zip");
        std::fs::create_dir_all(&d).unwrap();
        let to = d.join("report.zip");
        save_zip(&report(), &d, &to).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&to).unwrap()).unwrap();
        let mut json = String::new();
        std::io::Read::read_to_string(&mut z.by_name("report.json").unwrap(), &mut json).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["title"], "Crash at the match");
        assert_eq!(v["discord_user"], "mark");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn install_id_is_kept() {
        let d = temp("id");
        let id = install_id(&d);
        assert_eq!(id.len(), 32);
        assert_eq!(install_id(&d), id);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn redacts_user_home_paths() {
        let raw = "Opening /home/alice/.local/share/IE Recomp/ie2.pak\n\
                   macOS /Users/bob/Library/Application Support/IE Recomp\n\
                   Win C:\\Users\\Charlie\\AppData\\Roaming\\IE Recomp\n\
                   WinSlash C:/Users/Administrator/AppData/Local/IE Recomp/ie3.log\n\
                   WinLower c:/users/loweradmin/AppData/Local/ie3.log\n\
                   WinJson \"C:\\\\Users\\\\Dave\\\\AppData\\\\Local\\\\ie3.log\"\n\
                   WinMix1 C:\\Users/Eve/AppData/Local/ie3.log\n\
                   WinMix2 C:/Users\\Frank\\AppData\\Local\\ie3.log\n\
                   WinSpace C:\\Users\\Jean Dupont\\AppData\\Roaming\\IE Recomp\n\
                   WinSpaceSlash C:/Users/Jean Dupont/AppData/Local/IE Recomp\n\
                   WinSpaceJson \"C:\\\\Users\\\\Jean Dupont\\\\AppData\\\\Local\\\\IE Recomp\"\n\
                   WinSlashEnv D:\\Users\\Anne Marie\\Documents\\ie3.3ds\n\
                   SysPath C:\\Windows\\System32\\kernel32.dll\n\
                   Ansi \x1b[32m/home/ansiuser\x1b[0m\n\
                   Custom /var/home/diana/saves/mark-1.sav\n\
                   Adjacent /var/home/diana_2/file\n";
        let env = ["/var/home/diana", r"C:\Users\Jean Dupont", "D:/Users/Anne Marie/", r"C:\"];
        let got = redact_paths_with(raw, &env);
        assert!(got.contains("/home/<user>/.local/share/IE Recomp/ie2.pak"), "{got}");
        assert!(got.contains("/Users/<user>/Library/Application Support/IE Recomp"), "{got}");
        assert!(got.contains(r"C:\Users\<user>\AppData\Roaming\IE Recomp"), "{got}");
        assert!(got.contains("C:/Users/<user>/AppData/Local/IE Recomp/ie3.log"), "{got}");
        assert!(got.contains("c:/users/<user>/AppData/Local/ie3.log"), "{got}");
        assert!(got.contains(r#""C:\\Users\\<user>\\AppData\\Local\\ie3.log""#), "{got}");
        assert!(got.contains(r"C:\Users/<user>/AppData/Local/ie3.log"), "{got}");
        assert!(got.contains(r"C:/Users\<user>\AppData\Local\ie3.log"), "{got}");
        assert!(got.contains(r"%USERPROFILE%\AppData\Roaming\IE Recomp"), "{got}");
        assert!(got.contains("%USERPROFILE%/AppData/Local/IE Recomp"), "{got}");
        assert!(got.contains(r#""%USERPROFILE%\\AppData\\Local\\IE Recomp""#), "{got}");
        assert!(got.contains(r"%USERPROFILE%\Documents\ie3.3ds"), "{got}");
        assert!(got.contains(r"C:\Windows\System32\kernel32.dll"), "{got}");
        assert!(got.contains("\x1b[32m/home/<user>\x1b[0m"), "{got}");
        assert!(got.contains("~/saves/mark-1.sav"), "{got}");
        assert!(got.contains("/var/home/<user>/file"), "{got}");
        for secret in ["alice", "bob", "Charlie", "Administrator", "loweradmin", "Dave", "Eve", "Frank", "Jean", "Dupont", "Anne", "Marie", "ansiuser", "diana"] {
            assert!(!got.contains(secret), "leaked {secret} in:\n{got}");
        }
        // Redaction is idempotent.
        assert_eq!(redact_paths_with(&got, &env), got);

        // Bug report log attachments are also redacted.
        let d = temp("redact");
        let logs = logs_dir(&d);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("ie2firestorm-2026-12-10_14-03-22.log"), "path=/home/secretuser/ie2.nds\n").unwrap();
        let mut r = report();
        r.log = Some("ie2firestorm-2026-12-10_14-03-22.log".into());
        let attached = files(&r, &logs).unwrap();
        assert_eq!(String::from_utf8_lossy(&attached[0].bytes), "path=/home/<user>/ie2.nds\n");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn export_redacts_paths_and_enforces_safety() {
        let d = temp("export-redact");
        let logs = logs_dir(&d);
        let out_dir = d.join("out");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();

        let log_name = "ie3ogre-2026-12-18_12-00-00.log";
        let raw_log = concat!(
            "Linux: /home/linuxplayer/.local/share/IE Recomp/ie3.log\n",
            "macOS: /Users/macplayer/Library/Application Support/IE Recomp/ie3.log\n",
            "WinBS: C:\\Users\\WinPlayer\\AppData\\Local\\IE Recomp\\ie3.log\r\n",
            "WinFS: C:/Users/Administrator/AppData/Local/IE Recomp/ie3.log\r\n",
            "WinJson: \"C:\\\\Users\\\\JsonPlayer\\\\AppData\\\\Local\\\\ie3.log\"\n",
            "WinMix: C:\\Users/MixPlayer/AppData/Local/ie3.log\n",
            "WinMix2: C:/Users\\MixPlayer2\\AppData\\Local\\ie3.log\n",
        );
        std::fs::write(logs.join(log_name), raw_log).unwrap();

        // Both `.log` and `.txt` exports redact every OS path format and preserve line endings.
        for file_name in ["exported.log", "exported.txt"] {
            let dest = out_dir.join(file_name);
            export(&logs, log_name, &dest).unwrap();
            let got = std::fs::read_to_string(&dest).unwrap();
            assert!(got.contains("Linux: /home/<user>/.local/share/IE Recomp/ie3.log\n"), "{got}");
            assert!(got.contains("macOS: /Users/<user>/Library/Application Support/IE Recomp/ie3.log\n"), "{got}");
            assert!(got.contains("WinBS: C:\\Users\\<user>\\AppData\\Local\\IE Recomp\\ie3.log\r\n"), "{got}");
            assert!(got.contains("WinFS: C:/Users/<user>/AppData/Local/IE Recomp/ie3.log\r\n"), "{got}");
            assert!(got.contains("WinJson: \"C:\\\\Users\\\\<user>\\\\AppData\\\\Local\\\\ie3.log\"\n"), "{got}");
            assert!(got.contains("WinMix: C:\\Users/<user>/AppData/Local/ie3.log\n"), "{got}");
            assert!(got.contains("WinMix2: C:/Users\\<user>\\AppData\\Local\\ie3.log\n"), "{got}");
            for secret in ["linuxplayer", "macplayer", "WinPlayer", "Administrator", "JsonPlayer", "MixPlayer", "MixPlayer2"] {
                assert!(!got.contains(secret), "leaked {secret} in {file_name}:\n{got}");
            }
        }

        // Custom `$HOME` / spaced `%USERPROFILE%` (including forward-slash and JSON-escaped forms).
        let spaced_name = "ie2firestorm-2026-12-18_12-01-00.log";
        let spaced_raw = "A=/var/home/diana/rom.nds\n\
                          B=C:\\Users\\Jean Dupont\\AppData\\Local\\ie2.log\n\
                          C=C:/Users/Jean Dupont/AppData/Local/ie2.log\n\
                          D=\"C:\\\\Users\\\\Jean Dupont\\\\AppData\\\\Local\\\\ie2.log\"\n";
        std::fs::write(logs.join(spaced_name), spaced_raw).unwrap();
        let spaced_dest = out_dir.join("spaced.log");
        // Overwriting an existing regular file succeeds atomically.
        std::fs::write(&spaced_dest, "stale content").unwrap();
        export_with_homes(&logs, spaced_name, &spaced_dest, &["/var/home/diana", r"C:\Users\Jean Dupont"]).unwrap();
        let spaced_got = std::fs::read_to_string(&spaced_dest).unwrap();
        assert_eq!(
            spaced_got,
            "A=~/rom.nds\n\
             B=%USERPROFILE%\\AppData\\Local\\ie2.log\n\
             C=%USERPROFILE%/AppData/Local/ie2.log\n\
             D=\"%USERPROFILE%\\\\AppData\\\\Local\\\\ie2.log\"\n"
        );

        // Huge single line (> 64 KiB without `\n`) with non-UTF-8 bytes and a path straddling the chunk edge.
        let huge_name = "ie1-2026-12-18_12-02-00.log";
        let mut huge_bytes = vec![b'x'; EXPORT_CHUNK_BYTES - 10];
        huge_bytes.extend_from_slice(b" C:/Users/BoundaryUser/AppData/Local/ie1.log ");
        huge_bytes.extend_from_slice(&[0xFF, 0xFE]);
        huge_bytes.extend_from_slice(b" /home/tailuser/ie1.nds");
        std::fs::write(logs.join(huge_name), &huge_bytes).unwrap();
        let huge_dest = out_dir.join("huge.log");
        export(&logs, huge_name, &huge_dest).unwrap();
        let huge_got = std::fs::read_to_string(&huge_dest).unwrap();
        assert!(huge_got.len() > EXPORT_CHUNK_BYTES, "full log must not be truncated");
        assert!(huge_got.contains(" C:/Users/<user>/AppData/Local/ie1.log "), "boundary path not redacted");
        assert!(huge_got.contains(" /home/<user>/ie1.nds"), "tail path not redacted");
        assert!(!huge_got.contains("BoundaryUser"));
        assert!(!huge_got.contains("tailuser"));

        // Reject invalid extensions, path traversal, empty path, and directory targets with `logs.exportFailed`.
        let dir_target = out_dir.join("folder.log");
        std::fs::create_dir_all(&dir_target).unwrap();
        for bad in [out_dir.join("x.exe"), out_dir.join("x.json"), out_dir.join("noext"), out_dir.join("../escape.log"), PathBuf::new(), dir_target] {
            let err = export(&logs, log_name, &bad).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("logs.exportFailed"), "for {}", bad.display());
        }

        // Reject symlink destinations (both existing and dangling) and symlinked source logs.
        #[cfg(unix)]
        {
            let victim = out_dir.join("victim.log");
            std::fs::write(&victim, "untouched").unwrap();
            let link_existing = out_dir.join("link.log");
            std::os::unix::fs::symlink(&victim, &link_existing).unwrap();
            let err = export(&logs, log_name, &link_existing).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("logs.exportFailed"));
            assert_eq!(std::fs::read_to_string(&victim).unwrap(), "untouched");

            let link_dangling = out_dir.join("dangling.txt");
            std::os::unix::fs::symlink(out_dir.join("does-not-exist.txt"), &link_dangling).unwrap();
            let err = export(&logs, log_name, &link_dangling).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("logs.exportFailed"));

            let src_link_name = "ie1-2026-12-18_12-03-00.log";
            std::os::unix::fs::symlink(&victim, logs.join(src_link_name)).unwrap();
            let err = export(&logs, src_link_name, &out_dir.join("from-link.log")).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("logs.notALog"));
        }

        // Verify no temporary export files were left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&out_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");

        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn load_picture_and_export_enforce_path_bounds() {
        let d = temp("pic-sec");
        let shots = d.join("shots");
        let data = d.join("data");
        let outside = d.join("outside");
        std::fs::create_dir_all(&shots).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        let png = b"\x89PNG\r\n\x1a\npayload";
        let in_shots = shots.join("ok.png");
        let in_data = data.join("thumb.png");
        let in_outside = outside.join("secret.png");
        std::fs::write(&in_shots, png).unwrap();
        std::fs::write(&in_data, png).unwrap();
        std::fs::write(&in_outside, png).unwrap();
        std::fs::write(shots.join("not-img.png"), b"plain text").unwrap();

        let roots = vec![shots.clone(), data.clone()];
        assert_eq!(load_picture_in(&in_shots, &roots).unwrap().name, "ok.png");
        assert_eq!(load_picture_in(&in_data, &roots).unwrap().name, "thumb.png");

        // Paths outside allowed roots and traversal paths are rejected.
        let err = load_picture_in(&in_outside, &roots).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("report.pathNotAllowed"));
        let traversal = shots.join("..").join("outside").join("secret.png");
        let err = load_picture_in(&traversal, &roots).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("report.pathNotAllowed"));

        // Non-image content inside an allowed folder is still rejected by magic bytes.
        let err = load_picture_in(&shots.join("not-img.png"), &roots).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("report.badShot"));

        // Symlink inside shots pointing outside allowed roots is rejected after canonicalization.
        #[cfg(unix)]
        {
            let link = shots.join("escape.png");
            std::os::unix::fs::symlink(&in_outside, &link).unwrap();
            let err = load_picture_in(&link, &roots).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("report.pathNotAllowed"));
        }

        // Log export and report zip reject unexpected extensions and parent-dir traversal.
        let logs = logs_dir(&data);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("ie2firestorm-2026-12-10_14-03-22.log"), "ok\n").unwrap();
        assert!(export(&logs, "ie2firestorm-2026-12-10_14-03-22.log", &outside.join("x.exe")).is_err());
        assert!(export(&logs, "ie2firestorm-2026-12-10_14-03-22.log", &outside.join("../x.log")).is_err());
        assert!(export(&logs, "ie2firestorm-2026-12-10_14-03-22.log", &outside.join("ok.log")).is_ok());
        assert!(save_zip(&report(), &data, &outside.join("bad.exe")).is_err());
        assert!(save_zip(&report(), &data, &outside.join("../bad.zip")).is_err());
        assert!(save_zip(&report(), &data, &outside.join("ok.zip")).is_ok());

        std::fs::remove_dir_all(&d).unwrap();
    }
}
