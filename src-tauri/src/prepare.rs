//! Preparing the game on the player's machine (roadmap 2.3.e-6, decision record 0005), without
//! the C++ launcher: cartridge → data pack and code modules (once), then modules → `ntr-recomp`
//! → C++ → executable (again after each kit update).
//!
//! The kit (`sdk/`, next to the launcher) brings `ntr-recomp` (and `dsd` for older launchers), the C++ runtime, and on
//! Windows the compiler to download (`toolchain.txt`, checked by SHA-256). Everything built goes
//! into the player's local folder (`%LOCALAPPDATA%\IE Recomp`):
//!
//! ```text
//! cartridge/ie2firestorm.nds  the cartridge copy (ie2blizzard.nds for Tempête de Glace)
//! modules/                    the code extracted by `ntr-recomp extract` (arm9, arm9_overlays) and "ok"
//!                             (modules-ie1/ for IE1: each game has its own)
//! game/                       ie2(.exe), ie2firestorm.pak (and ie2blizzard.pak), SDL3, achievements/: the ready game
//!                             (ie1(.exe), ie1.pak and achievements-ie1/ next to them for IE1)
//! art-ie2firestorm/           the pictures read from the cartridge (art-ie2blizzard/ for Tempête de Glace)
//! tools/                      the compiler (Windows)
//! build/                      the work in progress (erased at the end)
//! game.version                the kit and compiler that built game/ (game-ie1.version for IE1)
//! ```
//!
//! A kit may hold several games (`games=ie2fr,ie1` in its `game.txt`, `versions=` listing the
//! versions of all of them): each game's own files (`game.txt`, `manifest.tsv`, `dsprot.tsv`,
//! `code_variants.tsv`, `icon.ico`, `achievements/`) are in `games/<game>/`, and the version
//! played picks the game that is built (`Sdk::for_version`). The first game's files are also at
//! the top of the kit, where a kit of one game has them.

use crate::cartridge::{versions, Version};
use crate::error::fail;
use crate::{cartridge, game, paths::Paths, settings};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
/// The kit and compiler that built the game (in the local folder).
const STAMP: &str = "game.version";

/// The kit: `IE_SDK_DIR` (development: a kit folder read in place, nothing else changes),
/// otherwise `kit/` in the local folder when `IE_RECOMP_DEV_KIT` gives a development kit
/// (installed there, updates.rs), otherwise `sdk/` next to the launcher if there is one,
/// otherwise the one the launcher downloaded (`kit/` in the local folder, updates.rs).
pub fn sdk_dir(paths: &Paths) -> PathBuf {
    if let Some(d) = std::env::var_os("IE_SDK_DIR") {
        return PathBuf::from(d);
    }
    if crate::updates::dev_kit_source().is_some() {
        return crate::updates::kit_dir(paths);
    }
    // The kit in the archive (catalog.rs): beside the launcher, or at the AppImage's root.
    crate::catalog::bundled_kit().unwrap_or_else(|| crate::updates::kit_dir(paths))
}

pub(crate) fn read(path: &Path) -> String {
    std::fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// "key=value" from a kit file (`toolchain.txt`, `game.txt`).
pub(crate) fn value(text: &str, key: &str) -> String {
    text.lines().find_map(|l| l.strip_prefix(&format!("{key}="))).map(|v| v.trim().to_string()).unwrap_or_default()
}

#[derive(Clone)]
pub struct Sdk {
    pub dir: PathBuf,
    /// The game's own files (manifest, DS Protect list, icon, achievements): `dir`, or
    /// `games/<game>/` in a kit of several games.
    pub files: PathBuf,
    /// The games of a kit of several games (`games=` in `game.txt`), the main one first.
    pub games: Vec<String>,
    pub version: String,
    /// The kit's game (`ie2fr`) and the name of its executable (`ie2`).
    pub game: String,
    pub stem: String,
    /// The executable's file name (without `.exe`): `stem`, or the game's own name when another
    /// game of the kit has the same stem (a region's game: `ie2en` beside `ie2fr`'s `ie2`).
    pub exe: String,
    /// The kit's game names the player's files after the version (`ie2firestorm.ini`,
    /// `versions=` in `game.txt`); older kits' read `ie2.ini` (rename.rs, `play`).
    pub version_files: bool,
    /// The game codes of the versions it plays (`versions=` in `game.txt`: `BEEF:ie2firestorm,...`);
    /// empty for older kits, which play IE2's two.
    pub codes: Vec<String>,
}

impl Sdk {
    /// The kit builds the game of this version: IE2's kit plays Tempête de Feu and de Glace, IE1's
    /// (`game=ie1`, `versions=YEEF:ie1`) plays IE1. A version of another game keeps its cartridge
    /// copy (the editor reads it) but waits for its own kit (`Readiness::NoGameKit`).
    pub fn supports(&self, v: &Version) -> bool {
        if self.codes.is_empty() {
            // Older kits play the French IE2 only.
            return v.config == versions()[0].config;
        }
        self.codes.iter().any(|c| c == v.code)
    }

    /// The kit as seen by the game of this version: in a kit of several games, that game's
    /// name, executable and files (`games/<game>/`); otherwise the kit itself.
    pub fn for_version(&self, v: &Version) -> Sdk {
        for g in &self.games {
            let files = self.dir.join("games").join(g);
            let Some(mut sub) = Sdk::read_game(self.dir.clone(), files, self.version.clone()) else { continue };
            if sub.codes.iter().any(|c| c == v.code) {
                sub.games = self.games.clone();
                // Two games of the kit named alike would build the same executable: the one that
                // is not the main game takes its own name.
                let clash = self.games.iter().filter(|o| *o != g).any(|o| value(&read(&self.dir.join("games").join(o).join("game.txt")), "stem") == sub.stem);
                if clash && !sub.is_main() {
                    sub.exe = sub.game.clone();
                }
                return sub;
            }
        }
        self.clone()
    }

    /// The kit's main game (the first one): it keeps the local folder's first names
    /// (`modules/`, `game.version`, `achievements/`).
    fn is_main(&self) -> bool {
        self.games.first().is_none_or(|g| *g == self.game)
    }

    /// `modules`, `game.version`: IE2's names; another game adds its own (`modules-ie1`).
    fn local_name(&self, base: &str) -> String {
        if self.game == "ie2fr" || self.game == "boej" { base.to_string() } else { format!("{base}-{}", self.game) }
    }

    /// The game's code modules, extracted from its cartridge.
    pub fn modules(&self, paths: &Paths) -> PathBuf {
        paths.local.join(self.local_name("modules"))
    }

    fn stamp_file(&self, paths: &Paths) -> PathBuf {
        let name = self.local_name("game");
        paths.local.join(if name == "game" { STAMP.to_string() } else { format!("{name}.version") })
    }

    /// The modules are there, and they are this game's ("ok" holds the kit version, then the
    /// game since kits of several games; older ones only the version).
    pub(crate) fn has_modules(&self, paths: &Paths) -> bool {
        let ok = read(&self.modules(paths).join("ok"));
        self.modules(paths).join("ok").is_file() && ok.split_whitespace().nth(1).is_none_or(|g| g == self.game)
    }

    /// The achievements' folder next to the executable: `achievements`, `achievements-ie1` for
    /// a game that is not the kit's main one (the game reads its own first).
    pub(crate) fn achievements_name(&self) -> String {
        if self.is_main() { "achievements".into() } else { format!("achievements-{}", self.exe) }
    }

    /// game.txt of a kit (or of one of its games, `games/<game>/game.txt`).
    fn read_game(dir: PathBuf, files: PathBuf, version: String) -> Option<Sdk> {
        let g = read(&files.join("game.txt"));
        if g.is_empty() && files != dir {
            return None;
        }
        let game = Some(value(&g, "game")).filter(|s| !s.is_empty()).unwrap_or_else(|| "ie2fr".into());
        let stem = Some(value(&g, "stem")).filter(|s| !s.is_empty()).unwrap_or_else(|| "ie2".into());
        let versions = value(&g, "versions");
        let version_files = !versions.is_empty();
        let codes = versions.split(',').filter_map(|e| e.split(':').next()).map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
        let games = value(&g, "games").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let exe = stem.clone();
        Some(Sdk { dir, files, games, version, game, stem, exe, version_files, codes })
    }
}

impl Sdk {
    pub fn open(dir: PathBuf) -> Option<Sdk> {
        let version = read(&dir.join("version.txt"));
        if version.is_empty() {
            return None;
        }
        // The versions and dumps the kit knows (a region added by the engine, renamed files).
        cartridge::load_kit(&dir);
        Sdk::read_game(dir.clone(), dir, version)
    }
}

/// The compiler: llvm-mingw in `tools/` on Windows, the system's elsewhere.
struct Toolchain {
    dir: String,
    cxx: PathBuf,
}

fn toolchain(paths: &Paths, sdk: &Sdk) -> Toolchain {
    if cfg!(windows) {
        let dir = value(&read(&sdk.dir.join("toolchain.txt")), "dir");
        let cxx = paths.local.join("tools").join(&dir).join("bin").join("x86_64-w64-mingw32-clang++.exe");
        Toolchain { dir, cxx }
    } else {
        Toolchain { dir: String::new(), cxx: PathBuf::from(std::env::var("CXX").unwrap_or_else(|_| "c++".into())) }
    }
}

fn stamp(paths: &Paths, sdk: &Sdk) -> String {
    let tc = toolchain(paths, sdk);
    format!("{} {}", sdk.version, if tc.dir.is_empty() { tc.cxx.display().to_string() } else { tc.dir })
}

/// The game must be rebuilt (a new development kit, even with the same version number): the
/// stamp of the prepared game is removed, `readiness` then answers `NeedsBuild`.
pub fn forget_build(paths: &Paths) {
    let _ = std::fs::remove_file(paths.local.join(STAMP));
    // Every game's (game-ie1.version...).
    for e in std::fs::read_dir(&paths.local).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("game-") && name.ends_with(".version") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn game_exe(paths: &Paths, sdk: &Sdk) -> PathBuf {
    paths.game().join(format!("{}{EXE}", sdk.exe))
}

/// The executable that plays version `v`: its game's in the kit, `clockwork` for 3DS, else the series' name (`ie2`).
pub fn exe_of(paths: &Paths, sdk: Option<&Sdk>, v: &Version) -> PathBuf {
    if v.is_3ds() {
        return crate::prepare_3ds::clockwork_exe(paths);
    }
    match sdk.filter(|s| s.supports(v)) {
        Some(s) => game_exe(paths, &s.for_version(v)),
        None => game::exe_of(&paths.game(), v),
    }
}

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Readiness {
    /// No kit next to the launcher (incomplete package).
    NoSdk,
    /// The cartridge is needed (first launch, or copy gone).
    NeedsCartridge,
    /// The cartridge is there; the game must be (re)built (first launch, kit update).
    NeedsBuild,
    Ready,
    /// The cartridge of another game than the kit's is there (IE1 with IE2's kit): it waits for
    /// that game's kit. The editor already reads it.
    NoGameKit,
}

/// A version's data pack: `game/ie2firestorm.pak`, `game/ie2blizzard.pak`.
pub fn pak(paths: &Paths, v: &Version) -> PathBuf {
    paths.game().join(format!("{}.pak", v.stem))
}

/// A version's copy of the cartridge: `cartridge/ie2firestorm.nds`, `cartridge/ie2blizzard.nds`.
pub fn cartridge_copy(paths: &Paths, v: &Version) -> PathBuf {
    paths.cartridge().join(cartridge::file(v))
}

/// Whether the player already gave this version's cartridge (or 3DS dump path).
pub fn has_cartridge(paths: &Paths, v: &Version) -> bool {
    if v.is_3ds() {
        crate::cartridge_3ds::has_dump(paths, v)
    } else {
        pak(paths, v).is_file() || cartridge_copy(paths, v).is_file()
    }
}

/// The version the launcher shows when it starts: the one chosen last (`saved_version`), else
/// the first one prepared or with a cartridge (Tempête de Feu for an older installation).
pub fn pick_version_with(paths: &Paths, saved_version: Option<&str>) -> &'static Version {
    let chosen = saved_version.and_then(cartridge::version_of);
    let has = |v: &&Version| has_cartridge(paths, v);
    chosen.filter(has).or_else(|| versions().iter().find(has)).unwrap_or(&versions()[0])
}

/// The version the launcher shows when it starts: the one chosen last (`launcher.json`), else
/// the first one prepared or with a cartridge (Tempête de Feu for an older installation).
pub fn pick_version(paths: &Paths) -> &'static Version {
    let conf = settings::load(&paths.data);
    pick_version_with(paths, conf.version.as_deref())
}

