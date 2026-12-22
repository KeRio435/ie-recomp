//! Updates (roadmap 2.3.c, decision record 0006): the game kit and the launcher come from the
//! releases of the **public** repository `NassCT/ie-recomp`, with no account or token:
//! the player downloads the launcher, starts it, and receives its updates. The engine stays
//! private: its kit is published here (no game, no data).
//!
//! Two release series in the same repository, told apart by their tag:
//!
//! - The **kit** (tag `game-vX.Y.Z`, `ie-recomp-kit-<version>-<system>.zip`): `dsd`, `ntr-recomp`,
//!   the C++ runtime, SDL3, the achievements. It is kept in `kit/` in the local folder; changing
//!   the kit rebuilds the game (prepare.rs), the cartridge and the compiler stay.
//! - The **3DS kit** (tag `game3ds-vX.Y.Z`, `ie-recomp-kit-3ds-<version>-<system>-<arch>.zip`,
//!   published by the 3DS engine's `release.yml`): Clockwork, `ctrx`, `recomp`, the module SDK
//!   for Inazuma Eleven 3. It is kept in `kit-3ds/` in the local folder (prepare_3ds.rs), never
//!   mixed with the DS kit: each series has its own tags, file names and folder.
//! - The **launcher** (tag `launcher-vX.Y.Z`): the installer
//!   `IE-Recomp-Launcher-<version>-Windows-x64-Setup.exe`, and the single file
//!   `IE-Recomp-Launcher-<version>-<System>-x64-Portable.exe`, replaced while it runs (the old one
//!   is renamed, then erased at the next launch). Up to 0.1.27 they were `ie-recomp-setup.exe`
//!   and `ie-recomp-<system>.exe`: both names are still recognised.
//!
//! - On macOS, the launcher is an app in a disk image, `IE-Recomp-Launcher-<version>-macOS-universal.dmg`
//!   (Apple silicon and Intel): a running app cannot replace itself in place, so the update
//!   downloads the new disk image, checks it, opens it in the Finder and closes the launcher; the
//!   player drags the new app onto the Applications folder, as at the first install.
//!
//! The **portable** copies never update themselves (`portable`): the single file, and the game
//! catalogs' archive run outside a catalog. Only the installed copy (the Windows installer, the
//! macOS app) does.
//!
//! Each release also publishes its checksums (`IE-Recomp-Launcher-<version>-SHA256.txt`, or
//! `sha256sums.txt` for the kit and older releases): every downloaded file is checked before use.

use crate::error::fail;
use crate::paths::Paths;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The public releases repository.
pub const RELEASES: &str = "NassCT/ie-recomp";
/// Its releases page, where a portable copy's player downloads new versions.
pub const RELEASES_PAGE: &str = "https://github.com/NassCT/ie-recomp/releases";
const API: &str = "https://api.github.com";
/// The checksums file of older releases and of the kit.
const SUMS: &str = "sha256sums.txt";

/// The name of the Windows installer in the launcher releases up to 0.1.27.
pub const SETUP: &str = "ie-recomp-setup.exe";
/// The launcher's files since 0.1.28: `IE-Recomp-Launcher-<version>-<System>-x64-<kind>`.
const LAUNCHER_PREFIX: &str = "IE-Recomp-Launcher-";
/// The kit's files, once renamed the same way: `IE-Recomp-Game-Kit-<version>-<System>-x64.zip`.
const KIT_PREFIX: &str = "IE-Recomp-Game-Kit-";
/// The 3DS kit's files: `ie-recomp-kit-3ds-<version>-<system>-<arch>.zip`.
const KIT3DS_PREFIX: &str = "ie-recomp-kit-3ds-";
/// The system as written in the new file names.
const OS_NAME: &str = if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" };
pub const OS: &str = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };

/// Installed by a game catalog (catalog.rs): it brings every release itself, so the launcher
/// neither asks GitHub nor downloads anything.
fn managed() -> Result<(), String> {
    if crate::catalog::managed() { Err(fail("updates.managed").into()) } else { Ok(()) }
}

// ---------- the portable launcher ----------
//
// A portable copy is not installed: nothing on the computer keeps track of it, it may sit on a
// USB stick or in a read-only folder, and the player chose that exact file. It therefore never
// updates itself and never asks GitHub on its own: Settings › Updates says to download the new
// version from the releases page. Only the installer's copy updates itself.
//
// How a copy knows it is portable, from the most explicit sign to the least (`is_portable_exe`):
//
// 1. its file name says so: `IE-Recomp-Launcher-X.Y.Z-<System>-x64-Portable[.exe]`, as published
//    (any case, so "…-portable.exe" too), or the single file's names up to 0.1.27,
//    `ie-recomp-windows.exe` and `ie-recomp-linux`. An update swaps the file in place and keeps
//    its name, so these names stay true for the copy's whole life;
// 2. a marker file named `portable` (or `portable.txt`) beside the program: for a player who
//    renamed the file, or a packager;
// 3. the game catalogs' archive (`recomplauncher.json`, or the kit in `sdk/`, beside the program
//    or at the root of the AppImage), when it is run outside its catalog (inside it, the copy is
//    *managed*, catalog.rs, which wins);
// 4. on Windows, in a release build: no `uninstall.exe` beside the program. The installer (NSIS)
//    always writes its uninstaller there, next to the program it registers in "Add or remove
//    programs"; a program without one was not installed. This is the same fact as the
//    installer's registry entry, read without touching the registry.
//
// Anything else (the installer's copy, a development build, the macOS app) keeps its updates.

/// The marker file names that make the program beside them portable.
const PORTABLE_MARKERS: &[&str] = &["portable", "portable.txt"];
/// The single file's names up to 0.1.27 (always portable).
const OLD_SINGLE_FILES: &[&str] = &["ie-recomp-windows.exe", "ie-recomp-linux", "ie-recomp-macos"];
/// What the Windows installer writes beside the program it installs.
const UNINSTALLER: &str = "uninstall.exe";

/// The program at `exe` is a portable copy (rules 1 to 4 above). `installer_rule`: apply rule 4
/// (only on Windows, in a release build; a parameter so that the tests cover it everywhere).
pub fn is_portable_exe(exe: &Path, installer_rule: bool) -> bool {
    let name = exe.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if name.contains("-portable") || OLD_SINGLE_FILES.contains(&name.as_str()) {
        return true;
    }
    let Some(dir) = exe.parent() else { return false };
    if PORTABLE_MARKERS.iter().any(|m| dir.join(m).is_file()) {
        return true;
    }
    if dir.join("recomplauncher.json").is_file() || dir.join("sdk").join("version.txt").is_file() {
        return true;
    }
    installer_rule && !dir.join(UNINSTALLER).is_file()
}

/// This copy of the launcher is portable: it never updates itself (read once, at the first ask).
pub fn portable() -> bool {
    static PORTABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PORTABLE.get_or_init(|| {
        let installer_rule = cfg!(windows) && !cfg!(debug_assertions);
        let exe = std::env::current_exe().ok();
        let found = exe.as_deref().is_some_and(|e| is_portable_exe(e, installer_rule)) || crate::catalog::bundled_kit().is_some();
        if found {
            eprintln!("[updates] portable copy ({}): updates are off", exe.as_deref().map(|e| e.display().to_string()).unwrap_or_default());
        }
        found
    })
}

/// No update for a portable copy; `first_kit`: the kit is not there yet, and a portable copy
/// downloads it once to prepare the game (that installs the game, it is not an update).
fn not_portable(first_kit: bool) -> Result<(), String> {
    if portable() && !first_kit { Err(fail("updates.portable").into()) } else { Ok(()) }
}

// ---------- releases ----------

#[derive(Debug, Deserialize, Clone)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub browser_download_url: String,
}

/// Which release series: the game kit or the launcher.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Kit,
    /// The 3DS kit (Inazuma Eleven 3), its own series.
    Kit3ds,
    Launcher,
}

impl Kind {
    /// Every series, for reading a tag.
    pub const ALL: [Kind; 3] = [Kind::Kit, Kind::Kit3ds, Kind::Launcher];

    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Kit => "game-v",
            Kind::Kit3ds => "game3ds-v",
            Kind::Launcher => "launcher-v",
        }
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

impl Release {
    /// "game-v0.1.42" → 0.1.42 (and which series it belongs to).
    pub fn version(&self) -> Option<semver::Version> {
        let tag = self.tag_name.trim();
        let rest = Kind::ALL.iter().find_map(|k| tag.strip_prefix(k.prefix())).unwrap_or(tag);
        parse_version(rest)
    }

