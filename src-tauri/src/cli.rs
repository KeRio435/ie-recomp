//! The launcher without its window, for the game catalogs (roadmap 2.7.b and 6.1): Quiver
//! Launcher and RecompLauncher read `recomplauncher.json` beside the program, run its setup step
//! once, then start the game. One program does all of it (catalog rules: no installer, no
//! separate builder):
//!
//! ```text
//! IE-Recomp --prepare --data <dir> [--ie2firestorm=<.nds|.zip>] [--ie2blizzard=…] [--ie1=…] [--dry-run]
//! IE-Recomp --play --data <dir> [--game=ie2firestorm|ie2blizzard|ie1|<version>]
//! IE-Recomp [--data <dir>]          the launcher's window, on the same files
//! ```
//!
//! `--ie2firestorm`, `--ie2blizzard` and `--ie1` take that game's cartridge of any region the
//! launcher supports (Fire Storm: French BEEF or European BEEP; Inazuma Eleven: YEEF, YEEP, YEEI):
//! its header says which version it is. Each version also has its own option, named after its
//! files (`--ie2firestorm-en=`, `--ie1it=`...), for a player who keeps several regions. The
//! Japanese Inazuma Eleven (YEEJ) is recognised, and refused as not supported yet.
//!
//! `--prepare` builds each version given (or, given none, the versions whose cartridge copy is
//! kept) exactly like the window's first launch (prepare.rs), with the kit in the archive. It
//! prints, in UTF-8, one line at a time:
//!
//! - `progress <0..1> <text>` as it goes (`progress 1 Already built` when there was nothing to do);
//! - `wrong-input <id> <reason>` for a cartridge that is not the one asked for (exit code 2);
//! - on any other failure, the log's path then the reason, last, on stderr (exit code 1).
//!
//! It leaves `game/prepared.txt` in the data folder once everything it was given is built
//! (`prepare.done`), and removes it before it starts. `--play` starts the version's game, waits
//! for it and exits with its exit code (4: that version is not built yet). Around the game, it
//! carries the settings of the catalog's page between `catalog-settings.ini` and the version's
//! own file (catalog.rs).
//!
//! On Windows the launcher is a program without a console: the catalogs read its output through
//! pipes, which it inherits; started by hand from a terminal, it attaches to that terminal's
//! console (`attach_console`).

use crate::cartridge::{self, versions, Version};
use crate::paths::Paths;
use crate::prepare::{self, Readiness, Sdk, Step};
use crate::{backups, catalog, error, game, settings};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_WRONG_INPUT: i32 = 2;
pub const EXIT_USAGE: i32 = 3;
pub const EXIT_NOT_BUILT: i32 = 4;

/// Left in `game/` by a preparation that built everything it was given (`prepare.done`).
pub const DONE: &str = "prepared.txt";

/// What the command line asks.
#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub data: Option<PathBuf>,
    pub prepare: bool,
    pub play: bool,
    pub help: bool,
    pub dry_run: bool,
    pub game: Option<&'static Version>,
    /// The cartridges given to `--prepare`, by version.
    pub inputs: Vec<(&'static Version, PathBuf)>,
    /// Mistakes on the command line (reported only by `--prepare` and `--play`).
    pub errors: Vec<String>,
}

/// A version by the name catalogs use (`ie2firestorm`, `ie2blizzard`, `ie1`, `ie2firestorm-en`:
/// its files' stem), or its game code.
pub fn version_named(name: &str) -> Option<&'static Version> {
    versions().iter().filter(|v| cartridge::supported(v)).find(|v| v.stem.eq_ignore_ascii_case(name) || v.code.eq_ignore_ascii_case(name))
}

/// The versions an option or a `--game` name stands for: the first version of a game (its
/// French one, `ie2firestorm`) stands for that game in every region (the same first three
/// letters of the game code: BEE, BEB, YEE); any other version for itself.
pub fn accepted_by(v: &'static Version) -> Vec<&'static Version> {
    let family = &v.code[..3];
    let first = versions().iter().find(|x| x.code.starts_with(family));
    if first.is_some_and(|f| f.code == v.code) {
        versions().iter().filter(|x| x.code.starts_with(family) && cartridge::supported(x)).collect()
    } else {
        vec![v]
    }
}

/// A region's name in the messages.
fn region_name(region: &str) -> &str {
    match region {
        "FR" => "France",
        "EU" => "Europe",
        "IT" => "Italy",
        "JP" => "Japan",
        "ES" => "Spain",
        "DE" => "Germany",
        "US" => "North America",
        other => other,
    }
}

/// The version's game, in English (the command line speaks English).
fn english(v: &Version) -> &'static str {
    match &v.code[..3] {
        "BEE" if v.region == "FR" => "Inazuma Eleven 2: Fire Storm",
        "BEE" => "Inazuma Eleven 2: Firestorm",
        "BEB" => "Inazuma Eleven 2: Blizzard",
        "YEE" => "Inazuma Eleven",
        _ => v.title,
    }
}

/// The version's name for players, with its region: "Inazuma Eleven 2: Firestorm (Europe)".
pub fn title(v: &Version) -> String {
    format!("{} ({})", english(v), region_name(v.region))
}

/// What an option asks for: "Inazuma Eleven 2: Fire Storm (France, Europe, Spain or Italy)".
fn wanted(accepted: &[&'static Version]) -> String {
    let mut regions: Vec<&str> = Vec::new();
    for v in accepted {
        let r = region_name(v.region);
        if !regions.contains(&r) {
            regions.push(r);
        }
    }
    match regions.as_slice() {
        [one] => format!("{} ({one})", english(accepted[0])),
        _ => {
            let (last, rest) = regions.split_last().unwrap();
            format!("{} ({} or {last})", english(accepted[0]), rest.join(", "))
        }
    }
}

/// "BEEF or BEEP".
fn codes_of(accepted: &[&'static Version]) -> String {
    let codes: Vec<&str> = accepted.iter().map(|v| v.code).collect();
    match codes.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => codes.join(""),
    }
}

pub fn parse(raw: Vec<OsString>) -> Args {
    let mut a = Args::default();
    let mut it = raw.into_iter().peekable();
    while let Some(arg) = it.next() {
        if arg.to_string_lossy().starts_with("discord-") {
            continue;
        }
        let Some(text) = arg.to_str().map(str::to_string) else {
            a.errors.push(format!("unreadable argument {arg:?}"));
            continue;
        };
        let (key, inline) = match text.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())),
            _ => (text.clone(), None),
        };
        // The value: after "=", else the next argument (kept as the system gave it).
        let mut value = |a: &mut Args| -> Option<PathBuf> {
            match &inline {
                Some(v) => Some(PathBuf::from(v)),
                None => match it.peek() {
                    Some(next) if !next.to_string_lossy().starts_with("--") => it.next().map(PathBuf::from),
                    _ => {
                        a.errors.push(format!("{key} needs a value"));
                        None
                    }
                },
            }
        };
        match key.as_str() {
            "--prepare" => a.prepare = true,
            "--play" => a.play = true,
            "--dry-run" => a.dry_run = true,
            "--help" | "-h" => a.help = true,
            "--data" => a.data = value(&mut a).filter(|p| !p.as_os_str().is_empty()),
            "--game" => {
                if let Some(name) = value(&mut a) {
                    match version_named(&name.to_string_lossy()) {
                        Some(v) => a.game = Some(v),
                        None => a.errors.push(format!("unknown game {}: {}", name.display(), versions().iter().map(|v| v.stem).collect::<Vec<_>>().join(", "))),
                    }
                }
            }
            k if k.starts_with("--") && version_named(&k[2..]).is_some_and(|v| v.stem == &k[2..]) => {
                let v = version_named(&k[2..]).unwrap();
                // An empty value: the catalog had no file for it.
                if let Some(path) = value(&mut a).filter(|p| !p.as_os_str().is_empty()) {
                    a.inputs.retain(|(x, _)| x.code != v.code);
                    a.inputs.push((v, path));
                }
            }
            // Anything else is left to the window (Quiver may keep other words of the start line).
            _ => {}
        }
    }
    a
}