/// The version a cartridge given on the home page must be: the one shown, once another version
/// is installed. On a first installation, any version is welcome.
pub fn expected_version(paths: &Paths) -> Option<&'static Version> {
    expected_for(paths, game::version())
}

fn expected_for(paths: &Paths, current: &'static Version) -> Option<&'static Version> {
    let other = versions().iter().any(|v| v.code != current.code && has_cartridge(paths, v));
    other.then_some(current)
}

/// Plays this version from now on, updating an already-loaded settings struct and saving only when
/// the active version actually changes.
pub fn choose_version_with(paths: &Paths, v: &'static Version, conf: &mut settings::Settings) -> Result<(), String> {
    game::set_version(v);
    // A version chosen for the first time takes the controls already set for its game.
    if let Err(e) = crate::game_settings::seed_shared(&paths.data, v) {
        eprintln!("[settings] {e}");
    }
    if conf.version.as_deref() == Some(v.code) {
        return Ok(());
    }
    conf.version = Some(v.code.to_string());
    settings::save(&paths.data, conf)
}

/// Plays this version from now on, and remembers it for the next start.
pub fn choose_version(paths: &Paths, v: &'static Version) -> Result<(), String> {
    let mut conf = settings::load(&paths.data);
    choose_version_with(paths, v, &mut conf)
}

pub fn readiness(paths: &Paths, sdk: Option<&Sdk>) -> Readiness {
    readiness_of(paths, sdk, game::version())
}

/// Where a version stands. The executable is the same for every version: only the data pack
/// (and, to make it, the cartridge) is the version's own. 3DS versions delegate to `prepare_3ds`.
pub fn readiness_of(paths: &Paths, sdk: Option<&Sdk>, v: &Version) -> Readiness {
    if v.is_3ds() {
        let sdk3 = crate::prepare_3ds::Sdk3ds::open(crate::prepare_3ds::sdk_dir(paths));
        return crate::prepare_3ds::readiness_of(paths, sdk3.as_ref(), v);
    }
    let Some(sdk) = sdk else { return Readiness::NoSdk };
    if !sdk.supports(v) {
        return if cartridge_copy(paths, v).is_file() { Readiness::NoGameKit } else { Readiness::NeedsCartridge };
    }
    let sdk = &sdk.for_version(v);
    let has_data = pak(paths, v).is_file() && sdk.has_modules(paths);
    if !has_data && !cartridge_copy(paths, v).is_file() {
        return Readiness::NeedsCartridge;
    }
    if !has_data || !game_exe(paths, sdk).is_file() || read(&sdk.stamp_file(paths)) != stamp(paths, sdk) {
        return Readiness::NeedsBuild;
    }
    Readiness::Ready
}

/// Where the preparation stands, for the screen: a step (translated by the interface) and its
/// progress from 0 to 1 (negative: unknown).
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub step: &'static str,
    pub progress: f64,
    /// A detail: the number of files and cores during the compilation.
    pub detail: String,
}

pub type Report<'a> = &'a (dyn Fn(Step) + Sync);

pub(crate) fn step(report: Report, step: &'static str, progress: f64) {
    report(Step { step, progress, detail: String::new() });
}

/// Why a program did not finish well: it failed (its output), or the player cancelled.
pub(crate) enum Stop {
    Failed(String),
    Cancelled,
}

/// Never set: for the programs that cannot be cancelled.
static NEVER: AtomicBool = AtomicBool::new(false);

