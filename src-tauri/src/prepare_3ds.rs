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
/// otherwise `<local>/kit-3ds/`.
pub fn sdk_dir(paths: &Paths) -> PathBuf {
    if let Some(d) = std::env::var_os(KIT_DIR_VAR).filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    bundled_kit().unwrap_or_else(|| paths.local.join("kit-3ds"))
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

/// Compiled 3DS game module (`<local>/game/ie3_eur.{dll,so,dylib}`).
pub fn module_path(paths: &Paths, v: &Version) -> PathBuf {
    paths.game().join(format!("{}{DLL_EXT}", v.config))
}

/// Runtime executable copied beside the module (`<local>/game/clockwork(.exe)`).
pub fn clockwork_exe(paths: &Paths) -> PathBuf {
    paths.game().join(format!("clockwork{EXE}"))
}

/// Build stamp recording the 3DS kit and compiler version (`<local>/game-ie3_eur.version`).
pub fn stamp_file(paths: &Paths, v: &Version) -> PathBuf {
    paths.local.join(format!("game-{}.version", v.config))
}

/// Extracted code + CRO/CRS/CRR modules (`<local>/modules-ie3_eur`).
pub fn modules_dir(paths: &Paths, v: &Version) -> PathBuf {
    paths.local.join(format!("modules-{}", v.config))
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
    format!("{} {}", sdk.version, tc.id)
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
        prepare::log(paths, &format!("[cartridge-3ds] {} ({}, {:016X})", version.code, checked.product_code, checked.program_id));
        (version, resolved)
    } else {
        let version = game::version();
        let dump = cartridge_3ds::resolve_dump(paths, version).ok_or_else(|| String::from(fail("prepare.cartridgeMissing")))?;
        prepare::step(report, "verify", 0.0);
        cartridge_3ds::check_file(&dump)?;
        prepare::step(report, "verify", 1.0);
        prepare::go_on(cancel)?;
        (version, dump)
    };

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

    // 1. Extract code + CRO/CRS/CRR modules via ctrx --code-only -> <local>/modules-ie3_eur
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
    let _ = std::fs::write(modules.join("ok"), format!("{} {}\n", sdk.version, version.config));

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

    // 4. Link shared module ie3_eur.{dll,so,dylib}
    prepare::go_on(cancel)?;
    prepare::step(report, "link", -1.0);
    let rsp_path = work.join("objects.rsp");
    let rsp: String = objects.iter().map(|o| format!("\"{}\"\n", prepare::s(o).replace('\\', "/"))).collect();
    std::fs::write(&rsp_path, rsp).map_err(|e| fail("fs.writeFailed").with("path", rsp_path.display()).detail(e))?;

    let target = module_path(paths, version);
    std::fs::create_dir_all(paths.game()).map_err(|e| fail("fs.createFailed").with("path", paths.game().display()).detail(e))?;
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
        std::fs::create_dir_all(paths.game()).unwrap();
        std::fs::write(module_path(&paths, ogre), b"mod").unwrap();
        std::fs::write(clockwork_exe(&paths), b"exe").unwrap();
        std::fs::write(stamp_file(&paths, ogre), format!("{}\n", stamp(&paths, &sdk))).unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ogre), Readiness::Ready);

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
        std::fs::write(&dump, b"dump").unwrap();
        cartridge_3ds::save_dump_path(&paths.data, ogre, &dump).unwrap();
        assert!(cartridge_3ds::has_dump(&paths, ogre));

        undo(&paths, prev, Some(Added3ds { version: ogre, new: true }));
        assert!(!cartridge_3ds::has_dump(&paths, ogre));
        assert!(dump.is_file(), "player's original dump is never deleted");
        assert!(!paths.local.join("build-3ds").exists());
        assert_eq!(game::version().code, prev.code);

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
        std::fs::write(kit.join("version.txt"), "0.1.0\n").unwrap();
        std::fs::write(kit.join("lib/libSDL3.so.0"), b"sdl3").unwrap();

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
        assert!(stamp_file(&paths, ogre).is_file());
        assert!(!paths.local.join("build-3ds").exists());
        assert_eq!(cartridge_3ds::resolve_dump(&paths, ogre).unwrap(), std::fs::canonicalize(&dump).unwrap());
        let seen = steps.lock().unwrap();
        assert!(seen.contains(&"extract") && seen.contains(&"recompile") && seen.contains(&"compile") && seen.contains(&"link"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
