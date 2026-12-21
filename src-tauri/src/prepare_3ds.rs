//! Preparing Nintendo 3DS games (Inazuma Eleven 3 Europe) on the player's machine:
//! decrypted `.3ds`/`.cci` dump → `ctrx --code-only` (code + CRO/CRS/CRR modules) → `recomp emit`
//! → parallel C compilation → `ie3_eur.{dll,so,dylib}` shared module beside `clockwork(.exe)`.
//!
//! Unlike DS games, the 1.6 GiB RomFS stays inside the player's `.3ds` dump and is read directly
//! at runtime; only the dump's path is stored in `<data>/cartridge/<stem>.3ds.path` (or a player
//! copy at `<data>/cartridge/<stem>.3ds`).

use crate::cartridge::Version;
use crate::error::fail;
use crate::paths::Paths;
use crate::prepare::{self, Readiness, Report, Step, Stop};
use crate::{cartridge, cartridge_3ds, game};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
const DLL_EXT: &str = if cfg!(windows) {
    ".dll"
} else if cfg!(target_os = "macos") {
    ".dylib"
} else {
    ".so"
};

/// Environment variable pointing to a local 3DS kit folder (development / custom install).
pub const KIT_DIR_VAR: &str = "IE_3DS_KIT_DIR";

/// Bundled `sdk-3ds/` folder beside the launcher (portable zip/tarball, AppImage, macOS bundle).
pub fn bundled_kit() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut places = vec![dir.join("sdk-3ds")];
    if let Some(appdir) = std::env::var_os("APPDIR").filter(|v| !v.is_empty()) {
        places.push(PathBuf::from(appdir).join("sdk-3ds"));
    }
    if dir.ends_with("Contents/MacOS") {
        if let Some(beside) = dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            places.push(beside.join("sdk-3ds"));
        }
    }
    if dir.ends_with("usr/bin") {
        if let Some(root) = dir.parent().and_then(|p| p.parent()) {
            places.push(root.join("sdk-3ds"));
        }
    }
    places.into_iter().find(|p| p.join("version.txt").is_file())
}

/// Locates the 3DS kit directory: `IE_3DS_KIT_DIR`, then bundled `sdk-3ds/` beside the executable,
/// otherwise `<local>/kit-3ds/`, where the launcher installs the published 3DS kit
/// (`updates::update_kit_3ds`, the `game3ds-vX.Y.Z` releases).
pub fn sdk_dir(paths: &Paths) -> PathBuf {
    if let Some(d) = std::env::var_os(KIT_DIR_VAR).filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    bundled_kit().unwrap_or_else(|| crate::updates::kit3ds_dir(paths))
}

/// A validated 3DS engine kit containing Clockwork, `ctrx`, `recomp`, and the module SDK sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sdk3ds {
    pub dir: PathBuf,
    pub version: String,
}

impl Sdk3ds {
    /// Opens a 3DS kit if it contains `version.txt`, `bin/{clockwork,ctrx,recomp}(.exe)`, and
    /// `sdk/{recomp.h,recomp_module.h,module.c,arm_ops.c}`.
    pub fn open(dir: PathBuf) -> Option<Sdk3ds> {
        let version = prepare::read(&dir.join("version.txt"));
        if version.is_empty() {
            return None;
        }
        let bin = dir.join("bin");
        let sdk = dir.join("sdk");
        let required = [
            bin.join(format!("clockwork{EXE}")),
            bin.join(format!("ctrx{EXE}")),
            bin.join(format!("recomp{EXE}")),
            sdk.join("recomp.h"),
            sdk.join("recomp_module.h"),
            sdk.join("module.c"),
            sdk.join("arm_ops.c"),
        ];
        if !required.iter().all(|p| p.is_file()) {
            return None;
        }
        Some(Sdk3ds { dir, version })
    }

    pub fn supports(&self, v: &Version) -> bool {
        v.is_3ds() && v.config == "ie3_eur"
    }

    pub fn clockwork(&self) -> PathBuf {
        self.dir.join("bin").join(format!("clockwork{EXE}"))
    }

    pub fn ctrx(&self) -> PathBuf {
        self.dir.join("bin").join(format!("ctrx{EXE}"))
    }

    pub fn recomp(&self) -> PathBuf {
        self.dir.join("bin").join(format!("recomp{EXE}"))
    }

    pub fn sdk(&self) -> PathBuf {
        self.dir.join("sdk")
    }
}

/// Per-version directory holding the compiled 3DS game module (`<local>/game/3ds-<stem>/`),
/// passed to `clockwork` via `--module-dir` and `IE3_MODULE_DIR` so every edition and language
/// variant keeps its own `ie3_eur.{dll,so,dylib}` without overwriting sibling editions.
pub fn module_dir(paths: &Paths, v: &Version) -> PathBuf {
    paths.game().join(format!("3ds-{}", v.stem))
}

/// Compiled 3DS game module (`<local>/game/3ds-<stem>/ie3_eur.{dll,so,dylib}`).
pub fn module_path(paths: &Paths, v: &Version) -> PathBuf {
    module_dir(paths, v).join(format!("{}{DLL_EXT}", v.config))
}

/// Runtime executable copied into `<local>/game/clockwork(.exe)`.
pub fn clockwork_exe(paths: &Paths) -> PathBuf {
    paths.game().join(format!("clockwork{EXE}"))
}

/// Build stamp recording the 3DS kit and compiler version (`<local>/game-<stem>.version`).
pub fn stamp_file(paths: &Paths, v: &Version) -> PathBuf {
    paths.local.join(format!("game-{}.version", v.stem))
}

/// Extracted code + CRO/CRS/CRR modules (`<local>/modules-<stem>`).
pub fn modules_dir(paths: &Paths, v: &Version) -> PathBuf {
    paths.local.join(format!("modules-{}", v.stem))
}

/// Builds the `clockwork` launch command for a 3DS title: passes explicit CLI flags
/// (`--play`, `--data-dir`, `--shots-dir`, `--config`, `--module-dir`, `<dump>`) alongside the
/// matching environment variables (`NTR_DATA_DIR`, `NTR_SHOTS_DIR`, `NTR_CONFIG`,
/// `IE3_MODULE_DIR`, `NTR_RESTART_EXIT_CODE`, and `NTR_DIAGNOSTIC` in diagnostic mode).
#[allow(clippy::too_many_arguments)]
pub fn launch_command(
    exe: &Path,
    dump: &Path,
    data_dir: &Path,
    shots_dir: &Path,
    config_path: &Path,
    module_dir: &Path,
    work_dir: &Path,
    diagnostic: bool,
) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    crate::host_env::apply(&mut cmd);
    cmd.arg("--play")
        .arg("--data-dir")
        .arg(data_dir)
        .arg("--shots-dir")
        .arg(shots_dir)
        .arg("--config")
        .arg(config_path)
        .arg("--module-dir")
        .arg(module_dir)
        .arg(dump)
        .current_dir(work_dir)
        .env("NTR_DATA_DIR", data_dir)
        .env("NTR_SHOTS_DIR", shots_dir)
        .env("NTR_CONFIG", config_path)
        .env("IE3_MODULE_DIR", module_dir)
        .env(crate::process::RESTART_ENV, crate::process::RESTART_CODE.to_string());
    if diagnostic {
        cmd.envs(crate::report::DIAGNOSTIC_ENV_3DS.iter().copied());
    }
    #[cfg(target_os = "linux")]
    add_linux_lib_dir(&mut cmd, work_dir);
    cmd
}

