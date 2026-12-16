//! Android game modules (`.iemod`, roadmap 2.7.e, decision 0010; engine `docs/development/ANDROID.md`):
//! built on the player's PC from their own prepared game, then imported into the single signed
//! IE Recomp Android host app (`io.github.nassct.ierecomp`).
//!
//! Nothing of the game is ever downloaded: the game's code is generated here from the player's
//! cartridge (as for the PC game), compiled for Android's ARM64 as a host-loaded dynamic library
//! (`lib<stem>.so`, `-DNTR_ANDROID_MODULE=1`) with Android's NDK, and packaged with its data
//! package (`game/<module_id>.pak`), achievements and SHA-256 manifest (`module.json`, ABI v1,
//! `host_only: true`) into `<stem>.iemod`. Standalone per-game APKs are not produced (decision 0010).
//!
//! In the local folder:
//!
//! ```text
//! android/kit/       the kit's Android add-on (ie-recomp-kit-<version>-android.zip):
//!                    android/sdl3/ (headers, libSDL3.so), android/ndk.txt, android/ndk-license.txt
//! android/ndk/       the NDK, downloaded once the player has accepted its licence (only the
//!                    ARM64 compiler and libraries are unpacked)
//! android/accepted   the NDK licence the player accepted: its revision and the SHA-256 of its text
//! android/build/     the work in progress (erased at the end)
//! ```
//!
//! The `.iemod` archive goes to `android/` in the data folder (`<stem>.iemod`), alongside the
//! PC's signing key and certificate (`signing-key.txt`, `signing.crt`) used to compute the
//! module's `signer_fingerprint` and manifest signature.
//!
//! The NDK's licence is the player's to accept: the launcher shows its text and downloads nothing
//! of the NDK before the player has said yes (`accept_licence`).

use crate::apk;
use crate::error::fail;
use crate::paths::Paths;
use crate::prepare::{self, compile_jobs, go_on, log, read, run_or_cancel, s, step, value, Report, Sdk, Stop};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::DerSignature;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const ABI: &str = "arm64-v8a";
pub const MODULE_FORMAT_VERSION: u32 = 1;
pub const MODULE_ABI_VERSION: u32 = 1;
pub const DEFAULT_SDL3_VERSION: &str = "3.4.18";
pub const MANIFEST_FILE_NAME: &str = "module.json";
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const MAX_BUNDLE_ENTRIES: usize = 1024;
const MAX_BUNDLE_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB uncompressed budget
const ELF_MAGIC: [u8; 4] = [0x7F, b'E', b'L', b'F'];
const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
/// The NDK's prebuilt compiler folder for this PC.
const NDK_HOST: &str = if cfg!(windows) { "windows-x86_64" } else if cfg!(target_os = "macos") { "darwin-x86_64" } else { "linux-x86_64" };
/// Development: an unpacked add-on used in place (like `IE_SDK_DIR` for the kit).
pub const DEV_ADDON_VAR: &str = "IE_RECOMP_ANDROID_KIT";

pub fn root(paths: &Paths) -> PathBuf {
    paths.local.join("android")
}

/// The add-on: `IE_RECOMP_ANDROID_KIT`, or the downloaded one.
pub fn addon_dir(paths: &Paths) -> PathBuf {
    std::env::var_os(DEV_ADDON_VAR).map(PathBuf::from).unwrap_or_else(|| root(paths).join("kit"))
}

/// Where the `.iemod` game modules, signing key and certificate go (the player's data folder).
pub fn output_dir(paths: &Paths) -> PathBuf {
    paths.data.join("android")
}

/// The NDK of the add-on (`ndk.txt`): revision, folder, Android API level, SDL3 version, and this PC's archive.
#[derive(Debug, Clone, PartialEq)]
pub struct Ndk {
    pub revision: String,
    pub dir: String,
    pub api: u32,
    pub sdl3: String,
    pub url: String,
    pub size: u64,
    pub sha1: String,
}

impl Ndk {
    pub fn parse(text: &str, host: &str) -> Option<Ndk> {
        let archive = value(text, host);
        let mut parts = archive.split_whitespace();
        let (url, size, sha1) = (parts.next()?.to_string(), parts.next()?.parse().ok()?, parts.next()?.to_ascii_lowercase());
        let api = value(text, "api").parse().ok()?;
        let (revision, dir) = (value(text, "revision"), value(text, "dir"));
        if revision.is_empty() || dir.is_empty() || dir.contains(['/', '\\']) || !url.starts_with("https://") {
            return None;
        }
        let sdl3 = Some(value(text, "sdl3")).filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_SDL3_VERSION.to_string());
        Some(Ndk { revision, dir, api, sdl3, url, size, sha1 })
    }

    fn of(paths: &Paths) -> Option<Ndk> {
        let text = read(&addon(paths).join("ndk.txt"));
        let text = if text.is_empty() { read(&addon_dir(paths).join("ndk.txt")) } else { text };
        Ndk::parse(&text, crate::updates::OS)
    }

    /// The prebuilt toolchain once unpacked.
    fn toolchain(&self, paths: &Paths) -> PathBuf {
        root(paths).join("ndk").join(&self.dir).join("toolchains").join("llvm").join("prebuilt").join(NDK_HOST)
    }

    fn cxx(&self, paths: &Paths) -> PathBuf {
        self.toolchain(paths).join("bin").join(format!("clang++{EXE}"))
    }

    fn installed(&self, paths: &Paths) -> bool {
        self.cxx(paths).is_file() && read(&root(paths).join("ndk").join("ok")) == self.revision
    }
}

/// What the Android page shows.
#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The game is prepared (its code modules are on this PC): the `.iemod` module can be built.
    pub game_ready: bool,
    /// The add-on of the installed kit is here.
    pub addon: bool,
    /// The NDK's licence text was accepted, and the NDK is unpacked.
    pub accepted: bool,
    pub ndk_installed: bool,
    /// The NDK archive's size, for the page (bytes).
    pub ndk_size: u64,
    /// The last `.iemod` module built for the active version, if it is still there.
    pub module: Option<String>,
    pub running: bool,
}

fn addon_matches(paths: &Paths, sdk: &Sdk) -> bool {
    let dir = addon_dir(paths);
    if std::env::var_os(DEV_ADDON_VAR).is_some() {
        return true;
    }
    let a = addon(paths);
    read(&dir.join("version.txt")) == sdk.version && a.join("ndk.txt").is_file() && a.join("sdl3").join("lib").join("libSDL3.so").is_file()
}

/// Inside the add-on: its `android/` folder.
fn addon(paths: &Paths) -> PathBuf {
    addon_dir(paths).join("android")
}

fn licence_text(paths: &Paths) -> String {
    std::fs::read_to_string(addon(paths).join("ndk-license.txt")).unwrap_or_default()
}

fn licence_stamp(ndk: &Ndk, text: &str) -> String {
    let hash = sha256_bytes(text.as_bytes());
    format!("{} {hash}", ndk.revision)
}

fn accepted(paths: &Paths) -> bool {
    let Some(ndk) = Ndk::of(paths) else { return false };
    let text = licence_text(paths);
    !text.trim().is_empty() && read(&root(paths).join("accepted")) == licence_stamp(&ndk, &text)
}

/// Destination path of the `.iemod` game module (`<data>/android/<stem>.iemod`).
pub fn module_path(paths: &Paths, v: &crate::cartridge::Version) -> PathBuf {
    output_dir(paths).join(format!("{}.iemod", v.stem))
}

pub fn status(paths: &Paths, sdk: Option<&Sdk>, running: bool) -> Status {
    let v = crate::game::version();
    let sdk = sdk.map(|k| k.for_version(v));
    let ndk = sdk.as_ref().filter(|k| addon_matches(paths, k)).and_then(|_| Ndk::of(paths));
    let module = module_path(paths, v);
    Status {
        game_ready: sdk.as_ref().is_some_and(|k| k.supports(v) && k.has_modules(paths)) && prepare::pak(paths, v).is_file(),
        addon: ndk.is_some(),
        accepted: accepted(paths),
        ndk_installed: ndk.as_ref().is_some_and(|n| n.installed(paths)),
        ndk_size: ndk.as_ref().map(|n| n.size).unwrap_or(0),
        module: module.is_file().then(|| s(&module)),
        running,
    }
}

