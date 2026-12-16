//! The Android app, in preview (roadmap 2.7.e; the engine's docs/development/ANDROID.md): made
//! on the player's PC from their own prepared game, then copied by them to their phone.
//!
//! Nothing of the game is ever downloaded: the game's code is generated here from the player's
//! cartridge (as for the PC game), compiled for Android's ARM64 with Android's NDK, and put with
//! the game's data package into the *runtime APK* (the app without any game, from the kit's
//! Android add-on), then signed with a key made on this PC. In the local folder:
//!
//! ```text
//! android/kit/       the kit's Android add-on (ie-recomp-kit-<version>-android.zip): runtime.apk,
//!                    sdl3/ (headers, libSDL3.so), ndk.txt (the NDK to download), ndk-license.txt
//! android/ndk/       the NDK, downloaded once the player has accepted its licence (only the
//!                    ARM64 compiler and libraries are unpacked)
//! android/accepted   the NDK licence the player accepted: its revision and the SHA-256 of its text
//! android/build/     the work in progress (erased at the end)
//! ```
//!
//! The APK goes to `android/` in the data folder (`<stem>.apk`), with the signing key and its
//! certificate (`signing-key.txt`, `signing.crt`): the same key must sign every later version, or
//! Android refuses to install it over the app (and its saves).
//!
//! The NDK's licence is the player's to accept: the launcher shows its text and downloads nothing
//! of the NDK before the player has said yes (`accept_licence`).

use crate::apk;
use crate::error::fail;
use crate::paths::Paths;
use crate::prepare::{self, compile_jobs, go_on, log, read, run_or_cancel, s, step, value, Report, Sdk, Stop};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const ABI: &str = "arm64-v8a";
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

/// Where the APKs, the key and the certificate go (the player's data folder).
pub fn output_dir(paths: &Paths) -> PathBuf {
    paths.data.join("android")
}

/// The NDK of the add-on (`ndk.txt`): revision, folder, Android API level, and this PC's archive.
#[derive(Debug, Clone, PartialEq)]
pub struct Ndk {
    pub revision: String,
    pub dir: String,
    pub api: u32,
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
        Some(Ndk { revision, dir, api, url, size, sha1 })
    }

    fn of(paths: &Paths) -> Option<Ndk> {
        Ndk::parse(&read(&addon_dir(paths).join("ndk.txt")), crate::updates::OS)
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
    /// The game is prepared (its code modules are on this PC): the app can be made.
    pub game_ready: bool,
    /// The add-on of the installed kit is here.
    pub addon: bool,
    /// The NDK's licence text was accepted, and the NDK is unpacked.
    pub accepted: bool,
    pub ndk_installed: bool,
    /// The NDK archive's size, for the page (bytes).
    pub ndk_size: u64,
    /// The last APK made, if it is still there.
    pub apk: Option<String>,
    pub running: bool,
}

fn addon_matches(paths: &Paths, sdk: &Sdk) -> bool {
    let dir = addon_dir(paths);
    std::env::var_os(DEV_ADDON_VAR).is_some() || (read(&dir.join("version.txt")) == sdk.version && dir.join("android").join("runtime.apk").is_file())
}

/// Inside the add-on: its `android/` folder.
fn addon(paths: &Paths) -> PathBuf {
    addon_dir(paths).join("android")
}

fn licence_text(paths: &Paths) -> String {
    std::fs::read_to_string(addon(paths).join("ndk-license.txt")).unwrap_or_default()
}

fn licence_stamp(ndk: &Ndk, text: &str) -> String {
    use sha2::Digest;
    let hash: String = sha2::Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    format!("{} {hash}", ndk.revision)
}

fn accepted(paths: &Paths) -> bool {
    let Some(ndk) = Ndk::of(paths) else { return false };
    let text = licence_text(paths);
    !text.trim().is_empty() && read(&root(paths).join("accepted")) == licence_stamp(&ndk, &text)
}

pub fn apk_path(paths: &Paths, v: &crate::cartridge::Version) -> PathBuf {
    output_dir(paths).join(format!("{}.apk", v.stem))
}