#[cfg(target_os = "linux")]
fn add_linux_lib_dir(cmd: &mut std::process::Command, dir: &Path) {
    if !dir.join("libSDL3.so.0").is_file() {
        return;
    }
    let current = match cmd.get_envs().find(|(k, _)| *k == "LD_LIBRARY_PATH") {
        Some((_, v)) => v.map(|s| s.to_os_string()),
        None => std::env::var_os("LD_LIBRARY_PATH"),
    };
    let mut joined = std::ffi::OsString::from(dir.as_os_str());
    if let Some(prev) = current.filter(|s| !s.is_empty()) {
        joined.push(":");
        joined.push(prev);
    }
    cmd.env("LD_LIBRARY_PATH", joined);
}

struct Toolchain3ds {
    id: String,
    cc: PathBuf,
    #[cfg_attr(not(windows), allow(dead_code))]
    toolchain_spec: Option<PathBuf>,
}

/// Finds the C compiler for 3DS module compilation: reuses the downloaded llvm-mingw
/// `x86_64-w64-mingw32-clang.exe` on Windows, or `CC` / system `cc` on Linux and macOS.
fn toolchain(paths: &Paths, sdk: &Sdk3ds) -> Toolchain3ds {
    if cfg!(windows) {
        let candidates = [sdk.dir.join("toolchain.txt"), prepare::sdk_dir(paths).join("toolchain.txt")];
        for spec_path in &candidates {
            let dir = prepare::value(&prepare::read(spec_path), "dir");
            if !dir.is_empty() {
                let cc = paths.local.join("tools").join(&dir).join("bin").join("x86_64-w64-mingw32-clang.exe");
                return Toolchain3ds { id: dir, cc, toolchain_spec: Some(spec_path.clone()) };
            }
        }
        // Scan already-downloaded toolchains under `<local>/tools/`.
        if let Ok(entries) = std::fs::read_dir(paths.local.join("tools")) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for d in dirs {
                let cc = d.join("bin").join("x86_64-w64-mingw32-clang.exe");
                if cc.is_file() {
                    let id = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    return Toolchain3ds { id, cc, toolchain_spec: None };
                }
            }
        }
        let cc = PathBuf::from(std::env::var("CC").unwrap_or_else(|_| "x86_64-w64-mingw32-clang.exe".into()));
        let id = cc.display().to_string();
        Toolchain3ds { id, cc, toolchain_spec: None }
    } else {
        let cc = PathBuf::from(std::env::var("CC").unwrap_or_else(|_| "cc".into()));
        let id = cc.display().to_string();
        Toolchain3ds { id, cc, toolchain_spec: None }
    }
}

pub fn stamp(paths: &Paths, sdk: &Sdk3ds) -> String {
    let tc = toolchain(paths, sdk);
    format!("{} {} {}", sdk.version, tc.id, kit_fingerprint(sdk))
}

/// Size and modification time of the kit's runtime and recompiler: test kits all carry the same
/// version number, so a new kit is told apart by its files and the game is prepared again with it.
fn kit_fingerprint(sdk: &Sdk3ds) -> String {
    [sdk.clockwork(), sdk.recomp()]
        .iter()
        .map(|f| match std::fs::metadata(f) {
            Ok(m) => {
                let t = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                format!("{}:{}", m.len(), t)
            }
            Err(_) => "-".to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Readiness of a 3DS version: checks the 3DS kit, dump path, compiled module, Clockwork runtime,
/// and build stamp.
pub fn readiness_of(paths: &Paths, sdk: Option<&Sdk3ds>, v: &Version) -> Readiness {
    let has_dump = cartridge_3ds::has_dump(paths, v);
    let Some(sdk) = sdk.filter(|s| s.supports(v)) else {
        return if has_dump { Readiness::NoGameKit } else { Readiness::NeedsCartridge };
    };
    if !has_dump {
        return Readiness::NeedsCartridge;
    }
    if !module_path(paths, v).is_file()
        || !clockwork_exe(paths).is_file()
        || prepare::read(&stamp_file(paths, v)) != stamp(paths, sdk)
    {
        return Readiness::NeedsBuild;
    }
    Readiness::Ready
}

fn c_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "c"))
        .collect();
    v.sort();
    v
}