/// The add-on of the installed kit: downloaded from the same release when absent or older.
fn ensure_addon(paths: &Paths, sdk: &Sdk, report: Report) -> Result<(), String> {
    if addon_matches(paths, sdk) {
        return Ok(());
    }
    step(report, "addon", -1.0);
    let releases = crate::updates::releases()?;
    let rel = releases
        .iter()
        .find(|r| r.kind() == Some(crate::updates::Kind::Kit) && r.version().map(|v| v.to_string()) == Some(sdk.version.clone()))
        .ok_or_else(|| fail("android.noAddon").with("version", &sdk.version))?;
    let asset = rel.android_asset().ok_or_else(|| fail("android.noAddon").with("version", &sdk.version))?.clone();
    let zip = paths.downloads().join(&asset.name);
    crate::updates::fetch_checked(rel, &asset, &zip, &mut |p| step(report, "addon", p))?;
    let fresh = root(paths).join("kit.new");
    let _ = std::fs::remove_dir_all(&fresh);
    unzip(&zip, &fresh, &|_| true, &AtomicBool::new(false)).map_err(|e| fail("android.addonUnreadable").detail(e))?;
    let _ = std::fs::remove_file(&zip);
    // The archive's single top folder (ie-recomp-kit/) becomes kit/.
    let top = std::fs::read_dir(&fresh).ok().and_then(|mut d| d.next()).and_then(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("android").is_dir());
    let from = top.unwrap_or_else(|| fresh.clone());
    let kit = root(paths).join("kit");
    let _ = std::fs::remove_dir_all(&kit);
    std::fs::rename(&from, &kit).map_err(|e| fail("android.addonUnreadable").detail(e))?;
    let _ = std::fs::remove_dir_all(&fresh);
    if addon_matches(paths, sdk) { Ok(()) } else { Err(fail("android.addonUnreadable").detail("version.txt").into()) }
}

/// The licence the player must accept before the NDK is downloaded: the add-on comes first if
/// needed (it holds the text). Returns its text.
pub fn licence(paths: &Paths, sdk: &Sdk) -> Result<String, String> {
    let sdk = sdk.for_version(crate::game::version());
    ensure_addon(paths, &sdk, &|_| {})?;
    let text = licence_text(paths);
    if text.trim().is_empty() {
        return Err(fail("android.addonUnreadable").detail("ndk-license.txt").into());
    }
    Ok(text)
}

/// The player accepted the NDK's licence shown to them (the text of this add-on).
pub fn accept_licence(paths: &Paths) -> Result<(), String> {
    let ndk = Ndk::of(paths).ok_or(fail("android.addonUnreadable").detail("ndk.txt"))?;
    let text = licence_text(paths);
    if text.trim().is_empty() {
        return Err(fail("android.addonUnreadable").detail("ndk-license.txt").into());
    }
    std::fs::create_dir_all(root(paths)).map_err(|e| e.to_string())?;
    std::fs::write(root(paths).join("accepted"), licence_stamp(&ndk, &text)).map_err(|e| e.to_string())
}

/// The NDK paths kept when unpacking: the prebuilt compiler of this PC (without its Python), the
/// ARM64 libraries of its sysroot, and the licence notices.
fn keep_ndk_entry(name: &str, dir: &str) -> bool {
    let Some(rest) = name.strip_prefix(&format!("{dir}/")) else { return false };
    if rest == "source.properties" || rest.starts_with("NOTICE") {
        return true;
    }
    let Some(tc) = rest.strip_prefix(&format!("toolchains/llvm/prebuilt/{NDK_HOST}/")) else { return false };
    if tc.starts_with("python3/") || tc.starts_with("lib/python3") || tc.contains("/python3.") {
        return false;
    }
    if let Some(lib) = tc.strip_prefix("sysroot/usr/lib/") {
        return lib.starts_with("aarch64-linux-android/") || !lib.contains('/');
    }
    // The compiler's runtime libraries of the other Android targets (sanitizers...).
    if tc.contains("/lib/linux/") && !tc.contains("aarch64") && tc.contains("libclang_rt") {
        return false;
    }
    true
}

/// `target` of a symlink at `rel` (inside the unpack folder) stays lexically within that folder.
fn safe_symlink_target(rel: &Path, target: &str) -> bool {
    if target.is_empty() || target.contains('\0') || target.starts_with('/') || target.starts_with('\\') {
        return false;
    }
    let mut depth: usize = rel
        .parent()
        .into_iter()
        .flat_map(|p| p.components())
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    for c in Path::new(target).components() {
        match c {
            std::path::Component::Prefix(_) | std::path::Component::RootDir => return false,
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            std::path::Component::Normal(_) => depth += 1,
        }
    }
    true
}

/// Unpacks `zip` into `to`, the entries `keep` accepts; symbolic links are made again (the
/// Linux and macOS NDKs have some). Stops at `cancel`.
fn unzip(zip: &Path, to: &Path, keep: &dyn Fn(&str) -> bool, cancel: &AtomicBool) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        if cancel.load(Ordering::SeqCst) {
            return Err(prepare::cancelled());
        }
        let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else { continue };
        if !keep(&f.name().replace('\\', "/")) {
            continue;
        }
        let out = to.join(&rel);
        // Never traverse through an existing symlink ancestor inside `to`.
        let mut cur = to.to_path_buf();
        if let Some(parent) = rel.parent() {
            for c in parent.components() {
                cur.push(c);
                if cur.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
                    return Err(format!("unsafe symlink ancestor in archive: {}", rel.display()));
                }
            }
        }
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mode = f.unix_mode().unwrap_or(0);
        if mode & 0o170000 == 0o120000 {
            let mut target = String::new();
            f.take(4096).read_to_string(&mut target).map_err(|e| e.to_string())?;
            if !safe_symlink_target(&rel, &target) {
                return Err(format!("unsafe symlink in archive: {} -> {target}", rel.display()));
            }
            #[cfg(unix)]
            {
                let _ = std::fs::remove_file(&out);
                std::os::unix::fs::symlink(&target, &out).map_err(|e| e.to_string())?;
            }
            // Windows' NDK has no links (and Windows would need rights to make them).
            continue;
        }
        if out.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
            let _ = std::fs::remove_file(&out);
        }
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut w).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if mode != 0 {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o0777));
        }
    }
    Ok(())
}

/// Downloads `url` (`size` bytes) to `dest`, reporting `step`; stops at `cancel`.
fn download(url: &str, size: u64, dest: &Path, report: Report, name: &'static str, cancel: &AtomicBool) -> Result<(), String> {
    let mut r = crate::updates::client()?.get(url).timeout(std::time::Duration::from_secs(3600)).send().map_err(crate::updates::net_error)?;
    if !r.status().is_success() {
        return Err(crate::updates::http_error(r.status()));
    }
    let part = dest.with_extension("part");
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut got = 0u64;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if cancel.load(Ordering::SeqCst) {
            drop(out);
            let _ = std::fs::remove_file(&part);
            return Err(prepare::cancelled());
        }
        let n = r.read(&mut buf).map_err(|e| fail("updates.interrupted").detail(e))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        step(report, name, (got as f64 / size.max(1) as f64).min(1.0));
    }
    drop(out);
    if got != size {
        let _ = std::fs::remove_file(&part);
        return Err(fail("updates.incomplete").with("got", got).with("size", size).into());
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

fn sha1_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = sha1_smol::Sha1::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.digest().to_string())
}

fn sha256_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_and_head_limited(mut r: impl Read, max_bytes: u64) -> Result<(String, Vec<u8>), String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut head = Vec::with_capacity(4);
    let mut total = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n as u64).ok_or_else(|| "module bundle exceeds uncompressed size limit".to_string())?;
        if total > max_bytes {
            return Err("module bundle exceeds uncompressed size limit".into());
        }
        if head.len() < 4 {
            let need = (4 - head.len()).min(n);
            head.extend_from_slice(&buf[..need]);
        }
        h.update(&buf[..n]);
    }
    Ok((h.finalize().iter().map(|b| format!("{b:02x}")).collect(), head))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (digest, _) = sha256_and_head_limited(f, MAX_BUNDLE_BYTES)?;
    Ok(digest)
}