pub fn status(paths: &Paths, sdk: Option<&Sdk>, running: bool) -> Status {
    let v = crate::game::version();
    let sdk = sdk.map(|k| k.for_version(v));
    let ndk = sdk.as_ref().filter(|k| addon_matches(paths, k)).and_then(|_| Ndk::of(paths));
    let apk = apk_path(paths, v);
    Status {
        game_ready: sdk.as_ref().is_some_and(|k| k.supports(v) && k.has_modules(paths)) && prepare::pak(paths, v).is_file(),
        addon: ndk.is_some(),
        accepted: accepted(paths),
        ndk_installed: ndk.as_ref().is_some_and(|n| n.installed(paths)),
        ndk_size: ndk.as_ref().map(|n| n.size).unwrap_or(0),
        apk: apk.is_file().then(|| s(&apk)),
        running,
    }
}

/// The add-on of the installed kit: downloaded from the same release when missing or older.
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

/// The signing key and its certificate, made the first time and kept.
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

/// Makes the APK of the version played: add-on, NDK (licence accepted), C++, libmain.so, APK.
/// Returns its path.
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
    // As game/CMakeLists.txt and prepare.rs: no stack canaries (savestates bring stacks back).
    let mut common = vec![s(&cxx), target.clone(), "-std=c++20".into(), "-fPIC".into(), "-fno-stack-protector".into(),
        inc(&sdk.dir.join("include")), inc(&sdk.dir.join("imgui")), inc(&addon(paths).join("sdl3").join("include"))];
    if sdk.game != "boej" {
        common.push(format!("-DNTR_KNOWN_DUMPS_HEADER=\"known_dumps_{}.h\"", sdk.game));
        common.push(format!("-DNTR_GAME_HEADER=\"game_{}.h\"", sdk.game));
    }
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
    let lib = work.join("libmain.so");
    // SDL's SDLActivity loads libSDL3.so, then libmain.so, and calls its SDL_main. Pages of
    // 16 KiB, as Android 15 devices may use; C++'s library inside (no libc++_shared.so).
    let link = vec![s(&cxx), target, "-shared".into(), "-o".into(), s(&lib), format!("@{}", s(&work.join("objects.rsp"))),
        format!("-L{}", s(&addon(paths).join("sdl3").join("lib"))), "-lSDL3".into(), "-landroid".into(), "-llog".into(),
        "-static-libstdc++".into(), "-Wl,-soname,libmain.so".into(), "-Wl,--no-undefined".into(),
        "-Wl,-z,max-page-size=16384".into(), "-Wl,--build-id=sha1".into()];
    run_or_cancel(&link, cancel).map_err(|e| match e {
        Stop::Cancelled => prepare::cancelled(),
        Stop::Failed(out) => {
            log(paths, &format!("[android link] {out}"));
            String::from(fail("prepare.linkFailed"))
        }
    })?;
    go_on(cancel)?;

    step(report, "package", -1.0);
    let out = apk_path(paths, v);
    std::fs::create_dir_all(output_dir(paths)).map_err(|e| e.to_string())?;
    let tmp = out.with_extension("apk.tmp");
    let achievements = if sdk.files != sdk.dir { sdk.files.join("achievements") } else { sdk.dir.join("achievements") };
    package(&addon(paths).join("runtime.apk"), &tmp, &lib, &prepare::pak(paths, v), v.stem, &achievements).map_err(|e| fail("android.packageFailed").detail(e))?;
    step(report, "sign", -1.0);
    let (key, cert) = signing(paths)?;
    apk::sign(&tmp, &key, &cert).map_err(|e| fail("android.packageFailed").detail(e))?;
    let _ = std::fs::remove_file(&out);
    std::fs::rename(&tmp, &out).map_err(|e| fail("android.packageFailed").detail(e))?;
    log(paths, &format!("[android] {} made", out.display()));
    Ok(out)
}