const USAGE: &str = "Usage:
  IE-Recomp --prepare --data <folder> [--ie2firestorm=<cartridge>] [--ie2blizzard=<cartridge>] [--ie1=<cartridge>] [--ie3ogre=<dump>] [--dry-run]
  IE-Recomp --play --data <folder> [--game=ie2firestorm|ie2blizzard|ie1|ie3ogre|ie3bomb|ie3spark]
  IE-Recomp [--data <folder>]   (the launcher's window)
A cartridge is your own dump (.nds or zipped for DS, decrypted .3ds/.cci for 3DS): Fire Storm and
Blizzard from France, Europe, Spain or Italy (BEEF, BEBF, BEEP, BEBP, BEES, BEBS, BEEI, BEBI);
Inazuma Eleven from France, Europe, Italy, Spain or Japan (YEEF, YEEP, YEEI, YEES, YEEJ);
Inazuma Eleven 3 from Europe (AXGP, AXGZ, AXBP, AXBZ, AXSP, AXSZ). Its header says which one it is.
To keep several regions side by side, each has its own option and --game name too: --ie2firestorm-en,
--ie2firestorm-es, --ie2firestorm-it, --ie2blizzard-en, --ie2blizzard-es, --ie2blizzard-it, --ie1en,
--ie1it, --ie1es, --ie1jp, --ie3ogre-esit, --ie3bomb-esit, --ie3spark-esit.";

fn cli_args() -> Vec<OsString> {
    std::env::args_os().skip(1).filter(|a| !a.to_string_lossy().starts_with("discord-")).collect()
}

/// From `main`: `Some(exit code)` when the command line asked for `--prepare`, `--play` or
/// `--help` (done, no window); `None` for the window (with the data folder given, if any).
pub fn main() -> Option<i32> {
    let raw = cli_args();
    if raw.is_empty() {
        return None;
    }
    let args = parse(raw);
    if let Some(dir) = &args.data {
        let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.clone());
        catalog::set_data_arg(dir);
    }
    if !(args.prepare || args.play || args.help) {
        return None;
    }
    attach_console();
    if args.help {
        println!("{USAGE}");
        return Some(EXIT_OK);
    }
    // The kit may know more versions than the launcher (a region added since): read again with them.
    let paths = Paths::system();
    let sdk = Sdk::open(prepare::sdk_dir(&paths));
    let args = if sdk.is_some() { parse(cli_args()) } else { args };
    if !args.errors.is_empty() || (args.prepare && args.play) {
        for e in &args.errors {
            eprintln!("{e}");
        }
        eprintln!("{USAGE}");
        return Some(EXIT_USAGE);
    }
    if args.prepare {
        let mut out = std::io::stdout();
        let mut err = std::io::stderr();
        return Some(run_prepare(&paths, sdk.as_ref(), &args.inputs, args.dry_run, &Real, &mut out, &mut err));
    }
    // Quiver Launcher plays without the setup step: a game not built yet opens the window, whose
    // first launch asks for the cartridge. RecompLauncher runs `--prepare` itself and gets the code.
    let app_settings = settings::load(&paths.data);
    if !catalog::from_recomplauncher() && prepare::readiness_of(&paths, sdk.as_ref(), to_play_with(&paths, sdk.as_ref(), args.game, app_settings.version.as_deref())) != Readiness::Ready {
        eprintln!("The game is not built yet: opening the launcher to set it up.");
        return None;
    }
    Some(play_with(&paths, sdk.as_ref(), args.game, app_settings))
}

// ---------- --prepare ----------