fn verify_elf_magic_file(path: &Path) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut magic = [0u8; 4];
    let mut got = 0;
    while got < 4 {
        let n = f.read(&mut magic[got..]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        got += n;
    }
    if got != 4 || magic != ELF_MAGIC {
        return Err(format!("module library is not a valid ELF shared object: {}", path.display()));
    }
    Ok(())
}

/// The NDK, downloaded (checked by size and SHA-1, as Android's repository lists it) and unpacked
/// once; only after the player has accepted its licence.
fn ensure_ndk(paths: &Paths, ndk: &Ndk, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    if ndk.installed(paths) {
        return Ok(());
    }
    if !accepted(paths) {
        return Err(fail("android.licenceNotAccepted").into());
    }
    let dir = root(paths).join("ndk");
    let zip = root(paths).join("ndk.zip");
    std::fs::create_dir_all(root(paths)).map_err(|e| e.to_string())?;
    if !zip.is_file() || zip.metadata().map(|m| m.len()).unwrap_or(0) != ndk.size {
        download(&ndk.url, ndk.size, &zip, report, "ndkDownload", cancel).map_err(|e| {
            if prepare::is_cancelled(&e) { e } else { String::from(fail("android.ndkDownloadFailed").detail(e)) }
        })?;
    }
    step(report, "ndkVerify", -1.0);
    if sha1_file(&zip)? != ndk.sha1 {
        let _ = std::fs::remove_file(&zip);
        return Err(fail("android.ndkDamaged").into());
    }
    go_on(cancel)?;
    step(report, "ndkExtract", -1.0);
    let _ = std::fs::remove_dir_all(&dir);
    unzip(&zip, &dir, &|n| keep_ndk_entry(n, &ndk.dir), cancel).map_err(|e| {
        let _ = std::fs::remove_dir_all(&dir);
        if prepare::is_cancelled(&e) { e } else { String::from(fail("android.ndkExtractFailed").detail(e)) }
    })?;
    if !ndk.cxx(paths).is_file() {
        return Err(fail("android.ndkExtractFailed").detail("clang++").into());
    }
    std::fs::write(dir.join("ok"), &ndk.revision).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&zip);
    Ok(())
}

/// Writes a secret file with owner-only permissions (0600 on Unix), failing if it already exists.
fn write_private(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path).map_err(|e| e.to_string())?;
    f.write_all(data).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// The PC signing key and its certificate, made the first time and kept.
fn signing(paths: &Paths) -> Result<(p256::ecdsa::SigningKey, Vec<u8>), String> {
    let dir = output_dir(paths);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (key_file, cert_file) = (dir.join("signing-key.txt"), dir.join("signing.crt"));
    let key = match std::fs::read_to_string(&key_file) {
        Ok(raw) => {
            let hex = raw.trim();
            if !hex.is_ascii() || hex.len() != 64 {
                return Err(fail("android.badKey").detail("expected 64 hex characters").into());
            }
            let bytes: Vec<u8> = (0..32)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
                .collect::<Result<_, _>>()
                .map_err(|e| fail("android.badKey").detail(e))?;
            p256::ecdsa::SigningKey::from_slice(&bytes).map_err(|e| fail("android.badKey").detail(e))?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let key = apk::new_key();
            let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
            write_private(&key_file, format!("{hex}\n").as_bytes())?;
            let _ = std::fs::remove_file(&cert_file);
            key
        }
        Err(e) => return Err(fail("android.badKey").detail(e).into()),
    };
    let cert = match std::fs::read(&cert_file) {
        Ok(c) if !c.is_empty() => c,
        _ => {
            let c = apk::certificate(&key, "IE Recomp player")?;
            std::fs::write(&cert_file, &c).map_err(|e| e.to_string())?;
            c
        }
    };
    Ok((key, cert))
}

// ---------- Decision 0010 .iemod dynamic game module schema & packaging ----------

/// Schema of `module.json` inside a `.iemod` archive (must match `runtime/include/ntr/module_loader.h`,
/// `runtime/src/module_loader.cpp`, `tools/android.py`, and Android `ModuleManifest.java`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub format_version: u32,
    pub abi_version: u32,
    pub host_only: bool,
    pub engine_version: String,
    #[serde(default)]
    pub sdl_version: String,
    pub abi: String,
    pub module_id: String,
    pub game_id: String,
    pub game_code: String,
    pub region: String,
    pub languages: Vec<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subtitle: String,
    pub library: String,
    pub library_sha256: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pak: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pak_sha256: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub achievements: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signer_fingerprint: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signature: String,
}

/// Inputs used to construct a validated [`ModuleManifest`].
pub struct ModuleSpec<'a> {
    pub engine_version: &'a str,
    pub sdl_version: &'a str,
    pub abi: &'a str,
    pub module_id: &'a str,
    pub game_id: &'a str,
    pub lib_stem: &'a str,
    pub game_code: &'a str,
    pub region: &'a str,
    pub languages: Vec<String>,
    pub title: &'a str,
    pub subtitle: &'a str,
}

pub fn is_safe_module_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn is_safe_relative_path(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.ends_with('/') {
        return false;
    }
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains(['\\', ':', '\0']) {
            return false;
        }
    }
    true
}

pub fn is_valid_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn has_library_filename(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.len() >= 7 && name.starts_with("lib") && name.ends_with(".so")
}

/// Validates every field of `m` against the Decision 0010 / ABI v1 contract.
pub fn validate_manifest(m: &ModuleManifest, expected_engine_version: Option<&str>, expected_abi: Option<&str>) -> Result<(), String> {
    if m.format_version != MODULE_FORMAT_VERSION {
        return Err(format!("unsupported module format_version {}", m.format_version));
    }
    if m.abi_version != MODULE_ABI_VERSION {
        return Err(format!("incompatible module abi_version {} (host expects {MODULE_ABI_VERSION})", m.abi_version));
    }
    if !m.host_only {
        return Err("module must set host_only=true (standalone execution is disabled)".into());
    }
    if m.engine_version.is_empty() {
        return Err("module.json: engine_version is empty".into());
    }
    if let Some(want) = expected_engine_version.filter(|w| !w.is_empty()) {
        if m.engine_version != want {
            return Err(format!("module built for engine {}, expected {want}", m.engine_version));
        }
    }
    if m.abi.is_empty() {
        return Err("module.json: abi is empty".into());
    }
    if let Some(want) = expected_abi.filter(|w| !w.is_empty()) {
        if m.abi != want {
            return Err(format!("module ABI {} does not match {want}", m.abi));
        }
    }
    if !is_safe_module_id(&m.module_id) {
        return Err("module.json: invalid module_id".into());
    }
    if !is_safe_module_id(&m.game_id) {
        return Err("module.json: invalid game_id".into());
    }
    if m.game_code.len() != 4 || !m.game_code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        return Err("module.json: game_code must be 4 uppercase alphanumeric characters".into());
    }
    if m.region.is_empty() || m.languages.is_empty() || m.languages.iter().any(|l| l.is_empty()) || m.title.is_empty() {
        return Err("module.json: region, languages and title are required".into());
    }
    if !is_safe_relative_path(&m.library) || !has_library_filename(&m.library) {
        return Err(format!("module.json: invalid library path: {}", m.library));
    }
    if !is_valid_sha256_hex(&m.library_sha256) {
        return Err("module.json: invalid library_sha256".into());
    }
    if !m.pak.is_empty() {
        if !is_safe_relative_path(&m.pak) {
            return Err(format!("module.json: invalid pak path: {}", m.pak));
        }
        if !is_valid_sha256_hex(&m.pak_sha256) {
            return Err("module.json: invalid pak_sha256".into());
        }
    }
    if !m.achievements.is_empty() && !is_safe_relative_path(&m.achievements) {
        return Err(format!("module.json: invalid achievements path: {}", m.achievements));
    }
    if !m.signer_fingerprint.is_empty() && !is_valid_sha256_hex(&m.signer_fingerprint) {
        return Err("module.json: invalid signer_fingerprint".into());
    }
    Ok(())
}

/// Canonical payload signed by the player's PC ECDSA P-256 key.
fn manifest_signing_payload(m: &ModuleManifest) -> String {
    format!(
        "ie-recomp-module-v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
        m.module_id, m.game_id, m.game_code, m.engine_version, m.abi, m.library_sha256, m.pak_sha256
    )
}