/// The runtime APK with the game's library and files added (`assets/game/`, unpacked on the
/// phone at the first launch); its old signature, if any, left out.
pub fn package(runtime: &Path, out: &Path, lib: &Path, pak: &Path, stem: &str, achievements: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let mut src = zip::ZipArchive::new(std::fs::File::open(runtime).map_err(io)?).map_err(|e| e.to_string())?;
    let mut w = apk::ApkWriter::new(std::io::BufWriter::new(std::fs::File::create(out).map_err(io)?));
    let lib_name = format!("lib/{ABI}/libmain.so");
    for i in 0..src.len() {
        let mut f = src.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = f.name().to_string();
        if name.starts_with("META-INF/") || name == lib_name || name.starts_with("assets/game/") || f.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(io)?;
        match f.compression() {
            zip::CompressionMethod::Stored => w.stored(&name, apk::Content::Bytes(&data)).map_err(io)?,
            zip::CompressionMethod::Deflated => w.raw(&name, 8, f.crc32(), f.size(), &data).map_err(io)?,
            other => return Err(format!("{name}: unexpected compression {other:?}")),
        }
    }
    w.stored(&lib_name, apk::Content::File(lib)).map_err(io)?;
    w.stored(&format!("assets/game/{stem}.pak"), apk::Content::File(pak)).map_err(io)?;
    let mut files = Vec::new();
    collect(achievements, achievements, &mut files);
    files.sort();
    for (rel, path) in files {
        w.stored(&format!("assets/game/achievements/{rel}"), apk::Content::File(&path)).map_err(io)?;
    }
    let mut buf = w.finish().map_err(io)?;
    buf.flush().map_err(io)
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), p));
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
        assert_eq!(n.size, 833850862);
        assert_eq!(n.sha1, "ab3bb30fbb9e6903666d60c55d11e78b04e07472");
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

    #[test]
    fn package_puts_the_game_in() {
        let dir = std::env::temp_dir().join(format!("android-pkg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ach/icons")).unwrap();
        // A runtime APK as Gradle writes it: compressed and stored entries, an old signature.
        let runtime = dir.join("runtime.apk");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&runtime).unwrap());
            let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            z.start_file("AndroidManifest.xml", deflated).unwrap();
            z.write_all(&[3u8; 900]).unwrap();
            z.start_file("classes.dex", deflated).unwrap();
            z.write_all(b"dex\n035").unwrap();
            z.start_file("resources.arsc", stored).unwrap();
            z.write_all(&[9u8; 333]).unwrap();
            z.start_file("lib/arm64-v8a/libSDL3.so", stored).unwrap();
            z.write_all(&[1u8; 5000]).unwrap();
            z.start_file("META-INF/CERT.SF", deflated).unwrap();
            z.write_all(b"old").unwrap();
            z.finish().unwrap();
        }
        std::fs::write(dir.join("libmain.so"), [2u8; 7000]).unwrap();
        std::fs::write(dir.join("game.pak"), [4u8; 4096]).unwrap();
        std::fs::write(dir.join("ach/achievements.json"), b"{}").unwrap();
        std::fs::write(dir.join("ach/icons/a.png"), b"png").unwrap();
        let out = dir.join("out.apk");
        package(&runtime, &out, &dir.join("libmain.so"), &dir.join("game.pak"), "ie2firestorm", &dir.join("ach")).unwrap();
        let key = apk::new_key();
        let cert = apk::certificate(&key, "t").unwrap();
        apk::sign(&out, &key, &cert).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let names: Vec<String> = z.file_names().map(String::from).collect();
        for want in ["AndroidManifest.xml", "classes.dex", "resources.arsc", "lib/arm64-v8a/libSDL3.so", "lib/arm64-v8a/libmain.so",
            "assets/game/ie2firestorm.pak", "assets/game/achievements/achievements.json", "assets/game/achievements/icons/a.png"] {
            assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
        }
        assert!(!names.iter().any(|n| n.starts_with("META-INF/")));
        let mut m = Vec::new();
        z.by_name("AndroidManifest.xml").unwrap().read_to_end(&mut m).unwrap();
        assert_eq!(m, vec![3u8; 900]);
        for i in 0..z.len() {
            let f = z.by_index(i).unwrap();
            if f.compression() == zip::CompressionMethod::Stored {
                let align = if f.name().ends_with(".so") { 16384 } else { 4 };
                assert_eq!(f.data_start() % align, 0, "{}", f.name());
            }
        }
        // An external check (apksigner verify), when APKSIG_CHECK names one (docs/development.md).
        if let Ok(check) = std::env::var("APKSIG_CHECK") {
            assert!(std::process::Command::new(check).arg(&out).status().unwrap().success());
        }
        let _ = std::fs::remove_dir_all(&dir);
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