    pub fn kind(&self) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| self.tag_name.trim().starts_with(k.prefix()))
    }

    fn asset(&self, pred: impl Fn(&str) -> bool) -> Option<&Asset> {
        self.assets.iter().find(|a| pred(&a.name))
    }

    /// The kit's Android add-on (android.rs): `ie-recomp-kit-<version>-android.zip`.
    pub fn android_asset(&self) -> Option<&Asset> {
        self.asset(|n| !is_kit3ds_file(n) && (n.starts_with(KIT_PREFIX) || n.starts_with("ie-recomp-kit-")) && n.to_ascii_lowercase().ends_with("-android.zip"))
    }

    pub fn kit_asset(&self) -> Option<&Asset> {
        let new = format!("-{OS_NAME}-x64.zip");
        // A macOS kit is universal (Apple silicon and Intel).
        let universal = cfg!(target_os = "macos").then(|| self.asset(|n| n.starts_with(KIT_PREFIX) && n.ends_with("-macOS-universal.zip"))).flatten();
        universal
            .or_else(|| self.asset(|n| n.starts_with(KIT_PREFIX) && n.ends_with(&new)))
            // Never a 3DS kit, whatever its name ends with.
            .or_else(|| self.asset(|n| !is_kit3ds_file(n) && n.starts_with("ie-recomp-kit-") && n.ends_with(&format!("-{OS}.zip"))))
    }

    /// The 3DS kit for this computer (see `kit3ds_asset_for`).
    pub fn kit3ds_asset(&self) -> Option<&Asset> {
        self.kit3ds_asset_for(OS, std::env::consts::ARCH)
    }

    /// The 3DS kit for a system (`windows`, `linux`, `macos`) and a processor (Rust's
    /// `std::env::consts::ARCH`: `x86_64`, `aarch64`): `ie-recomp-kit-3ds-<version>-<system>-<arch>.zip`,
    /// the processor as `uname -m` writes it (`x86_64`, `arm64` on macOS, `aarch64` on Linux). On
    /// macOS a universal kit (`-macos-universal.zip`) is taken first. Only from a 3DS kit release
    /// (`game3ds-v…`), so a DS kit is never installed as a 3DS kit, nor the other way round.
    pub fn kit3ds_asset_for(&self, os: &str, arch: &str) -> Option<&Asset> {
        if self.kind() != Some(Kind::Kit3ds) {
            return None;
        }
        let archs: &[&str] = match (os, arch) {
            ("macos", "aarch64") => &["universal", "arm64", "aarch64"],
            ("macos", "x86_64") => &["universal", "x86_64"],
            (_, "x86_64") => &["x86_64", "x64", "amd64"],
            (_, "aarch64") => &["aarch64", "arm64"],
            _ => &[],
        };
        archs.iter().find_map(|a| {
            let end = format!("-{os}-{a}.zip");
            self.asset(|n| is_kit3ds_file(n) && n.to_ascii_lowercase().ends_with(&end))
        })
    }

    /// The file that replaces this launcher: on macOS, the disk image (`…-macOS-universal.dmg`,
    /// or any `…-macOS…dmg`), opened for the player (`update_launcher`).
    pub fn launcher_asset(&self) -> Option<&Asset> {
        if cfg!(target_os = "macos") {
            return self.disk_image();
        }
        let ext = if cfg!(windows) { ".exe" } else { "" };
        let new = format!("-{OS_NAME}-x64-Portable{ext}");
        self.asset(|n| n.starts_with(LAUNCHER_PREFIX) && n.ends_with(&new))
            .or_else(|| self.asset(|n| n == format!("ie-recomp-{OS}{ext}")))
    }

    /// The macOS disk image of a launcher release.
    fn disk_image(&self) -> Option<&Asset> {
        self.asset(|n| n.starts_with(LAUNCHER_PREFIX) && n.ends_with("-macOS-universal.dmg"))
            .or_else(|| self.asset(is_disk_image))
    }

    /// The Windows installer (NSIS), published next to the single file since 0.1.1.
    pub fn setup_asset(&self) -> Option<&Asset> {
        if !cfg!(windows) {
            return None;
        }
        self.asset(is_setup)
    }

    /// The release's checksums file.
    fn sums_asset(&self) -> Option<&Asset> {
        self.asset(|n| (n.starts_with(LAUNCHER_PREFIX) || n.starts_with(KIT_PREFIX)) && n.ends_with("-SHA256.txt"))
            .or_else(|| self.asset(|n| n == SUMS))
    }
}

/// A 3DS kit file (`ie-recomp-kit-3ds-…`), which no DS lookup ever takes.
fn is_kit3ds_file(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(KIT3DS_PREFIX)
}

fn is_setup(name: &str) -> bool {
    name == SETUP || (name.starts_with(LAUNCHER_PREFIX) && name.ends_with("-Windows-x64-Setup.exe"))
}

fn is_disk_image(name: &str) -> bool {
    name.starts_with(LAUNCHER_PREFIX) && name.contains("-macOS") && name.ends_with(".dmg")
}

fn is_stale_download(name: &str) -> bool {
    is_setup(name) || is_disk_image(name) || name.ends_with(".tmp") || name.ends_with(".part")
}

pub fn parse_version(s: &str) -> Option<semver::Version> {
    semver::Version::parse(s.trim().trim_start_matches('v')).ok()
}

pub(crate) fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("IE-Recomp-launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| fail("updates.network").detail(e).into())
}

/// The error to show for a GitHub answer that is not a success.
pub(crate) fn http_error(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        403 | 429 => fail("updates.rateLimited"),
        404 => fail("updates.repoNotFound").with("repo", RELEASES),
        s => fail("updates.httpStatus").with("status", s),
    }
    .into()
}

pub(crate) fn net_error(e: reqwest::Error) -> String {
    if e.is_timeout() || e.is_connect() {
        fail("updates.offline").into()
    } else {
        fail("updates.network").detail(e).into()
    }
}

/// Maximum number of GitHub release pages followed (`per_page=100`, so up to 1000 releases).
pub const MAX_RELEASE_PAGES: usize = 10;

#[derive(Clone, Debug)]
struct ReleasesCache {
    etag: String,
    releases: Vec<Release>,
}

static RELEASES_CACHE: std::sync::Mutex<Option<ReleasesCache>> = std::sync::Mutex::new(None);

/// Extracts the `rel="next"` URL from an RFC 8288 HTTP `Link` header, if present.
pub(crate) fn next_link(header: &str) -> Option<String> {
    for part in header.split(',') {
        let mut segments = part.split(';');
        let raw_url = segments.next()?.trim();
        let url = raw_url.strip_prefix('<')?.strip_suffix('>')?.trim();
        if url.is_empty() {
            continue;
        }
        let is_next = segments.any(|param| {
            let Some((k, v)) = param.split_once('=') else { return false };
            if !k.trim().eq_ignore_ascii_case("rel") {
                return false;
            }
            let v = v.trim().trim_matches('"');
            v.split_ascii_whitespace().any(|tok| tok.eq_ignore_ascii_case("next"))
        });
        if is_next {
            return Some(url.to_string());
        }
    }
    None
}

/// Fetches published releases from `first_url`, following `Link: rel="next"` up to
/// [`MAX_RELEASE_PAGES`] (restricted to `allowed_prefix`) and sending `If-None-Match` on page 1
/// when `cache` holds an ETag so `304 Not Modified` reuses the cached list without using quota.
fn fetch_releases_from(
    http: &reqwest::blocking::Client,
    first_url: &str,
    allowed_prefix: &str,
    cache: &mut Option<ReleasesCache>,
) -> Result<Vec<Release>, String> {
    let mut all = Vec::new();
    let mut url = first_url.to_string();
    let mut first_etag: Option<String> = None;

    for page in 0..MAX_RELEASE_PAGES {
        let mut req = http
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if page == 0 {
            if let Some(cached) = cache.as_ref().filter(|c| !c.etag.is_empty()) {
                req = req.header(reqwest::header::IF_NONE_MATCH, &cached.etag);
            }
        }
        let r = req.send().map_err(net_error)?;
        if page == 0 && r.status() == reqwest::StatusCode::NOT_MODIFIED {
            if let Some(cached) = cache.as_ref() {
                return Ok(cached.releases.clone());
            }
        }
        if !r.status().is_success() {
            return Err(http_error(r.status()));
        }
        if page == 0 {
            first_etag = r
                .headers()
                .get(reqwest::header::ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
        }
        let next = r
            .headers()
            .get(reqwest::header::LINK)
            .and_then(|v| v.to_str().ok())
            .and_then(next_link);
        let list: Vec<Release> = r.json().map_err(|e| fail("updates.badResponse").detail(e))?;
        all.extend(list.into_iter().filter(|rel| !rel.draft && !rel.prerelease));
        match next {
            Some(next_url) if next_url.starts_with(allowed_prefix) => url = next_url,
            _ => break,
        }
    }

    *cache = first_etag.map(|etag| ReleasesCache { etag, releases: all.clone() });
    Ok(all)
}

/// The published releases (no drafts or pre-releases), most recent first.
pub fn releases() -> Result<Vec<Release>, String> {
    managed()?;
    eprintln!("[updates] asking GitHub for the releases of {RELEASES}");
    let http = client()?;
    let mut cached = RELEASES_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let list = fetch_releases_from(
        &http,
        &format!("{API}/repos/{RELEASES}/releases?per_page=100"),
        &format!("{API}/"),
        &mut cached,
    )?;
    *RELEASES_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = cached;
    Ok(list)
}

/// The most recent of a series (`None`: none yet), among `list`.
pub fn latest_of(list: &[Release], kind: Kind) -> Option<Release> {
    list.iter().filter(|r| !r.draft && !r.prerelease && r.kind() == Some(kind) && r.version().is_some()).max_by_key(|r| r.version()).cloned()
}

/// Every published version of a series, most recent first (the notes of past versions).
pub fn history_of(list: &[Release], kind: Kind) -> Vec<Release> {
    let mut v: Vec<Release> = list.iter().filter(|r| !r.draft && !r.prerelease && r.kind() == Some(kind) && r.version().is_some()).cloned().collect();
    v.sort_by_key(|r| std::cmp::Reverse(r.version()));
    v
}

pub fn latest(kind: Kind) -> Result<Option<Release>, String> {
    Ok(latest_of(&releases()?, kind))
}

/// Writes `bytes` to `dest` via a sibling `.tmp` file, removing `.tmp` on any failure.
fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    }
    let tmp = with_suffix(dest, ".tmp");
    let _ = std::fs::remove_file(&tmp);
    let write_res = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.flush()
    });
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeFailed").with("path", tmp.display()).detail(e).into());
    }
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeFailed").with("path", dest.display()).detail(e).into());
    }
    Ok(())
}