/// Runs a program; its output (stdout and stderr) on failure.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    run_or_cancel(args, &NEVER).map_err(|e| match e {
        Stop::Failed(out) => out,
        Stop::Cancelled => String::new(),
    })
}

/// Runs a program, and stops it as soon as `cancel` is set (checked every 100 ms): a long step
/// (the code extraction, the translation, the compiler download) is not waited for.
pub(crate) fn run_or_cancel(args: &[String], cancel: &AtomicBool) -> Result<(), Stop> {
    use std::io::Read;
    if cancel.load(Ordering::SeqCst) {
        return Err(Stop::Cancelled);
    }
    let mut cmd = std::process::Command::new(&args[0]);
    crate::host_env::apply(&mut cmd);
    cmd.args(&args[1..]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no flashing console
    }
    let mut child = cmd.spawn().map_err(|e| Stop::Failed(format!("could not start {}: {e}", args[0])))?;
    // The output is read while the program runs (a full pipe would block it).
    fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut v = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut v);
            }
            v
        })
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Stop::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => return Err(Stop::Failed(e.to_string())),
        }
    };
    if status.success() {
        return Ok(());
    }
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    Err(Stop::Failed(format!("{}{}", String::from_utf8_lossy(&out), String::from_utf8_lossy(&err))))
}

/// The error of a cancelled preparation.
pub(crate) fn cancelled() -> String {
    fail("prepare.cancelled").into()
}

/// The preparation stopped because the player cancelled it (not because of a failure).
pub fn is_cancelled(error: &str) -> bool {
    error.contains("\"prepare.cancelled\"")
}

/// Stops here when the player cancelled.
pub(crate) fn go_on(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) { Err(cancelled()) } else { Ok(()) }
}

pub(crate) fn s(p: &Path) -> String {
    p.display().to_string()
}

pub(crate) fn log(paths: &Paths, text: &str) {
    let dir = paths.data.join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("preparation.log")) {
        use std::io::Write;
        let _ = writeln!(f, "{text}");
    }
}

/// A cartridge being added: its version, and whether the player had not given it before (then
/// a cancelled preparation takes it away again, `forget_cartridge`).
#[derive(Clone, Copy)]
struct Added {
    version: &'static Version,
    new: bool,
}

/// Cartridge → copy, data pack, code modules; the cartridge's version. `expected`: the version
/// whose cartridge is asked for (another one is refused before anything is copied). Checks
/// `cancel` between the steps; `added` says which version it touches as soon as it is known.
fn import_cartridge(paths: &Paths, sdk: &Sdk, from: &Path, expected: Option<&Version>, report: Report, cancel: &AtomicBool, added: &mut Option<Added>) -> Result<&'static Version, String> {
    step(report, "read", -1.0);
    let rom = std::fs::read(from).map_err(|e| fail("prepare.cartridgeReadFailed").detail(e))?;
    go_on(cancel)?;
    let checked = cartridge::check(&rom, &mut |p| step(report, "verify", p))?;
    go_on(cancel)?;
    let version = cartridge::version_of(&checked.code).ok_or_else(|| fail("cartridge.unknown").with("sha1", &checked.sha1))?;
    if let Some(want) = expected.filter(|w| w.code != version.code) {
        return Err(fail("cartridge.otherVersion").with("given", version.id).with("wanted", want.id).into());
    }
    // The version recognised from the dump (SHA-1, game code): the screen says which, before the
    // long steps, in particular when it is not the one the player added it for.
    report(Step { step: "detected", progress: 1.0, detail: version.code.to_string() });
    *added = Some(Added { version, new: !cartridge_copy(paths, version).is_file() && !pak(paths, version).is_file() });
    // In a kit of several games, the files of this cartridge's game.
    let sdk = &sdk.for_version(version);
    // Another version's code is made the first one's by "ntr-recomp extract" with the kit's
    // code_variants.tsv (the same executable): an older kit does not have it.
    let variants = sdk.files.join("code_variants.tsv");
    let supported = sdk.supports(version);
    if supported && !version.canonical && !variants.is_file() {
        return Err(fail("prepare.kitTooOld").into());
    }
    go_on(cancel)?;
    step(report, "copy", -1.0);
    let copy = cartridge::copy_in(&paths.cartridge(), from, &rom, version)?;
    cartridge::record_cached_meta(&paths.cartridge_meta(), &copy, cartridge::CartridgeMeta::from_version(version));
    go_on(cancel)?;
    cartridge::write_pak(&rom, &checked.sha1, &pak(paths, version), &mut |p| step(report, "pack", p))?;
    go_on(cancel)?;
    // The launcher's illustrations (art.rs), each version's own: a failure only leaves the gradients.
    if let Err(e) = crate::art::extract(&rom, &paths.art_of(version)) {
        log(paths, &format!("[art] {e}"));
    }
    drop(rom);
    // Another game's cartridge (IE1 with IE2's kit): kept, but its code is not this kit's game's,
    // so the modules of the kit's game stay as they are.
    if !supported {
        log(paths, &format!("[cartridge] {} ({}), {}: waits for its game's kit", version.code, checked.region, checked.sha1));
        return Ok(version);
    }

    step(report, "extract", -1.0);
    let extract = paths.local.join("build").join("extract");
    let _ = std::fs::remove_dir_all(&extract);
    // Kits that carry dsprot.tsv have "ntr-recomp extract"; older ones only dsd.
    let dsprot = sdk.files.join("dsprot.tsv");
    let (tag, command) = if dsprot.is_file() {
        let recomp = sdk.dir.join("bin").join(format!("ntr-recomp{EXE}"));
        let mut args = vec![s(&recomp), "extract".into(), s(&copy), s(&extract), s(&dsprot)];
        if variants.is_file() {
            args.push(s(&variants));
        }
        ("ntr-recomp extract", args)
    } else {
        let dsd = sdk.dir.join("bin").join(format!("dsd{EXE}"));
        ("dsd", vec![s(&dsd), "rom".into(), "extract".into(), "--rom".into(), s(&copy), "--output-path".into(), s(&extract)])
    };
    run_or_cancel(&command, cancel).map_err(|e| match e {
        Stop::Cancelled => cancelled(),
        Stop::Failed(out) => {
            log(paths, &format!("[{tag}] {out}"));
            String::from(fail("prepare.extractFailed"))
        }
    })?;
    go_on(cancel)?;
    let modules = sdk.modules(paths);
    let _ = std::fs::remove_dir_all(&modules);
    std::fs::create_dir_all(&modules).map_err(|e| e.to_string())?;
    for part in ["arm9", "arm9_overlays"] {
        std::fs::rename(extract.join(part), modules.join(part)).map_err(|e| fail("fs.writeFailed").with("path", modules.display()).detail(e))?;
    }
    let _ = std::fs::remove_dir_all(&extract); // the rest is already in the pack
    std::fs::write(modules.join("ok"), format!("{} {}\n", sdk.version, sdk.game)).map_err(|e| e.to_string())?;
    log(paths, &format!("[cartridge] {} ({}), {}", version.code, checked.region, checked.sha1));
    Ok(version)
}

/// Validated fields of `toolchain.txt` (Windows compiler download).
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ToolchainSpec {
    pub dir: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// Parses and validates `toolchain.txt`: refuses an empty or malformed expected SHA-256 (or an
/// unsafe directory / non-HTTPS URL) before any download or extraction starts.
#[cfg(any(windows, test))]
pub(crate) fn parse_toolchain_spec(spec: &str) -> Result<ToolchainSpec, String> {
    let dir = value(spec, "dir");
    let url = value(spec, "url");
    let sha256 = value(spec, "sha256").to_ascii_lowercase();
    let size: u64 = value(spec, "size").parse().unwrap_or(0);
    if dir.is_empty() || dir.contains(['/', '\\']) || dir == "." || dir == ".." {
        return Err(fail("prepare.compilerDownloadFailed").detail("invalid toolchain directory").into());
    }
    if !url.starts_with("https://") {
        return Err(fail("prepare.compilerDownloadFailed").detail("invalid toolchain URL").into());
    }
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(fail("prepare.compilerDownloadFailed").detail("empty or invalid toolchain SHA-256").into());
    }
    Ok(ToolchainSpec { dir, url, sha256, size })
}