/// What builds the game: the real preparation (prepare.rs), or a stand-in in the tests.
pub trait Builder {
    /// Builds version `v` from the cartridge at `rom`, or from the kept copy (`None`).
    fn build(&self, paths: &Paths, sdk: &Sdk, rom: Option<&Path>, v: &'static Version, report: prepare::Report) -> Result<(), String>;
    /// The version is built with this kit.
    fn ready(&self, paths: &Paths, sdk: &Sdk, v: &'static Version) -> bool;
}

static CANCEL: AtomicBool = AtomicBool::new(false);

struct Real;

impl Builder for Real {
    fn build(&self, paths: &Paths, sdk: &Sdk, rom: Option<&Path>, v: &'static Version, report: prepare::Report) -> Result<(), String> {
        game::set_version(v);
        if v.is_3ds() {
            let sdk3 = crate::prepare_3ds::Sdk3ds::open(crate::prepare_3ds::sdk_dir(paths));
            crate::prepare_3ds::prepare(paths, sdk3.as_ref(), rom, Some(v), report, &CANCEL)
        } else {
            prepare::prepare(paths, sdk, rom, Some(v), report, &CANCEL)
        }
    }

    fn ready(&self, paths: &Paths, sdk: &Sdk, v: &'static Version) -> bool {
        prepare::readiness_of(paths, Some(sdk), v) == Readiness::Ready
    }
}

/// Where each step of prepare.rs sits in the whole (from, to) and what the player reads.
fn stage(step: &str) -> (f64, f64, &'static str) {
    match step {
        "read" => (0.0, 0.01, "Reading your cartridge"),
        "verify" => (0.01, 0.05, "Checking your cartridge"),
        "detected" => (0.05, 0.05, "Cartridge recognised"),
        "copy" => (0.05, 0.06, "Copying your cartridge"),
        "pack" => (0.06, 0.10, "Reading the game's data"),
        "extract" => (0.10, 0.12, "Extracting the game's code"),
        "download" => (0.12, 0.30, "Downloading the compiler (once, about 190 MB)"),
        "verifyDownload" => (0.30, 0.31, "Checking the compiler"),
        "installCompiler" => (0.31, 0.34, "Installing the compiler"),
        "recompile" => (0.34, 0.38, "Translating the game's code"),
        "compile" => (0.38, 0.96, "Compiling the game"),
        "link" => (0.96, 0.99, "Linking the game"),
        "done" => (1.0, 1.0, "Built"),
        _ => (0.0, 0.0, "Working"),
    }
}

/// The progress lines, written at most once per 1 % or new text (several threads report).
struct Lines<'a> {
    out: Mutex<(&'a mut (dyn Write + Send), String, f64)>,
}

impl<'a> Lines<'a> {
    fn new(out: &'a mut (dyn Write + Send)) -> Self {
        Lines { out: Mutex::new((out, String::new(), -1.0)) }
    }

    fn progress(&self, p: f64, text: &str) {
        let mut g = self.out.lock().unwrap();
        let p = p.clamp(0.0, 1.0);
        if g.1 == text && (p - g.2).abs() < 0.01 && p < 1.0 {
            return;
        }
        // Never backwards: a step without a known fraction keeps the last one.
        let p = p.max(g.2.max(0.0));
        let _ = writeln!(g.0, "progress {} {text}", fmt_fraction(p));
        let _ = g.0.flush();
        g.1 = text.to_string();
        g.2 = p;
    }

    fn line(&self, text: &str) {
        let mut g = self.out.lock().unwrap();
        let _ = writeln!(g.0, "{text}");
        let _ = g.0.flush();
    }
}

fn fmt_fraction(p: f64) -> String {
    let s = format!("{p:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

/// The English text of an error made by `fail` (error.rs), or the error itself.
fn message(e: &str) -> String {
    serde_json::from_str::<serde_json::Value>(e)
        .ok()
        .and_then(|v| v.get("message")?.as_str().map(String::from))
        .unwrap_or_else(|| e.to_string())
}

/// A file the player gave, ready to read: the .nds itself, or the one a .zip holds, unpacked to
/// the temp folder (removed when this is dropped).
struct Cartridge {
    path: PathBuf,
    temp: bool,
}

impl Drop for Cartridge {
    fn drop(&mut self) {
        if self.temp {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Opens the file given for an option (the versions it accepts, `accepted_by`) and checks its
/// header: the version it is, or a reason for the player when it is none of them. The SHA-1 is
/// checked by the preparation (and by a dry run).
fn open_input(accepted: &[&'static Version], path: &Path) -> Result<(&'static Version, Cartridge), String> {
    let want = wanted(accepted);
    let codes = codes_of(accepted);
    if !path.is_file() {
        return Err(format!("This file cannot be found: {}. Choose your {want} cartridge again.", path.display()));
    }
    if accepted[0].is_3ds() {
        let checked = crate::cartridge_3ds::check_file(path).map_err(|e| message(&e))?;
        if let Some(v) = accepted.iter().find(|v| v.code == checked.code) {
            return Ok((v, Cartridge { path: path.to_path_buf(), temp: false }));
        }
        return Err(match cartridge::version_of(&checked.code) {
            Some(other) => format!("This is the {} cartridge ({}). Choose your {want} cartridge ({codes}).", title(other), other.code),
            None => format!("This is not {} (code {}). Choose your {want} cartridge ({codes}).", english(accepted[0]), checked.code),
        });
    }
    let mut head = [0u8; 4];
    let zipped = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"PK\x03\x04";
    let cart = if zipped { unzip_nds(path, accepted)? } else { Cartridge { path: path.to_path_buf(), temp: false } };
    let mut header = [0u8; 0x10];
    let size = std::fs::metadata(&cart.path).map(|m| m.len()).unwrap_or(0);
    let read = std::fs::File::open(&cart.path).and_then(|mut f| f.read_exact(&mut header));
    if read.is_err() || size < 0x4000 {
        return Err(format!("This file is not a DS cartridge (.nds). Choose your {want} cartridge ({codes})."));
    }
    let code = String::from_utf8_lossy(&header[0x0C..0x10]).to_string();
    if let Some(v) = accepted.iter().find(|v| v.code == code) {
        return Ok((v, cart));
    }
    let family = &accepted[0].code[..3];
    Err(match cartridge::version_of(&code) {
        Some(other) if !cartridge::supported(other) => {
            format!("This is the {} cartridge ({code}): it is recognised, but not supported yet. Choose your {want} cartridge ({codes}).", title(other))
        }
        Some(other) => format!("This is the {} cartridge ({code}). Choose your {want} cartridge ({codes}).", title(other)),
        None if code.starts_with(family) => {
            let region = region_name(cartridge::region_of_code(&code));
            let region = if region.is_empty() { code.clone() } else { format!("{region}, {code}") };
            format!("This cartridge's region ({region}) is not supported yet. This recompilation plays {want} ({codes}).")
        }
        None => format!("This is not {} (its game code is {}). Choose your {want} cartridge ({codes}).", english(accepted[0]), code.trim_matches(char::from(0))),
    })
}

/// Maximum size of a DS cartridge unpacked from a .zip (DS cartridges are at most 512 MiB).
const MAX_NDS_BYTES: u64 = 512 * 1024 * 1024;

/// The .nds a .zip holds, unpacked to the temp folder.
fn unzip_nds(path: &Path, accepted: &[&'static Version]) -> Result<Cartridge, String> {
    let v = accepted[0];
    let bad = || format!("This zip holds no DS cartridge (.nds). Choose your {} cartridge ({}).", wanted(accepted), codes_of(accepted));
    let file = std::fs::File::open(path).map_err(|_| bad())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| bad())?;
    let index = (0..zip.len()).find(|&i| zip.by_index(i).is_ok_and(|f| f.is_file() && f.name().to_ascii_lowercase().ends_with(".nds"))).ok_or_else(bad)?;
    let entry = zip.by_index(index).map_err(|_| bad())?;
    let to = std::env::temp_dir().join(format!("ie-recomp-{}-{}.nds", v.stem, std::process::id()));
    let cart = Cartridge { path: to.clone(), temp: true };
    let copied = {
        let mut w = std::fs::File::create(&to).map_err(|e| format!("Could not unpack the zip to {}: {e}", to.display()))?;
        std::io::copy(&mut entry.take(MAX_NDS_BYTES + 1), &mut w).map_err(|e| format!("Could not unpack the zip: {e}"))?
    };
    if copied > MAX_NDS_BYTES {
        return Err(format!("This file is too large to be a DS cartridge (.nds). Choose your {} cartridge ({}).", wanted(accepted), codes_of(accepted)));
    }
    Ok(cart)
}

/// The two files hold the same bytes.
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else { return false };
    if ma.len() != mb.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let n = match fa.read(&mut ba) {
            Ok(0) => return true,
            Ok(n) => n,
            Err(_) => return false,
        };
        if fb.read_exact(&mut bb[..n]).is_err() || ba[..n] != bb[..n] {
            return false;
        }
    }
}

/// `--prepare`: builds what it is given; the exit code.
pub fn run_prepare(paths: &Paths, sdk: Option<&Sdk>, inputs: &[(&'static Version, PathBuf)], dry_run: bool, builder: &dyn Builder, out: &mut (dyn Write + Send), err: &mut dyn Write) -> i32 {
    let lines = Lines::new(out);
    let Some(sdk) = sdk else {
        let _ = writeln!(err, "The game kit is missing: the sdk folder beside the program. Download the release again.");
        return EXIT_FAILED;
    };
    // Each cartridge is checked before anything is written; its header says its version.
    let mut jobs: Vec<(&'static Version, Option<Cartridge>)> = Vec::new();
    for (named, path) in inputs {
        match open_input(&accepted_by(named), path) {
            Ok((v, c)) => {
                if jobs.iter().any(|(x, _)| x.code == v.code) {
                    lines.line(&format!("wrong-input {} This {} cartridge is given twice: give it once.", named.stem, title(v)));
                    return EXIT_WRONG_INPUT;
                }
                jobs.push((v, Some(c)));
            }
            Err(reason) => {
                lines.line(&format!("wrong-input {} {reason}", named.stem));
                return EXIT_WRONG_INPUT;
            }
        }
    }
    // The option each job came from, for its wrong-input lines.
    let input_of = |v: &Version| inputs.iter().find(|(n, _)| accepted_by(n).iter().any(|x| x.code == v.code)).map_or(v.stem, |(n, _)| n.stem);
    let sdk3 = crate::prepare_3ds::Sdk3ds::open(crate::prepare_3ds::sdk_dir(paths));
    let kit_supports = |v: &Version| if v.is_3ds() { sdk3.as_ref().is_some_and(|s| s.supports(v)) } else { sdk.supports(v) };
    // None given: the versions whose cartridge copy (or 3DS dump path) is kept are built again.
    if inputs.is_empty() {
        // (A copy that waits for a kit that builds its game stays as it is.)
        jobs = versions().iter().filter(|v| kit_supports(v) && prepare::has_cartridge(paths, v)).map(|v| (v, None)).collect();
        if jobs.is_empty() {
            let _ = writeln!(err, "No cartridge was given: pass --ie2firestorm=, --ie2blizzard=, --ie1= or --ie3ogre= with your own cartridge dump.");
            return EXIT_USAGE;
        }
    }
    if dry_run {
        // The dumps themselves (SHA-1 for DS, header check for 3DS), and what this kit builds.
        for (v, c) in &jobs {
            if let Some(c) = c {
                if v.is_3ds() {
                    match crate::cartridge_3ds::check_file(&c.path) {
                        Ok(k) if k.code == v.code => lines.line(&format!("recognised {} ({}, {}): {}", title(v), v.code, v.stem, k.product_code)),
                        Ok(k) => {
                            lines.line(&format!("wrong-input {} This dump is the {} cartridge ({}).", input_of(v), cartridge::version_of(&k.code).map_or(k.code.clone(), title), k.code));
                            return EXIT_WRONG_INPUT;
                        }
                        Err(e) => {
                            lines.line(&format!("wrong-input {} {}", input_of(v), message(&e)));
                            return EXIT_WRONG_INPUT;
                        }
                    }
                } else {
                    let checked = std::fs::read(&c.path).map_err(|e| e.to_string()).and_then(|rom| cartridge::check(&rom, &mut |_| {}));
                    match checked {
                        Ok(k) if k.code == v.code => lines.line(&format!("recognised {} ({}, {}): SHA-1 {}", title(v), v.code, v.stem, k.sha1)),
                        Ok(k) => {
                            lines.line(&format!("wrong-input {} This dump is the {} cartridge ({}).", input_of(v), cartridge::version_of(&k.code).map_or(k.code.clone(), title), k.code));
                            return EXIT_WRONG_INPUT;
                        }
                        Err(e) => {
                            lines.line(&format!("wrong-input {} {}", input_of(v), unrecognised(v, &e)));
                            return EXIT_WRONG_INPUT;
                        }
                    }
                }
            }
        }
    }
    if let Some((v, _)) = jobs.iter().find(|(v, _)| !kit_supports(v)) {
        let _ = writeln!(err, "This kit (version {}) does not build {} yet: its cartridge is recognised, its game will come with a later kit.", sdk.version, title(v));
        return EXIT_FAILED;
    }
    let done = paths.game().join(DONE);
    // Already built from the same cartridge with this kit: nothing to do.
    let todo: Vec<_> = jobs
        .into_iter()
        .filter(|(v, c)| !builder.ready(paths, sdk, v) || (!v.is_3ds() && c.as_ref().is_some_and(|c| !same_file(&c.path, &prepare::cartridge_copy(paths, v)))))
        .collect();
    if dry_run {
        for (v, c) in &todo {
            let game = sdk.for_version(v);
            let kit_game = if v.is_3ds() { v.config } else { game.game.as_str() };
            lines.line(&format!("would build {} ({}, {}) with the kit's {kit_game} from {}", title(v), v.code, v.stem, c.as_ref().map_or("the kept copy".into(), |c| c.path.display().to_string())));
        }
        lines.progress(1.0, "Dry run: nothing was built");
        return EXIT_OK;
    }
    if todo.is_empty() {
        let _ = write_done(&done, sdk);
        lines.progress(1.0, "Already built");
        return EXIT_OK;
    }
    let _ = std::fs::remove_file(&done);
    let n = todo.len() as f64;
    for (i, (v, cart)) in todo.iter().enumerate() {
        let name = if n > 1.0 { format!("{}: ", title(v)) } else { String::new() };
        lines.progress(i as f64 / n, &format!("{name}Starting"));
        let report = |s: Step| {
            let (from, to, text) = stage(s.step);
            let mut text = text.to_string();
            if s.step == "compile" {
                if let Some((files, cores)) = s.detail.split_once('|') {
                    text = format!("{text} ({files} files, {cores} cores)");
                }
            }
            let part = from + (to - from) * s.progress.max(0.0);
            lines.progress((i as f64 + part) / n, &format!("{name}{text}"));
        };
        if let Err(e) = builder.build(paths, sdk, cart.as_ref().map(|c| c.path.as_path()), v, &report) {
            if error::code_of(&e).is_some_and(|c| c.starts_with("cartridge.")) {
                lines.line(&format!("wrong-input {} {}", input_of(v), unrecognised(v, &e)));
                return EXIT_WRONG_INPUT;
            }
            let _ = writeln!(err, "Full log: {}", paths.data.join("logs").join("preparation.log").display());
            let _ = writeln!(err, "{}", message(&e));
            return EXIT_FAILED;
        }
    }
    if let Err(e) = write_done(&done, sdk) {
        let _ = writeln!(err, "Could not write {}: {e}", done.display());
        return EXIT_FAILED;
    }
    lines.progress(1.0, "Ready to play");
    EXIT_OK
}

/// The reason given for a dump the preparation refuses.
fn unrecognised(v: &Version, e: &str) -> String {
    match error::code_of(e).as_deref() {
        Some("cartridge.unknown") => format!("This {} cartridge dump is not recognised: it may be modified or badly dumped. Dump it again from your cartridge ({}).", title(v), v.code),
        _ => message(e),
    }
}

fn write_done(done: &Path, sdk: &Sdk) -> std::io::Result<()> {
    if let Some(dir) = done.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(done, format!("kit {}\n", sdk.version))
}

// ---------- --play ----------

/// The version `--play` starts: the named game's region that is built (the one played last, else
/// the one named), or the version played last.
fn to_play_with(paths: &Paths, sdk: Option<&Sdk>, game_version: Option<&'static Version>, saved_version: Option<&str>) -> &'static Version {
    let last = prepare::pick_version_with(paths, saved_version);
    match game_version {
        Some(named) => accepted_by(named)
            .into_iter()
            .filter(|x| prepare::readiness_of(paths, sdk, x) == Readiness::Ready)
            .min_by_key(|x| (x.code != last.code, x.code != named.code))
            .unwrap_or(named),
        None => last,
    }
}

/// `--play`: starts the version's game (the one played last without `--game`), waits for it,
/// and returns its exit code. A game's name (`ie2firestorm`) plays its region that is built: the
/// one played last, else the one named, else the first.
pub fn play(paths: &Paths, sdk: Option<&Sdk>, game_version: Option<&'static Version>) -> i32 {
    let app_settings = settings::load(&paths.data);
    play_with(paths, sdk, game_version, app_settings)
}

fn play_with(paths: &Paths, sdk: Option<&Sdk>, game_version: Option<&'static Version>, mut app_settings: settings::Settings) -> i32 {
    let v = to_play_with(paths, sdk, game_version, app_settings.version.as_deref());
    game::set_version(v);
    if prepare::readiness_of(paths, sdk, v) != Readiness::Ready {
        eprintln!("{} is not built yet: set it up again with your cartridge.", title(v));
        return EXIT_NOT_BUILT;
    }
    if let Err(e) = prepare::choose_version_with(paths, v, &mut app_settings) {
        eprintln!("[version] {e}");
    }
    let root = &paths.data;
    crate::sync_builtin_mods_with(paths, &mut app_settings);
    let conf = app_settings.backups;
    if v.is_3ds() {
        if conf.enabled {
            let dir = paths.backups();
            if let Err(e) = backups::backup_dir(&dir, &paths.saves(), v.stem) {
                eprintln!("[backups] {e}");
            }
            backups::recycle(&dir, &conf);
        }
    } else {
        // The save played last, else a new one (like the window's Play).
        let save = game::current_save_of(root, v).filter(|s| paths.saves().join(s).is_file());
        // A catalog cannot show the window's question: the save was chosen in the launcher,
        // which asked then; the log says it once more.
        if let Some(code) = save.as_ref().filter(|_| app_settings.launcher.warn_other_version).and_then(|s| crate::saves::other_version(&paths.saves(), s, v.code)) {
            eprintln!("[saves] the save played was made with {code}, another version than {}: it is played as chosen in the launcher", v.code);
        }
        if let (true, Some(save)) = (conf.enabled, &save) {
            let dir = paths.backups();
            if let Err(e) = backups::backup_save(&dir, &paths.saves(), save) {
                eprintln!("[backups] {e}");
            }
            if conf.states {
                let _ = backups::backup_states(&dir, &root.join("savestates"));
            }
            backups::recycle(&dir, &conf);
        }
        let chosen = match save {
            Some(s) => game::choose_save_of(root, &s, v),
            None => game::new_save_of(root, v).map(|_| ()),
        };
        if let Err(e) = chosen {
            eprintln!("{}", message(&e));
            return EXIT_FAILED;
        }
    }
    // The settings of the catalog's page (catalog.rs): to this version's file, and back after.
    let ini = game::ini_of(root, v);
    if let Err(e) = crate::catalog::settings_to_game_for(root, &ini, v.is_3ds()) {
        eprintln!("[settings] {e}");
    }
    let exe = prepare::exe_of(paths, sdk, v);
    let mut cmd = if v.is_3ds() {
        let Some(dump) = crate::cartridge_3ds::resolve_dump(paths, v) else {
            eprintln!("{} dump not found: set it up again with your cartridge.", title(v));
            return EXIT_NOT_BUILT;
        };
        let game_dir = paths.game();
        let mod_dir = crate::prepare_3ds::module_dir(paths, v);
        crate::prepare_3ds::launch_command(&exe, &dump, root, &paths.shots, &ini, &mod_dir, &game_dir, false)
    } else {
        let mut cmd = std::process::Command::new(&exe);
        crate::host_env::apply(&mut cmd);
        cmd.arg(prepare::pak(paths, v)).current_dir(paths.game()).env("NTR_DATA_DIR", root).env("NTR_SHOTS_DIR", &paths.shots);
        if sdk.is_some_and(|s| !s.version_files) {
            cmd.env("NTR_CONFIG", &ini);
        }
        // "Restart" in the game's menu: the game exits with this code and is started again here,
        // so the catalog keeps seeing one game until it really ends.
        cmd.env(crate::process::RESTART_ENV, crate::process::RESTART_CODE.to_string());
        cmd
    };
    let mut status = cmd.status();
    while matches!(&status, Ok(s) if s.code() == Some(crate::process::RESTART_CODE)) {
        status = cmd.status();
    }
    match status {
        Ok(s) => {
            if let Err(e) = crate::catalog::settings_from_game_for(root, &ini, v.is_3ds()) {
                eprintln!("[settings] {e}");
            }
            // Controls changed in the pause menu: to the game's other versions too.
            if let Err(e) = crate::game_settings::sync_shared(root, v) {
                eprintln!("[settings] {e}");
            }
            s.code().unwrap_or(EXIT_FAILED)
        }
        Err(e) => {
            eprintln!("Could not start {}: {e}", exe.display());
            EXIT_FAILED
        }
    }
}

// ---------- the console on Windows ----------

/// Windows: the launcher has no console of its own. The catalogs give it pipes, which it uses as
/// they are; started from a terminal, it writes to that terminal.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::{AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
    let missing = |h: windows_sys::Win32::Foundation::HANDLE| h.is_null() || h == INVALID_HANDLE_VALUE;
    // SAFETY: plain Win32 calls on the process's own standard handles.
    unsafe {
        let (out, err) = (GetStdHandle(STD_OUTPUT_HANDLE), GetStdHandle(STD_ERROR_HANDLE));
        if !missing(out) && !missing(err) {
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let console = CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if missing(console) {
            return;
        }
        if missing(out) {
            SetStdHandle(STD_OUTPUT_HANDLE, console);
        }
        if missing(err) {
            SetStdHandle(STD_ERROR_HANDLE, console);
        }
    }
}

#[cfg(not(windows))]
fn attach_console() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn command_line() {
        let a = parse(os(&["--prepare", "--data", "/g/recompdata", "--ie2firestorm=/r/fire.nds", "--ie2blizzard=", "--ie1", "/r/ie1.zip"]));
        assert!(a.prepare && !a.play && a.errors.is_empty());
        assert_eq!(a.data, Some(PathBuf::from("/g/recompdata")));
        assert_eq!(a.inputs.iter().map(|(v, p)| (v.code, p.clone())).collect::<Vec<_>>(), [("BEEF", PathBuf::from("/r/fire.nds")), ("YEEF", PathBuf::from("/r/ie1.zip"))]);
        let a = parse(os(&["--play", "--data=/d", "--game=ie2blizzard"]));
        assert!(a.play && a.game.is_some_and(|v| v.code == "BEBF") && a.data == Some(PathBuf::from("/d")));
        assert_eq!(parse(os(&["--play", "--game", "ie1"])).game.map(|v| v.code), Some("YEEF"));
        assert_eq!(parse(os(&["--play", "--game=ie1jp"])).game.map(|v| v.code), Some("YEEJ"));
        assert_eq!(parse(os(&["--play", "--game=ie1es"])).game.map(|v| v.code), Some("YEES"));
        assert_eq!(parse(os(&["--play", "--game=ie2firestorm-es"])).game.map(|v| v.code), Some("BEES"));
        assert_eq!(parse(os(&["--play", "--game=ie2blizzard-it"])).game.map(|v| v.code), Some("BEBI"));
        assert_eq!(parse(os(&["--play", "--game=ie3ogre-esit"])).game.map(|v| v.code), Some("AXGZ"));
        let a = parse(os(&["--prepare", "--ie2firestorm-en=/r/eu.nds", "--ie1it", "/r/it.nds", "--ie1="]));
        assert_eq!(a.inputs.iter().map(|(v, _)| v.code).collect::<Vec<_>>(), ["BEEP", "YEEI"]);
        // Mistakes are kept for --prepare and --play to report; the window ignores other words.
        assert_eq!(parse(os(&["--play", "--game=ie3"])).errors.len(), 1);
        assert_eq!(parse(os(&["--data"])).errors.len(), 1);
        let a = parse(os(&["--no-launcher", "-psn_0_1", "discord-1579259552942260304://join?--prepare"]));
        assert!(!a.prepare && !a.play && a.errors.is_empty() && a.data.is_none());
        assert_eq!(fmt_fraction(0.0), "0");
        assert_eq!(fmt_fraction(1.0), "1");
        assert_eq!(fmt_fraction(0.4204), "0.42");
    }

    /// A kit and a data folder of their own, for one test.
    fn setup(name: &str) -> (PathBuf, Paths, Sdk) {
        let d = std::env::temp_dir().join(format!("ie-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sdk")).unwrap();
        std::fs::write(d.join("sdk/version.txt"), "0.1.60\n").unwrap();
        std::fs::write(d.join("sdk/game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        let sdk = Sdk::open(d.join("sdk")).unwrap();
        (d.clone(), Paths::catalog(d.join("recompdata")), sdk)
    }

    /// A file with a DS header of that game code (not a real cartridge).
    fn fake_cartridge(path: &Path, code: &str) {
        let mut rom = vec![0u8; 0x8000];
        rom[..12].copy_from_slice(b"INAZUMA11_2\0");
        rom[0x0C..0x10].copy_from_slice(code.as_bytes());
        std::fs::write(path, rom).unwrap();
    }

    /// Stands in for prepare.rs: reports its steps, keeps the copy, and fails if asked.
    #[derive(Default)]
    struct Fake {
        built: RefCell<Vec<&'static str>>,
        fail: Option<String>,
    }

    impl Builder for Fake {
        fn build(&self, paths: &Paths, _: &Sdk, rom: Option<&Path>, v: &'static Version, report: prepare::Report) -> Result<(), String> {
            for (step, p) in [("read", -1.0), ("verify", 0.5), ("verify", 1.0), ("copy", -1.0), ("pack", 1.0), ("extract", -1.0), ("recompile", -1.0)] {
                report(Step { step, progress: p, detail: String::new() });
            }
            if let Some(e) = &self.fail {
                return Err(e.clone());
            }
            for k in 1..=4 {
                report(Step { step: "compile", progress: k as f64 / 4.0, detail: "120|3".into() });
            }
            report(Step { step: "link", progress: -1.0, detail: String::new() });
            std::fs::create_dir_all(paths.cartridge()).unwrap();
            if let Some(rom) = rom {
                std::fs::copy(rom, prepare::cartridge_copy(paths, v)).unwrap();
            }
            std::fs::create_dir_all(paths.game()).unwrap();
            std::fs::write(paths.game().join(format!("{}.built", v.stem)), b"").unwrap();
            self.built.borrow_mut().push(v.code);
            Ok(())
        }

        fn ready(&self, paths: &Paths, _: &Sdk, v: &'static Version) -> bool {
            paths.game().join(format!("{}.built", v.stem)).is_file()
        }
    }

    fn run(paths: &Paths, sdk: Option<&Sdk>, inputs: &[(&'static Version, PathBuf)], b: &Fake) -> (i32, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_prepare(paths, sdk, inputs, false, b, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    /// Every line of the setup step is one the catalogs read: `progress <0..1> <text>`, rising,
    /// ending at 1.
    fn check_progress(out: &str) {
        let mut last = 0.0;
        for l in out.lines() {
            let rest = l.strip_prefix("progress ").unwrap_or_else(|| panic!("not a progress line: {l}"));
            let (p, text) = rest.split_once(' ').unwrap();
            let p: f64 = p.parse().unwrap();
            assert!((0.0..=1.0).contains(&p) && p >= last && !text.is_empty(), "{l}");
            last = p;
        }
        assert_eq!(last, 1.0);
    }

    #[test]
    fn prepare_protocol() {
        let (d, paths, sdk) = setup("protocol");
        let fire = version_named("ie2firestorm").unwrap();
        let ice = version_named("ie2blizzard").unwrap();
        let rom = d.join("fire.nds");
        fake_cartridge(&rom, "BEEF");
        let b = Fake::default();

        // No kit beside the program.
        let (code, out, err) = run(&paths, None, &[(fire, rom.clone())], &b);
        assert_eq!((code, out.as_str()), (EXIT_FAILED, ""));
        assert!(err.contains("kit is missing"));

        // Nothing given, nothing kept.
        assert_eq!(run(&paths, Some(&sdk), &[], &b).0, EXIT_USAGE);

        // The Blizzard cartridge given for Fire Storm: refused before anything is written.
        let blizzard = d.join("blizzard.nds");
        fake_cartridge(&blizzard, "BEBF");
        let (code, out, _) = run(&paths, Some(&sdk), &[(fire, blizzard.clone())], &b);
        assert_eq!(code, EXIT_WRONG_INPUT);
        assert!(out.starts_with("wrong-input ie2firestorm This is the Inazuma Eleven 2: Blizzard (France) cartridge (BEBF). Choose your Inazuma Eleven 2: Fire Storm (France, Europe, Spain or Italy) cartridge (BEEF, BEEP, BEES or BEEI)."), "{out}");
        // A region not supported yet (Germany), another game, not a cartridge at all.
        let other = d.join("other.nds");
        fake_cartridge(&other, "BEED");
        let out = run(&paths, Some(&sdk), &[(fire, other.clone())], &b).1;
        assert!(out.contains("This cartridge's region (Germany, BEED) is not supported yet"), "{out}");
        fake_cartridge(&other, "BOEJ");
        assert!(run(&paths, Some(&sdk), &[(fire, other.clone())], &b).1.contains("This is not Inazuma Eleven 2: Fire Storm"));
        // A version's own option takes that version only.
        let eu = version_named("ie2firestorm-en").unwrap();
        let out = run(&paths, Some(&sdk), &[(eu, rom.clone())], &b).1;
        assert!(out.starts_with("wrong-input ie2firestorm-en This is the Inazuma Eleven 2: Fire Storm (France) cartridge (BEEF). Choose your Inazuma Eleven 2: Firestorm (Europe) cartridge (BEEP)."), "{out}");
        // The European cartridge for Fire Storm: recognised, but this kit plays the French ones only.
        fake_cartridge(&other, "BEEP");
        let (code, _, err) = run(&paths, Some(&sdk), &[(fire, other.clone())], &b);
        assert_eq!(code, EXIT_FAILED);
        assert!(err.contains("does not build Inazuma Eleven 2: Firestorm (Europe) yet"), "{err}");
        std::fs::write(&other, b"hello").unwrap();
        assert!(run(&paths, Some(&sdk), &[(fire, other.clone())], &b).1.contains("not a DS cartridge"));
        assert!(run(&paths, Some(&sdk), &[(fire, d.join("missing.nds"))], &b).1.starts_with("wrong-input ie2firestorm This file cannot be found"));
        assert!(b.built.borrow().is_empty() && !paths.game().join(DONE).exists());

        // The right one: progress lines only, the done file at the end.
        let (code, out, err) = run(&paths, Some(&sdk), &[(fire, rom.clone())], &b);
        assert_eq!((code, err.as_str()), (EXIT_OK, ""), "{out}");
        check_progress(&out);
        assert!(out.contains("Compiling the game (120 files, 3 cores)") && out.ends_with("progress 1 Ready to play\n"), "{out}");
        assert!(paths.game().join(DONE).is_file());
        assert_eq!(*b.built.borrow(), ["BEEF"]);

        // Again with the same cartridge: nothing to do. Without any: built from the kept copy
        // only if it is not ready.
        let (code, out, _) = run(&paths, Some(&sdk), &[(fire, rom.clone())], &b);
        assert_eq!((code, out.as_str()), (EXIT_OK, "progress 1 Already built\n"));
        assert_eq!(run(&paths, Some(&sdk), &[], &b).1, "progress 1 Already built\n");
        assert_eq!(b.built.borrow().len(), 1);

        // Zipped, for Blizzard; the done file is removed while it builds, and a failure leaves
        // it out, with the reason last on stderr.
        let zipped = d.join("blizzard.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zipped).unwrap());
            z.start_file("readme.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.start_file("Inazuma Eleven 2 - Blizzard (France).nds", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(&std::fs::read(&blizzard).unwrap()).unwrap();
            z.finish().unwrap();
        }
        let failing = Fake { fail: Some(crate::error::fail("prepare.compileFailed").into()), ..Fake::default() };
        let (code, out, err) = run(&paths, Some(&sdk), &[(ice, zipped.clone())], &failing);
        assert_eq!(code, EXIT_FAILED);
        assert!(out.lines().all(|l| l.starts_with("progress ")));
        assert!(err.trim_end().ends_with("The compilation failed: details in logs/preparation.log") && err.contains("Full log:"), "{err}");
        assert!(!paths.game().join(DONE).exists());
        // A dump the preparation does not recognise: that row is asked again.
        let unknown = Fake { fail: Some(crate::error::fail("cartridge.unknown").with("sha1", "00").with("expected", "11").into()), ..Fake::default() };
        let (code, out, _) = run(&paths, Some(&sdk), &[(ice, zipped.clone())], &unknown);
        assert_eq!(code, EXIT_WRONG_INPUT);
        assert!(out.lines().last().unwrap().starts_with("wrong-input ie2blizzard This Inazuma Eleven 2: Blizzard (France) cartridge dump is not recognised"), "{out}");
        let (code, out, _) = run(&paths, Some(&sdk), &[(ice, zipped.clone())], &b);
        assert_eq!(code, EXIT_OK, "{out}");
        assert!(paths.game().join(DONE).is_file() && prepare::cartridge_copy(&paths, ice).is_file());
        // The temporary .nds unpacked from the zip is gone.
        assert!(!std::env::temp_dir().join(format!("ie-recomp-ie2blizzard-{}.nds", std::process::id())).exists());

        // IE1 with a kit of IE2 alone.
        let ie1 = d.join("ie1.nds");
        fake_cartridge(&ie1, "YEEF");
        let (code, _, err) = run(&paths, Some(&sdk), &[(version_named("ie1").unwrap(), ie1)], &b);
        assert_eq!(code, EXIT_FAILED);
        assert!(err.contains("does not build Inazuma Eleven (France) yet"), "{err}");

        // A dry run checks and says what it would build, and writes nothing.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        std::fs::remove_file(paths.game().join("ie2firestorm.built")).unwrap();
        assert_eq!(run_prepare(&paths, Some(&sdk), &[(fire, rom.clone())], true, &b, &mut out, &mut err), EXIT_WRONG_INPUT);
        let out = String::from_utf8(out).unwrap();
        // (The fake cartridge is no real dump: its SHA-1 is not recognised.)
        assert!(out.starts_with("wrong-input ie2firestorm This Inazuma Eleven 2: Fire Storm (France) cartridge dump is not recognised"), "{out}");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run_prepare(&paths, Some(&sdk), &[], true, &b, &mut out, &mut err), EXIT_OK);
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("would build Inazuma Eleven 2: Fire Storm (France) (BEEF, ie2firestorm) with the kit's ie2fr from the kept copy") && out.ends_with("progress 1 Dry run: nothing was built\n"), "{out}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The European, Spanish, Italian and Japanese cartridges, with a kit that plays them: each
    /// option takes its game in every region, and each version is built on its own, beside the French one.
    #[test]
    fn prepare_regions() {
        let (d, paths, _) = setup("regions");
        // A kit of every game, as tools/release.py makes it (the launcher's own names: the
        // versions it knows stay as they are).
        let games = [
            ("ie2fr", "ie2", "BEEF:ie2firestorm,BEBF:ie2blizzard"),
            ("ie2en", "ie2", "BEEP:ie2firestorm-en,BEBP:ie2blizzard-en"),
            ("ie2es", "ie2", "BEES:ie2firestorm-es,BEBS:ie2blizzard-es"),
            ("ie2it", "ie2", "BEEI:ie2firestorm-it,BEBI:ie2blizzard-it"),
            ("ie1", "ie1", "YEEF:ie1"),
            ("ie1en", "ie1", "YEEP:ie1en"),
            ("ie1it", "ie1", "YEEI:ie1it"),
            ("ie1es", "ie1", "YEES:ie1es"),
            ("ie1jp", "ie1", "YEEJ:ie1jp"),
        ];
        let all: Vec<&str> = games.iter().map(|g| g.2).collect();
        let ids: Vec<&str> = games.iter().map(|g| g.0).collect();
        std::fs::write(d.join("sdk/game.txt"), format!("game=ie2fr\nstem=ie2\nversions={}\ngames={}\n", all.join(","), ids.join(","))).unwrap();
        for (game, stem, versions) in games {
            std::fs::create_dir_all(d.join("sdk/games").join(game)).unwrap();
            std::fs::write(d.join("sdk/games").join(game).join("game.txt"), format!("game={game}\nstem={stem}\nversions={versions}\n")).unwrap();
        }
        let sdk = Sdk::open(d.join("sdk")).unwrap();
        let b = Fake::default();
        let cart = |name: &str, code: &str| {
            let p = d.join(format!("{name}.nds"));
            fake_cartridge(&p, code);
            p
        };
        let (fire, ice, ie1) = (version_named("ie2firestorm").unwrap(), version_named("ie2blizzard").unwrap(), version_named("ie1").unwrap());
        let inputs = [
            (fire, cart("fs-eu", "BEEP")),
            (ice, cart("bz-eu", "BEBP")),
            (ie1, cart("ie1en", "YEEP")),
            (version_named("ie1it").unwrap(), cart("ie1it", "YEEI")),
            (version_named("ie1es").unwrap(), cart("ie1es", "YEES")),
            (version_named("ie1jp").unwrap(), cart("ie1jp", "YEEJ")),
            (version_named("ie2firestorm-es").unwrap(), cart("fs-es", "BEES")),
            (version_named("ie2blizzard-it").unwrap(), cart("bz-it", "BEBI")),
            (version_named("ie2firestorm-en").unwrap(), cart("fs-fr", "BEEF")),
        ];
        let out = run(&paths, Some(&sdk), &inputs, &b).1;
        // The last one is refused (BEEF given for the European Fire Storm option) before anything is built.
        assert!(out.starts_with("wrong-input ie2firestorm-en This is the Inazuma Eleven 2: Fire Storm (France) cartridge (BEEF)."), "{out}");
        assert!(b.built.borrow().is_empty());
        let (code, out, err) = run(&paths, Some(&sdk), &inputs[..8], &b);
        assert_eq!((code, err.as_str()), (EXIT_OK, ""), "{out}");
        check_progress(&out);
        assert!(out.contains("Inazuma Eleven (Italy): Compiling the game"), "{out}");
        assert_eq!(*b.built.borrow(), ["BEEP", "BEBP", "YEEP", "YEEI", "YEES", "YEEJ", "BEES", "BEBI"]);
        // An unsupported region (Germany) is refused.
        let out = run(&paths, Some(&sdk), &[(ie1, cart("ie1de", "YEED"))], &b).1;
        assert!(out.contains("This cartridge's region (Germany, YEED) is not supported yet"), "{out}");
        // Two cartridges of one version: refused.
        let twice = [(fire, cart("a", "BEEP")), (version_named("ie2firestorm-en").unwrap(), cart("b", "BEEP"))];
        assert!(run(&paths, Some(&sdk), &twice, &b).1.contains("is given twice"));
        // --play with a game's name plays its region that is built.
        assert_eq!(accepted_by(fire).iter().map(|v| v.code).collect::<Vec<_>>(), ["BEEF", "BEEP", "BEES", "BEEI"]);
        assert_eq!(accepted_by(ice).iter().map(|v| v.code).collect::<Vec<_>>(), ["BEBF", "BEBP", "BEBS", "BEBI"]);
        assert_eq!(accepted_by(ie1).iter().map(|v| v.code).collect::<Vec<_>>(), ["YEEF", "YEEP", "YEEI", "YEES", "YEEJ"]);
        assert_eq!(accepted_by(version_named("YEEI").unwrap()).iter().map(|v| v.code).collect::<Vec<_>>(), ["YEEI"]);
        assert_eq!(accepted_by(version_named("ie3ogre").unwrap()).iter().map(|v| v.code).collect::<Vec<_>>(), ["AXGP", "AXGZ"]);
        assert_eq!(wanted(&accepted_by(version_named("ie3ogre").unwrap())), "Inazuma Eleven 3: Team Ogre Attacks! (Europe)");
        // The kit changed none of the launcher's versions; the European/Spanish/Italian/Japanese
        // games take their own executable (same stem as the French game's: the game's name).
        assert_eq!(cartridge::versions(), cartridge::BUILTIN);
        assert_eq!((sdk.for_version(fire).exe.as_str(), sdk.for_version(version_named("BEEP").unwrap()).exe.as_str()), ("ie2", "ie2en"));
        assert_eq!(sdk.for_version(version_named("BEES").unwrap()).exe, "ie2es");
        assert_eq!(sdk.for_version(version_named("BEEI").unwrap()).exe, "ie2it");
        assert_eq!(sdk.for_version(version_named("YEEI").unwrap()).exe, "ie1it");
        assert_eq!(sdk.for_version(version_named("YEES").unwrap()).exe, "ie1es");
        assert_eq!(sdk.for_version(version_named("YEEJ").unwrap()).exe, "ie1jp");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// --play refuses a version that is not built, with its own exit code.
    #[test]
    fn play_needs_a_build() {
        let (d, paths, sdk) = setup("play");
        assert_eq!(play(&paths, Some(&sdk), version_named("ie2blizzard")), EXIT_NOT_BUILT);
        assert_eq!(play(&paths, None, None), EXIT_NOT_BUILT);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// recomplauncher.json (the repository's copy, put in every archive) names this program's
    /// options and the done file, and its games are the versions.
    #[test]
    fn manifest_matches() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../recomplauncher.json")).unwrap();
        let m: serde_json::Value = serde_json::from_str(&text).unwrap();
        let args: Vec<&str> = m["prepare"]["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        assert!(args.contains(&"--prepare") && m["start"]["args"].as_array().unwrap().iter().any(|a| a == "--play"));
        assert_eq!(m["prepare"]["done"][0], format!("{{data}}/game/{DONE}"));
        for g in m["games"].as_array().unwrap() {
            let id = g["id"].as_str().unwrap();
            let v = version_named(id).unwrap_or_else(|| panic!("{id}"));
            assert_eq!(g["args"][0], format!("--game={}", v.stem));
            assert!(args.contains(&format!("--{id}={{input:{id}}}").as_str()));
            let input = m["inputs"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap();
            // The cartridges it checks are those the option takes, each with its dump.
            let ids: Vec<&str> = input["check"]["ids"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
            assert_eq!(ids, accepted_by(v).iter().map(|x| x.code).collect::<Vec<_>>());
            let sizes: Vec<u64> = input["dumps"].as_array().unwrap().iter().map(|x| x["size"].as_u64().unwrap()).collect();
            let known: Vec<u64> = ids.iter().map(|c| cartridge::KNOWN.iter().find(|k| k.code == *c).unwrap().size).collect();
            assert_eq!(sizes, known, "{id}");
        }
        // The settings of the catalog's page (catalog.rs): one INI file, the keys `--play`
        // carries over, values the game accepts, and the game's own defaults.
        assert_eq!(m["config"].as_array().unwrap().len(), 1);
        assert_eq!(m["config"][0]["format"], "ini");
        assert_eq!(m["config"][0]["file"][0]["path"], format!("{{data}}/{}", crate::catalog::SETTINGS_FILE));
        let dotted = |k: &str| k.replacen('/', ".", 1);
        let accepted = |k: &str, v: &str| crate::game_settings::write_text("", &[(dotted(k), v.to_string())].into()).is_ok();
        let defaults = crate::game_settings::read_text("");
        let mut keys = std::collections::BTreeSet::new();
        for s in m["settings"].as_array().unwrap() {
            let id = s["id"].as_str().unwrap();
            if let Some(slider) = s["slider"].as_object() {
                let k = slider["key"].as_str().unwrap();
                for end in ["min", "max"] {
                    assert!(accepted(k, &slider[end].to_string()), "{id} {end}");
                }
                assert_eq!(slider["format"], "%d", "{id}");
                keys.insert(dotted(k));
            }
            for c in s["choices"].as_array().into_iter().flatten() {
                for (k, v) in c["set"].as_object().unwrap() {
                    assert!(accepted(k, v.as_str().unwrap()), "{id}: {k}={v}");
                    keys.insert(dotted(k));
                }
            }
            for (k, v) in s["defaults"].as_object().unwrap() {
                assert_eq!(defaults[&dotted(k)], v.as_str().unwrap(), "{id}: {k}");
            }
        }
        assert_eq!(keys, crate::catalog::SETTINGS_KEYS.iter().map(|k| k.to_string()).collect());
    }

    #[test]
    fn sync_builtin_mods_uses_effective_data_dir() {
        let d = std::env::temp_dir().join(format!("ie-cli-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = Paths::catalog(d.join("recompdata"));
        let kit_mod = paths.local.join("kit/mods/cli-test-mod");
        std::fs::create_dir_all(&kit_mod).unwrap();
        std::fs::write(kit_mod.join("mod.ini"), "name=CLI Test Mod\nversion=1.0\ngame=BEEF\n").unwrap();
        let prev = game::version();
        game::set_version(cartridge::version_of("BEEF").unwrap());
        crate::sync_builtin_mods(&paths);
        game::set_version(prev);
        assert!(paths.data.join("mods/cli-test-mod/mod.ini").is_file(), "builtin mod must be synced into --data");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