/// Downloads a release file to `dest` (staged beside it as `<name>.tmp`, then renamed; the `.tmp`
/// file is always removed if the transfer, write, size check, or rename fails).
pub fn download(asset: &Asset, dest: &Path, progress: &mut dyn FnMut(f64)) -> Result<(), String> {
    let mut r = client()?
        .get(&asset.browser_download_url)
        .timeout(std::time::Duration::from_secs(600))
        .send()
        .map_err(net_error)?;
    if !r.status().is_success() {
        return Err(http_error(r.status()));
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    }
    let part = with_suffix(dest, ".tmp");
    let _ = std::fs::remove_file(&part);
    let mut stream_to_part = || -> Result<u64, String> {
        let mut out = std::fs::File::create(&part).map_err(|e| fail("fs.writeFailed").with("path", part.display()).detail(e))?;
        let total = asset.size.max(1) as f64;
        let mut got = 0u64;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = r.read(&mut buf).map_err(|e| fail("updates.interrupted").detail(e))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| fail("fs.writeFailed").with("path", part.display()).detail(e))?;
            got += n as u64;
            progress((got as f64 / total).min(1.0));
        }
        out.flush().map_err(|e| fail("fs.writeFailed").with("path", part.display()).detail(e))?;
        Ok(got)
    };
    let got = match stream_to_part() {
        Ok(g) => g,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    if got != asset.size {
        let _ = std::fs::remove_file(&part);
        return Err(fail("updates.incomplete").with("got", got).with("size", asset.size).into());
    }
    if let Err(e) = std::fs::rename(&part, dest) {
        let _ = std::fs::remove_file(&part);
        return Err(fail("fs.writeFailed").with("path", dest.display()).detail(e).into());
    }
    Ok(())
}

/// The expected checksum of `name` in a `sha256sums.txt` ("<hex>  <name>").
pub fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, file) = l.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads a release file into a staging `.tmp` file, checks it against the same release's
/// `sha256sums.txt`, and only renames it to `dest` once verified (cleaning `.tmp` on any failure).
pub(crate) fn fetch_checked(rel: &Release, asset: &Asset, dest: &Path, progress: &mut dyn FnMut(f64)) -> Result<(), String> {
    let sums_asset = rel.sums_asset().ok_or(fail("updates.noChecksums"))?;
    let sums_path = dest.with_file_name(&sums_asset.name);
    download(sums_asset, &sums_path, &mut |_| {})?;
    let sums_res = std::fs::read_to_string(&sums_path).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&sums_path);
    let sums = sums_res?;
    let want = expected_sum(&sums, &asset.name).ok_or_else(|| fail("updates.notInChecksums").with("file", &asset.name))?;
    let staged = with_suffix(dest, ".verify.tmp");
    let _ = std::fs::remove_file(&staged);
    download(asset, &staged, progress)?;
    let got = match sha256_file(&staged) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&staged);
            return Err(e);
        }
    };
    if got != want {
        let _ = std::fs::remove_file(&staged);
        return Err(fail("updates.damaged").with("file", &asset.name).into());
    }
    if let Err(e) = std::fs::rename(&staged, dest) {
        let _ = std::fs::remove_file(&staged);
        return Err(fail("fs.writeFailed").with("path", dest.display()).detail(e).into());
    }
    Ok(())
}

// ---------- the kit ----------

/// The downloaded kit's folder.
pub fn kit_dir(paths: &Paths) -> PathBuf {
    paths.local.join("kit")
}

/// Puts the kit from a .zip into `kit/`: extracted beside it, then swapped in one go (a half-
/// written kit is never used). The .zip's common folder (`ie-recomp-kit/`) is removed.
pub fn install_kit(paths: &Paths, zip_path: &Path) -> Result<(), String> {
    install_zip_into(zip_path, &kit_dir(paths), |d| d.join("version.txt").is_file())
}

/// Extracts a kit .zip beside `target` (`<target>.new`), checks it with `valid`, then swaps it in
/// (`swap_in`). The .zip's common folder is removed.
fn install_zip_into(zip_path: &Path, target: &Path, valid: impl Fn(&Path) -> bool) -> Result<(), String> {
    let fresh = with_suffix(target, ".new");
    let _ = std::fs::remove_dir_all(&fresh);
    let extract = || -> Result<(), String> {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(zip_path).map_err(|e| e.to_string())?).map_err(|e| fail("updates.kitUnreadable").detail(e))?;
        let names: Vec<PathBuf> = (0..archive.len()).filter_map(|i| archive.by_index(i).ok()?.enclosed_name()).collect();
        let prefix = names.first().and_then(|p| p.components().next()).map(|c| PathBuf::from(c.as_os_str()));
        let common = prefix.filter(|p| names.iter().all(|n| n.starts_with(p)) && names.iter().any(|n| n != p));
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
            let Some(name) = f.enclosed_name() else { continue };
            let rel = match &common {
                Some(c) => name.strip_prefix(c).map(Path::to_path_buf).unwrap_or(name),
                None => name,
            };
            if rel.as_os_str().is_empty() {
                continue;
            }
            if f.unix_mode().is_some_and(|m| (m & 0o170000) == 0o120000) {
                continue;
            }
            let out = fresh.join(&rel);
            if f.is_dir() {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(d) = out.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, &mut w).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            if let Some(mode) = f.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o0777));
            }
        }
        Ok(())
    };
    if let Err(e) = extract() {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(e);
    }
    swap_in(&fresh, target, valid)
}

/// The kit prepared in `fresh` (`kit.new`) takes the place of `kit` (`kit/`) in one go (checked
/// first: a kit that `valid` refuses, at least one without `version.txt`, is removed and the
/// installed one stays; if moving `fresh` in fails, `kit.old` is restored automatically).
fn swap_in(fresh: &Path, kit: &Path, valid: impl Fn(&Path) -> bool) -> Result<(), String> {
    let old = with_suffix(kit, ".old");
    if !fresh.join("version.txt").is_file() || !valid(fresh) {
        let _ = std::fs::remove_dir_all(fresh);
        return Err(fail("updates.kitIncomplete").into());
    }
    let _ = std::fs::remove_dir_all(&old);
    let had_old = kit.exists();
    if had_old {
        if let Err(e) = std::fs::rename(kit, &old) {
            let _ = std::fs::remove_dir_all(fresh);
            return Err(fail("updates.oldKitInUse").detail(e).into());
        }
    }
    if let Err(e) = std::fs::rename(fresh, kit) {
        if had_old {
            let _ = std::fs::rename(&old, kit);
        }
        let _ = std::fs::remove_dir_all(fresh);
        return Err(fail("fs.writeFailed").with("path", kit.display()).detail(e).into());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

// ---------- the development kit ----------
//
// For the project's developer (docs/development.md): `IE_RECOMP_DEV_KIT` names a kit built by
// hand with the game's `tools/release.py`, either its .zip or an unpacked kit folder. The
// launcher then installs that kit into `kit/` whenever it differs from the one installed
// (`kit.dev`, next to `kit/`, keeps its fingerprint), never downloads kit updates, and shows a
// "Dev kit" badge. The launcher's own updates are unchanged. Unlike `IE_SDK_DIR` (prepare.rs),
// which reads a kit folder in place and changes nothing else, a new dev kit rebuilds the game
// even when its version number is the same.

/// The variable naming the development kit.
pub const DEV_KIT_VAR: &str = "IE_RECOMP_DEV_KIT";
/// The fingerprint of the installed development kit, in the local folder.
const DEV_STAMP: &str = "kit.dev";

/// The development kit given by `IE_RECOMP_DEV_KIT`, if any.
pub fn dev_kit_source() -> Option<PathBuf> {
    std::env::var_os(DEV_KIT_VAR).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn mtime(meta: &std::fs::Metadata) -> u128 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos())
}

/// What tells two development kits apart without reading them whole: a .zip's size and date;
/// for a folder, the path, size and date of each of its files.
pub fn dev_fingerprint(src: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(src).map_err(|_| fail("updates.devKitMissing").with("path", src.display()))?;
    if meta.is_file() {
        return Ok(format!("zip {} {}", meta.len(), mtime(&meta)));
    }
    let mut files = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                let rel = e.path().strip_prefix(src).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                files.push(format!("{rel}\t{}\t{}", m.len(), mtime(&m)));
            }
        }
    }
    files.sort();
    let mut h = Sha256::new();
    for f in &files {
        h.update(f.as_bytes());
        h.update(b"\n");
    }
    Ok(format!("dir {}", h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &dest)?;
        } else {
            std::fs::copy(e.path(), &dest)?;
        }
    }
    Ok(())
}

/// Installs the development kit `src` (a .zip or a kit folder) if it differs from the installed
/// one; returns its version when it was installed, `None` when nothing changed. The game is then
/// rebuilt as after a kit update: the stamp of the prepared game is removed (prepare.rs).
pub fn sync_dev_kit(paths: &Paths, src: &Path) -> Result<Option<String>, String> {
    let print = dev_fingerprint(src)?;
    let stamp = paths.local.join(DEV_STAMP);
    let installed = kit_dir(paths).join("version.txt").is_file();
    if installed && std::fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == print) {
        return Ok(None);
    }
    std::fs::create_dir_all(&paths.local).map_err(|e| e.to_string())?;
    if src.is_dir() {
        let fresh = paths.local.join("kit.new");
        let _ = std::fs::remove_dir_all(&fresh);
        if let Err(e) = copy_tree(src, &fresh) {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err(fail("updates.devKitFailed").detail(e).into());
        }
        swap_in(&fresh, &kit_dir(paths), |_| true)?;
    } else {
        install_kit(paths, src)?;
    }
    write_atomic(&stamp, print.as_bytes())?;
    crate::prepare::forget_build(paths);
    Ok(Some(std::fs::read_to_string(kit_dir(paths).join("version.txt")).unwrap_or_default().trim().to_string()))
}

/// The kit in `kit/` is a development kit (installed by `sync_dev_kit`).
#[cfg(test)]
fn is_dev_kit_installed(paths: &Paths) -> bool {
    paths.local.join(DEV_STAMP).is_file()
}

/// Where an update stands, for the screen.
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub step: &'static str,
    pub progress: f64,
}