/// Windows: downloads once the compiler pinned in `toolchain.txt` and checks its SHA-256.
#[cfg(windows)]
fn ensure_toolchain(paths: &Paths, sdk: &Sdk, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    ensure_toolchain_from(paths, &sdk.dir.join("toolchain.txt"), report, cancel)
}

#[cfg(windows)]
pub(crate) fn ensure_toolchain_from(paths: &Paths, spec_path: &Path, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    let spec = read(spec_path);
    let parsed = parse_toolchain_spec(&spec)?;
    let cxx = paths.local.join("tools").join(&parsed.dir).join("bin").join("x86_64-w64-mingw32-clang++.exe");
    if cxx.is_file() {
        return Ok(());
    }
    let tools = paths.local.join("tools");
    std::fs::create_dir_all(&tools).map_err(|e| e.to_string())?;
    let zip = tools.join("download.zip");
    let sum = |p: &Path| -> String {
        use sha2::Digest;
        std::fs::File::open(p)
            .ok()
            .and_then(|mut f| {
                let mut h = sha2::Sha256::new();
                std::io::copy(&mut f, &mut h).ok()?;
                Some(format!("{:x}", h.finalize()))
            })
            .unwrap_or_default()
    };
    if sum(&zip) != parsed.sha256 {
        step(report, "download", 0.0);
        let done = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if let (Ok(m), true) = (zip.metadata(), parsed.size > 0) {
                        step(report, "download", m.len() as f64 / parsed.size as f64);
                    }
                }
            });
            let r = run_or_cancel(
                &["curl.exe".into(), "-L".into(), "--fail".into(), "--silent".into(), "--show-error".into(), "--retry".into(), "3".into(), "-o".into(), s(&zip), parsed.url.clone()],
                cancel,
            );
            done.store(true, Ordering::SeqCst);
            r
        });
        result.map_err(|e| match e {
            Stop::Cancelled => {
                let _ = std::fs::remove_file(&zip);
                cancelled()
            }
            Stop::Failed(out) => fail("prepare.compilerDownloadFailed").detail(out.trim()).into(),
        })?;
        step(report, "verifyDownload", -1.0);
        if sum(&zip) != parsed.sha256 {
            let _ = std::fs::remove_file(&zip);
            return Err(fail("prepare.compilerDamaged").into());
        }
    }
    go_on(cancel)?;
    step(report, "installCompiler", -1.0);
    // Only the x86-64 target: the other three (≈ 210 MB) are never used. Not cancelled halfway:
    // a half-unpacked compiler would look complete to the next preparation.
    run(&["tar.exe".into(), "-xf".into(), s(&zip), "-C".into(), s(&tools), "--exclude".into(), "*/armv7-w64-mingw32/*".into(),
        "--exclude".into(), "*/i686-w64-mingw32/*".into(), "--exclude".into(), "*/aarch64-w64-mingw32/*".into()])
        .map_err(|out| fail("prepare.compilerExtractFailed").detail(out.trim()))?;
    let _ = std::fs::remove_file(&zip);
    if cxx.is_file() { Ok(()) } else { Err(fail("prepare.compilerIncomplete").into()) }
}

/// The cores used: 80 % (at least one), so the PC stays usable during the compilation.
pub fn workers() -> usize {
    (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2) * 4 / 5).max(1)
}