/// Attaches the PC certificate SHA-256 fingerprint and ECDSA P-256 signature to `m`.
pub fn sign_manifest(key: &p256::ecdsa::SigningKey, cert_der: &[u8], m: &mut ModuleManifest) {
    m.signer_fingerprint = sha256_bytes(cert_der);
    let sig: DerSignature = key.sign(manifest_signing_payload(m).as_bytes());
    m.signature = sig.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
}

/// Builds a validated `module.json` descriptor from the built shared library, `.pak`, and achievements dir.
pub fn build_module_manifest(spec: &ModuleSpec<'_>, lib: &Path, pak: &Path, achievements: &Path) -> Result<ModuleManifest, String> {
    if !lib.is_file() {
        return Err(format!("module library is absent: {}", lib.display()));
    }
    verify_elf_magic_file(lib)?;
    if !pak.is_file() {
        return Err(format!("data package is absent: {}", pak.display()));
    }
    let languages = if spec.languages.is_empty() { vec!["en".to_string()] } else { spec.languages.clone() };
    let has_achievements = achievements.join("achievements.json").is_file();
    let manifest = ModuleManifest {
        format_version: MODULE_FORMAT_VERSION,
        abi_version: MODULE_ABI_VERSION,
        host_only: true,
        engine_version: spec.engine_version.to_string(),
        sdl_version: spec.sdl_version.to_string(),
        abi: spec.abi.to_string(),
        module_id: spec.module_id.to_string(),
        game_id: spec.game_id.to_string(),
        game_code: spec.game_code.to_string(),
        region: spec.region.to_string(),
        languages,
        title: spec.title.to_string(),
        subtitle: spec.subtitle.to_string(),
        library: format!("lib/{}/lib{}.so", spec.abi, spec.lib_stem),
        library_sha256: sha256_file(lib)?,
        pak: format!("game/{}.pak", spec.module_id),
        pak_sha256: sha256_file(pak)?,
        achievements: if has_achievements { "game/achievements/achievements.json".to_string() } else { String::new() },
        signer_fingerprint: String::new(),
        signature: String::new(),
    };
    validate_manifest(&manifest, Some(spec.engine_version), Some(spec.abi))?;
    Ok(manifest)
}

/// Optional metadata (`region`, `subtitle`, `title`) from the kit's `dumps.json` for `code`, if present.
fn dump_meta_from_kit(sdk: &Sdk, code: &str) -> (Option<String>, String, Option<String>) {
    let raw = std::fs::read_to_string(sdk.files.join("dumps.json")).unwrap_or_default();
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else { return (None, String::new(), None) };
    let entry = json["dumps"].as_array().and_then(|arr| arr.iter().find(|d| d["game_code"].as_str() == Some(code)));
    let region = entry.and_then(|d| d["region"].as_str()).filter(|s| !s.is_empty()).map(String::from);
    let subtitle = entry
        .and_then(|d| d.get("subtitle").and_then(|s| s.as_str()))
        .or_else(|| json["subtitle"].as_str())
        .unwrap_or_default()
        .to_string();
    let title = entry.and_then(|d| d["title"].as_str()).or_else(|| json["title"].as_str()).filter(|s| !s.is_empty()).map(String::from);
    (region, subtitle, title)
}

/// Packages a Decision 0010 `.iemod` game module archive (ZIP) containing `module.json`,
/// `lib/<abi>/lib<stem>.so` (stored), `game/<module_id>.pak` (stored), and optional achievements (deflated).
pub fn package_module(out: &Path, manifest: &ModuleManifest, lib: &Path, pak: &Path, achievements: &Path) -> Result<(), String> {
    validate_manifest(manifest, None, None)?;
    if manifest.pak.is_empty() {
        return Err("module.json must specify a data package (pak)".into());
    }
    if !lib.is_file() {
        return Err(format!("module library is absent: {}", lib.display()));
    }
    verify_elf_magic_file(lib)?;
    if !pak.is_file() {
        return Err(format!("data package is absent: {}", pak.display()));
    }
    if sha256_file(lib)? != manifest.library_sha256.to_ascii_lowercase() {
        return Err("library SHA-256 does not match manifest".into());
    }
    if sha256_file(pak)? != manifest.pak_sha256.to_ascii_lowercase() {
        return Err("data package SHA-256 does not match manifest".into());
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    let json = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())? + "\n";
    z.start_file(MANIFEST_FILE_NAME, deflated).map_err(|e| e.to_string())?;
    z.write_all(json.as_bytes()).map_err(|e| e.to_string())?;

    z.start_file(&manifest.library, stored).map_err(|e| e.to_string())?;
    std::io::copy(&mut std::fs::File::open(lib).map_err(|e| e.to_string())?, &mut z).map_err(|e| e.to_string())?;

    z.start_file(&manifest.pak, stored).map_err(|e| e.to_string())?;
    std::io::copy(&mut std::fs::File::open(pak).map_err(|e| e.to_string())?, &mut z).map_err(|e| e.to_string())?;

    if !manifest.achievements.is_empty() && achievements.join("achievements.json").is_file() {
        let mut files = Vec::new();
        collect(achievements, achievements, &mut files);
        files.sort();
        for (rel, path) in files {
            let entry_name = format!("game/achievements/{rel}");
            if !is_safe_relative_path(&entry_name) {
                return Err(format!("unsafe achievements path: {entry_name}"));
            }
            z.start_file(&entry_name, deflated).map_err(|e| e.to_string())?;
            std::io::copy(&mut std::fs::File::open(&path).map_err(|e| e.to_string())?, &mut z).map_err(|e| e.to_string())?;
        }
    }

    let mut buf = z.finish().map_err(|e| e.to_string())?;
    buf.flush().map_err(|e| e.to_string())
}

/// Rejects ZIPs whose End-of-Central-Directory entry count exceeds `MAX_BUNDLE_ENTRIES` or differs
/// from `zip::ZipArchive::len()` (which silently collapses duplicate filenames in its `IndexMap`).
fn check_cd_entry_count(file: &mut std::fs::File, parsed_len: usize) -> Result<(), String> {
    use std::io::{Seek, SeekFrom};
    let file_len = file.metadata().map_err(|e| e.to_string())?.len();
    let tail_len = file_len.min(22 + 65535) as usize;
    if tail_len < 22 {
        return Err("invalid zip archive".into());
    }
    file.seek(SeekFrom::End(-(tail_len as i64))).map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail).map_err(|e| e.to_string())?;
    for from_end in 22..=tail_len {
        let pos = tail_len - from_end;
        if tail[pos..pos + 4] == [0x50, 0x4B, 0x05, 0x06] {
            let comment_len = u16::from_le_bytes([tail[pos + 20], tail[pos + 21]]) as usize;
            if 22 + comment_len == from_end {
                let cd_entries = u16::from_le_bytes([tail[pos + 10], tail[pos + 11]]) as usize;
                if cd_entries != 0xFFFF {
                    if cd_entries > MAX_BUNDLE_ENTRIES {
                        return Err("module bundle exceeds entry count limit".into());
                    }
                    if cd_entries != parsed_len {
                        return Err("duplicate entry in module bundle".into());
                    }
                }
                break;
            }
        }
    }
    Ok(())
}