/// Downloads and installs the latest kit; returns its version.
pub fn update_kit(paths: &Paths, report: &dyn Fn(Step)) -> Result<String, String> {
    managed()?;
    if dev_kit_source().is_some() {
        return Err(fail("updates.devKit").into());
    }
    not_portable(crate::prepare::Sdk::open(crate::prepare::sdk_dir(paths)).is_none())?;
    report(Step { step: "check", progress: -1.0 });
    let rel = latest(Kind::Kit)?.ok_or(fail("updates.noGameRelease"))?;
    let asset = rel.kit_asset().ok_or_else(|| fail("updates.noKitForSystem").with("version", &rel.tag_name))?.clone();
    let zip = paths.downloads().join(&asset.name);
    fetch_checked(&rel, &asset, &zip, &mut |p| report(Step { step: "download", progress: p }))?;
    report(Step { step: "install", progress: -1.0 });
    let installed = install_kit(paths, &zip);
    let _ = std::fs::remove_file(&zip);
    installed?;
    let _ = std::fs::remove_file(paths.local.join(DEV_STAMP)); // a published kit again
    Ok(rel.version().map(|v| v.to_string()).unwrap_or(rel.tag_name))
}

// ---------- the 3DS kit ----------
//
// Inazuma Eleven 3 (3DS) is built with its own kit (prepare_3ds.rs), published as the
// `game3ds-vX.Y.Z` releases. Same rules as the DS kit: checked against the release's
// `sha256sums.txt`, swapped in whole, never downloaded by a copy a game catalog manages, and a
// portable copy only downloads it when it has none yet (installing the game is not an update).
// A kit given with `IE_3DS_KIT_DIR` (development) or bundled beside the launcher (`sdk-3ds/`)
// is used as it is.

/// The downloaded 3DS kit's folder: the one prepare_3ds.rs falls back to.
pub fn kit3ds_dir(paths: &Paths) -> PathBuf {
    paths.local.join("kit-3ds")
}

/// The installed 3DS kit (wherever `prepare_3ds::sdk_dir` finds it), and the latest published
/// for this computer, for the preparation page.
#[derive(Debug, Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Kit3dsStatus {
    pub current: Option<String>,
    /// The latest `game3ds-v…` version with a kit for this system; `None` when none is published.
    pub latest: Option<String>,
    /// The kit is missing and can be downloaded now: no kit, one published for this system, no
    /// `IE_3DS_KIT_DIR`, not a catalog's copy.
    pub offer: bool,
    /// Why the published versions could not be read (offline…), if they could not.
    pub error: Option<String>,
}

/// `kit3ds_status` without the system: the installed kit's version, whether the kit's place is
/// fixed (`IE_3DS_KIT_DIR`, a catalog), and the published releases (read only when the kit is
/// missing: an installed kit asks nothing).
pub fn kit3ds_status_of(current: Option<String>, fixed: bool, releases: impl FnOnce() -> Result<Vec<Release>, String>) -> Kit3dsStatus {
    let mut st = Kit3dsStatus { current, ..Kit3dsStatus::default() };
    if st.current.is_some() || fixed {
        return st;
    }
    match releases() {
        Ok(list) => {
            st.latest = latest_of(&list, Kind::Kit3ds).filter(|r| r.kit3ds_asset().is_some()).and_then(|r| r.version()).map(|v| v.to_string());
            st.offer = st.latest.is_some();
        }
        Err(e) => st.error = Some(e),
    }
    st
}

pub fn kit3ds_status(paths: &Paths) -> Kit3dsStatus {
    let current = crate::prepare_3ds::Sdk3ds::open(crate::prepare_3ds::sdk_dir(paths)).map(|s| s.version);
    let fixed = crate::catalog::managed() || kit3ds_dir_given();
    kit3ds_status_of(current, fixed, releases)
}

/// `IE_3DS_KIT_DIR` names the 3DS kit: it is never downloaded over.
fn kit3ds_dir_given() -> bool {
    std::env::var_os(crate::prepare_3ds::KIT_DIR_VAR).is_some_and(|v| !v.is_empty())
}

/// Downloads and installs the latest 3DS kit into `kit-3ds/`; returns its version. The game is
/// then rebuilt (the build stamp holds the kit's version, prepare_3ds.rs).
pub fn update_kit_3ds(paths: &Paths, report: &dyn Fn(Step)) -> Result<String, String> {
    managed()?;
    if kit3ds_dir_given() {
        return Err(fail("updates.devKit").into());
    }
    let installed = crate::prepare_3ds::Sdk3ds::open(crate::prepare_3ds::sdk_dir(paths));
    not_portable(installed.is_none())?;
    if installed.is_some() && crate::prepare_3ds::bundled_kit().is_some() {
        return Err(fail("updates.portable").into()); // the kit beside the launcher is used as it is
    }
    report(Step { step: "check", progress: -1.0 });
    let rel = latest(Kind::Kit3ds)?.ok_or(fail("updates.noGameRelease"))?;
    install_kit3ds_from(paths, &rel, report)
}

/// The download and installation of `rel`'s 3DS kit (`update_kit_3ds` once the release is known).
fn install_kit3ds_from(paths: &Paths, rel: &Release, report: &dyn Fn(Step)) -> Result<String, String> {
    let asset = rel.kit3ds_asset().ok_or_else(|| fail("updates.noKitForSystem").with("version", &rel.tag_name))?.clone();
    let zip = paths.downloads().join(&asset.name);
    fetch_checked(rel, &asset, &zip, &mut |p| report(Step { step: "download", progress: p }))?;
    report(Step { step: "install", progress: -1.0 });
    let installed = install_kit3ds(paths, &zip);
    let _ = std::fs::remove_file(&zip);
    installed?;
    Ok(rel.version().map(|v| v.to_string()).unwrap_or(rel.tag_name.clone()))
}

/// Puts a 3DS kit .zip into `kit-3ds/` (as `install_kit`; refused unless it is a whole 3DS kit).
pub fn install_kit3ds(paths: &Paths, zip_path: &Path) -> Result<(), String> {
    install_zip_into(zip_path, &kit3ds_dir(paths), |d| crate::prepare_3ds::Sdk3ds::open(d.to_path_buf()).is_some())
}

// ---------- the launcher ----------

/// How the new launcher was put in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// The file took the old one's place: the launcher must be restarted.
    Swapped,
    /// The installer is running (progress bar, no questions): the launcher must close, the
    /// installer restarts it at the end.
    Installer,
    /// macOS: the new disk image is open in the Finder; the launcher must close so that the
    /// player can drag the new app onto the Applications folder, over the old one.
    DiskImage,
}

/// Runs `program <image>` (macOS `open <dmg>`) and verifies that it exited with status 0.
fn open_disk_image_with(program: &str, image: &Path) -> Result<(), String> {
    let status = std::process::Command::new(program)
        .arg(image)
        .status()
        .map_err(|e| fail("updates.openImageFailed").detail(e))?;
    if !status.success() {
        let detail = match status.code() {
            Some(code) => format!("exit status {code}"),
            None => "terminated by signal".to_string(),
        };
        return Err(fail("updates.openImageFailed").detail(detail).into());
    }
    Ok(())
}