pub(crate) fn cpp_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "cpp")).collect();
    v.sort();
    v
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()))?;
        } else {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Runs the compiler commands (`jobs`: the command and its source file) on `workers()` cores,
/// reporting the `compile` step; the first failure stops the others (in logs/preparation.log).
pub(crate) fn compile_jobs(paths: &Paths, jobs: &[(Vec<String>, PathBuf)], report: Report, cancel: &AtomicBool) -> Result<(), String> {
    let total = jobs.len();
    let threads = workers();
    report(Step { step: "compile", progress: 0.0, detail: format!("{total}|{threads}") });
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let failure: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= total || cancel.load(Ordering::SeqCst) || failure.lock().unwrap().is_some() {
                    return;
                }
                match run_or_cancel(&jobs[i].0, cancel) {
                    Ok(()) => {}
                    Err(Stop::Cancelled) => return,
                    Err(Stop::Failed(out)) => {
                        failure.lock().unwrap().get_or_insert(format!("{}:\n{out}", jobs[i].1.display()));
                        return;
                    }
                }
                let n = done.fetch_add(1, Ordering::SeqCst) + 1;
                report(Step { step: "compile", progress: n as f64 / total as f64, detail: format!("{total}|{threads}") });
            });
        }
    });
    go_on(cancel)?;
    if let Some(f) = failure.into_inner().unwrap() {
        log(paths, &format!("[compile] {f}"));
        return Err(fail("prepare.compileFailed").into());
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum LinkTarget {
    Windows,
    MacOs,
    Linux,
}

impl LinkTarget {
    fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// Linker arguments for the recompiled DS executable, matching `runtime/CMakeLists.txt` and
/// `game/CMakeLists.txt` (including Winsock2 and BCrypt for `online_bridge.cpp` on Windows).
fn link_args(cxx: &Path, output: &Path, rsp: &Path, sdk_dir: &Path, own_sdl: bool, target: LinkTarget) -> Vec<String> {
    let mut link = vec![s(cxx), "-o".into(), s(output), format!("@{}", s(rsp))];
    match target {
        LinkTarget::Windows => {
            link.extend([
                "-static".into(),
                s(&sdk_dir.join("sdl3/lib/libSDL3.dll.a")),
                "-lshell32".into(),
                "-lws2_32".into(),
                "-lbcrypt".into(),
                "-Wl,--disable-dynamicbase".into(),
                "-Wl,--large-address-aware".into(),
            ]);
        }
        LinkTarget::MacOs | LinkTarget::Linux => {
            // SDL3 next to the game: $ORIGIN on Linux, @executable_path on macOS.
            let here = if matches!(target, LinkTarget::MacOs) { "@executable_path" } else { "$ORIGIN" };
            if own_sdl {
                link.extend([format!("-L{}", s(&sdk_dir.join("sdl3/lib"))), format!("-Wl,-rpath,{here}")]);
            }
            link.extend(["-lSDL3".into(), "-pthread".into()]);
            if matches!(target, LinkTarget::Linux) {
                link.push("-ldl".into());
                // A fixed address for the savestates (game/CMakeLists.txt); Apple silicon only makes
                // position-independent programs, so a savestate there lasts as long as the game runs.
                link.push("-no-pie".into());
            }
        }
    }
    link
}

/// Modules → C++ → executable, in `game/`.
fn build(paths: &Paths, sdk: &Sdk, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    let tc = toolchain(paths, sdk);
    // Linux and macOS use the system's compiler: without one, say so plainly. On macOS, asking
    // for it opens Apple's window to install the Command Line Tools.
    if !cfg!(windows) && run(&[s(&tc.cxx), "--version".into()]).is_err() {
        log(paths, &format!("[compile] {} --version failed", tc.cxx.display()));
        return Err(fail("prepare.compilerMissing").into());
    }
    let work = paths.local.join("build");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("obj")).map_err(|e| e.to_string())?;

    // The manifest names the modules {modules}/…: they exist only on this PC.
    let modules = s(&sdk.modules(paths)).replace('\\', "/");
    let manifest = std::fs::read_to_string(sdk.files.join("manifest.tsv")).map_err(|e| fail("prepare.kitIncomplete").detail(e))?;
    std::fs::write(work.join("manifest.tsv"), manifest.replace("{modules}", &modules)).map_err(|e| e.to_string())?;
    go_on(cancel)?;
    step(report, "recompile", -1.0);
    let recomp = sdk.dir.join("bin").join(format!("ntr-recomp{EXE}"));
    run_or_cancel(&[s(&recomp), s(&work.join("manifest.tsv")), s(&work.join("gen"))], cancel).map_err(|e| match e {
        Stop::Cancelled => cancelled(),
        Stop::Failed(out) => {
            log(paths, &format!("[ntr-recomp] {out}"));
            String::from(fail("prepare.recompileFailed"))
        }
    })?;

    // Savestates restore stacks from another session: no canaries (they change at each launch)
    // and, at link time, a fixed address. Like game/CMakeLists.txt.
    let inc = |d: &str| format!("-I{}", s(&sdk.dir.join(d)));
    let mut common = vec![s(&tc.cxx), "-std=c++20".into(), "-fno-stack-protector".into(), inc("include"), inc("imgui")];
    let own_sdl = sdk.dir.join("sdl3").join("include").join("SDL3").join("SDL.h").is_file();
    if own_sdl {
        common.push(inc("sdl3/include"));
    }
    if sdk.game != "boej" {
        common.push(format!("-DNTR_KNOWN_DUMPS_HEADER=\"known_dumps_{}.h\"", sdk.game));
        common.push(format!("-DNTR_GAME_HEADER=\"game_{}.h\"", sdk.game));
    }
    common.push(format!("-DNTR_GAME_ID=\"{}\"", sdk.game));
    common.push(format!("-DNTR_ENGINE_VERSION=\"{}\"", sdk.version));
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
    // The generated code first: it is most of the work, so the cores stay busy until the end.
    let gen_flags = ["-O1".into(), "-w".into(), "-fno-strict-aliasing".into(), format!("-I{}", s(&work.join("gen")))];
    for f in cpp_files(&work.join("gen")) {
        let name = format!("gen_{}", f.file_stem().unwrap().to_string_lossy());
        add(f, name, &gen_flags);
    }
    let opt = ["-O2".into(), "-DNDEBUG".into()];
    for (dir, prefix) in [("runtime", "rt"), ("ui", "ui"), ("imgui", "imgui")] {
        for f in cpp_files(&sdk.dir.join(dir)) {
            let name = format!("{prefix}_{}", f.file_stem().unwrap().to_string_lossy());
            add(f, name, &opt);
        }
    }
    add(sdk.dir.join("game").join("main.cpp"), "main".into(), &opt);

    compile_jobs(paths, &jobs, report, cancel)?;

    step(report, "link", -1.0);
    let game = paths.game();
    std::fs::create_dir_all(&game).map_err(|e| e.to_string())?;
    if cfg!(windows) {
        // The icon (game/icon.rc); without windres, the game simply has no icon.
        let windres = tc.cxx.with_file_name(format!("x86_64-w64-mingw32-windres{EXE}"));
        let icon = work.join("obj").join("icon.o");
        // A game of a kit of several games has its own icon (games/<game>/icon.ico).
        let mut rc = sdk.dir.join("game").join("icon.rc");
        let own = sdk.files.join("icon.ico");
        if sdk.files != sdk.dir && own.is_file() {
            rc = work.join("icon.rc");
            std::fs::write(&rc, format!("1 ICON \"{}\"\n", s(&own).replace('\\', "/"))).map_err(|e| e.to_string())?;
        }
        if run(&[s(&windres), s(&rc), "-O".into(), "coff".into(), "-o".into(), s(&icon)]).is_ok() {
            objects.push(icon);
        }
    }
    // The response file: forward slashes, as it reads backslashes as escapes.
    let rsp: String = objects.iter().map(|o| format!("\"{}\"\n", s(o).replace('\\', "/"))).collect();
    let rsp_path = work.join("objects.rsp");
    std::fs::write(&rsp_path, rsp).map_err(|e| e.to_string())?;
    let target = game_exe(paths, sdk);
    let tmp = target.with_extension("tmp");
    let link = link_args(&tc.cxx, &tmp, &rsp_path, &sdk.dir, own_sdl, LinkTarget::current());
    run_or_cancel(&link, cancel).map_err(|e| match e {
        Stop::Cancelled => {
            let _ = std::fs::remove_file(&tmp);
            cancelled()
        }
        Stop::Failed(out) => {
            let _ = std::fs::remove_file(&tmp);
            log(paths, &format!("[link] {out}"));
            String::from(fail("prepare.linkFailed"))
        }
    })?;
    let old = target.with_extension("old");
    let _ = std::fs::remove_file(&old);
    let had_old = target.exists();
    if had_old {
        if let Err(e) = std::fs::rename(&target, &old) {
            let _ = std::fs::remove_file(&tmp);
            return Err(fail("prepare.replaceFailed").detail(e).into());
        }
    }
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        if had_old {
            let _ = std::fs::rename(&old, &target);
        }
        return Err(fail("prepare.replaceFailed").detail(e).into());
    }
    let _ = std::fs::remove_file(&old);

    // Next to the game: SDL3 and the achievement definitions, from the kit (or, for an old
    // package, next to sdk/).
    let parent = sdk.dir.parent().map(Path::to_path_buf).unwrap_or_default();
    let find = |name: &str| [sdk.dir.join(name), parent.join(name)].into_iter().find(|p| p.exists());
    if let Some(dll) = find("SDL3.dll") {
        let _ = std::fs::copy(dll, game.join("SDL3.dll"));
    }
    if own_sdl && !cfg!(windows) {
        for e in std::fs::read_dir(sdk.dir.join("sdl3/lib")).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("libSDL3.so") || (name.starts_with("libSDL3") && name.ends_with(".dylib")) {
                let _ = std::fs::copy(e.path(), game.join(e.file_name()));
            }
        }
    }
    let ach = if sdk.files != sdk.dir { Some(sdk.files.join("achievements")) } else { find("achievements") };
    if let Some(ach) = ach.filter(|p| p.is_dir()) {
        let to = game.join(sdk.achievements_name());
        let _ = std::fs::remove_dir_all(&to);
        let _ = copy_dir(&ach, &to);
    }
    std::fs::write(sdk.stamp_file(paths), format!("{}\n", stamp(paths, sdk))).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

/// Everything needed for the game to be ready. `cartridge`: the cartridge the player just gave
/// (otherwise the copy already made, if the modules are missing). The cartridge given says
/// which version is played from now on (Tempête de Feu or de Glace), unless `expected` names the
/// version asked for: a cartridge of another version is then refused.
///
/// Cancelled (`cancel` set), it stops at the next step and leaves things as they were: a
/// cartridge the player was adding is taken away again (no half-copied cartridge, nor a version
/// that looks given), the version played goes back to the one before, and the work folder goes.
pub fn prepare(paths: &Paths, sdk: &Sdk, cartridge: Option<&Path>, expected: Option<&Version>, report: Report, cancel: &AtomicBool) -> Result<(), String> {
    let previous = game::version();
    let mut added = None;
    let result = prepare_steps(paths, sdk, cartridge, expected, report, cancel, &mut added);
    if let Err(e) = &result {
        if is_cancelled(e) {
            undo(paths, previous, added);
        }
    }
    result
}

/// After a cancel: the work in progress goes, and the cartridge being added if it was new.
fn undo(paths: &Paths, previous: &'static Version, added: Option<Added>) {
    let _ = std::fs::remove_dir_all(paths.local.join("build"));
    if let Some(a) = added {
        // The temporary files of a copy or a pack cut short.
        let _ = std::fs::remove_file(cartridge_copy(paths, a.version).with_extension("nds.tmp"));
        let _ = std::fs::remove_file(pak(paths, a.version).with_extension("pak.tmp"));
        if a.new {
            forget_cartridge(paths, a.version);
        }
    }
    if game::version().code != previous.code {
        if let Err(e) = choose_version(paths, previous) {
            log(paths, &format!("[version] {e}"));
        }
    }
    log(paths, "--- cancelled");
}

/// Takes a version's cartridge away (its copy, data pack and pictures): as if it was never given.
fn forget_cartridge(paths: &Paths, v: &Version) {
    let _ = std::fs::remove_file(cartridge_copy(paths, v));
    let _ = std::fs::remove_file(pak(paths, v));
    let _ = std::fs::remove_dir_all(paths.art_of(v));
}