/// Verifies a `.iemod` archive's path safety, `module.json` schema, ABI version, `host_only` flag,
/// required entries, and SHA-256 digests of the library and data package.
pub fn verify_module(bundle: &Path, expected_engine_version: Option<&str>, expected_abi: Option<&str>) -> Result<ModuleManifest, String> {
    let f = std::fs::File::open(bundle).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    if z.len() > MAX_BUNDLE_ENTRIES {
        return Err("module bundle exceeds entry count limit".into());
    }
    {
        let mut raw_f = std::fs::File::open(bundle).map_err(|e| e.to_string())?;
        check_cd_entry_count(&mut raw_f, z.len())?;
    }
    let mut names = std::collections::BTreeSet::new();
    let mut total_declared_bytes = 0u64;
    for i in 0..z.len() {
        let entry = z.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if entry.unix_mode().unwrap_or(0) & 0o170000 == 0o120000 {
            return Err(format!("symlink entry is forbidden in module bundle: {name}"));
        }
        if !is_safe_relative_path(&name) {
            return Err(format!("unsafe path in module bundle: {name}"));
        }
        if !names.insert(name.clone()) {
            return Err(format!("duplicate entry in module bundle: {name}"));
        }
        total_declared_bytes = total_declared_bytes
            .checked_add(entry.size())
            .ok_or_else(|| "module bundle exceeds uncompressed size limit".to_string())?;
        if total_declared_bytes > MAX_BUNDLE_BYTES {
            return Err("module bundle exceeds uncompressed size limit".into());
        }
    }
    if !names.contains(MANIFEST_FILE_NAME) {
        return Err("module.json is absent from module bundle".into());
    }
    let manifest_text = {
        let entry = z.by_name(MANIFEST_FILE_NAME).map_err(|e| e.to_string())?;
        if entry.size() > MAX_MANIFEST_BYTES {
            return Err("module.json exceeds size limit".into());
        }
        let mut s = String::new();
        entry.take(MAX_MANIFEST_BYTES + 1).read_to_string(&mut s).map_err(|e| e.to_string())?;
        if s.len() as u64 > MAX_MANIFEST_BYTES {
            return Err("module.json exceeds size limit".into());
        }
        s
    };
    let mut manifest: ModuleManifest = serde_json::from_str(&manifest_text).map_err(|e| format!("invalid module.json: {e}"))?;
    manifest.library_sha256 = manifest.library_sha256.to_ascii_lowercase();
    manifest.pak_sha256 = manifest.pak_sha256.to_ascii_lowercase();
    manifest.signer_fingerprint = manifest.signer_fingerprint.to_ascii_lowercase();
    validate_manifest(&manifest, expected_engine_version, expected_abi)?;

    if !names.contains(&manifest.library) {
        return Err(format!("declared module library is absent from bundle: {}", manifest.library));
    }
    let (actual_lib_sha, lib_head) = {
        let entry = z.by_name(&manifest.library).map_err(|e| e.to_string())?;
        sha256_and_head_limited(entry, MAX_BUNDLE_BYTES)?
    };
    if lib_head.as_slice() != ELF_MAGIC {
        return Err(format!("module library is not a valid ELF shared object: {}", manifest.library));
    }
    if actual_lib_sha != manifest.library_sha256 {
        return Err(format!("library SHA-256 mismatch (expected {}, got {actual_lib_sha})", manifest.library_sha256));
    }

    if !manifest.pak.is_empty() {
        if !names.contains(&manifest.pak) {
            return Err(format!("declared data package is absent from bundle: {}", manifest.pak));
        }
        let (actual_pak_sha, _) = {
            let entry = z.by_name(&manifest.pak).map_err(|e| e.to_string())?;
            sha256_and_head_limited(entry, MAX_BUNDLE_BYTES)?
        };
        if actual_pak_sha != manifest.pak_sha256 {
            return Err("data package SHA-256 mismatch".into());
        }
    }

    if !manifest.achievements.is_empty() && !names.contains(&manifest.achievements) {
        return Err(format!("declared achievements file is absent from bundle: {}", manifest.achievements));
    }

    Ok(manifest)
}

/// Builds the `.iemod` game module of the version played: add-on, NDK (licence accepted), C++,
/// `lib<stem>.so` (`-DNTR_ANDROID_MODULE=1`), signed `module.json`, `.iemod` archive. Returns its path.
pub fn build(paths: &Paths, sdk: &Sdk, report: Report, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let v = crate::game::version();
    let sdk = sdk.for_version(v);
    if !(sdk.supports(v) && sdk.has_modules(paths) && prepare::pak(paths, v).is_file()) {
        return Err(fail("android.gameNotReady").into());
    }
    ensure_addon(paths, &sdk, report)?;
    let ndk = Ndk::of(paths).ok_or(fail("android.addonUnreadable").detail("ndk.txt"))?;
    ensure_ndk(paths, &ndk, report, cancel)?;
    go_on(cancel)?;

    let work = root(paths).join("build");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("obj")).map_err(|e| e.to_string())?;
    let result = build_in(paths, &sdk, v, &ndk, &work, report, cancel);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn build_in(paths: &Paths, sdk: &Sdk, v: &crate::cartridge::Version, ndk: &Ndk, work: &Path, report: Report, cancel: &AtomicBool) -> Result<PathBuf, String> {
    // The game's C++, from the modules extracted from the player's cartridge (as for the PC).
    let modules = s(&sdk.modules(paths)).replace('\\', "/");
    let manifest = std::fs::read_to_string(sdk.files.join("manifest.tsv")).map_err(|e| fail("prepare.kitIncomplete").detail(e))?;
    std::fs::write(work.join("manifest.tsv"), manifest.replace("{modules}", &modules)).map_err(|e| e.to_string())?;
    step(report, "recompile", -1.0);
    let recomp = sdk.dir.join("bin").join(format!("ntr-recomp{EXE}"));
    run_or_cancel(&[s(&recomp), s(&work.join("manifest.tsv")), s(&work.join("gen"))], cancel).map_err(|e| match e {
        Stop::Cancelled => prepare::cancelled(),
        Stop::Failed(out) => {
            log(paths, &format!("[android ntr-recomp] {out}"));
            String::from(fail("prepare.recompileFailed"))
        }
    })?;

    let cxx = ndk.cxx(paths);
    let target = format!("--target=aarch64-linux-android{}", ndk.api);
    let inc = |d: &Path| format!("-I{}", s(d));
    let common = ndk_compile_flags(&cxx, &target, &sdk.game, &sdk.version, &ndk.sdl3, &sdk.dir, &addon(paths));
    let mut jobs: Vec<(Vec<String>, PathBuf)> = Vec::new();
    let mut objects: Vec<PathBuf> = Vec::new();
    let mut add = |source: PathBuf, name: String, flags: &[String]| {
        let obj = work.join("obj").join(format!("{name}.o"));
        let mut args = common.clone();
        args.extend_from_slice(flags);
        args.extend(["-c".into(), s(&source), "-o".into(), s(&obj)]);
        jobs.push((args, source));
        objects.push(obj);
    };
    let gen_flags = ["-O1".into(), "-w".into(), "-fno-strict-aliasing".into(), inc(&work.join("gen"))];
    for f in prepare::cpp_files(&work.join("gen")) {
        let name = format!("gen_{}", f.file_stem().unwrap().to_string_lossy());
        add(f, name, &gen_flags);
    }
    let opt = ["-O2".into(), "-DNDEBUG".into()];
    for (dir, prefix) in [("runtime", "rt"), ("ui", "ui"), ("imgui", "imgui")] {
        for f in prepare::cpp_files(&sdk.dir.join(dir)) {
            let name = format!("{prefix}_{}", f.file_stem().unwrap().to_string_lossy());
            add(f, name, &opt);
        }
    }
    add(sdk.dir.join("game").join("main.cpp"), "main".into(), &opt);
    compile_jobs(paths, &jobs, report, cancel)?;

    step(report, "link", -1.0);
    let rsp: String = objects.iter().map(|o| format!("\"{}\"\n", s(o).replace('\\', "/"))).collect();
    std::fs::write(work.join("objects.rsp"), rsp).map_err(|e| e.to_string())?;
    let lib_file_name = format!("lib{}.so", sdk.stem);
    let lib = work.join(&lib_file_name);
    let link = ndk_link_flags(&cxx, &target, &lib, &work.join("objects.rsp"), &addon(paths), &lib_file_name);
    run_or_cancel(&link, cancel).map_err(|e| match e {
        Stop::Cancelled => prepare::cancelled(),
        Stop::Failed(out) => {
            log(paths, &format!("[android link] {out}"));
            String::from(fail("prepare.linkFailed"))
        }
    })?;
    go_on(cancel)?;

    step(report, "sign", -1.0);
    let (key, cert) = signing(paths)?;
    let pak = prepare::pak(paths, v);
    let achievements = if sdk.files != sdk.dir { sdk.files.join("achievements") } else { sdk.dir.join("achievements") };
    let (kit_region, subtitle, kit_title) = dump_meta_from_kit(sdk, v.code);
    let spec = ModuleSpec {
        engine_version: &sdk.version,
        sdl_version: &ndk.sdl3,
        abi: ABI,
        module_id: v.stem,
        game_id: &sdk.game,
        lib_stem: &sdk.stem,
        game_code: v.code,
        region: kit_region.as_deref().unwrap_or(v.region),
        languages: v.languages.iter().map(|l| (*l).to_string()).collect(),
        title: kit_title.as_deref().unwrap_or(v.title),
        subtitle: &subtitle,
    };
    let mut mod_manifest = build_module_manifest(&spec, &lib, &pak, &achievements).map_err(|e| fail("android.packageFailed").detail(e))?;
    sign_manifest(&key, &cert, &mut mod_manifest);

    step(report, "package", -1.0);
    let out = module_path(paths, v);
    std::fs::create_dir_all(output_dir(paths)).map_err(|e| e.to_string())?;
    let tmp = out.with_extension("iemod.tmp");
    let _ = std::fs::remove_file(&tmp);
    if let Err(e) = package_module(&tmp, &mod_manifest, &lib, &pak, &achievements)
        .and_then(|()| verify_module(&tmp, Some(&sdk.version), Some(ABI)).map(|_| ()))
    {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("android.packageFailed").detail(e).into());
    }
    let _ = std::fs::remove_file(&out);
    std::fs::rename(&tmp, &out).map_err(|e| fail("android.packageFailed").detail(e))?;
    log(paths, &format!("[android] {} built", out.display()));
    Ok(out)
}