/// Removes stale launcher update installers, macOS `.dmg` disk images, and `.tmp`/`.part` files
/// from `downloads` (skipping `keep`, if any).
fn cleanup_stale_downloads(downloads: &Path, keep: Option<&str>) {
    if let Ok(dir) = std::fs::read_dir(downloads) {
        for e in dir.flatten() {
            let name = e.file_name();
            let Some(name) = name.to_str() else { continue };
            if keep == Some(name) {
                continue;
            }
            if is_stale_download(name) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Updates the launcher to the latest version; returns its version and how it was put in place.
/// On Windows, the installer does it (Start menu, "Add or remove programs" kept up to date);
/// otherwise the file replaces the old one: an open .exe cannot be written to, but it can be
/// renamed.
pub fn update_launcher(paths: &Paths, report: &dyn Fn(Step)) -> Result<(String, Placed), String> {
    managed()?;
    not_portable(false)?;
    report(Step { step: "check", progress: -1.0 });
    let rel = latest(Kind::Launcher)?.ok_or(fail("updates.noLauncherRelease"))?;
    let version = rel.version().map(|v| v.to_string()).unwrap_or(rel.tag_name.clone());
    let downloads = paths.downloads();
    if let Some(setup) = rel.setup_asset().cloned() {
        let file = downloads.join(&setup.name);
        fetch_checked(&rel, &setup, &file, &mut |p| report(Step { step: "download", progress: p }))?;
        report(Step { step: "install", progress: -1.0 });
        // /P: no questions, with its progress bar; /UPDATE: keeps the shortcuts; /R: restarts the launcher.
        std::process::Command::new(&file)
            .args(["/P", "/UPDATE", "/R"])
            .spawn()
            .map_err(|e| fail("updates.installerFailed").detail(e))?;
        return Ok((version, Placed::Installer));
    }
    let asset = rel.launcher_asset().ok_or_else(|| fail("updates.noLauncherForSystem").with("version", &rel.tag_name))?.clone();
    if cfg!(target_os = "macos") {
        cleanup_stale_downloads(&downloads, Some(&asset.name));
        let image = downloads.join(&asset.name);
        fetch_checked(&rel, &asset, &image, &mut |p| report(Step { step: "download", progress: p }))?;
        report(Step { step: "open", progress: -1.0 });
        open_disk_image_with("open", &image)?;
        return Ok((version, Placed::DiskImage));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = downloads.join(&asset.name);
    fetch_checked(&rel, &asset, &new, &mut |p| report(Step { step: "download", progress: p }))?;
    report(Step { step: "install", progress: -1.0 });
    swap_exe(&exe, &new)?;
    Ok((version, Placed::Swapped))
}

fn old_exe(exe: &Path) -> PathBuf {
    with_suffix(exe, ".old")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// The new launcher takes the old one's place, staged beside `exe` first so the final swap is a
/// same-filesystem rename with rollback and `.tmp` cleanup on any failure.
pub fn swap_exe(exe: &Path, new: &Path) -> Result<(), String> {
    let staged = with_suffix(exe, ".tmp");
    let _ = std::fs::remove_file(&staged);
    let staged_ok = std::fs::rename(new, &staged).or_else(|_| std::fs::copy(new, &staged).map(|_| ()));
    if let Err(e) = staged_ok {
        let _ = std::fs::remove_file(&staged);
        return Err(fail("updates.placeFailed").detail(e).into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }
    let old = old_exe(exe);
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&staged);
        return Err(fail("updates.replaceFailed").detail(e).into());
    }
    if let Err(e) = std::fs::rename(&staged, exe) {
        let _ = std::fs::remove_file(&staged);
        let _ = std::fs::rename(&old, exe); // put the old one back
        return Err(fail("updates.placeFailed").detail(e).into());
    }
    let _ = std::fs::remove_file(new);
    Ok(())
}

/// At startup: the old launcher, leftover staging `.tmp`/`.part` files, Windows installers, and
/// stale macOS `.dmg` disk images left by previous updates are erased.
pub fn cleanup_old_exe(paths: &Paths) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_exe(&exe));
        let _ = std::fs::remove_file(with_suffix(&exe, ".tmp"));
    }
    cleanup_stale_downloads(&paths.downloads(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, names: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            body: None,
            published_at: None,
            draft: false,
            prerelease: false,
            assets: names.iter().map(|n| Asset { name: n.to_string(), size: 1, browser_download_url: String::new() }).collect(),
        }
    }

    #[test]
    fn versions_and_files() {
        let kit = release("game-v0.2.1", &["sha256sums.txt", "ie-recomp-kit-0.2.1-windows.zip", "ie-recomp-kit-0.2.1-linux.zip", "ie-recomp-kit-0.2.1-macos.zip"]);
        let launcher = release("launcher-v0.1.3", &["sha256sums.txt", "ie-recomp-windows.exe", "ie-recomp-linux", SETUP]);
        assert_eq!(kit.version(), Some(semver::Version::new(0, 2, 1)));
        assert_eq!((kit.kind(), launcher.kind()), (Some(Kind::Kit), Some(Kind::Launcher)));
        assert_eq!(kit.kit_asset().unwrap().name, format!("ie-recomp-kit-0.2.1-{OS}.zip"));
        let want = if cfg!(windows) { Some("ie-recomp-windows.exe") } else if cfg!(target_os = "macos") { None } else { Some("ie-recomp-linux") };
        assert_eq!(launcher.launcher_asset().map(|a| a.name.as_str()), want);
        assert_eq!(launcher.setup_asset().is_some(), cfg!(windows));
        assert!(release("launcher-v0.1.0", &["ie-recomp-windows.exe"]).setup_asset().is_none());
        // Each series takes its most recent, even if published before the other; "0.10" comes after "0.9".
        let mut draft = release("game-v0.3.0", &[]);
        draft.draft = true;
        let list = vec![release("launcher-v0.1.10", &[]), kit.clone(), release("game-v0.1.9", &[]), release("launcher-v0.1.9", &[]), draft, release("other", &[])];
        assert_eq!(latest_of(&list, Kind::Kit).unwrap().tag_name, "game-v0.2.1");
        assert_eq!(latest_of(&list, Kind::Launcher).unwrap().tag_name, "launcher-v0.1.10");
        assert!(latest_of(&[], Kind::Kit).is_none());
        // The names since 0.1.28, and the transition release that has both.
        let new = release("launcher-v0.1.28", &[
            "IE-Recomp-Launcher-0.1.28-SHA256.txt",
            "IE-Recomp-Launcher-0.1.28-Windows-x64-Setup.exe",
            "IE-Recomp-Launcher-0.1.28-Windows-x64-Portable.exe",
            "IE-Recomp-Launcher-0.1.28-Linux-x64-Portable",
            "IE-Recomp-Launcher-0.1.28-macOS.dmg",
            "sha256sums.txt", "ie-recomp-windows.exe", SETUP,
        ]);
        assert_eq!(new.sums_asset().unwrap().name, "IE-Recomp-Launcher-0.1.28-SHA256.txt");
        let want = if cfg!(windows) { Some("IE-Recomp-Launcher-0.1.28-Windows-x64-Portable.exe") } else if cfg!(target_os = "macos") { Some("IE-Recomp-Launcher-0.1.28-macOS.dmg") } else { Some("IE-Recomp-Launcher-0.1.28-Linux-x64-Portable") };
        assert_eq!(new.launcher_asset().map(|a| a.name.as_str()), want);
        if cfg!(windows) {
            assert_eq!(new.setup_asset().unwrap().name, "IE-Recomp-Launcher-0.1.28-Windows-x64-Setup.exe");
        }
        assert!(is_setup(SETUP) && is_setup("IE-Recomp-Launcher-0.1.28-Windows-x64-Setup.exe"));
        assert!(!is_setup("IE-Recomp-Launcher-0.1.28-Windows-x64-Portable.exe"));
        assert_eq!(launcher.sums_asset().unwrap().name, "sha256sums.txt");
        let kit2 = release("game-v0.3.0", &["IE-Recomp-Game-Kit-0.3.0-SHA256.txt", "IE-Recomp-Game-Kit-0.3.0-Windows-x64.zip", "IE-Recomp-Game-Kit-0.3.0-Linux-x64.zip", "IE-Recomp-Game-Kit-0.3.0-macOS-x64.zip"]);
        assert_eq!(kit2.kit_asset().unwrap().name, format!("IE-Recomp-Game-Kit-0.3.0-{OS_NAME}-x64.zip"));
        assert_eq!(kit2.sums_asset().unwrap().name, "IE-Recomp-Game-Kit-0.3.0-SHA256.txt");
        // macOS: the universal disk image and kit (any system can read the names).
        let mac = release("launcher-v0.1.40", &["IE-Recomp-Launcher-0.1.40-macOS.dmg", "IE-Recomp-Launcher-0.1.40-macOS-universal.dmg"]);
        assert_eq!(mac.disk_image().unwrap().name, "IE-Recomp-Launcher-0.1.40-macOS-universal.dmg");
        assert!(release("launcher-v0.1.40", &["IE-Recomp-Launcher-0.1.40-Linux-x64.AppImage"]).disk_image().is_none());
        let kit3 = release("game-v0.4.0", &["IE-Recomp-Game-Kit-0.4.0-macOS-universal.zip", "IE-Recomp-Game-Kit-0.4.0-Linux-x64.zip"]);
        let want = if cfg!(windows) { None } else if cfg!(target_os = "macos") { Some("IE-Recomp-Game-Kit-0.4.0-macOS-universal.zip") } else { Some("IE-Recomp-Game-Kit-0.4.0-Linux-x64.zip") };
        assert_eq!(kit3.kit_asset().map(|a| a.name.as_str()), want);
        // Every version of a series, most recent first, for the notes of past versions.
        let tags: Vec<String> = history_of(&list, Kind::Launcher).into_iter().map(|r| r.tag_name).collect();
        assert_eq!(tags, ["launcher-v0.1.10", "launcher-v0.1.9"]);
        assert_eq!(history_of(&list, Kind::Kit).len(), 2);
        assert!(parse_version("0.1.41\n").unwrap() < parse_version("v0.1.42").unwrap());
        assert!(parse_version("abc").is_none());
    }

    /// The launcher's version number has a single source, Cargo.toml: if tauri.conf.json had another,
    /// the published launcher would think it is older than its version and update in a loop.
    #[test]
    fn single_version_source() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert!(conf.get("version").is_none(), "the version is changed in Cargo.toml, not in tauri.conf.json");
    }

    /// Which copies are portable (no update of their own): the published names, the markers, the
    /// catalogs' archive, and on Windows a program without the installer's uninstaller.
    #[test]
    fn portable_detection() {
        let d = std::env::temp_dir().join(format!("ie-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let at = |name: &str| d.join(name);
        // 1. The file name, whatever the rule 4 says.
        for name in ["IE-Recomp-Launcher-0.1.31-Windows-x64-Portable.exe", "IE-Recomp-Launcher-0.1.31-Linux-x64-Portable", "ie-recomp-launcher-portable.exe", "ie-recomp-windows.exe", "ie-recomp-linux"] {
            assert!(is_portable_exe(&at(name), false), "{name}");
        }
        for name in ["ie2-launcher", "ie2-launcher.exe", "Inazuma Eleven Recomp.exe", "IE-Recomp-Launcher-0.1.31-Windows-x64-Setup.exe", "Portable.exe"] {
            assert!(!is_portable_exe(&at(name), false), "{name}");
        }
        // 4. Windows: the installer leaves its uninstaller beside the program; none means not installed.
        let installed = at("Inazuma Eleven Recomp.exe");
        assert!(is_portable_exe(&installed, true));
        std::fs::write(at(UNINSTALLER), b"").unwrap();
        assert!(!is_portable_exe(&installed, true));
        // Even installed, the published portable name wins.
        assert!(is_portable_exe(&at("IE-Recomp-Launcher-0.1.31-Windows-x64-Portable.exe"), true));
        // 2. A marker file beside the program.
        for marker in PORTABLE_MARKERS {
            std::fs::write(at(marker), b"").unwrap();
            assert!(is_portable_exe(&at("ie2-launcher"), false), "{marker}");
            std::fs::remove_file(at(marker)).unwrap();
        }
        // A folder named "portable" is not the marker.
        std::fs::create_dir_all(at("portable")).unwrap();
        assert!(!is_portable_exe(&at("ie2-launcher"), false));
        // 3. The catalogs' archive (IE-Recomp.exe, recomplauncher.json, sdk/) run by hand.
        let zip = at("IE-Recomp-0.1.31-Windows-x64");
        std::fs::create_dir_all(zip.join("sdk")).unwrap();
        assert!(!is_portable_exe(&zip.join("IE-Recomp.exe"), false));
        std::fs::write(zip.join("sdk/version.txt"), "0.1.60").unwrap();
        assert!(is_portable_exe(&zip.join("IE-Recomp.exe"), false));
        std::fs::remove_file(zip.join("sdk/version.txt")).unwrap();
        std::fs::write(zip.join("recomplauncher.json"), "{}").unwrap();
        assert!(is_portable_exe(&zip.join("IE-Recomp.exe"), false));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The test program (`ie2_launcher_lib-<hash>`) is not portable (no marker beside it): its
    /// launcher update is not refused for that reason, and the first kit is always allowed.
    #[test]
    fn portable_refuses_updates_only() {
        if portable() {
            assert!(not_portable(false).unwrap_err().contains("updates.portable"));
        } else {
            assert!(not_portable(false).is_ok());
        }
        assert!(not_portable(true).is_ok());
    }

    #[test]
    fn checksums() {
        let sums = "abc123  ie-recomp-kit-0.2.1-windows.zip\nDEF456 *sha256sums-other.txt\n";
        assert_eq!(expected_sum(sums, "ie-recomp-kit-0.2.1-windows.zip").as_deref(), Some("abc123"));
        assert_eq!(expected_sum(sums, "sha256sums-other.txt").as_deref(), Some("def456"));
        assert_eq!(expected_sum(sums, "absent"), None);
    }

    /// The real releases repository: cargo test --lib real_api -- --ignored
    #[test]
    #[ignore]
    fn real_api() {
        let list = releases().unwrap();
        eprintln!("{} releases; kit {:?}; launcher {:?}", list.len(), latest_of(&list, Kind::Kit).map(|r| r.tag_name), latest_of(&list, Kind::Launcher).map(|r| r.tag_name));
    }

    /// IE_RECOMP_DEV_KIT: a .zip or a folder, installed once per change, and the game rebuilt.
    #[test]
    fn dev_kit() {
        let d = std::env::temp_dir().join(format!("ie-devkit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let paths = Paths::single(d.join("dev"));
        let built = paths.local.join("game.version"); // prepare.rs's stamp of the prepared game
        let zip = d.join("ie-recomp-kit-0.4.0-linux.zip");
        let write_zip = |version: &str| {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("ie-recomp-kit/version.txt", o).unwrap();
            z.write_all(version.as_bytes()).unwrap();
            z.finish().unwrap();
        };
        // A missing kit: a clear error, nothing installed.
        assert!(sync_dev_kit(&paths, &d.join("absent.zip")).unwrap_err().contains("updates.devKitMissing"));
        assert!(!is_dev_kit_installed(&paths));

        write_zip("0.4.0");
        assert_eq!(sync_dev_kit(&paths, &zip).unwrap().as_deref(), Some("0.4.0"));
        assert!(is_dev_kit_installed(&paths));
        assert_eq!(std::fs::read_to_string(kit_dir(&paths).join("version.txt")).unwrap(), "0.4.0");
        // The same .zip again: nothing to do, the prepared game stays.
        std::fs::write(&built, "0.4.0 c++").unwrap();
        assert_eq!(sync_dev_kit(&paths, &zip).unwrap(), None);
        assert!(built.is_file());
        // Rebuilt with the same version (another size): installed again, the game is rebuilt.
        write_zip("0.4.0 ");
        assert_eq!(sync_dev_kit(&paths, &zip).unwrap().as_deref(), Some("0.4.0"));
        assert!(!built.exists());

        // An unpacked kit folder.
        let dir = d.join("kit-src");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("version.txt"), "0.4.1").unwrap();
        std::fs::write(dir.join("bin/ntr-recomp"), "a").unwrap();
        assert_eq!(sync_dev_kit(&paths, &dir).unwrap().as_deref(), Some("0.4.1"));
        assert_eq!(std::fs::read(kit_dir(&paths).join("bin/ntr-recomp")).unwrap(), b"a");
        std::fs::write(&built, "0.4.1 c++").unwrap();
        assert_eq!(sync_dev_kit(&paths, &dir).unwrap(), None);
        std::fs::write(dir.join("bin/ntr-recomp"), "bb").unwrap();
        assert!(sync_dev_kit(&paths, &dir).unwrap().is_some());
        assert_eq!(std::fs::read(kit_dir(&paths).join("bin/ntr-recomp")).unwrap(), b"bb");
        assert!(!built.exists());
        // A folder that is not a kit: refused, the installed one stays.
        let empty = d.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(sync_dev_kit(&paths, &empty).is_err());
        assert_eq!(std::fs::read_to_string(kit_dir(&paths).join("version.txt")).unwrap(), "0.4.1");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn install_kit_and_swap_launcher() {
        let d = std::env::temp_dir().join(format!("ie-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let make = |version: &str| {
            let zip = d.join(format!("kit-{version}.zip"));
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.add_directory("ie-recomp-kit/", o).unwrap();
            z.start_file("ie-recomp-kit/version.txt", o).unwrap();
            z.write_all(version.as_bytes()).unwrap();
            z.start_file("ie-recomp-kit/bin/dsd", o.unix_permissions(0o755)).unwrap();
            z.write_all(b"#!").unwrap();
            z.finish().unwrap();
            zip
        };
        install_kit(&paths, &make("0.2.0")).unwrap();
        assert_eq!(std::fs::read_to_string(kit_dir(&paths).join("version.txt")).unwrap(), "0.2.0");
        install_kit(&paths, &make("0.2.1")).unwrap();
        assert_eq!(std::fs::read_to_string(kit_dir(&paths).join("version.txt")).unwrap(), "0.2.1");
        assert!(kit_dir(&paths).join("bin/dsd").is_file());
        assert!(!paths.local.join("kit.old").exists() && !paths.local.join("kit.new").exists());
        // A .zip without version.txt: the installed kit does not change.
        let bad = d.join("bad.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        z.start_file("other.txt", zip::write::SimpleFileOptions::default()).unwrap();
        z.finish().unwrap();
        assert!(install_kit(&paths, &bad).is_err());
        assert_eq!(std::fs::read_to_string(kit_dir(&paths).join("version.txt")).unwrap(), "0.2.1");

        // Replacing an "exe": the new one takes its place, the old one waits beside it.
        let exe = d.join("ie-recomp.exe");
        std::fs::write(&exe, b"old").unwrap();
        let new = d.join("new.exe");
        std::fs::write(&new, b"new").unwrap();
        swap_exe(&exe, &new).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old_exe(&exe)).unwrap(), b"old");
        assert_eq!(old_exe(&exe), d.join("ie-recomp.exe.old"));
        assert!(!new.exists());
        assert_eq!(sha256_file(&exe).unwrap(), "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn link_header_next_parsing() {
        assert_eq!(
            next_link(r#"<https://api.github.com/repos/a/b/releases?page=2>; rel="next", <https://api.github.com/repos/a/b/releases?page=5>; rel="last""#).as_deref(),
            Some("https://api.github.com/repos/a/b/releases?page=2")
        );
        assert_eq!(
            next_link(r#"<https://api.github.com/repos/a/b/releases?page=1>; rel="prev", <https://api.github.com/repos/a/b/releases?page=3>; rel=next"#).as_deref(),
            Some("https://api.github.com/repos/a/b/releases?page=3")
        );
        assert_eq!(next_link(r#"<https://api.github.com/repos/a/b/releases?page=1>; rel="prev""#), None);
        assert_eq!(next_link(""), None);
    }

    #[test]
    fn releases_pagination_etag_and_page_cap() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let mode = Arc::new(Mutex::new("v1"));
        let hits = Arc::new(Mutex::new(Vec::<(String, Option<String>)>::new()));
        let mode_srv = Arc::clone(&mode);
        let hits_srv = Arc::clone(&hits);
        let base_srv = base.clone();

        let server = std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                    continue;
                }
                let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let mut inm = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("if-none-match") {
                            inm = Some(v.trim().to_string());
                        }
                    }
                }
                if path == "/shutdown" {
                    let mut s = reader.into_inner();
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    break;
                }
                hits_srv.lock().unwrap().push((path.clone(), inm.clone()));
                let cur = *mode_srv.lock().unwrap();
                let (status, headers, body) = match cur {
                    "v1" => match path.as_str() {
                        "/releases?per_page=100" => {
                            if inm.as_deref() == Some(r#"W/"etag-v1""#) {
                                ("304 Not Modified", r#"ETag: W/"etag-v1""#.to_string(), String::new())
                            } else {
                                (
                                    "200 OK",
                                    format!("ETag: W/\"etag-v1\"\r\nLink: <{base_srv}/releases?page=2>; rel=\"next\""),
                                    r#"[{"tag_name":"launcher-v0.1.32","assets":[]},{"tag_name":"launcher-v0.1.99","draft":true,"assets":[]}]"#.to_string(),
                                )
                            }
                        }
                        "/releases?page=2" => (
                            "200 OK",
                            format!("Link: <{base_srv}/releases?page=3>; rel=\"next\""),
                            r#"[{"tag_name":"game-v0.1.63","assets":[]},{"tag_name":"game-v0.1.64","prerelease":true,"assets":[]}]"#.to_string(),
                        ),
                        "/releases?page=3" => (
                            "200 OK",
                            // Off-origin Link must not be followed.
                            r#"Link: <https://evil.example/releases?page=4>; rel="next""#.to_string(),
                            r#"[{"tag_name":"game-v0.1.62","assets":[]}]"#.to_string(),
                        ),
                        _ => ("404 Not Found", String::new(), "[]".to_string()),
                    },
                    "v2" => (
                        "200 OK",
                        r#"ETag: W/"etag-v2""#.to_string(),
                        r#"[{"tag_name":"launcher-v0.1.33","assets":[]}]"#.to_string(),
                    ),
                    "infinite" => {
                        let page: usize = path.rsplit("page=").next().and_then(|s| s.parse().ok()).unwrap_or(1);
                        let next = page + 1;
                        (
                            "200 OK",
                            format!("Link: <{base_srv}/loop?page={next}>; rel=\"next\""),
                            format!(r#"[{{"tag_name":"game-v0.1.{page}","assets":[]}}]"#),
                        )
                    }
                    _ => ("500 Internal Server Error", String::new(), String::new()),
                };
                let mut stream = reader.into_inner();
                let resp = if headers.is_empty() {
                    format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                } else {
                    format!("HTTP/1.1 {status}\r\n{headers}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let http = client().unwrap();
        let allowed = format!("{base}/");
        let mut cache = None;

        // 1. Multi-page fetch (3 pages), filtering drafts & prereleases, ignoring off-origin Link.
        let list = fetch_releases_from(&http, &format!("{base}/releases?per_page=100"), &allowed, &mut cache).unwrap();
        let tags: Vec<&str> = list.iter().map(|r| r.tag_name.as_str()).collect();
        assert_eq!(tags, ["launcher-v0.1.32", "game-v0.1.63", "game-v0.1.62"]);
        assert_eq!(cache.as_ref().map(|c| c.etag.as_str()), Some(r#"W/"etag-v1""#));

        // 2. Conditional request sends If-None-Match and returns cached list on 304 without fetching page 2+.
        hits.lock().unwrap().clear();
        let cached_list = fetch_releases_from(&http, &format!("{base}/releases?per_page=100"), &allowed, &mut cache).unwrap();
        assert_eq!(cached_list.iter().map(|r| r.tag_name.as_str()).collect::<Vec<_>>(), tags);
        let h = hits.lock().unwrap().clone();
        assert_eq!(h, vec![("/releases?per_page=100".to_string(), Some(r#"W/"etag-v1""#.to_string()))]);

        // 3. Updated server response (200 OK with new ETag) replaces cache.
        *mode.lock().unwrap() = "v2";
        let updated = fetch_releases_from(&http, &format!("{base}/releases?per_page=100"), &allowed, &mut cache).unwrap();
        assert_eq!(updated.iter().map(|r| r.tag_name.as_str()).collect::<Vec<_>>(), ["launcher-v0.1.33"]);
        assert_eq!(cache.as_ref().map(|c| c.etag.as_str()), Some(r#"W/"etag-v2""#));

        // 4. Infinite pagination is strictly capped at MAX_RELEASE_PAGES.
        *mode.lock().unwrap() = "infinite";
        hits.lock().unwrap().clear();
        let mut loop_cache = None;
        let capped = fetch_releases_from(&http, &format!("{base}/loop?page=1"), &allowed, &mut loop_cache).unwrap();
        assert_eq!(capped.len(), MAX_RELEASE_PAGES);
        assert_eq!(hits.lock().unwrap().len(), MAX_RELEASE_PAGES);

        let _ = http.get(format!("{base}/shutdown")).send();
        server.join().unwrap();
    }

    #[test]
    fn open_disk_image_checks_exit_status() {
        let img = Path::new("/tmp/IE-Recomp-Launcher-0.1.32-macOS-universal.dmg");
        #[cfg(unix)]
        {
            assert!(open_disk_image_with("true", img).is_ok());
            let err = open_disk_image_with("false", img).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("updates.openImageFailed"), "{err}");
        }
        let err = open_disk_image_with("definitely-not-a-real-binary-ie-recomp", img).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("updates.openImageFailed"), "{err}");
    }

    #[test]
    fn cleanup_removes_stale_dmg_setup_and_tmp_files() {
        let d = std::env::temp_dir().join(format!("ie-cleanup-dmg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths::single(d.clone());
        let dl = paths.downloads();
        std::fs::create_dir_all(&dl).unwrap();

        let stale = [
            "IE-Recomp-Launcher-0.1.31-macOS-universal.dmg",
            "IE-Recomp-Launcher-0.1.30-macOS.dmg",
            "IE-Recomp-Launcher-0.1.31-Windows-x64-Setup.exe",
            "ie-recomp-setup.exe",
            "IE-Recomp-Launcher-0.1.32-Linux-x64-Portable.tmp",
            "partial.part",
        ];
        for name in stale {
            std::fs::write(dl.join(name), b"stale").unwrap();
        }
        // Unrelated user files and non-launcher .dmg files must stay untouched.
        let keep = ["notes.txt", "other-app.dmg"];
        for name in keep {
            std::fs::write(dl.join(name), b"keep").unwrap();
        }

        // Passing a keep name retains the currently downloaded image while removing older ones.
        cleanup_stale_downloads(&dl, Some("IE-Recomp-Launcher-0.1.31-macOS-universal.dmg"));
        assert!(dl.join("IE-Recomp-Launcher-0.1.31-macOS-universal.dmg").is_file());
        assert!(!dl.join("IE-Recomp-Launcher-0.1.30-macOS.dmg").exists());
        assert!(!dl.join("partial.part").exists());

        // Startup cleanup removes all stale installers, .dmg images, and temp files.
        cleanup_old_exe(&paths);
        for name in stale {
            assert!(!dl.join(name).exists(), "{name} should have been removed");
        }
        for name in keep {
            assert!(dl.join(name).is_file(), "{name} should have been kept");
        }

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn staging_cleans_up_tmp_on_failure_and_preserves_existing_files() {
        use std::net::TcpListener;

        let d = std::env::temp_dir().join(format!("ie-staging-clean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();

        // 1. Download staging cleans up `<dest>.tmp` on incomplete transfer and keeps any prior `dest`.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req = [0u8; 512];
                let _ = stream.read(&mut req);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\npart");
            }
        });
        let dest = d.join("IE-Recomp-Launcher-0.1.32-Linux-x64-Portable");
        std::fs::write(&dest, b"existing").unwrap();
        let asset = Asset {
            name: "IE-Recomp-Launcher-0.1.32-Linux-x64-Portable".into(),
            size: 100, // server only sends 4 bytes -> updates.incomplete
            browser_download_url: format!("http://{addr}/bin"),
        };
        let err = download(&asset, &dest, &mut |_| {}).unwrap_err();
        srv.join().unwrap();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("updates.incomplete"), "{err}");
        assert!(!with_suffix(&dest, ".tmp").exists(), "staging .tmp must be cleaned up on failure");
        assert_eq!(std::fs::read(&dest).unwrap(), b"existing");

        // 2. swap_exe failure when `new` does not exist leaves `exe` untouched and leaves no `.tmp`.
        let exe = d.join("ie2-launcher");
        std::fs::write(&exe, b"good-exe").unwrap();
        let err = swap_exe(&exe, &d.join("absent-new")).unwrap_err();
        assert_eq!(crate::error::code_of(&err).as_deref(), Some("updates.placeFailed"), "{err}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"good-exe");
        assert!(!with_suffix(&exe, ".tmp").exists());
        assert!(!old_exe(&exe).exists());

        // 3. write_atomic cleans up `.tmp` when rename target is a directory.
        let dir_target = d.join("target-dir");
        std::fs::create_dir_all(&dir_target).unwrap();
        assert!(write_atomic(&dir_target, b"data").is_err());
        assert!(!with_suffix(&dir_target, ".tmp").exists());

        // 4. install_kit failure on a corrupt zip cleans up `kit.new` and keeps installed `kit/`.
        let paths = Paths::single(d.join("app"));
        std::fs::create_dir_all(kit_dir(&paths)).unwrap();
        std::fs::write(kit_dir(&paths).join("version.txt"), "0.1.63").unwrap();
        let corrupt_zip = d.join("corrupt.zip");
        std::fs::write(&corrupt_zip, b"not-a-zip").unwrap();
        assert!(install_kit(&paths, &corrupt_zip).is_err());
        assert!(!paths.local.join("kit.new").exists());
        assert_eq!(std::fs::read_to_string(kit_dir(&paths).join("version.txt")).unwrap(), "0.1.63");

        let _ = std::fs::remove_dir_all(&d);
    }

    // ---------- the 3DS kit ----------

    fn kit3ds_release(tag: &str, version: &str, systems: &[&str]) -> Release {
        let mut names: Vec<String> = systems.iter().map(|s| format!("ie-recomp-kit-3ds-{version}-{s}.zip")).collect();
        names.push(SUMS.to_string());
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        release(tag, &refs)
    }

    #[test]
    fn kit3ds_tag_series() {
        let r = |t: &str| release(t, &[]);
        assert_eq!(r("game3ds-v0.1.0").kind(), Some(Kind::Kit3ds));
        assert_eq!(r("game3ds-v0.1.0").version(), Some(semver::Version::new(0, 1, 0)));
        assert_eq!(r("game3ds-v1.2.3").version(), Some(semver::Version::new(1, 2, 3)));
        assert_eq!(r("game-v0.1.63").kind(), Some(Kind::Kit));
        assert_eq!(r("game-v0.1.63").version(), Some(semver::Version::new(0, 1, 63)));
        assert_eq!(r("launcher-v0.1.33").kind(), Some(Kind::Launcher));
        // Neither prefix is the start of another.
        for a in Kind::ALL {
            for b in Kind::ALL {
                if a != b {
                    assert!(!a.prefix().starts_with(b.prefix()), "{a:?} / {b:?}");
                }
            }
        }
        assert_eq!(r("game3ds-vX").version(), None);
        assert_eq!(r("3ds-v0.1.0").kind(), None);
        // Each series takes its own latest: a newer 3DS kit never stands for the DS kit, nor the other way round.
        let list = vec![
            r("game-v0.1.63"),
            kit3ds_release("game3ds-v0.2.0", "0.2.0", &["linux-x86_64"]),
            kit3ds_release("game3ds-v0.1.0", "0.1.0", &["linux-x86_64"]),
            r("launcher-v0.1.33"),
            r("game-v0.1.62"),
        ];
        assert_eq!(latest_of(&list, Kind::Kit).unwrap().tag_name, "game-v0.1.63");
        assert_eq!(latest_of(&list, Kind::Kit3ds).unwrap().tag_name, "game3ds-v0.2.0");
        assert_eq!(latest_of(&list, Kind::Launcher).unwrap().tag_name, "launcher-v0.1.33");
        assert!(latest_of(&[r("game-v0.1.63")], Kind::Kit3ds).is_none());
        let mut pre = kit3ds_release("game3ds-v0.3.0", "0.3.0", &["linux-x86_64"]);
        pre.prerelease = true;
        assert!(latest_of(&[pre], Kind::Kit3ds).is_none());
    }

    #[test]
    fn kit3ds_asset_per_system() {
        let rel = kit3ds_release("game3ds-v0.1.0", "0.1.0", &["windows-x86_64", "linux-x86_64", "macos-arm64"]);
        let pick = |os: &str, arch: &str| rel.kit3ds_asset_for(os, arch).map(|a| a.name.clone());
        assert_eq!(pick("windows", "x86_64").as_deref(), Some("ie-recomp-kit-3ds-0.1.0-windows-x86_64.zip"));
        assert_eq!(pick("linux", "x86_64").as_deref(), Some("ie-recomp-kit-3ds-0.1.0-linux-x86_64.zip"));
        assert_eq!(pick("macos", "aarch64").as_deref(), Some("ie-recomp-kit-3ds-0.1.0-macos-arm64.zip"));
        // No kit built for these: nothing rather than another system's.
        assert_eq!(pick("macos", "x86_64"), None);
        assert_eq!(pick("linux", "aarch64"), None);
        assert_eq!(pick("windows", "aarch64"), None);
        assert_eq!(pick("freebsd", "x86_64"), None);
        assert_eq!(pick("linux", "riscv64"), None);
        // A universal macOS kit comes first, on both processors.
        let mac = kit3ds_release("game3ds-v0.1.1", "0.1.1", &["macos-arm64", "macos-universal"]);
        assert_eq!(mac.kit3ds_asset_for("macos", "aarch64").unwrap().name, "ie-recomp-kit-3ds-0.1.1-macos-universal.zip");
        assert_eq!(mac.kit3ds_asset_for("macos", "x86_64").unwrap().name, "ie-recomp-kit-3ds-0.1.1-macos-universal.zip");
        // Linux on ARM, once built (uname writes aarch64).
        let arm = kit3ds_release("game3ds-v0.1.2", "0.1.2", &["linux-aarch64"]);
        assert_eq!(arm.kit3ds_asset_for("linux", "aarch64").unwrap().name, "ie-recomp-kit-3ds-0.1.2-linux-aarch64.zip");
        // The checksums file is the kit's (sha256sums.txt).
        assert_eq!(rel.sums_asset().unwrap().name, SUMS);
        // This computer's own kit.
        let here = match (OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "macos-arm64".to_string(),
            (os, arch) => format!("{os}-{arch}"),
        };
        let mine = kit3ds_release("game3ds-v0.1.0", "0.1.0", &[&here]);
        assert_eq!(mine.kit3ds_asset().unwrap().name, format!("ie-recomp-kit-3ds-0.1.0-{here}.zip"));
    }

    #[test]
    fn kit3ds_never_mixed_with_the_ds_kit() {
        // A DS kit release: no 3DS kit in it, even for a name that looks like one.
        let ds = release("game-v0.1.63", &[SUMS, "ie-recomp-kit-0.1.63-windows.zip", "ie-recomp-kit-0.1.63-linux.zip", "ie-recomp-kit-3ds-0.1.63-linux-x86_64.zip"]);
        for (os, arch) in [("windows", "x86_64"), ("linux", "x86_64"), ("macos", "aarch64")] {
            assert!(ds.kit3ds_asset_for(os, arch).is_none(), "{os}");
        }
        // A 3DS kit release: never taken as a DS kit, nor as the Android add-on, nor as a launcher.
        let tds = release("game3ds-v0.1.0", &[
            SUMS,
            "ie-recomp-kit-3ds-0.1.0-windows-x86_64.zip",
            "ie-recomp-kit-3ds-0.1.0-linux-x86_64.zip",
            "ie-recomp-kit-3ds-0.1.0-linux.zip",
            "ie-recomp-kit-3ds-0.1.0-windows.zip",
            "ie-recomp-kit-3ds-0.1.0-macos.zip",
            "ie-recomp-kit-3ds-0.1.0-android.zip",
        ]);
        assert!(tds.kit_asset().is_none());
        assert!(tds.android_asset().is_none());
        assert!(tds.launcher_asset().is_none());
        // The DS lookups still find the DS kit beside a 3DS-looking name.
        assert_eq!(ds.kit_asset().map(|a| a.name.as_str()), Some(format!("ie-recomp-kit-0.1.63-{OS}.zip")).as_deref().filter(|_| OS != "macos"));
        // A DS kit's name in a 3DS release is not a 3DS kit.
        let wrong = release("game3ds-v0.1.0", &[SUMS, "ie-recomp-kit-0.1.0-linux-x86_64.zip", "IE-Recomp-Game-Kit-0.1.0-Linux-x64.zip"]);
        assert!(wrong.kit3ds_asset_for("linux", "x86_64").is_none());
        // The folders are apart.
        let paths = Paths { data: "d".into(), shots: "s".into(), local: PathBuf::from("local"), single: false };
        assert_ne!(kit_dir(&paths), kit3ds_dir(&paths));
        assert_eq!(kit3ds_dir(&paths), PathBuf::from("local").join("kit-3ds"));
    }

    #[test]
    fn kit3ds_status_offers_the_download_only_when_missing_and_published() {
        let here = match (OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "macos-arm64".to_string(),
            (os, arch) => format!("{os}-{arch}"),
        };
        let published = || Ok(vec![release("game-v0.1.63", &[]), kit3ds_release("game3ds-v0.1.0", "0.1.0", &[&here])]);
        // Installed, or given by IE_3DS_KIT_DIR / a catalog: GitHub is not asked.
        let st = kit3ds_status_of(Some("0.1.0".into()), false, || panic!("asked GitHub"));
        assert_eq!(st, Kit3dsStatus { current: Some("0.1.0".into()), ..Kit3dsStatus::default() });
        let st = kit3ds_status_of(None, true, || panic!("asked GitHub"));
        assert!(!st.offer && st.latest.is_none());
        // Missing and published for this system: offered.
        let st = kit3ds_status_of(None, false, published);
        assert_eq!((st.latest.as_deref(), st.offer), (Some("0.1.0"), true));
        // Only DS kits, or a 3DS kit for another system: nothing to offer.
        let st = kit3ds_status_of(None, false, || Ok(vec![release("game-v0.1.63", &[SUMS, "ie-recomp-kit-0.1.63-linux.zip"])]));
        assert_eq!((st.latest, st.offer), (None, false));
        let st = kit3ds_status_of(None, false, || Ok(vec![kit3ds_release("game3ds-v0.1.0", "0.1.0", &["haiku-sparc"])]));
        assert_eq!((st.latest, st.offer), (None, false));
        // Offline: said, nothing offered.
        let st = kit3ds_status_of(None, false, || Err("offline".into()));
        assert_eq!((st.offer, st.error.as_deref()), (false, Some("offline")));
    }

    #[test]
    fn install_kit3ds_into_its_own_folder() {
        let d = std::env::temp_dir().join(format!("ie-update-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let exe = if cfg!(windows) { ".exe" } else { "" };
        // As tools/kit.py writes it: one folder named after the .zip.
        let make = |version: &str, whole: bool| {
            let zip = d.join(format!("ie-recomp-kit-3ds-{version}-linux-x86_64.zip"));
            let top = "ie-recomp-kit-3ds-linux-x86_64";
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            let mut files = vec![
                "version.txt".to_string(),
                format!("bin/clockwork{exe}"),
                format!("bin/ctrx{exe}"),
                format!("bin/recomp{exe}"),
                "sdk/recomp.h".into(),
                "sdk/recomp_module.h".into(),
                "sdk/module.c".into(),
            ];
            if whole {
                files.push("sdk/arm_ops.c".into());
            }
            for f in files {
                z.start_file(format!("{top}/{f}"), o.unix_permissions(0o755)).unwrap();
                z.write_all(if f == "version.txt" { version.as_bytes() } else { b"x" }).unwrap();
            }
            z.finish().unwrap();
            zip
        };
        install_kit3ds(&paths, &make("0.1.0", true)).unwrap();
        let kit = kit3ds_dir(&paths);
        let sdk = crate::prepare_3ds::Sdk3ds::open(kit.clone()).expect("a whole 3DS kit");
        assert_eq!(sdk.version, "0.1.0");
        assert!(!kit_dir(&paths).exists(), "the DS kit's folder is left alone");
        install_kit3ds(&paths, &make("0.1.1", true)).unwrap();
        assert_eq!(crate::prepare_3ds::Sdk3ds::open(kit.clone()).unwrap().version, "0.1.1");
        assert!(!paths.local.join("kit-3ds.new").exists() && !paths.local.join("kit-3ds.old").exists());
        // A kit missing a file, or a DS kit: refused, the installed one stays.
        assert!(install_kit3ds(&paths, &make("0.1.2", false)).is_err());
        let ds = d.join("ds.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&ds).unwrap());
        z.start_file("ie-recomp-kit/version.txt", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"0.1.63").unwrap();
        z.finish().unwrap();
        assert!(install_kit3ds(&paths, &ds).is_err());
        assert_eq!(crate::prepare_3ds::Sdk3ds::open(kit).unwrap().version, "0.1.1");
        assert!(!paths.local.join("kit-3ds.new").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