fn prepare_steps(paths: &Paths, sdk: &Sdk, cartridge: Option<&Path>, expected: Option<&Version>, report: Report, cancel: &AtomicBool, added: &mut Option<Added>) -> Result<(), String> {
    let started = std::time::Instant::now();
    log(paths, &format!("--- preparation, kit {}", sdk.version));
    let current = game::version();
    let copy = cartridge_copy(paths, current);
    let has_data = pak(paths, current).is_file() && sdk.for_version(current).has_modules(paths);
    if let Some(from) = cartridge {
        let version = import_cartridge(paths, sdk, from, expected, report, cancel, added)?;
        go_on(cancel)?;
        if let Err(e) = choose_version(paths, version) {
            log(paths, &format!("[version] {e}"));
        }
        if !sdk.supports(version) {
            step(report, "done", 1.0);
            return Ok(()); // readiness: NoGameKit
        }
    } else if !sdk.supports(current) {
        return Err(fail("prepare.noGameKit").into());
    } else if !has_data {
        if !copy.is_file() {
            return Err(fail("prepare.cartridgeMissing").into());
        }
        import_cartridge(paths, sdk, &copy, None, report, cancel, &mut None)?;
    }
    #[cfg(windows)]
    ensure_toolchain(paths, sdk, report, cancel)?;
    if readiness(paths, Some(sdk)) != Readiness::Ready {
        // The game of the version played (a kit of several games builds one at a time).
        build(paths, &sdk.for_version(game::version()), report, cancel)?;
    }
    log(paths, &format!("--- ready in {:.0} s", started.elapsed().as_secs_f64()));
    step(report, "done", 1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states() {
        let d = std::env::temp_dir().join(format!("ie-prep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        assert_eq!(readiness(&paths, None), Readiness::NoSdk);
        assert!(Sdk::open(d.join("sdk")).is_none());
        std::fs::create_dir_all(d.join("sdk")).unwrap();
        std::fs::write(d.join("sdk/version.txt"), "0.2.0\n").unwrap();
        let sdk = Sdk::open(d.join("sdk")).unwrap();
        assert_eq!((sdk.game.as_str(), sdk.stem.as_str(), sdk.version_files), ("ie2fr", "ie2", false));
        // A kit whose game names the files after the version.
        std::fs::write(d.join("sdk/game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        assert!(Sdk::open(d.join("sdk")).unwrap().version_files);
        std::fs::remove_file(d.join("sdk/game.txt")).unwrap();
        assert_eq!(readiness(&paths, Some(&sdk)), Readiness::NeedsCartridge);
        let fire = &versions()[0];
        std::fs::create_dir_all(paths.cartridge()).unwrap();
        std::fs::write(cartridge_copy(&paths, fire), b"x").unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), fire), Readiness::NeedsBuild);
        // Game built with this kit: ready; another kit (update): to rebuild.
        std::fs::create_dir_all(paths.game()).unwrap();
        std::fs::create_dir_all(paths.local.join("modules")).unwrap();
        std::fs::write(paths.local.join("modules/ok"), "0.2.0").unwrap();
        std::fs::write(paths.game().join("ie2firestorm.pak"), b"p").unwrap();
        std::fs::write(game_exe(&paths, &sdk), b"e").unwrap();
        std::fs::write(paths.local.join(STAMP), stamp(&paths, &sdk)).unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), fire), Readiness::Ready);
        // Tempête de Glace: the same executable, but its own cartridge and data pack.
        let ice = cartridge::version_of("BEBF").unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ice), Readiness::NeedsCartridge);
        std::fs::write(cartridge_copy(&paths, ice), b"x").unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ice), Readiness::NeedsBuild);
        std::fs::write(paths.game().join("ie2blizzard.pak"), b"p").unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ice), Readiness::Ready);
        // IE1 with IE2's kit: its cartridge is kept, and waits for IE1's kit.
        let ie1 = cartridge::version_of("YEEF").unwrap();
        assert!(sdk.supports(fire) && sdk.supports(ice) && !sdk.supports(ie1));
        assert_eq!(readiness_of(&paths, Some(&sdk), ie1), Readiness::NeedsCartridge);
        std::fs::write(cartridge_copy(&paths, ie1), b"x").unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ie1), Readiness::NoGameKit);
        // IE1's kit plays IE1 only.
        std::fs::write(d.join("sdk/game.txt"), "game=ie1\nstem=ie1\nversions=YEEF:ie1\n").unwrap();
        let ie1_kit = Sdk::open(d.join("sdk")).unwrap();
        assert_eq!((ie1_kit.codes.as_slice(), ie1_kit.supports(ie1), ie1_kit.supports(fire)), (&["YEEF".to_string()][..], true, false));
        assert_eq!(readiness_of(&paths, Some(&ie1_kit), ie1), Readiness::NeedsBuild);
        std::fs::remove_file(d.join("sdk/game.txt")).unwrap();
        std::fs::write(d.join("sdk/version.txt"), "0.3.0\n").unwrap();
        assert_eq!(readiness_of(&paths, Sdk::open(d.join("sdk")).as_ref(), fire), Readiness::NeedsBuild);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A kit of several games: each version is built from its own game's files, with its own
    /// modules, stamp and achievements folder.
    #[test]
    fn kit_of_several_games() {
        let d = std::env::temp_dir().join(format!("ie-prep-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let kit = d.join("sdk");
        std::fs::create_dir_all(kit.join("games/ie2fr")).unwrap();
        std::fs::create_dir_all(kit.join("games/ie1")).unwrap();
        std::fs::write(kit.join("version.txt"), "0.4.0\n").unwrap();
        std::fs::write(kit.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard,YEEF:ie1\ngames=ie2fr,ie1\n").unwrap();
        std::fs::write(kit.join("games/ie2fr/game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        std::fs::write(kit.join("games/ie1/game.txt"), "game=ie1\nstem=ie1\nversions=YEEF:ie1\n").unwrap();
        let sdk = Sdk::open(kit.clone()).unwrap();
        let (fire, ice, ie1) = (&versions()[0], &versions()[1], cartridge::version_of("YEEF").unwrap());
        assert!(sdk.supports(fire) && sdk.supports(ice) && sdk.supports(ie1));
        assert_eq!(sdk.games, ["ie2fr", "ie1"]);
        let one = sdk.for_version(ie1);
        assert_eq!((one.game.as_str(), one.stem.as_str(), one.files.clone()), ("ie1", "ie1", kit.join("games/ie1")));
        assert_eq!((one.modules(&paths), one.achievements_name()), (paths.local.join("modules-ie1"), "achievements-ie1".to_string()));
        let two = sdk.for_version(ice);
        assert_eq!((two.game.as_str(), two.files.clone()), ("ie2fr", kit.join("games/ie2fr")));
        assert_eq!((two.modules(&paths), two.achievements_name()), (paths.local.join("modules"), "achievements".to_string()));
        assert_eq!(two.stamp_file(&paths), paths.local.join(STAMP));
        // IE1 built: IE2 is not ready for all that (its own modules, executable and stamp).
        std::fs::create_dir_all(paths.cartridge()).unwrap();
        std::fs::create_dir_all(paths.game()).unwrap();
        for v in [fire, ie1] {
            std::fs::write(cartridge_copy(&paths, v), b"x").unwrap();
            std::fs::write(pak(&paths, v), b"p").unwrap();
        }
        std::fs::create_dir_all(one.modules(&paths)).unwrap();
        std::fs::write(one.modules(&paths).join("ok"), "0.4.0 ie1\n").unwrap();
        std::fs::write(game_exe(&paths, &one), b"e").unwrap();
        std::fs::write(one.stamp_file(&paths), stamp(&paths, &one)).unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), ie1), Readiness::Ready);
        assert_eq!(readiness_of(&paths, Some(&sdk), fire), Readiness::NeedsBuild);
        // IE1's modules in IE2's folder (an older IE1 kit's) are not taken for IE2's.
        std::fs::create_dir_all(paths.local.join("modules")).unwrap();
        std::fs::write(paths.local.join("modules/ok"), "0.4.0 ie1\n").unwrap();
        assert!(!two.has_modules(&paths));
        std::fs::write(paths.local.join("modules/ok"), "0.4.0 ie2fr\n").unwrap();
        std::fs::write(game_exe(&paths, &two), b"e").unwrap();
        std::fs::write(two.stamp_file(&paths), stamp(&paths, &two)).unwrap();
        assert_eq!(readiness_of(&paths, Some(&sdk), fire), Readiness::Ready);
        // A new kit: every game is built again.
        forget_build(&paths);
        assert_eq!(readiness_of(&paths, Some(&sdk), fire), Readiness::NeedsBuild);
        assert_eq!(readiness_of(&paths, Some(&sdk), ie1), Readiness::NeedsBuild);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The French and European IE2 side by side, with a kit of both: each its own engine game,
    /// modules, executable (the European game's own name, both stems being `ie2`) and data pack;
    /// with the French kit alone, the European cartridge is kept and waits.
    #[test]
    fn regions_side_by_side() {
        let d = std::env::temp_dir().join(format!("ie-prep-regions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let kit = d.join("sdk");
        std::fs::create_dir_all(kit.join("games/ie2fr")).unwrap();
        std::fs::create_dir_all(kit.join("games/ie2en")).unwrap();
        std::fs::write(kit.join("version.txt"), "0.5.0\n").unwrap();
        std::fs::write(kit.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        let (fire, ice) = (cartridge::version_of("BEEF").unwrap(), cartridge::version_of("BEBF").unwrap());
        let (fire_eu, ice_eu) = (cartridge::version_of("BEEP").unwrap(), cartridge::version_of("BEBP").unwrap());
        // The French kit alone (and an older one, without versions=): the European cartridge waits.
        let fr = Sdk::open(kit.clone()).unwrap();
        assert!(fr.supports(fire) && fr.supports(ice) && !fr.supports(fire_eu));
        std::fs::write(kit.join("game.txt"), "").unwrap();
        assert!(!Sdk::open(kit.clone()).unwrap().supports(fire_eu));
        std::fs::create_dir_all(paths.cartridge()).unwrap();
        std::fs::write(cartridge_copy(&paths, fire_eu), b"x").unwrap();
        assert_eq!(readiness_of(&paths, Some(&fr), fire_eu), Readiness::NoGameKit);
        assert_eq!(cartridge_copy(&paths, fire_eu), paths.cartridge().join("ie2firestorm-en.nds"));
        // A kit of both.
        std::fs::write(kit.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard,BEEP:ie2firestorm-en,BEBP:ie2blizzard-en\ngames=ie2fr,ie2en\n").unwrap();
        std::fs::write(kit.join("games/ie2fr/game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        std::fs::write(kit.join("games/ie2en/game.txt"), "game=ie2en\nstem=ie2\nversions=BEEP:ie2firestorm-en,BEBP:ie2blizzard-en\n").unwrap();
        let sdk = Sdk::open(kit.clone()).unwrap();
        let (one, two) = (sdk.for_version(fire), sdk.for_version(ice_eu));
        assert_eq!((one.game.as_str(), one.exe.as_str(), two.game.as_str(), two.exe.as_str()), ("ie2fr", "ie2", "ie2en", "ie2en"));
        assert_eq!((one.modules(&paths), two.modules(&paths)), (paths.local.join("modules"), paths.local.join("modules-ie2en")));
        assert_eq!((two.stamp_file(&paths), two.achievements_name()), (paths.local.join("game-ie2en.version"), "achievements-ie2en".to_string()));
        assert_ne!(game_exe(&paths, &one), game_exe(&paths, &two));
        assert_eq!(exe_of(&paths, Some(&sdk), fire_eu), game_exe(&paths, &two));
        assert_eq!((pak(&paths, fire), pak(&paths, fire_eu)), (paths.game().join("ie2firestorm.pak"), paths.game().join("ie2firestorm-en.pak")));
        assert_eq!(readiness_of(&paths, Some(&sdk), fire_eu), Readiness::NeedsBuild);
        assert_eq!(readiness_of(&paths, Some(&sdk), fire), Readiness::NeedsCartridge);
        // Blizzard needs the code variants of its engine game, Firestorm (canonical) does not.
        assert!(fire_eu.canonical && !ice_eu.canonical);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A cartridge given for the version shown: any version on a first installation, then only
    /// the version shown.
    #[test]
    fn expected_cartridge() {
        let d = std::env::temp_dir().join(format!("ie-prep-expected-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let (fire, ice) = (&versions()[0], &versions()[1]);
        assert!(expected_for(&paths, fire).is_none());
        assert!(expected_for(&paths, ice).is_none());
        std::fs::create_dir_all(paths.cartridge()).unwrap();
        std::fs::write(cartridge_copy(&paths, fire), b"x").unwrap();
        // Tempête de Feu is there: its own screen still takes any cartridge (a rebuild, a first
        // copy lost), Tempête de Glace's only a Tempête de Glace one.
        assert!(expected_for(&paths, fire).is_none());
        assert_eq!(expected_for(&paths, ice).map(|v| v.code), Some("BEBF"));
        std::fs::write(cartridge_copy(&paths, ice), b"x").unwrap();
        assert_eq!(expected_for(&paths, fire).map(|v| v.code), Some("BEEF"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The version shown at start: the one chosen last if it is there, else the first one there.
    #[test]
    fn version_at_start() {
        let d = std::env::temp_dir().join(format!("ie-prep-version-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        assert_eq!(pick_version(&paths).code, "BEEF");
        std::fs::create_dir_all(paths.game()).unwrap();
        std::fs::write(paths.game().join("ie2blizzard.pak"), b"p").unwrap();
        assert_eq!(pick_version(&paths).code, "BEBF"); // only Tempête de Glace is there
        std::fs::write(paths.game().join("ie2firestorm.pak"), b"p").unwrap();
        assert_eq!(pick_version(&paths).code, "BEEF");
        let mut conf = settings::load(&paths.data);
        conf.version = Some("BEBF".into());
        settings::save(&paths.data, &conf).unwrap();
        assert_eq!(pick_version(&paths).code, "BEBF");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Feu FR → Glace FR → Feu FR and Feu FR → Glace ES → Feu FR (no Spanish Fire): each choice
    /// is the version played at once and the one restored at the next start, never the other half.
    #[test]
    fn version_chosen_is_restored_exactly() {
        let d = std::env::temp_dir().join(format!("ie-prep-chosen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        std::fs::create_dir_all(paths.cartridge()).unwrap();
        let (fire_fr, ice_fr, ice_es) =
            (crate::cartridge::version_of("BEEF").unwrap(), crate::cartridge::version_of("BEBF").unwrap(), crate::cartridge::version_of("BEBS").unwrap());
        for v in [fire_fr, ice_fr, ice_es] {
            std::fs::write(cartridge_copy(&paths, v), b"x").unwrap();
        }
        let prev = game::version();
        for path in [["BEEF", "BEBF", "BEEF"], ["BEEF", "BEBS", "BEEF"], ["BEBS", "BEBF", "BEBS"]] {
            for code in path {
                choose_version(&paths, crate::cartridge::version_of(code).unwrap()).unwrap();
                assert_eq!(pick_version(&paths).code, code, "restored at the next start");
            }
        }
        // A saved version whose cartridge is gone falls back to one given, never to one missing.
        let mut conf = settings::load(&paths.data);
        conf.version = Some("BEES".into());
        settings::save(&paths.data, &conf).unwrap();
        assert_ne!(pick_version(&paths).code, "BEES");
        game::set_version(prev);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The real preparation, from the cartridge to the ready game:
    /// IE_TEST_ROM=… IE_SDK_DIR=… IE_TEST_DIR=… cargo test --lib real_preparation -- --ignored
    #[test]
    #[ignore]
    fn real_preparation() {
        let rom = PathBuf::from(std::env::var("IE_TEST_ROM").expect("IE_TEST_ROM"));
        let d = PathBuf::from(std::env::var("IE_TEST_DIR").expect("IE_TEST_DIR"));
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let sdk = Sdk::open(sdk_dir(&paths)).expect("kit");
        let cancel = AtomicBool::new(false);
        let report = |s: Step| {
            if s.progress < 0.0 || s.step != "compile" || (s.progress * 100.0).fract() < 0.01 {
                eprintln!("{} {:.2} {}", s.step, s.progress, s.detail);
            }
        };
        prepare(&paths, &sdk, Some(&rom), None, &report, &cancel).unwrap();
        assert_eq!(readiness(&paths, Some(&sdk)), Readiness::Ready);
        assert!(game_exe(&paths, &sdk).is_file());
        assert!(pak(&paths, game::version()).is_file());
    }

    #[test]
    fn values() {
        assert_eq!(value("url=a\ndir=llvm\n", "dir"), "llvm");
        assert_eq!(value("url=a", "size"), "");
        assert!(workers() >= 1);
    }

    /// A long program is stopped as soon as the player cancels, without waiting for its end.
    #[cfg(unix)]
    #[test]
    fn cancel_stops_a_running_program() {
        let cancel = AtomicBool::new(false);
        let t = std::time::Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(150));
                cancel.store(true, Ordering::SeqCst);
            });
            assert!(matches!(run_or_cancel(&["sleep".into(), "20".into()], &cancel), Err(Stop::Cancelled)));
        });
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
        // Already cancelled: nothing starts. Not cancelled: the program's own result.
        assert!(matches!(run_or_cancel(&["true".into()], &cancel), Err(Stop::Cancelled)));
        let go = AtomicBool::new(false);
        assert!(run_or_cancel(&["true".into()], &go).is_ok());
        assert!(matches!(run_or_cancel(&["sh".into(), "-c".into(), "echo oops >&2; exit 1".into()], &go), Err(Stop::Failed(out)) if out.contains("oops")));
        assert!(is_cancelled(&cancelled()));
        assert!(!is_cancelled(&String::from(fail("prepare.compileFailed"))));
    }

    /// Cancelled before anything was written: no cartridge copy, no data pack, an error that
    /// says so (the interface then shows nothing as failed).
    #[test]
    fn cancel_before_the_copy_writes_nothing() {
        let d = std::env::temp_dir().join(format!("ie-prep-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        std::fs::create_dir_all(d.join("sdk")).unwrap();
        std::fs::write(d.join("sdk/version.txt"), "0.2.0\n").unwrap();
        let sdk = Sdk::open(d.join("sdk")).unwrap();
        let rom = d.join("given.nds");
        std::fs::write(&rom, vec![0u8; 4096]).unwrap();
        let cancel = AtomicBool::new(true);
        let steps = Mutex::new(Vec::new());
        let report = |s: Step| steps.lock().unwrap().push(s.step);
        let err = prepare(&paths, &sdk, Some(&rom), None, &report, &cancel).unwrap_err();
        assert!(is_cancelled(&err), "{err}");
        assert_eq!(*steps.lock().unwrap(), ["read"]);
        assert!(!paths.cartridge().exists());
        assert!(!paths.game().exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// After a cancel, a cartridge being added for the first time is taken away again (copy,
    /// data pack, pictures, half-written files, work folder); one given before is kept.
    #[test]
    fn cancel_takes_a_new_cartridge_away() {
        let d = std::env::temp_dir().join(format!("ie-prep-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths { data: d.join("data"), shots: d.join("shots"), local: d.join("local"), single: false };
        let (new, kept) = (cartridge::version_of("BEBP").unwrap(), cartridge::version_of("BEEP").unwrap());
        std::fs::create_dir_all(paths.cartridge()).unwrap();
        std::fs::create_dir_all(paths.game()).unwrap();
        std::fs::create_dir_all(paths.local.join("build/obj")).unwrap();
        for v in [new, kept] {
            std::fs::write(cartridge_copy(&paths, v), b"x").unwrap();
            std::fs::write(cartridge_copy(&paths, v).with_extension("nds.tmp"), b"x").unwrap();
            std::fs::write(pak(&paths, v), b"p").unwrap();
            std::fs::write(pak(&paths, v).with_extension("pak.tmp"), b"p").unwrap();
            std::fs::create_dir_all(paths.art_of(v)).unwrap();
        }
        let current = game::version();
        undo(&paths, current, Some(Added { version: new, new: true }));
        assert!(!cartridge_copy(&paths, new).exists() && !pak(&paths, new).exists() && !paths.art_of(new).exists());
        assert!(!cartridge_copy(&paths, new).with_extension("nds.tmp").exists());
        assert!(!paths.local.join("build").exists());
        undo(&paths, current, Some(Added { version: kept, new: false }));
        assert!(cartridge_copy(&paths, kept).is_file() && pak(&paths, kept).is_file() && paths.art_of(kept).is_dir());
        assert!(!pak(&paths, kept).with_extension("pak.tmp").exists());
        assert_eq!(game::version().code, current.code);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn toolchain_spec_refuses_empty_or_invalid_sha256() {
        let valid_sha = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        // Missing or empty sha256 is refused.
        assert!(parse_toolchain_spec("dir=llvm-mingw\nurl=https://example.invalid/tc.zip\n").is_err());
        assert!(parse_toolchain_spec("dir=llvm-mingw\nurl=https://example.invalid/tc.zip\nsha256=\n").is_err());
        assert!(parse_toolchain_spec("dir=llvm-mingw\nurl=https://example.invalid/tc.zip\nsha256=   \n").is_err());
        // Short or non-hex sha256 is refused.
        assert!(parse_toolchain_spec("dir=llvm-mingw\nurl=https://example.invalid/tc.zip\nsha256=deadbeef\n").is_err());
        assert!(parse_toolchain_spec(&format!("dir=llvm-mingw\nurl=https://example.invalid/tc.zip\nsha256={}z\n", &valid_sha[..63])).is_err());
        // Unsafe dir or non-HTTPS url is refused.
        assert!(parse_toolchain_spec(&format!("dir=../escape\nurl=https://example.invalid/tc.zip\nsha256={valid_sha}\n")).is_err());
        assert!(parse_toolchain_spec(&format!("dir=llvm-mingw\nurl=http://example.invalid/tc.zip\nsha256={valid_sha}\n")).is_err());
        // Valid spec normalises uppercase SHA-256 to lowercase.
        let ok = parse_toolchain_spec(&format!("dir=llvm-mingw\nurl=https://example.invalid/tc.zip\nsha256={}\nsize=42\n", valid_sha.to_ascii_uppercase())).unwrap();
        assert_eq!(ok, ToolchainSpec { dir: "llvm-mingw".into(), url: "https://example.invalid/tc.zip".into(), sha256: valid_sha.into(), size: 42 });
    }

    #[test]
    fn link_args_include_runtime_system_libraries() {
        let cxx = Path::new("clang++");
        let out = Path::new("game/ie2.tmp");
        let rsp = Path::new("build/objects.rsp");
        let sdk = Path::new("kit");

        let win = link_args(cxx, out, rsp, sdk, true, LinkTarget::Windows);
        assert!(win.iter().any(|a| a == "-lshell32"));
        assert!(win.iter().any(|a| a == "-lws2_32"));
        assert!(win.iter().any(|a| a == "-lbcrypt"));
        assert!(win.iter().any(|a| a == "-Wl,--disable-dynamicbase"));
        assert!(win.iter().any(|a| a == "-Wl,--large-address-aware"));

        let lin = link_args(cxx, out, rsp, sdk, true, LinkTarget::Linux);
        assert!(lin.iter().any(|a| a == "-lSDL3"));
        assert!(lin.iter().any(|a| a == "-pthread"));
        assert!(lin.iter().any(|a| a == "-ldl"));
        assert!(lin.iter().any(|a| a == "-no-pie"));
        assert!(lin.iter().any(|a| a == "-Wl,-rpath,$ORIGIN"));

        let mac = link_args(cxx, out, rsp, sdk, true, LinkTarget::MacOs);
        assert!(mac.iter().any(|a| a == "-lSDL3"));
        assert!(mac.iter().any(|a| a == "-pthread"));
        assert!(mac.iter().any(|a| a == "-Wl,-rpath,@executable_path"));
        assert!(!mac.iter().any(|a| a == "-no-pie"));
    }
}