/// Copies `clockwork(.exe)` and any runtime libraries (`lib/`, `sdl3/lib/`, `SDL3*`) from the 3DS
/// kit into `<local>/game/`.
fn copy_runtime(paths: &Paths, sdk: &Sdk3ds) -> Result<(), String> {
    let game = paths.game();
    std::fs::create_dir_all(&game).map_err(|e| fail("fs.createFailed").with("path", game.display()).detail(e))?;
    let target = clockwork_exe(paths);
    let tmp = target.with_extension("tmp");
    std::fs::copy(sdk.clockwork(), &tmp).map_err(|e| fail("prepare.replaceFailed").detail(e))?;
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&tmp, &target).map_err(|e| fail("prepare.replaceFailed").detail(e))?;

    // Copy shared libraries shipped in `lib/` or `sdl3/lib/`.
    for sub in ["lib", "sdl3/lib"] {
        let dir = sdk.dir.join(sub);
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_file() {
                let _ = std::fs::copy(&p, game.join(e.file_name()));
            }
        }
    }
    // Copy SDL3 shared libraries placed directly in the kit root or `bin/`.
    for dir in [sdk.dir.clone(), sdk.dir.join("bin")] {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            let is_sdl = lower.starts_with("sdl3") || lower.starts_with("libsdl3");
            let is_win_dll = cfg!(windows) && lower.ends_with(".dll");
            if is_sdl || is_win_dll {
                let _ = std::fs::copy(&p, game.join(e.file_name()));
            }
        }
    }
    // Copy the 3DS achievements catalog (achievements/achievements.json) next to clockwork.
    let ach_src = sdk.dir.join("achievements").join("achievements.json");
    if ach_src.is_file() {
        let ach_dir = game.join("achievements");
        if std::fs::create_dir_all(&ach_dir).is_ok() {
            let _ = std::fs::copy(&ach_src, ach_dir.join("achievements.json"));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Added3ds {
    version: &'static Version,
    new: bool,
}

fn undo(paths: &Paths, previous: &'static Version, added: Option<Added3ds>) {
    let _ = std::fs::remove_dir_all(paths.local.join("build-3ds"));
    if let Some(a) = added {
        if a.new {
            cartridge_3ds::forget_dump(paths, a.version);
            let _ = std::fs::remove_dir_all(paths.art_of(a.version));
        }
    }
    if game::version().code != previous.code {
        if let Err(e) = prepare::choose_version(paths, previous) {
            prepare::log(paths, &format!("[version] {e}"));
        }
    }
    prepare::log(paths, "--- cancelled (3ds)");
}

/// Validates a 3DS dump, saves its path, and builds `<local>/game/ie3_eur.{dll,so,dylib}` with
/// `clockwork(.exe)`. Supports cancellation at every step.
pub fn prepare(
    paths: &Paths,
    sdk: Option<&Sdk3ds>,
    cartridge: Option<&Path>,
    expected: Option<&Version>,
    report: Report,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let previous = game::version();
    let mut added = None;
    let result = prepare_steps(paths, sdk, cartridge, expected, report, cancel, &mut added);
    if let Err(e) = &result {
        if prepare::is_cancelled(e) {
            undo(paths, previous, added);
        }
    }
    result
}

fn prepare_steps(
    paths: &Paths,
    sdk: Option<&Sdk3ds>,
    cartridge: Option<&Path>,
    expected: Option<&Version>,
    report: Report,
    cancel: &AtomicBool,
    added: &mut Option<Added3ds>,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    let kit_ver = sdk.map(|s| s.version.as_str()).unwrap_or("none");
    prepare::log(paths, &format!("--- preparation (3ds), kit {kit_ver}"));

    let (version, dump_path) = if let Some(from) = cartridge {
        prepare::step(report, "read", -1.0);
        prepare::go_on(cancel)?;
        prepare::step(report, "verify", 0.0);
        let checked = cartridge_3ds::check_file(from)?;
        prepare::step(report, "verify", 1.0);
        prepare::go_on(cancel)?;
        let version = cartridge::version_of(&checked.code).ok_or_else(|| String::from(fail("cartridge.ie3NotSupported")))?;
        if let Some(want) = expected.filter(|w| w.code != version.code) {
            return Err(fail("cartridge.otherVersion").with("given", version.id).with("wanted", want.id).into());
        }
        report(Step { step: "detected", progress: 1.0, detail: version.code.to_string() });
        *added = Some(Added3ds { version, new: !cartridge_3ds::has_dump(paths, version) });
        prepare::go_on(cancel)?;
        prepare::step(report, "copy", -1.0);
        cartridge_3ds::save_dump_path(&paths.data, version, from)?;
        prepare::go_on(cancel)?;
        if let Err(e) = prepare::choose_version(paths, version) {
            prepare::log(paths, &format!("[version] {e}"));
        }
        let resolved = cartridge_3ds::resolve_dump(paths, version).unwrap_or_else(|| from.to_path_buf());
        cartridge::record_cached_meta(&paths.cartridge_meta(), &resolved, cartridge::CartridgeMeta::from_version(version));
        prepare::log(paths, &format!("[cartridge-3ds] {} ({}, {:016X})", version.code, checked.product_code, checked.program_id));
        (version, resolved)
    } else {
        let version = game::version();
        let dump = cartridge_3ds::resolve_dump(paths, version).ok_or_else(|| String::from(fail("prepare.cartridgeMissing")))?;
        prepare::step(report, "verify", 0.0);
        cartridge_3ds::check_file_cached(&paths.cartridge_meta(), &dump)?;
        prepare::step(report, "verify", 1.0);
        prepare::go_on(cancel)?;
        (version, dump)
    };

    // Best-effort 3DS illustrations (a00..a25.png) and 48x48 SMDH icon extraction into
    // <local>/art-<stem>/ (non-fatal).
    let art_dir = paths.art_of(version);
    if cartridge.is_some() || crate::art::ready(&art_dir).is_none() || crate::art::icon(&art_dir).is_none() {
        if let Err(e) = crate::art::extract_3ds(&dump_path, &art_dir) {
            prepare::log(paths, &format!("[art-3ds] {e}"));
        }
    }

    let Some(sdk) = sdk.filter(|s| s.supports(version)) else {
        if cartridge.is_some() {
            prepare::log(paths, &format!("[cartridge-3ds] {}: waiting for 3DS kit", version.code));
            prepare::step(report, "done", 1.0);
            return Ok(());
        }
        return Err(fail("prepare.noGameKit").into());
    };

    if readiness_of(paths, Some(sdk), version) == Readiness::Ready {
        prepare::step(report, "done", 1.0);
        return Ok(());
    }

    build(paths, sdk, version, &dump_path, report, cancel)?;
    prepare::log(paths, &format!("--- ready (3ds) in {:.0} s", started.elapsed().as_secs_f64()));
    prepare::step(report, "done", 1.0);
    Ok(())
}

fn build(paths: &Paths, sdk: &Sdk3ds, version: &Version, dump_path: &Path, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let tc = toolchain(paths, sdk);
        if !tc.cc.is_file() {
            if let Some(spec_path) = tc.toolchain_spec {
                prepare::ensure_toolchain_from(paths, &spec_path, report, cancel)?;
            }
        }
    }
    let tc = toolchain(paths, sdk);
    if !cfg!(windows) && prepare::run(&[prepare::s(&tc.cc), "--version".into()]).is_err() {
        prepare::log(paths, &format!("[compile-3ds] {} --version failed", tc.cc.display()));
        return Err(fail("prepare.compilerMissing").into());
    }
    if cfg!(windows) && !tc.cc.is_file() && prepare::run(&[prepare::s(&tc.cc), "--version".into()]).is_err() {
        prepare::log(paths, &format!("[compile-3ds] {} unavailable", tc.cc.display()));
        return Err(fail("prepare.compilerMissing").into());
    }

    let work = paths.local.join("build-3ds");
    let gen = work.join("gen");
    let obj = work.join("obj");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&gen).map_err(|e| fail("fs.createFailed").with("path", gen.display()).detail(e))?;
    std::fs::create_dir_all(&obj).map_err(|e| fail("fs.createFailed").with("path", obj.display()).detail(e))?;

    // 1. Extract code + CRO/CRS/CRR modules via ctrx --code-only -> <local>/modules-<stem>
    let modules = modules_dir(paths, version);
    let _ = std::fs::remove_dir_all(&modules);
    std::fs::create_dir_all(&modules).map_err(|e| fail("fs.createFailed").with("path", modules.display()).detail(e))?;
    prepare::go_on(cancel)?;
    prepare::step(report, "extract", -1.0);
    prepare::run_or_cancel(&[prepare::s(&sdk.ctrx()), "--code-only".into(), prepare::s(dump_path), prepare::s(&modules)], cancel).map_err(|e| match e {
        Stop::Cancelled => prepare::cancelled(),
        Stop::Failed(out) => {
            prepare::log(paths, &format!("[ctrx] {out}"));
            String::from(fail("prepare.extractFailed"))
        }
    })?;
    let _ = std::fs::write(modules.join("ok"), format!("{} {}\n", sdk.version, version.stem));

    // 2. Emit generated C via recomp emit -> <local>/build-3ds/gen
    prepare::go_on(cancel)?;
    prepare::step(report, "recompile", -1.0);
    prepare::run_or_cancel(&[prepare::s(&sdk.recomp()), "emit".into(), prepare::s(&modules), prepare::s(&gen)], cancel).map_err(|e| match e {
        Stop::Cancelled => prepare::cancelled(),
        Stop::Failed(out) => {
            prepare::log(paths, &format!("[recomp] {out}"));
            String::from(fail("prepare.recompileFailed"))
        }
    })?;

    // 3. Compile generated *.c + sdk/module.c + sdk/arm_ops.c in parallel via prepare::compile_jobs
    prepare::go_on(cancel)?;
    let mut common = vec![prepare::s(&tc.cc), "-c".into(), "-O2".into(), "-ffp-contract=off".into(), "-fwrapv".into(), "-w".into()];
    if !cfg!(windows) {
        common.extend(["-fPIC".into(), "-fvisibility=hidden".into()]);
    }
    common.push(format!("-I{}", prepare::s(&sdk.sdk())));
    common.push(format!("-I{}", prepare::s(&gen)));

    let mut jobs: Vec<(Vec<String>, PathBuf)> = Vec::new();
    let mut objects: Vec<PathBuf> = Vec::new();
    let mut add = |source: PathBuf, name: String| {
        let out_obj = obj.join(format!("{name}.o"));
        let mut args = common.clone();
        args.extend([prepare::s(&source), "-o".into(), prepare::s(&out_obj)]);
        jobs.push((args, source));
        objects.push(out_obj);
    };
    for f in c_files(&gen) {
        let name = format!("gen_{}", f.file_stem().unwrap().to_string_lossy());
        add(f, name);
    }
    for name in ["module", "arm_ops"] {
        add(sdk.sdk().join(format!("{name}.c")), format!("sdk_{name}"));
    }
    if jobs.is_empty() {
        return Err(fail("prepare.recompileFailed").into());
    }
    prepare::compile_jobs(paths, &jobs, report, cancel)?;

    // 4. Link shared module <local>/game/3ds-<stem>/ie3_eur.{dll,so,dylib}
    prepare::go_on(cancel)?;
    prepare::step(report, "link", -1.0);
    let rsp_path = work.join("objects.rsp");
    let rsp: String = objects.iter().map(|o| format!("\"{}\"\n", prepare::s(o).replace('\\', "/"))).collect();
    std::fs::write(&rsp_path, rsp).map_err(|e| fail("fs.writeFailed").with("path", rsp_path.display()).detail(e))?;

    let mod_dir = module_dir(paths, version);
    let target = module_path(paths, version);
    std::fs::create_dir_all(&mod_dir).map_err(|e| fail("fs.createFailed").with("path", mod_dir.display()).detail(e))?;
    let staged = work.join(target.file_name().unwrap());
    let mut link = vec![prepare::s(&tc.cc)];
    if cfg!(target_os = "macos") {
        link.push("-dynamiclib".into());
    } else {
        link.push("-shared".into());
    }
    link.extend(["-o".into(), prepare::s(&staged), format!("@{}", prepare::s(&rsp_path))]);
    if !cfg!(target_os = "macos") {
        link.push("-lm".into());
    }
    prepare::run_or_cancel(&link, cancel).map_err(|e| match e {
        Stop::Cancelled => {
            let _ = std::fs::remove_file(&staged);
            prepare::cancelled()
        }
        Stop::Failed(out) => {
            prepare::log(paths, &format!("[link-3ds] {out}"));
            String::from(fail("prepare.linkFailed"))
        }
    })?;
    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&staged);
        return Err(prepare::cancelled());
    }
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&staged, &target).map_err(|e| fail("prepare.replaceFailed").detail(e))?;

    // 5. Copy clockwork runtime + runtime libraries, write stamp, clean temp directory.
    copy_runtime(paths, sdk)?;
    std::fs::write(stamp_file(paths, version), format!("{}\n", stamp(paths, sdk)))
        .map_err(|e| fail("fs.writeFailed").with("path", stamp_file(paths, version).display()).detail(e))?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_kit(dir: &Path) {
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("sdk")).unwrap();
        std::fs::write(dir.join("version.txt"), "0.1.0\n").unwrap();
        for b in ["clockwork", "ctrx", "recomp"] {
            std::fs::write(dir.join("bin").join(format!("{b}{EXE}")), b"bin").unwrap();
        }
        for s in ["recomp.h", "recomp_module.h", "module.c", "arm_ops.c"] {
            std::fs::write(dir.join("sdk").join(s), b"/* sdk */").unwrap();
        }
    }

    #[test]
    fn kit_validation_and_readiness() {
        let root = std::env::temp_dir().join(format!("ie-prep-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths { data: root.join("data"), shots: root.join("shots"), local: root.join("local"), single: false };
        let kit_dir = root.join("sdk-3ds");
        let ogre = cartridge::version_of("AXGP").unwrap();
        let fire = cartridge::version_of("BEEF").unwrap();

        // Missing or incomplete kit is rejected.
        assert!(Sdk3ds::open(kit_dir.clone()).is_none());
        fake_kit(&kit_dir);
        std::fs::remove_file(kit_dir.join("sdk/arm_ops.c")).unwrap();
        assert!(Sdk3ds::open(kit_dir.clone()).is_none());
        std::fs::write(kit_dir.join("sdk/arm_ops.c"), b"/* ok */").unwrap();
        let sdk = Sdk3ds::open(kit_dir.clone()).unwrap();
        assert_eq!(sdk.version, "0.1.0");
        assert!(sdk.supports(ogre));
        assert!(!sdk.supports(fire));

        // No dump yet: NeedsCartridge (with or without kit).
        assert_eq!(readiness_of(&paths, None, ogre), Readiness::NeedsCartridge);
        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::NeedsCartridge);

        // With dump but no kit: NoGameKit; with kit: NeedsBuild.
        let dump = root.join("ogre.3ds");
        std::fs::write(&dump, b"placeholder").unwrap();
        cartridge_3ds::save_dump_path(&paths.data, ogre, &dump).unwrap();
        assert_eq!(readiness_of(&paths, None, ogre), Readiness::NoGameKit);
        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::NeedsBuild);

        // Built module + clockwork + matching stamp: Ready.
        std::fs::create_dir_all(module_dir(&paths, ogre)).unwrap();
        std::fs::write(module_path(&paths, ogre), b"mod").unwrap();
        std::fs::write(clockwork_exe(&paths), b"exe").unwrap();
        std::fs::write(stamp_file(&paths, ogre), format!("{}\n", stamp(&paths, &sdk))).unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::Ready);

        // Building AXGP must never mark sibling editions (AXGZ, AXBP, AXBZ, AXSP, AXSZ) as Ready.
        for code in ["AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"] {
            let sibling = cartridge::version_of(code).unwrap();
            assert!(sdk.supports(sibling), "{code}");
            assert_ne!(module_dir(&paths, sibling), module_dir(&paths, ogre), "{code}");
            assert_ne!(module_path(&paths, sibling), module_path(&paths, ogre), "{code}");
            assert_ne!(stamp_file(&paths, sibling), stamp_file(&paths, ogre), "{code}");
            assert_ne!(modules_dir(&paths, sibling), modules_dir(&paths, ogre), "{code}");
            let sib_dump = root.join(format!("{code}.3ds"));
            std::fs::write(&sib_dump, b"placeholder").unwrap();
            cartridge_3ds::save_dump_path(&paths.data, sibling, &sib_dump).unwrap();
            assert_eq!(readiness_of(&paths, Some(&sdk), sibling), Readiness::NeedsBuild, "{code}");
        }

        // All 6 European 3DS editions have unique module dirs, module paths, stamps, and extracted dirs.
        let all_3ds: Vec<_> = ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"]
            .into_iter()
            .map(|c| cartridge::version_of(c).unwrap())
            .collect();
        let mod_dirs: std::collections::HashSet<_> = all_3ds.iter().map(|v| module_dir(&paths, v)).collect();
        let stamps: std::collections::HashSet<_> = all_3ds.iter().map(|v| stamp_file(&paths, v)).collect();
        let extracted: std::collections::HashSet<_> = all_3ds.iter().map(|v| modules_dir(&paths, v)).collect();
        assert_eq!((mod_dirs.len(), stamps.len(), extracted.len()), (6, 6, 6));

        // Kit bump triggers NeedsBuild.
        std::fs::write(kit_dir.join("version.txt"), "0.2.0\n").unwrap();
        let newer = Sdk3ds::open(kit_dir.clone()).unwrap();
        assert_eq!(readiness_of(&paths, Some(&newer), ogre), Readiness::NeedsBuild);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_undo_removes_new_pointer_and_build_dir() {
        let root = std::env::temp_dir().join(format!("ie-prep-3ds-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths { data: root.join("data"), shots: root.join("shots"), local: root.join("local"), single: false };
        let ogre = cartridge::version_of("AXGP").unwrap();
        let prev = game::version();
        let dump = root.join("ogre.3ds");
        std::fs::create_dir_all(paths.local.join("build-3ds/gen")).unwrap();
        std::fs::create_dir_all(paths.art_of(ogre)).unwrap();
        std::fs::write(paths.art_of(ogre).join(crate::art::ICON), b"png").unwrap();
        std::fs::write(&dump, b"dump").unwrap();
        cartridge_3ds::save_dump_path(&paths.data, ogre, &dump).unwrap();
        assert!(cartridge_3ds::has_dump(&paths, ogre));
        assert!(crate::art::icon(&paths.art_of(ogre)).is_some());

        undo(&paths, prev, Some(Added3ds { version: ogre, new: true }));
        assert!(!cartridge_3ds::has_dump(&paths, ogre));
        assert!(dump.is_file(), "player's original dump is never deleted");
        assert!(!paths.local.join("build-3ds").exists());
        assert!(!paths.art_of(ogre).exists());
        // The process-wide current version is not checked here: other tests running in parallel change it.

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prepare_extracts_3ds_icon_best_effort() {
        let root = std::env::temp_dir().join(format!("ie-prep-3ds-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths { data: root.join("data"), shots: root.join("shots"), local: root.join("local"), single: false };
        let prev = game::version();
        let cancel = AtomicBool::new(false);
        let noop = |_: Step| {};

        // Valid dump with SMDH icon: extracted even when no 3DS kit is installed yet.
        let smdh = cartridge_3ds::tests::synthetic_smdh_landmarks();
        let with_icon = root.join("ogre.3ds");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            &with_icon,
            cartridge_3ds::tests::synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&smdh)),
        )
        .unwrap();
        let ogre = cartridge::version_of("AXGP").unwrap();
        prepare(&paths, None, Some(&with_icon), None, &noop, &cancel).unwrap();
        assert!(crate::art::icon(&paths.art_of(ogre)).is_some());

        // Valid dump without SMDH icon: non-fatal, prepare still succeeds.
        let no_icon = root.join("bomb.3ds");
        std::fs::write(
            &no_icon,
            cartridge_3ds::tests::synthetic_3ds_with_icon(0x0004_0000_000F_7B00, "CTR-P-AXBP", true, None),
        )
        .unwrap();
        let bomb = cartridge::version_of("AXBP").unwrap();
        prepare(&paths, None, Some(&no_icon), None, &noop, &cancel).unwrap();
        assert!(crate::art::icon(&paths.art_of(bomb)).is_none());

        game::set_version(prev);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prepare_extracts_3ds_stills_and_icon_best_effort() {
        let root = std::env::temp_dir().join(format!("ie-prep-3ds-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let paths = Paths { data: root.join("data"), shots: root.join("shots"), local: root.join("local"), single: false };
        let prev = game::version();
        let cancel = AtomicBool::new(false);
        let noop = |_: Step| {};

        let smdh = cartridge_3ds::tests::synthetic_smdh_landmarks();
        let still = crate::art::tests::synthetic_sszl_ctpk_rgba5551(16, 16, 12, 8, (31u16 << 6) | 1);
        let fa = cartridge_3ds::tests::synthetic_b123(&[
            ("en/inazuma3/data_iz/a_data_replace/ending/data/ie3_end_edu00f.arc", &still),
            ("en/inazuma3/data_iz/a_data_replace/ending/data/ie3_end_edu05.arc", &still),
        ]);
        let spark_dump = root.join("spark.3ds");
        std::fs::write(
            &spark_dump,
            cartridge_3ds::tests::synthetic_3ds_with_icon_and_romfs(
                0x0004_0000_000F_7D00,
                "CTR-P-AXSP",
                Some(&smdh),
                &[("archive_sp.fa", &fa)],
            ),
        )
        .unwrap();
        let spark = cartridge::version_of("AXSP").unwrap();
        prepare(&paths, None, Some(&spark_dump), None, &noop, &cancel).unwrap();
        assert!(crate::art::ready(&paths.art_of(spark)).is_some());
        assert!(paths.art_of(spark).join("a05.png").is_file());
        assert!(crate::art::icon(&paths.art_of(spark)).is_some());

        game::set_version(prev);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// End-to-end pipeline on Unix: synthetic valid .3ds -> fake ctrx/recomp -> real cc compile
    /// and link -> Ready with module, clockwork, runtime lib, stamp and cleaned temp dir.
    #[cfg(unix)]
    #[test]
    fn full_pipeline_builds_shared_module() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!("ie-prep-3ds-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths { data: root.join("data"), shots: root.join("shots"), local: root.join("local"), single: false };
        let kit = root.join("sdk-3ds");
        std::fs::create_dir_all(kit.join("bin")).unwrap();
        std::fs::create_dir_all(kit.join("sdk")).unwrap();
        std::fs::create_dir_all(kit.join("lib")).unwrap();
        std::fs::create_dir_all(kit.join("achievements")).unwrap();
        std::fs::write(kit.join("version.txt"), "0.1.0\n").unwrap();
        std::fs::write(kit.join("lib/libSDL3.so.0"), b"sdl3").unwrap();
        std::fs::write(kit.join("achievements/achievements.json"), br#"{"version":1,"achievements":[]}"#).unwrap();

        let write_script = |path: PathBuf, body: &str| {
            std::fs::write(&path, body).unwrap();
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).unwrap();
        };
        write_script(kit.join("bin/clockwork"), "#!/bin/sh\nexit 0\n");
        write_script(
            kit.join("bin/ctrx"),
            "#!/bin/sh\n# expects --code-only <dump> <out>\nmkdir -p \"$3\"\necho ok > \"$3/code.bin\"\n",
        );
        write_script(
            kit.join("bin/recomp"),
            "#!/bin/sh\n# expects emit <modules> <gen>\nmkdir -p \"$3\"\ncat > \"$3/gen_00.c\" <<'EOF'\n#include \"recomp.h\"\nint gen_fn(void) { return 42; }\nEOF\n",
        );
        std::fs::write(kit.join("sdk/recomp.h"), "int gen_fn(void);\n").unwrap();
        std::fs::write(kit.join("sdk/recomp_module.h"), "int mod_entry(void);\n").unwrap();
        std::fs::write(
            kit.join("sdk/module.c"),
            "#include \"recomp.h\"\n#include \"recomp_module.h\"\n__attribute__((visibility(\"default\"))) int mod_entry(void) { return gen_fn(); }\n",
        )
        .unwrap();
        std::fs::write(kit.join("sdk/arm_ops.c"), "int arm_add(int a, int b) { return a + b; }\n").unwrap();

        // Build a minimal valid synthetic AXGP .3ds dump.
        let dump = root.join("ie3ogre.3ds");
        let part0_off_mu: u32 = 0x20;
        let part0_size_mu: u32 = 0x07;
        let mut raw = vec![0u8; (part0_off_mu + part0_size_mu) as usize * 0x200];
        raw[0x100..0x104].copy_from_slice(b"NCSD");
        raw[0x120..0x124].copy_from_slice(&part0_off_mu.to_le_bytes());
        raw[0x124..0x128].copy_from_slice(&part0_size_mu.to_le_bytes());
        let ncch = part0_off_mu as usize * 0x200;
        raw[ncch + 0x100..ncch + 0x104].copy_from_slice(b"NCCH");
        raw[ncch + 0x104..ncch + 0x108].copy_from_slice(&part0_size_mu.to_le_bytes());
        raw[ncch + 0x118..ncch + 0x120].copy_from_slice(&0x0004_0000_000F_7F00u64.to_le_bytes());
        raw[ncch + 0x150..ncch + 0x15A].copy_from_slice(b"CTR-P-AXGP");
        raw[ncch + 0x18D] = 0x02;
        raw[ncch + 0x18F] = 0x04;
        raw[ncch + 0x1A0..ncch + 0x1A4].copy_from_slice(&3u32.to_le_bytes());
        raw[ncch + 0x1A4..ncch + 0x1A8].copy_from_slice(&2u32.to_le_bytes());
        raw[ncch + 0x1B0..ncch + 0x1B4].copy_from_slice(&5u32.to_le_bytes());
        raw[ncch + 0x1B4..ncch + 0x1B8].copy_from_slice(&2u32.to_le_bytes());
        raw[ncch + 5 * 0x200..ncch + 5 * 0x200 + 4].copy_from_slice(b"IVFC");
        std::fs::write(&dump, &raw).unwrap();

        let sdk = Sdk3ds::open(kit).unwrap();
        let ogre = cartridge::version_of("AXGP").unwrap();
        let cancel = AtomicBool::new(false);
        let steps = std::sync::Mutex::new(Vec::<&'static str>::new());
        let report = |s: Step| steps.lock().unwrap().push(s.step);

        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::NeedsCartridge);
        let checked = cartridge_3ds::check_file(&dump).unwrap();
        assert_eq!(checked.code, "AXGP");
        cartridge_3ds::save_dump_path(&paths.data, ogre, &dump).unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::NeedsBuild);

        build(&paths, &sdk, ogre, &dump, &report, &cancel).unwrap();

        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::Ready);
        assert!(module_path(&paths, ogre).is_file());
        assert!(clockwork_exe(&paths).is_file());
        assert!(paths.game().join("libSDL3.so.0").is_file());
        assert!(paths.game().join("achievements/achievements.json").is_file());
        assert!(stamp_file(&paths, ogre).is_file());
        assert!(!paths.local.join("build-3ds").exists());
        assert_eq!(cartridge_3ds::resolve_dump(&paths, ogre).unwrap(), std::fs::canonicalize(&dump).unwrap());
        let seen = steps.lock().unwrap();
        assert!(seen.contains(&"extract") && seen.contains(&"recompile") && seen.contains(&"compile") && seen.contains(&"link"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn launch_command_sets_cli_flags_and_env() {
        let root = std::env::temp_dir().join(format!("ie-launch-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let game_dir = root.join("game");
        std::fs::create_dir_all(&game_dir).unwrap();
        let exe = game_dir.join(format!("clockwork{EXE}"));
        let dump = root.join("ie3.3ds");
        let data = root.join("data");
        let shots = root.join("shots");
        let cfg = data.join("ie3ogre.ini");

        let cmd = launch_command(&exe, &dump, &data, &shots, &cfg, &game_dir, &game_dir, false);
        let args: Vec<std::ffi::OsString> = cmd.get_args().map(|a| a.to_os_string()).collect();
        assert_eq!(
            args,
            vec![
                std::ffi::OsString::from("--play"),
                std::ffi::OsString::from("--data-dir"),
                data.as_os_str().to_os_string(),
                std::ffi::OsString::from("--shots-dir"),
                shots.as_os_str().to_os_string(),
                std::ffi::OsString::from("--config"),
                cfg.as_os_str().to_os_string(),
                std::ffi::OsString::from("--module-dir"),
                game_dir.as_os_str().to_os_string(),
                dump.as_os_str().to_os_string(),
            ]
        );
        let envs: std::collections::BTreeMap<String, Option<std::ffi::OsString>> =
            cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|s| s.to_os_string()))).collect();
        assert_eq!(envs.get("NTR_DATA_DIR").and_then(|v| v.as_ref()), Some(&data.as_os_str().to_os_string()));
        assert_eq!(envs.get("NTR_SHOTS_DIR").and_then(|v| v.as_ref()), Some(&shots.as_os_str().to_os_string()));
        assert_eq!(envs.get("NTR_CONFIG").and_then(|v| v.as_ref()), Some(&cfg.as_os_str().to_os_string()));
        assert_eq!(envs.get("IE3_MODULE_DIR").and_then(|v| v.as_ref()), Some(&game_dir.as_os_str().to_os_string()));
        assert_eq!(
            envs.get(crate::process::RESTART_ENV).and_then(|v| v.as_ref()),
            Some(&std::ffi::OsString::from(crate::process::RESTART_CODE.to_string()))
        );
        assert!(!envs.contains_key("NTR_DIAGNOSTIC"));

        let diag_cmd = launch_command(&exe, &dump, &data, &shots, &cfg, &game_dir, &game_dir, true);
        let diag_envs: std::collections::BTreeMap<String, Option<std::ffi::OsString>> =
            diag_cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|s| s.to_os_string()))).collect();
        assert_eq!(diag_envs.get("NTR_DIAGNOSTIC").and_then(|v| v.as_ref()), Some(&std::ffi::OsString::from("1")));

        let _ = std::fs::remove_dir_all(&root);
    }

    fn contains_troubleshoot_word(line: &str) -> Option<&'static str> {
        let lower = line.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        for word in ["missing", "not found", "error", "failed"] {
            let mut start = 0;
            while let Some(pos) = lower[start..].find(word) {
                let abs = start + pos;
                let end = abs + word.len();
                let left_ok = abs == 0 || !is_word(bytes[abs - 1]);
                let right_ok = end == bytes.len() || !is_word(bytes[end]);
                if left_ok && right_ok {
                    return Some(word);
                }
                start = abs + 1;
            }
        }
        None
    }

    fn run_clockwork_burst(mut cmd: std::process::Command, timeout_secs: u64) -> (std::process::ExitStatus, String) {
        use std::io::Read;
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().expect("failed to spawn clockwork");
        let drain = |pipe: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut p) = pipe {
                    let _ = p.read_to_end(&mut buf);
                }
                buf
            })
        };
        let out_h = drain(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let err_h = drain(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
        let status = loop {
            if let Some(st) = child.try_wait().expect("try_wait failed") {
                break st;
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                break child.wait().expect("wait after kill failed");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let mut combined = out_h.join().unwrap_or_default();
        combined.extend_from_slice(&err_h.join().unwrap_or_default());
        (status, String::from_utf8_lossy(&combined).into_owned())
    }

    /// Live end-to-end verification of the launcher-to-IE3-3DS pipeline with a real decrypted
    /// Inazuma Eleven 3 (.3ds) dump and built 3DS kit/module (strictly outside any git repo).
    ///
    /// Usage:
    ///   IE3_ROM="/path/to/Inazuma Eleven 3 - Team Ogre Attacks! (Europe) (En,Fr,De).3ds" \
    ///   IE3_KIT="/path/to/kit" \
    ///   IE3_MODULE_DIR="/path/to/mod" \
    ///   cargo test --manifest-path src-tauri/Cargo.toml --lib real_ie3 -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie3_3ds_launcher_e2e() {
        let rom_path = PathBuf::from(std::env::var("IE3_ROM").expect("set IE3_ROM to a decrypted IE3 .3ds dump"));
        assert!(rom_path.is_file(), "IE3_ROM does not exist: {}", rom_path.display());

        // 1. Validate the real .3ds cartridge dump via streaming header checks.
        let checked = cartridge_3ds::check_file(&rom_path).expect("cartridge_3ds::check_file failed");
        assert_eq!(checked.code, "AXGP");
        assert_eq!(checked.product_code, "CTR-P-AXGP");
        assert_eq!(checked.program_id, 0x0004_0000_000F_7F00);
        assert_eq!(checked.region, "EU");

        let ogre = cartridge::version_of(&checked.code).expect("AXGP version must exist");
        let bomb = cartridge::version_of("AXBP").expect("AXBP version must exist");
        assert_eq!(ogre.id, "ogre");
        assert_eq!(ogre.game, "ie3");
        assert_eq!(ogre.platform, "3ds");
        assert_eq!(ogre.stem, "ie3ogre");
        assert_eq!(ogre.region, "EU");
        assert_eq!(ogre.languages, &["en", "fr", "de"]);
        assert_eq!(ogre.title, "Inazuma Eleven 3: Team Ogre Attacks!");
        println!("[e2e] cartridge verified: {} ({}, {:016X}, {:?})", ogre.title, checked.product_code, checked.program_id, ogre.languages);

        // 2. Stage isolated scratch directory strictly under /tmp (never inside the repo).
        let scratch = std::env::var_os("IE3_E2E_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("ie3-launcher-e2e"));
        let _ = std::fs::remove_dir_all(&scratch);
        let paths = Paths::catalog(scratch.clone());
        std::fs::create_dir_all(&paths.data).unwrap();
        std::fs::create_dir_all(&paths.shots).unwrap();
        std::fs::create_dir_all(paths.game()).unwrap();

        // Persist and resolve dump path without copying the ~2 GiB dump.
        let ptr_file = cartridge_3ds::save_dump_path(&paths.data, ogre, &rom_path).expect("save_dump_path failed");
        assert!(ptr_file.is_file());
        let resolved_dump = cartridge_3ds::resolve_dump(&paths, ogre).expect("resolve_dump returned None");
        assert_eq!(resolved_dump, std::fs::canonicalize(&rom_path).unwrap());

        // 3. Stage kit runtime and verify no shared_font.bin is present anywhere in scratch.
        let kit_dir = std::env::var_os("IE3_KIT").map(PathBuf::from);
        if let Some(ref kd) = kit_dir {
            let sdk = Sdk3ds::open(kd.clone()).unwrap_or_else(|| panic!("invalid IE3_KIT: {}", kd.display()));
            assert!(sdk.supports(ogre));
            copy_runtime(&paths, &sdk).expect("copy_runtime failed");
        }
        let clockwork = if let Some(explicit) = std::env::var_os("IE3_CLOCKWORK").filter(|v| !v.is_empty()) {
            PathBuf::from(explicit)
        } else if kit_dir.is_some() {
            clockwork_exe(&paths)
        } else {
            panic!("set IE3_KIT (or IE3_CLOCKWORK) to run the live clockwork E2E test");
        };
        assert!(clockwork.is_file(), "clockwork executable missing: {}", clockwork.display());

        let module_dir = if let Some(d) = std::env::var_os("IE3_MODULE_DIR").filter(|v| !v.is_empty()) {
            PathBuf::from(d)
        } else if let Some(m) = std::env::var_os("IE3_MODULE").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(m);
            if p.is_file() { p.parent().unwrap().to_path_buf() } else { p }
        } else {
            module_dir(&paths, ogre)
        };
        assert!(
            module_dir.join(format!("{}{DLL_EXT}", ogre.config)).is_file(),
            "3DS game module missing in {}",
            module_dir.display()
        );
        assert!(!paths.data.join("sysdata/shared_font.bin").exists(), "test must run without shared_font.bin");

        // 4. Write launcher config with 0.1.33 settings + sibling propagation, then boot clockwork.
        std::fs::write(game::ini_of(&paths.data, bomb), "; sibling\n[video]\nhud_size = 95\n").unwrap();
        let written = crate::game_settings::write_for(
            &paths.data,
            ogre,
            &std::collections::BTreeMap::from([
                ("video.widescreen".into(), "16:10".into()),
                ("video.fps_cap".into(), "30".into()),
                ("video.second_window".into(), "true".into()),
                ("video.resolution_3d".into(), "auto".into()),
                ("ui.language".into(), "fr".into()),
                ("game.language".into(), "fr".into()),
                ("keyboard.A".into(), "Space".into()),
                ("gamepad.A".into(), "south".into()),
            ]),
        )
        .expect("game_settings::write_for failed");
        assert_eq!(written["video.widescreen"], "16:10");
        assert_eq!(written["video.fps_cap"], "30");
        assert_eq!(written["video.second_window"], "true");
        assert_eq!(written["video.resolution_3d"], "auto");
        let bomb_raw = std::fs::read_to_string(game::ini_of(&paths.data, bomb)).unwrap();
        assert_eq!(game::ini_get(&bomb_raw, "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(game::ini_get(&bomb_raw, "gamepad", "A").as_deref(), Some("south"));

        let config_path = game::ini_of(&paths.data, ogre);
        let shot_prefix = paths.shots.join("e2e_custom_");
        let mut cmd = launch_command(&clockwork, &resolved_dump, &paths.data, &paths.shots, &config_path, &module_dir, &paths.game(), false);
        cmd.env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy")
            .env("YW2_WINDOW_SCREENSHOT", format!("{}:120:1:1", shot_prefix.display()));

        let (status, output) = run_clockwork_burst(cmd, 30);
        println!("[e2e] custom-config clockwork exit: {status}\n--- clockwork output ---\n{output}--- end output ---");
        assert!(status.success(), "clockwork exited unsuccessfully ({status}):\n{output}");
        assert!(output.contains("config: loaded settings from"), "expected launcher config to be loaded:\n{output}");
        assert!(output.contains("dump: program 00040000000f7f00"), "expected AXGP program id in log:\n{output}");
        assert!(output.contains("APT: using built-in fallback shared font"), "expected in-memory OFL shared font:\n{output}");
        assert!(output.contains("ldr:ro:"), "expected static module load:\n{output}");
        assert!(output.contains("cro: ina_menu"), "expected ina_menu CRO load:\n{output}");
        assert!(!output.contains("fatal:") && !output.contains("guest memory fault"), "unexpected fault:\n{output}");
        for line in output.lines() {
            if let Some(word) = contains_troubleshoot_word(line) {
                panic!("RecompLauncher Troubleshoot trigger word {word:?} found in normal startup line: {line}");
            }
        }
        let shot_file = paths.shots.join("e2e_custom_0.png");
        let shot_bytes = std::fs::read(&shot_file).expect("120-frame screenshot should exist");
        assert!(shot_bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "screenshot is not a valid PNG");

        // Verify launcher config round-trips cleanly after clockwork ran.
        let after_raw = std::fs::read_to_string(&config_path).unwrap();
        let after = crate::game_settings::read_text_for(&after_raw, true);
        assert_eq!(after["video.widescreen"], "16:10");
        assert_eq!(after["video.fps_cap"], "30");
        assert_eq!(after["video.second_window"], "true");
        assert_eq!(after["video.resolution_3d"], "auto");
        assert_eq!(after["ui.language"], "fr");
        assert_eq!(after["game.language"], "fr");
        assert_eq!(after["keyboard.A"], "Space");
        assert_eq!(after["gamepad.A"], "south");
        assert_eq!(after["keyboard.by_position"], "true");

        // 5. Second burst with no pre-existing INI: clockwork generates default ie3ogre.ini,
        //    which must match AGENTS.md §6 defaults and round-trip cleanly through game_settings.
        let default_data = scratch.join("data-default");
        let default_shots = scratch.join("shots-default");
        std::fs::create_dir_all(&default_data).unwrap();
        std::fs::create_dir_all(&default_shots).unwrap();
        let default_cfg = game::ini_of(&default_data, ogre);
        let default_shot_prefix = default_shots.join("e2e_default_");
        let mut cmd2 = launch_command(&clockwork, &resolved_dump, &default_data, &default_shots, &default_cfg, &module_dir, &paths.game(), false);
        cmd2.env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy")
            .env("YW2_WINDOW_SCREENSHOT", format!("{}:120:1:1", default_shot_prefix.display()));

        let (status2, output2) = run_clockwork_burst(cmd2, 30);
        println!("[e2e] default-config clockwork exit: {status2}\n--- clockwork output ---\n{output2}--- end output ---");
        assert!(status2.success(), "default-config clockwork failed ({status2}):\n{output2}");
        assert!(output2.contains("config: wrote default settings to"), "expected default INI creation:\n{output2}");
        assert!(output2.contains("APT: using built-in fallback shared font"), "expected in-memory OFL shared font:\n{output2}");
        for line in output2.lines() {
            if let Some(word) = contains_troubleshoot_word(line) {
                panic!("RecompLauncher Troubleshoot trigger word {word:?} found in default startup line: {line}");
            }
        }
        let gen_raw = std::fs::read_to_string(&default_cfg).expect("clockwork should write default ie3ogre.ini");
        assert_eq!(game::ini_get(&gen_raw, "audio", "mute_unfocused").as_deref(), Some("false"));
        assert_eq!(game::ini_get(&gen_raw, "ui", "achievement_popups").as_deref(), Some("true"));
        assert_eq!(game::ini_get(&gen_raw, "game", "rewind_seconds"), None, "3DS INI omits DS-only rewind_seconds");
        let gen = crate::game_settings::read_text_for(&gen_raw, true);
        assert_eq!(gen["video.fullscreen"], "true");
        assert_eq!(gen["video.vsync"], "auto");
        assert_eq!(gen["video.widescreen"], "auto");
        assert_eq!(gen["video.resolution_3d"], "2");
        assert_eq!(gen["video.filter"], "nearest");
        assert_eq!(gen["video.smooth_textures"], "false");
        assert_eq!(gen["video.post_aa"], "off");
        assert_eq!(gen["video.upscaler"], "off");
        assert_eq!(gen["video.api"], "auto");
        assert_eq!(gen["audio.volume"], "35");
        assert_eq!(gen["ui.button_icons"], "auto");
        assert_eq!(gen["game.fast_forward_speed"], "4");
        // Kept in read_text_for's schema map for cross-platform compatibility while omitted from 3DS INIs.
        assert_eq!(gen["game.rewind_seconds"], "30");
        assert_eq!(gen["ui.language"], "en");
        assert_eq!(gen["game.language"], "auto");
        assert_eq!(gen["keyboard.by_position"], "true");

        if std::env::var_os("IE3_E2E_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&scratch);
        }
    }
}