fn ndk_compile_flags(cxx: &Path, target: &str, game: &str, engine_version: &str, sdl3_version: &str, sdk_dir: &Path, addon_dir: &Path) -> Vec<String> {
    let inc = |d: &Path| format!("-I{}", s(d));
    // As game/CMakeLists.txt and runtime/CMakeLists.txt: no stack canaries (savestates bring stacks back);
    // NTR_ANDROID_MODULE=1 and NTR_GAME_ID ensure ntr_module_describe() matches module.json's game_id.
    let mut common = vec![
        s(cxx),
        target.into(),
        "-std=c++20".into(),
        "-fPIC".into(),
        "-fno-stack-protector".into(),
        "-DNTR_ANDROID_MODULE=1".into(),
        format!("-DNTR_GAME_ID=\"{game}\""),
        format!("-DNTR_ENGINE_VERSION=\"{engine_version}\""),
        format!("-DNTR_SDL3_VERSION=\"{sdl3_version}\""),
        inc(&sdk_dir.join("include")),
        inc(&sdk_dir.join("imgui")),
        inc(&addon_dir.join("sdl3").join("include")),
    ];
    if game != "boej" {
        common.push(format!("-DNTR_KNOWN_DUMPS_HEADER=\"known_dumps_{game}.h\""));
        common.push(format!("-DNTR_GAME_HEADER=\"game_{game}.h\""));
    }
    common
}

fn ndk_link_flags(cxx: &Path, target: &str, lib: &Path, rsp: &Path, addon_dir: &Path, lib_file_name: &str) -> Vec<String> {
    // Decision 0010 host-loaded module library: loaded via dlopen by libie_recomp_host.so inside
    // io.github.nassct.ierecomp. 16 KiB pages for Android 15+; static C++ runtime (no libc++_shared.so);
    // -ldl provides dlopen/dlsym/dlclose for module_loader.cpp under -Wl,--no-undefined.
    vec![
        s(cxx),
        target.into(),
        "-shared".into(),
        "-o".into(),
        s(lib),
        format!("@{}", s(rsp)),
        format!("-L{}", s(&addon_dir.join("sdl3").join("lib"))),
        "-lSDL3".into(),
        "-landroid".into(),
        "-llog".into(),
        "-ldl".into(),
        "-static-libstdc++".into(),
        format!("-Wl,-soname,{lib_file_name}"),
        "-Wl,--no-undefined".into(),
        "-Wl,-z,max-page-size=16384".into(),
        "-Wl,--build-id=sha1".into(),
    ]
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        if ft.is_dir() {
            collect(base, &p, out);
        } else if ft.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push((rel.to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NDK_TXT: &str = "revision=29.0.14206865\ndir=android-ndk-r29\napi=24\nsdl3=3.4.18\n\
        linux=https://dl.google.com/android/repository/android-ndk-r29-linux.zip 783549481 87e2bb7e9be5d6a1c6cdf5ec40dd4e0c6d07c30b\n\
        windows=https://dl.google.com/android/repository/android-ndk-r29-windows.zip 833850862 AB3BB30FBB9E6903666D60C55D11E78B04E07472\n";

    #[test]
    fn ndk_spec() {
        let n = Ndk::parse(NDK_TXT, "windows").unwrap();
        assert_eq!(n.api, 24);
        assert_eq!(n.dir, "android-ndk-r29");
        assert_eq!(n.sdl3, "3.4.18");
        assert_eq!(n.size, 833850862);
        assert_eq!(n.sha1, "ab3bb30fbb9e6903666d60c55d11e78b04e07472");
        assert_eq!(Ndk::parse(&NDK_TXT.replace("sdl3=3.4.18\n", ""), "linux").unwrap().sdl3, DEFAULT_SDL3_VERSION);
        assert!(Ndk::parse(NDK_TXT, "macos").is_none());
        assert!(Ndk::parse(&NDK_TXT.replace("dir=android-ndk-r29", "dir=../x"), "linux").is_none());
        assert!(Ndk::parse(&NDK_TXT.replace("https://dl", "http://dl"), "linux").is_none());
    }

    #[test]
    fn ndk_entries_kept() {
        let d = "android-ndk-r29";
        let tc = format!("{d}/toolchains/llvm/prebuilt/{NDK_HOST}");
        assert!(keep_ndk_entry(&format!("{tc}/bin/clang++{EXE}"), d));
        assert!(keep_ndk_entry(&format!("{tc}/sysroot/usr/include/jni.h"), d));
        assert!(keep_ndk_entry(&format!("{tc}/sysroot/usr/lib/aarch64-linux-android/24/libandroid.so"), d));
        assert!(!keep_ndk_entry(&format!("{tc}/sysroot/usr/lib/x86_64-linux-android/24/libandroid.so"), d));
        assert!(!keep_ndk_entry(&format!("{tc}/python3/bin/python3"), d));
        assert!(!keep_ndk_entry(&format!("{d}/simpleperf/app_api/x.py"), d));
        assert!(!keep_ndk_entry("other/toolchains/x", d));
        assert!(keep_ndk_entry(&format!("{d}/source.properties"), d));
    }

    fn sample_spec() -> ModuleSpec<'static> {
        ModuleSpec {
            engine_version: "0.1.62",
            sdl_version: "3.4.18",
            abi: ABI,
            module_id: "ie2firestorm",
            game_id: "ie2fr",
            lib_stem: "ie2",
            game_code: "BEEF",
            region: "FRA",
            languages: vec!["fr".into()],
            title: "Inazuma Eleven 2 - Tempête de Feu",
            subtitle: "Tempête de Feu",
        }
    }

    #[test]
    fn iemod_package_and_verify_round_trip() {
        let dir = std::env::temp_dir().join(format!("android-iemod-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ach/icons")).unwrap();
        let lib = dir.join("libie2.so");
        let pak = dir.join("ie2firestorm.pak");
        std::fs::write(&lib, [0x7Fu8, b'E', b'L', b'F', 2, 1, 1, 0]).unwrap();
        std::fs::write(&pak, b"NTRPAK\0\0\x01\0\0\0BEEFpayload").unwrap();
        std::fs::write(dir.join("ach/achievements.json"), br#"{"version":1}"#).unwrap();
        std::fs::write(dir.join("ach/icons/a.png"), b"\x89PNG\r\n\x1a\n").unwrap();

        let spec = sample_spec();
        let mut manifest = build_module_manifest(&spec, &lib, &pak, &dir.join("ach")).unwrap();
        let key = apk::new_key();
        let cert = apk::certificate(&key, "IE Recomp player").unwrap();
        sign_manifest(&key, &cert, &mut manifest);

        let bundle = dir.join("ie2firestorm.iemod");
        package_module(&bundle, &manifest, &lib, &pak, &dir.join("ach")).unwrap();

        // Verify round-trip and exact archive layout.
        let verified = verify_module(&bundle, Some("0.1.62"), Some(ABI)).unwrap();
        assert_eq!(verified.format_version, MODULE_FORMAT_VERSION);
        assert_eq!(verified.abi_version, MODULE_ABI_VERSION);
        assert!(verified.host_only);
        assert_eq!(verified.engine_version, "0.1.62");
        assert_eq!(verified.sdl_version, "3.4.18");
        assert_eq!(verified.abi, ABI);
        assert_eq!(verified.module_id, "ie2firestorm");
        assert_eq!(verified.game_id, "ie2fr");
        assert_eq!(verified.game_code, "BEEF");
        assert_eq!(verified.region, "FRA");
        assert_eq!(verified.languages, vec!["fr"]);
        assert_eq!(verified.library, "lib/arm64-v8a/libie2.so");
        assert_eq!(verified.pak, "game/ie2firestorm.pak");
        assert_eq!(verified.achievements, "game/achievements/achievements.json");
        assert_eq!(verified.library_sha256, sha256_file(&lib).unwrap());
        assert_eq!(verified.pak_sha256, sha256_file(&pak).unwrap());
        assert_eq!(verified.signer_fingerprint, sha256_bytes(&cert));
        assert!(!verified.signature.is_empty());

        let mut z = zip::ZipArchive::new(std::fs::File::open(&bundle).unwrap()).unwrap();
        let names: Vec<String> = z.file_names().map(String::from).collect();
        for want in [
            "module.json",
            "lib/arm64-v8a/libie2.so",
            "game/ie2firestorm.pak",
            "game/achievements/achievements.json",
            "game/achievements/icons/a.png",
        ] {
            assert!(names.iter().any(|n| n == want), "{want} absent from {names:?}");
        }
        assert_eq!(z.by_name("lib/arm64-v8a/libie2.so").unwrap().compression(), zip::CompressionMethod::Stored);
        assert_eq!(z.by_name("game/ie2firestorm.pak").unwrap().compression(), zip::CompressionMethod::Stored);
        assert_eq!(z.by_name("module.json").unwrap().compression(), zip::CompressionMethod::Deflated);

        // Engine version and CPU ABI mismatches are rejected cleanly.
        assert!(verify_module(&bundle, Some("0.1.63"), Some(ABI)).is_err());
        assert!(verify_module(&bundle, Some("0.1.62"), Some("x86_64")).is_err());

        // Missing files on disk are refused cleanly by build_module_manifest / package_module.
        assert!(build_module_manifest(&spec, &dir.join("absent.so"), &pak, &dir.join("ach")).is_err());
        assert!(build_module_manifest(&spec, &lib, &dir.join("absent.pak"), &dir.join("ach")).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn iemod_rejects_malformed_and_tampered_bundles() {
        let dir = std::env::temp_dir().join(format!("android-iemod-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lib_bytes = b"\x7fELFgoodlib";
        let pak_bytes = b"NTRPAK\0\0goodpak";
        let lib_sha = sha256_bytes(lib_bytes);
        let pak_sha = sha256_bytes(pak_bytes);

        let valid_manifest = || ModuleManifest {
            format_version: MODULE_FORMAT_VERSION,
            abi_version: MODULE_ABI_VERSION,
            host_only: true,
            engine_version: "0.1.62".into(),
            sdl_version: "3.4.18".into(),
            abi: ABI.into(),
            module_id: "ie1".into(),
            game_id: "ie1".into(),
            game_code: "YEEF".into(),
            region: "FRA".into(),
            languages: vec!["fr".into()],
            title: "Inazuma Eleven".into(),
            subtitle: String::new(),
            library: "lib/arm64-v8a/libie1.so".into(),
            library_sha256: lib_sha.clone(),
            pak: "game/ie1.pak".into(),
            pak_sha256: pak_sha.clone(),
            achievements: String::new(),
            signer_fingerprint: String::new(),
            signature: String::new(),
        };

        let write_zip = |name: &str, entries: &[(&str, &[u8])]| -> PathBuf {
            let p = dir.join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for (k, v) in entries {
                z.start_file(*k, opts).unwrap();
                z.write_all(v).unwrap();
            }
            z.finish().unwrap();
            p
        };

        // 1. Missing module.json
        let p = write_zip("no-manifest.iemod", &[("lib/arm64-v8a/libie1.so", lib_bytes)]);
        assert!(verify_module(&p, None, None).is_err());

        // 2. host_only = false (violates decision 0010)
        let mut m = valid_manifest();
        m.host_only = false;
        let json = serde_json::to_vec(&m).unwrap();
        let p = write_zip("not-host-only.iemod", &[("module.json", &json), ("lib/arm64-v8a/libie1.so", lib_bytes), ("game/ie1.pak", pak_bytes)]);
        assert!(verify_module(&p, None, None).is_err());

        // 3. Incompatible abi_version
        let mut m = valid_manifest();
        m.abi_version = 2;
        let json = serde_json::to_vec(&m).unwrap();
        let p = write_zip("bad-abi.iemod", &[("module.json", &json), ("lib/arm64-v8a/libie1.so", lib_bytes), ("game/ie1.pak", pak_bytes)]);
        assert!(verify_module(&p, None, None).is_err());

        // 4. Tampered library bytes (SHA-256 mismatch)
        let m = valid_manifest();
        let json = serde_json::to_vec(&m).unwrap();
        let p = write_zip("bad-lib-sha.iemod", &[("module.json", &json), ("lib/arm64-v8a/libie1.so", b"tampered"), ("game/ie1.pak", pak_bytes)]);
        assert!(verify_module(&p, None, None).is_err());

        // 5. Tampered pak bytes (SHA-256 mismatch)
        let p = write_zip("bad-pak-sha.iemod", &[("module.json", &json), ("lib/arm64-v8a/libie1.so", lib_bytes), ("game/ie1.pak", b"tampered")]);
        assert!(verify_module(&p, None, None).is_err());

        // 6. Missing declared pak entry
        let p = write_zip("no-pak.iemod", &[("module.json", &json), ("lib/arm64-v8a/libie1.so", lib_bytes)]);
        assert!(verify_module(&p, None, None).is_err());

        // 7. Path traversal entry in ZIP
        let p = write_zip("traversal.iemod", &[("module.json", &json), ("../escape.txt", b"x"), ("lib/arm64-v8a/libie1.so", lib_bytes), ("game/ie1.pak", pak_bytes)]);
        assert!(verify_module(&p, None, None).is_err());

        // 8. Invalid library filename / game_code / module_id in manifest validation
        let mut bad_lib = valid_manifest();
        bad_lib.library = "lib/arm64-v8a/notalib.bin".into();
        assert!(validate_manifest(&bad_lib, None, None).is_err());
        let mut bad_code = valid_manifest();
        bad_code.game_code = "yeef".into();
        assert!(validate_manifest(&bad_code, None, None).is_err());
        let mut bad_id = valid_manifest();
        bad_id.module_id = "../ie1".into();
        assert!(validate_manifest(&bad_id, None, None).is_err());

        // 9. ZIP symlink entry in .iemod is rejected.
        let sym_path = dir.join("symlink.iemod");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&sym_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            z.start_file("module.json", opts).unwrap();
            z.write_all(&json).unwrap();
            z.add_symlink("game/link", "/etc/passwd", opts).unwrap();
            z.start_file("lib/arm64-v8a/libie1.so", opts).unwrap();
            z.write_all(lib_bytes).unwrap();
            z.start_file("game/ie1.pak", opts).unwrap();
            z.write_all(pak_bytes).unwrap();
            z.finish().unwrap();
        }
        assert!(verify_module(&sym_path, None, None).is_err());

        // 10. Duplicate entry in .iemod is rejected (hand-crafted raw ZIP since ZipWriter refuses duplicates).
        let dup_path = dir.join("dup.iemod");
        {
            let mut raw = Vec::<u8>::new();
            let mut cd = Vec::<u8>::new();
            let entries: &[(&str, &[u8])] = &[
                ("module.json", &json),
                ("module.json", &json),
                ("lib/arm64-v8a/libie1.so", lib_bytes),
                ("game/ie1.pak", pak_bytes),
            ];
            for (name, body) in entries {
                let off = raw.len() as u32;
                let crc = crc32fast::hash(body);
                let nb = name.as_bytes();
                let len = body.len() as u32;
                raw.extend_from_slice(&0x04034B50u32.to_le_bytes());
                raw.extend_from_slice(&20u16.to_le_bytes());
                raw.extend_from_slice(&0u16.to_le_bytes());
                raw.extend_from_slice(&0u16.to_le_bytes()); // stored
                raw.extend_from_slice(&0u16.to_le_bytes());
                raw.extend_from_slice(&0u16.to_le_bytes());
                raw.extend_from_slice(&crc.to_le_bytes());
                raw.extend_from_slice(&len.to_le_bytes());
                raw.extend_from_slice(&len.to_le_bytes());
                raw.extend_from_slice(&(nb.len() as u16).to_le_bytes());
                raw.extend_from_slice(&0u16.to_le_bytes());
                raw.extend_from_slice(nb);
                raw.extend_from_slice(body);

                cd.extend_from_slice(&0x02014B50u32.to_le_bytes());
                cd.extend_from_slice(&20u16.to_le_bytes());
                cd.extend_from_slice(&20u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&crc.to_le_bytes());
                cd.extend_from_slice(&len.to_le_bytes());
                cd.extend_from_slice(&len.to_le_bytes());
                cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u16.to_le_bytes());
                cd.extend_from_slice(&0u32.to_le_bytes());
                cd.extend_from_slice(&off.to_le_bytes());
                cd.extend_from_slice(nb);
            }
            let cd_off = raw.len() as u32;
            let cd_len = cd.len() as u32;
            let count = entries.len() as u16;
            raw.extend_from_slice(&cd);
            raw.extend_from_slice(&0x06054B50u32.to_le_bytes());
            raw.extend_from_slice(&0u16.to_le_bytes());
            raw.extend_from_slice(&0u16.to_le_bytes());
            raw.extend_from_slice(&count.to_le_bytes());
            raw.extend_from_slice(&count.to_le_bytes());
            raw.extend_from_slice(&cd_len.to_le_bytes());
            raw.extend_from_slice(&cd_off.to_le_bytes());
            raw.extend_from_slice(&0u16.to_le_bytes());
            std::fs::write(&dup_path, &raw).unwrap();
        }
        assert!(verify_module(&dup_path, None, None).is_err());

        // 11. Non-ELF .so rejected even when SHA-256 matches.
        let non_elf = b"not-an-elf-binary";
        let mut m_non_elf = valid_manifest();
        m_non_elf.library_sha256 = sha256_bytes(non_elf);
        let non_elf_json = serde_json::to_vec(&m_non_elf).unwrap();
        let p = write_zip("non-elf.iemod", &[("module.json", &non_elf_json), ("lib/arm64-v8a/libie1.so", non_elf), ("game/ie1.pak", pak_bytes)]);
        assert!(verify_module(&p, None, None).is_err());
        let non_elf_file = dir.join("fake.so");
        let pak_file = dir.join("ok.pak");
        std::fs::write(&non_elf_file, non_elf).unwrap();
        std::fs::write(&pak_file, pak_bytes).unwrap();
        assert!(build_module_manifest(&sample_spec(), &non_elf_file, &pak_file, &dir).is_err());

        // 12. Archive exceeding MAX_BUNDLE_ENTRIES is rejected.
        let too_many_path = dir.join("too-many.iemod");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&too_many_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            z.start_file("module.json", opts).unwrap();
            z.write_all(&json).unwrap();
            for idx in 0..=MAX_BUNDLE_ENTRIES {
                z.start_file(format!("pad/f{idx}.txt"), opts).unwrap();
                z.write_all(b"x").unwrap();
            }
            z.finish().unwrap();
        }
        assert!(verify_module(&too_many_path, None, None).is_err());

        // Valid baseline passes.
        let p = write_zip("ok.iemod", &[("module.json", &json), ("lib/arm64-v8a/libie1.so", lib_bytes), ("game/ie1.pak", pak_bytes)]);
        assert!(verify_module(&p, Some("0.1.62"), Some(ABI)).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ndk_flags_export_game_id_and_link_libdl() {
        let compile = ndk_compile_flags(
            Path::new("/ndk/clang++"),
            "--target=aarch64-linux-android24",
            "ie2fr",
            "0.1.62",
            "3.4.18",
            Path::new("/sdk"),
            Path::new("/addon/android"),
        );
        assert!(compile.iter().any(|a| a == "-DNTR_ANDROID_MODULE=1"));
        assert!(compile.iter().any(|a| a == "-DNTR_GAME_ID=\"ie2fr\""));
        assert!(compile.iter().any(|a| a == "-DNTR_ENGINE_VERSION=\"0.1.62\""));
        assert!(compile.iter().any(|a| a == "-DNTR_SDL3_VERSION=\"3.4.18\""));
        assert!(compile.iter().any(|a| a == "-DNTR_KNOWN_DUMPS_HEADER=\"known_dumps_ie2fr.h\""));
        assert!(compile.iter().any(|a| a == "-DNTR_GAME_HEADER=\"game_ie2fr.h\""));

        let link = ndk_link_flags(
            Path::new("/ndk/clang++"),
            "--target=aarch64-linux-android24",
            Path::new("/work/libie2.so"),
            Path::new("/work/objects.rsp"),
            Path::new("/addon/android"),
            "libie2.so",
        );
        assert!(link.iter().any(|a| a == "-ldl"));
        assert!(link.iter().any(|a| a == "-Wl,--no-undefined"));
        assert!(link.iter().any(|a| a == "-Wl,-soname,libie2.so"));
        assert!(link.iter().any(|a| a == "-Wl,-z,max-page-size=16384"));
    }

    #[test]
    fn signing_key_permissions_and_bad_key_refused() {
        let dir = std::env::temp_dir().join(format!("android-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = Paths::single(dir.clone());
        let (k1, c1) = signing(&paths).unwrap();
        let key_file = output_dir(&paths).join("signing-key.txt");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&key_file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let (k2, c2) = signing(&paths).unwrap();
        assert_eq!(k1.to_bytes(), k2.to_bytes());
        assert_eq!(c1, c2);
        // Corrupted or non-ASCII signing key is rejected without overwriting it.
        for bad in ["short\n", &"é".repeat(32), &"zz".repeat(32)] {
            std::fs::write(&key_file, bad).unwrap();
            let err = signing(&paths).unwrap_err();
            assert_eq!(crate::error::code_of(&err).as_deref(), Some("android.badKey"), "{err}");
            assert_eq!(std::fs::read_to_string(&key_file).unwrap(), bad);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unzip_blocks_symlink_slip_and_masks_special_bits() {
        let dir = std::env::temp_dir().join(format!("android-unzip-sec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cancel = AtomicBool::new(false);

        // Absolute symlink target is rejected.
        let abs_zip = dir.join("abs.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&abs_zip).unwrap());
            z.add_symlink("a/link", "/etc/passwd", zip::write::SimpleFileOptions::default()).unwrap();
            z.finish().unwrap();
        }
        assert!(unzip(&abs_zip, &dir.join("out-abs"), &|_| true, &cancel).is_err());

        // Relative symlink escaping `to` is rejected.
        let esc_zip = dir.join("esc.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&esc_zip).unwrap());
            z.add_symlink("a/link", "../../outside", zip::write::SimpleFileOptions::default()).unwrap();
            z.finish().unwrap();
        }
        assert!(unzip(&esc_zip, &dir.join("out-esc"), &|_| true, &cancel).is_err());

        // Safe internal symlink succeeds, and setuid/setgid/sticky bits are stripped.
        let ok_zip = dir.join("ok.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&ok_zip).unwrap());
            z.start_file("bin/tool", zip::write::SimpleFileOptions::default().unix_permissions(0o106755)).unwrap();
            z.write_all(b"elf").unwrap();
            z.add_symlink("sub/link", "../bin/tool", zip::write::SimpleFileOptions::default()).unwrap();
            z.finish().unwrap();
        }
        let out_ok = dir.join("out-ok");
        unzip(&ok_zip, &out_ok, &|_| true, &cancel).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(out_ok.join("bin/tool")).unwrap().permissions().mode() & 0o7777;
            assert_eq!(mode, 0o0755);
            assert_eq!(std::fs::read_link(out_ok.join("sub/link")).unwrap(), Path::new("../bin/tool"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
