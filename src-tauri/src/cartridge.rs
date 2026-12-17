//! The player's cartridge (roadmap 2.3.e-6, decision record 0005): recognise it (size then
//! SHA-1, like the runtime), copy it into `cartridge/`, and build the game's data pack from it
//! (`ie2firestorm.pak`). The original file is never modified.
//!
//! IE2 comes in two versions, Tempête de Feu (BEEF) and Tempête de Glace (BEBF): the same code,
//! so the same executable plays both, but their own data and player files (`VERSIONS`). The
//! cartridge says which one it is; each has its own copy (`cartridge/ie2firestorm.nds`,
//! `cartridge/ie2blizzard.nds`), data pack (`ie2firestorm.pak`, `ie2blizzard.pak`), settings
//! (`ie2firestorm.ini`, `ie2blizzard.ini`) and saves (`ie2firestorm.sav`, `ie2blizzard.sav`; the
//! game code is in each save). Older launchers and games named them `ie2.*` and `ie2glace.*`:
//! rename.rs renames them at startup.
//!
//! Inazuma Eleven 1 (YEEF) is recognised the same way: `cartridge/ie1.nds`, `ie1.pak`, `ie1.ini`.
//!
//! The pack is byte for byte the runtime's (`runtime/src/setup.cpp`, `write_pak`) and
//! `tools/ntr/pak.py`'s: an "NTRPAK" header, then the cartridge areas the game reads, aligned
//! on 4 KiB.

use crate::error::fail;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

/// A version of a game: one cartridge (game code) of one region. The launcher knows the
/// cartridges listed in the engine's `config/<game>/dumps.json` files (`BUILTIN`, keep in step);
/// a kit can add more or rename their files (`load_kit`), so a new region needs no launcher change.
#[derive(Debug, PartialEq, Clone)]
pub struct Version {
    /// The game code in the cartridge header (and in the saves, at 0x14).
    pub code: &'static str,
    /// The name of its files: `<stem>.nds`, `<stem>.pak`, `<stem>.ini`, `<stem>.sav`.
    pub stem: &'static str,
    /// The name older launchers and games gave them (rename.rs).
    pub old_stem: &'static str,
    /// The interface's name for it (`games.<id>` in the translations).
    pub id: &'static str,
    /// The series it belongs to (`ie2`, `ie1`): its music, achievements and heading in the menu,
    /// and the executable's name when the kit does not say otherwise.
    pub game: &'static str,
    /// The engine's game that plays it (`config/<config>` in the engine, `games/<config>/` in a
    /// kit): `ie2fr` plays both French versions of IE2, `ie2en` the European ones...
    pub config: &'static str,
    /// The region shown beside its name: FR, EU, IT, JP.
    pub region: &'static str,
    /// Its title, in the cartridge's own language (the command line, logs, Discord).
    pub title: &'static str,
    /// The versions whose saves it lists and plays: the European cartridges share their save
    /// layout, the Japanese ones have their own (`saves.rs`, `list_for`).
    pub saves: &'static str,
    /// Its save and its tables were checked against the launcher's editors (editor.rs,
    /// save_edit.rs); the others are shown read only.
    pub editor: bool,
    /// The dump its game's code is made from (the other versions of the same engine game need
    /// the kit's `code_variants.tsv`).
    pub canonical: bool,
    /// The languages of the cartridge's text, ISO 639-1 codes (`languages` of the kit's
    /// dumps.json; these built-in ones otherwise).
    pub languages: &'static [&'static str],
    /// Console platform: `"nds"` or `"3ds"`.
    pub platform: &'static str,
}

impl Version {
    pub fn is_3ds(&self) -> bool {
        self.platform == "3ds"
    }
}

#[allow(clippy::too_many_arguments)]
const fn version(code: &'static str, stem: &'static str, old_stem: &'static str, id: &'static str, game: &'static str, config: &'static str, region: &'static str, title: &'static str, saves: &'static str, editor: bool, canonical: bool, languages: &'static [&'static str]) -> Version {
    Version { code, stem, old_stem, id, game, config, region, title, saves, editor, canonical, languages, platform: "nds" }
}

#[allow(clippy::too_many_arguments)]
const fn version_3ds(code: &'static str, stem: &'static str, id: &'static str, game: &'static str, config: &'static str, region: &'static str, title: &'static str, canonical: bool, languages: &'static [&'static str]) -> Version {
    Version { code, stem, old_stem: stem, id, game, config, region, title, saves: stem, editor: false, canonical, languages, platform: "3ds" }
}

/// The versions, Tempête de Feu first: the one an installation of an older launcher has. The
/// French ones keep their names (`ie2firestorm`, `ie2blizzard`, `ie1`); every other region's
/// files carry its language, as the engine names them (`ie2firestorm-en`, `ie1it`, `ie1jp`), so a
/// player can keep several side by side.
/// Inazuma Eleven 1 is another game: its own executable, built from its kit's files for that game
/// (a kit of one game, or `games/ie1/` of a kit of several; prepare.rs, `Sdk::supports`,
/// `Sdk::for_version`).
/// Inazuma Eleven 3 (3DS Europe) uses the 3DS engine (`ie3_eur`, `prepare_3ds.rs`).
pub const BUILTIN: &[Version] = &[
    version("BEEF", "ie2firestorm", "ie2", "fire", "ie2", "ie2fr", "FR", "Inazuma Eleven 2 - Tempête de Feu", "ie2", true, true, &["fr"]),
    version("BEBF", "ie2blizzard", "ie2glace", "ice", "ie2", "ie2fr", "FR", "Inazuma Eleven 2 - Tempête de Glace", "ie2", true, false, &["fr"]),
    version("BEEP", "ie2firestorm-en", "ie2firestorm-en", "fireEu", "ie2", "ie2en", "EU", "Inazuma Eleven 2: Firestorm", "ie2", true, true, &["en"]),
    version("BEBP", "ie2blizzard-en", "ie2blizzard-en", "iceEu", "ie2", "ie2en", "EU", "Inazuma Eleven 2: Blizzard", "ie2", true, false, &["en"]),
    version("BEES", "ie2firestorm-es", "ie2firestorm-es", "fireEs", "ie2", "ie2es", "ES", "Inazuma Eleven 2: Tormenta de Fuego", "ie2", true, true, &["es"]),
    version("BEBS", "ie2blizzard-es", "ie2blizzard-es", "iceEs", "ie2", "ie2es", "ES", "Inazuma Eleven 2: Ventisca Eterna", "ie2", true, false, &["es"]),
    version("BEEI", "ie2firestorm-it", "ie2firestorm-it", "fireIt", "ie2", "ie2it", "IT", "Inazuma Eleven 2: Tempesta di Fuoco", "ie2", true, true, &["it"]),
    version("BEBI", "ie2blizzard-it", "ie2blizzard-it", "iceIt", "ie2", "ie2it", "IT", "Inazuma Eleven 2: Bufera di Neve", "ie2", true, false, &["it"]),
    version("YEEF", "ie1", "ie1", "ie1", "ie1", "ie1", "FR", "Inazuma Eleven", "ie1", true, true, &["fr"]),
    version("YEEP", "ie1en", "ie1en", "ie1Eu", "ie1", "ie1en", "EU", "Inazuma Eleven", "ie1", true, true, &["en"]),
    version("YEEI", "ie1it", "ie1it", "ie1It", "ie1", "ie1it", "IT", "Inazuma Eleven", "ie1", true, true, &["it"]),
    version("YEES", "ie1es", "ie1es", "ie1Es", "ie1", "ie1es", "ES", "Inazuma Eleven", "ie1", true, true, &["es"]),
    version("YEEJ", "ie1jp", "ie1jp", "ie1Jp", "ie1", "ie1jp", "JP", "イナズマイレブン", "ie1jp", false, true, &["ja"]),
    version_3ds("AXGP", "ie3ogre", "ogre", "ie3", "ie3_eur", "EU", "Inazuma Eleven 3: Team Ogre Attacks!", true, &["en", "fr", "de"]),
    version_3ds("AXGZ", "ie3ogre-esit", "ogre", "ie3", "ie3_eur", "EU", "Inazuma Eleven 3: Team Ogre Attacks!", false, &["en", "es", "it"]),
    version_3ds("AXBP", "ie3bomb", "bomb", "ie3", "ie3_eur", "EU", "Inazuma Eleven 3: Bomb Blast", false, &["en", "fr", "de"]),
    version_3ds("AXBZ", "ie3bomb-esit", "bomb", "ie3", "ie3_eur", "EU", "Inazuma Eleven 3: Bomb Blast", false, &["en", "es", "it"]),
    version_3ds("AXSP", "ie3spark", "spark", "ie3", "ie3_eur", "EU", "Inazuma Eleven 3: Lightning Bolt", false, &["en", "fr", "de"]),
    version_3ds("AXSZ", "ie3spark-esit", "spark", "ie3", "ie3_eur", "EU", "Inazuma Eleven 3: Lightning Bolt", false, &["en", "es", "it"]),
];

/// The recognised cartridges (the `dumps` of the engine's `config/<game>/dumps.json`; keep in step).
#[derive(Debug, PartialEq, Clone)]
pub struct Known {
    pub sha1: &'static str,
    pub size: u64,
    pub variant: &'static str,
    pub region: &'static str,
    pub supported: bool,
    /// Its version's game code.
    pub code: &'static str,
}

const fn known(sha1: &'static str, size: u64, variant: &'static str, region: &'static str, code: &'static str) -> Known {
    Known { sha1, size, variant, region, supported: true, code }
}

pub const KNOWN: &[Known] = &[
    known("233487cc3526194a40cc0f83e6b69b771c48eb31", 268_435_456, "retail", "FRA", "BEEF"),
    known("8d14f2c396c52502f3c1b2386fb9b94648f1bd22", 268_435_456, "glace", "FRA", "BEBF"),
    known("e4fc850fb5e574d5cce7b33ea333a4851eaea061", 268_435_456, "retail", "EUR", "BEEP"),
    known("18f2efd017f9e17779dbbb2c6834fd5e46b7459c", 268_435_456, "blizzard", "EUR", "BEBP"),
    known("d5332d94137e5378a548f7bb3a7b8431f353743a", 268_435_456, "retail", "ESP", "BEES"),
    known("2d261051432e60f74fb7fa0da747ff4f70816c88", 268_435_456, "blizzard", "ESP", "BEBS"),
    known("c2c7469648bca819ba73a56f341d14806baf0bc5", 268_435_456, "retail", "ITA", "BEEI"),
    known("2a5a4673e45f674a2d69881c27f0e4507be774ac", 268_435_456, "blizzard", "ITA", "BEBI"),
    known("7fd6dfbd3821b17e0f8dbbf0bcea151c659d2b52", 268_435_456, "retail", "FRA", "YEEF"),
    known("d55169c0b93d26b4037379d3b81a61b5404945e5", 268_435_456, "retail", "EUR", "YEEP"),
    known("c9208e3548a690bf74a481c4eaad61277fe862e5", 268_435_456, "retail", "ITA", "YEEI"),
    known("bd19705d83b1ccaf512ee873ff6ff574d8e211de", 268_435_456, "retail", "ESP", "YEES"),
    known("e74f1ccb2e948dea1f094a89df6247ce4fd631da", 134_217_728, "retail", "JPN", "YEEJ"),
];

/// The versions and dumps in use: `BUILTIN` and `KNOWN`, with what the kit adds (`load_kit`).
static REGISTRY: KitRegistry = KitRegistry::new();

/// Every version the launcher knows, the built-in ones first, in their order.
pub fn versions() -> &'static [Version] {
    REGISTRY.versions()
}

/// Every dump the launcher recognises.
pub fn known_dumps() -> &'static [Known] {
    REGISTRY.known_dumps()
}

/// The launcher takes this version's cartridge: one of its dumps is supported (a version the kit
/// added without dumps is too).
pub fn supported(v: &Version) -> bool {
    let mut dumps = known_dumps().iter().filter(|k| k.code == v.code).peekable();
    dumps.peek().is_none() || dumps.any(|k| k.supported)
}

pub fn version_of(code: &str) -> Option<&'static Version> {
    versions().iter().find(|v| v.code == code)
}

/// The region of a game code, from its last letter (BEEF FR, BEEP/AXGZ EU, YEEI IT, YEES ES, YEEJ JP...).
pub fn region_of_code(code: &str) -> &'static str {
    match code.as_bytes().get(3) {
        Some(b'F') => "FR",
        Some(b'P') | Some(b'X') | Some(b'Y') | Some(b'Z') => "EU",
        Some(b'I') => "IT",
        Some(b'J') => "JP",
        Some(b'D') => "DE",
        Some(b'S') => "ES",
        Some(b'E') => "US",
        Some(b'K') => "KR",
        _ => "",
    }
}

/// A dumps.json region (`FRA`, `EUR`, `ITA`, `JPN`...; `EUR-FR` in older files) as the launcher
/// shows it (`FR`, `EU`, `IT`, `JP`), or None for one it does not know.
fn region_name(region: &str) -> Option<&'static str> {
    let tail = region.rsplit('-').next().unwrap_or_default();
    Some(match tail.to_ascii_uppercase().as_str() {
        "FRA" | "FR" => "FR",
        "EUR" | "EU" => "EU",
        "ITA" | "IT" => "IT",
        "JPN" | "JP" => "JP",
        "ESP" | "SPA" | "ES" => "ES",
        "DEU" | "GER" | "DE" => "DE",
        "USA" | "US" => "US",
        "KOR" | "KR" => "KR",
        _ => return None,
    })
}

/// The version a save belongs to, from its game code: its own version when the launcher knows
/// it, else a version of the same game (the code's first three letters: BEE Fire Storm, BEB
/// Blizzard, YEE Inazuma Eleven) with the same save layout: the European cartridges (BEEF, BEEP,
/// BEBS...) share theirs, a Japanese save (…J) only goes with a Japanese version.
pub fn version_of_save(code: &str) -> Option<&'static Version> {
    if let Some(v) = version_of(code) {
        return Some(v);
    }
    let family = code.get(..3)?;
    let japanese = code.ends_with('J');
    versions().iter().find(|v| v.code.starts_with(family) && v.code.ends_with('J') == japanese)
}

/// "key=value" from a kit file.
fn kit_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=')).map(str::trim)
}

/// Owned mirror of [`Version`] used during kit merging so reading a kit never leaks memory.
#[derive(Debug, PartialEq, Eq, Clone)]
struct OwnedVersion {
    code: String,
    stem: String,
    old_stem: String,
    id: String,
    game: String,
    config: String,
    region: String,
    title: String,
    saves: String,
    editor: bool,
    canonical: bool,
    languages: Vec<String>,
    platform: String,
}

impl OwnedVersion {
    fn from_static(v: &Version) -> Self {
        OwnedVersion {
            code: v.code.to_string(),
            stem: v.stem.to_string(),
            old_stem: v.old_stem.to_string(),
            id: v.id.to_string(),
            game: v.game.to_string(),
            config: v.config.to_string(),
            region: v.region.to_string(),
            title: v.title.to_string(),
            saves: v.saves.to_string(),
            editor: v.editor,
            canonical: v.canonical,
            languages: v.languages.iter().map(|s| (*s).to_string()).collect(),
            platform: v.platform.to_string(),
        }
    }

    fn matches(&self, v: &Version) -> bool {
        self.code == v.code
            && self.stem == v.stem
            && self.old_stem == v.old_stem
            && self.id == v.id
            && self.game == v.game
            && self.config == v.config
            && self.region == v.region
            && self.title == v.title
            && self.saves == v.saves
            && self.editor == v.editor
            && self.canonical == v.canonical
            && self.platform == v.platform
            && self.languages.len() == v.languages.len()
            && self.languages.iter().zip(v.languages.iter()).all(|(a, b)| a == b)
    }
}

/// Owned mirror of [`Known`] used during kit merging so reading a kit never leaks memory.
#[derive(Debug, PartialEq, Eq, Clone)]
struct OwnedKnown {
    sha1: String,
    size: u64,
    variant: String,
    region: String,
    supported: bool,
    code: String,
}

impl OwnedKnown {
    fn from_static(k: &Known) -> Self {
        OwnedKnown {
            sha1: k.sha1.to_string(),
            size: k.size,
            variant: k.variant.to_string(),
            region: k.region.to_string(),
            supported: k.supported,
            code: k.code.to_string(),
        }
    }

    fn matches(&self, k: &Known) -> bool {
        self.sha1 == k.sha1
            && self.size == k.size
            && self.variant == k.variant
            && self.region == k.region
            && self.supported == k.supported
            && self.code == k.code
    }
}

fn matches_versions(slice: &[Version], owned: &[OwnedVersion]) -> bool {
    slice.len() == owned.len() && owned.iter().zip(slice.iter()).all(|(o, s)| o.matches(s))
}

fn matches_known(slice: &[Known], owned: &[OwnedKnown]) -> bool {
    slice.len() == owned.len() && owned.iter().zip(slice.iter()).all(|(o, s)| o.matches(s))
}

/// Bounded deduplicating cache backing [`KitRegistry`] so repeated [`load_kit`] / `Sdk::open`
/// calls never leak memory, even when a kit adds new versions or alternates between kits.
const MAX_SNAPSHOTS: usize = 16;
const MAX_INTERNED_STRINGS: usize = 512;

#[derive(Default)]
struct Interner {
    strings: HashSet<&'static str>,
    langs: HashMap<Vec<&'static str>, &'static [&'static str]>,
    snapshots: Vec<(&'static [Version], &'static [Known])>,
}

impl Interner {
    fn builtin_str(s: &str) -> Option<&'static str> {
        if s.is_empty() {
            return Some("");
        }
        for v in BUILTIN {
            for candidate in [v.code, v.stem, v.old_stem, v.id, v.game, v.config, v.region, v.title, v.saves, v.platform] {
                if candidate == s {
                    return Some(candidate);
                }
            }
            for &lang in v.languages {
                if lang == s {
                    return Some(lang);
                }
            }
        }
        for k in KNOWN {
            for candidate in [k.sha1, k.variant, k.region, k.code] {
                if candidate == s {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn intern_str(&mut self, s: &str) -> Option<&'static str> {
        if let Some(existing) = Self::builtin_str(s) {
            return Some(existing);
        }
        if let Some(&existing) = self.strings.get(s) {
            return Some(existing);
        }
        if self.strings.len() >= MAX_INTERNED_STRINGS {
            return None;
        }
        let leaked: &'static str = Box::leak(s.to_string().into_boxed_str());
        self.strings.insert(leaked);
        Some(leaked)
    }

    fn intern_langs(&mut self, list: &[String]) -> Option<&'static [&'static str]> {
        if list.is_empty() {
            return Some(&[]);
        }
        for v in BUILTIN {
            if v.languages.len() == list.len() && v.languages.iter().zip(list.iter()).all(|(a, b)| a == b) {
                return Some(v.languages);
            }
        }
        let mut key = Vec::with_capacity(list.len());
        for lang in list {
            key.push(self.intern_str(lang)?);
        }
        if let Some(&existing) = self.langs.get(&key) {
            return Some(existing);
        }
        let leaked: &'static [&'static str] = Box::leak(key.clone().into_boxed_slice());
        self.langs.insert(key, leaked);
        Some(leaked)
    }

    fn materialize(&mut self, owned_v: &[OwnedVersion], owned_k: &[OwnedKnown]) -> Option<(&'static [Version], &'static [Known])> {
        if let Some(&existing) = self.snapshots.iter().find(|(v, k)| matches_versions(v, owned_v) && matches_known(k, owned_k)) {
            return Some(existing);
        }
        if self.snapshots.len() >= MAX_SNAPSHOTS {
            return None;
        }
        let mut versions = Vec::with_capacity(owned_v.len());
        for o in owned_v {
            versions.push(Version {
                code: self.intern_str(&o.code)?,
                stem: self.intern_str(&o.stem)?,
                old_stem: self.intern_str(&o.old_stem)?,
                id: self.intern_str(&o.id)?,
                game: self.intern_str(&o.game)?,
                config: self.intern_str(&o.config)?,
                region: self.intern_str(&o.region)?,
                title: self.intern_str(&o.title)?,
                saves: self.intern_str(&o.saves)?,
                editor: o.editor,
                canonical: o.canonical,
                languages: self.intern_langs(&o.languages)?,
                platform: self.intern_str(&o.platform)?,
            });
        }
        let mut dumps = Vec::with_capacity(owned_k.len());
        for o in owned_k {
            dumps.push(Known {
                sha1: self.intern_str(&o.sha1)?,
                size: o.size,
                variant: self.intern_str(&o.variant)?,
                region: self.intern_str(&o.region)?,
                supported: o.supported,
                code: self.intern_str(&o.code)?,
            });
        }
        let snap: (&'static [Version], &'static [Known]) = (Box::leak(versions.into_boxed_slice()), Box::leak(dumps.into_boxed_slice()));
        self.snapshots.push(snap);
        Some(snap)
    }
}

struct KitRegistry {
    active: RwLock<Option<(&'static [Version], &'static [Known])>>,
    interner: Mutex<Option<Interner>>,
}

impl KitRegistry {
    const fn new() -> Self {
        KitRegistry {
            active: RwLock::new(None),
            interner: Mutex::new(None),
        }
    }

    fn versions(&self) -> &'static [Version] {
        self.active.read().ok().and_then(|r| r.map(|r| r.0)).unwrap_or(BUILTIN)
    }

    fn known_dumps(&self) -> &'static [Known] {
        self.active.read().ok().and_then(|r| r.map(|r| r.1)).unwrap_or(KNOWN)
    }

    fn load_kit(&self, dir: &Path) {
        let (owned_v, owned_k) = merge_kit(dir);
        // Fast path: unchanged metadata needs neither a write lock nor any interning.
        if let Ok(r) = self.active.read() {
            let (v, k) = r.unwrap_or((BUILTIN, KNOWN));
            if matches_versions(v, &owned_v) && matches_known(k, &owned_k) {
                return;
            }
        }
        if let Ok(mut r) = self.active.write() {
            let (v, k) = r.unwrap_or((BUILTIN, KNOWN));
            if matches_versions(v, &owned_v) && matches_known(k, &owned_k) {
                return;
            }
            if matches_versions(BUILTIN, &owned_v) && matches_known(KNOWN, &owned_k) {
                *r = None;
                return;
            }
            let mut guard = self.interner.lock().unwrap_or_else(|e| e.into_inner());
            let interner = guard.get_or_insert_with(Interner::default);
            if let Some(snap) = interner.materialize(&owned_v, &owned_k) {
                *r = Some(snap);
            }
        }
    }

    #[cfg(test)]
    fn stats(&self) -> (usize, usize, usize) {
        let guard = self.interner.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map_or((0, 0, 0), |i| (i.strings.len(), i.langs.len(), i.snapshots.len()))
    }
}

/// A language's name in that language (the launcher's own table: src/lib/format.ts, languageName).
pub fn language_name(code: &str) -> &str {
    match code {
        "en" => "English",
        "fr" => "Français",
        "it" => "Italiano",
        "ja" => "日本語",
        "es" => "Español",
        "de" => "Deutsch",
        "nl" => "Nederlands",
        "ko" => "한국어",
        other => other,
    }
}

/// The languages of a version's cartridge, by their names ("English", "Français, Deutsch").
pub fn languages_text(v: &Version) -> String {
    v.languages.iter().map(|l| language_name(l)).collect::<Vec<_>>().join(", ")
}

/// The `languages` of a dumps.json entry (["en"]), if it has some (owned, zero leaks).
fn languages_of(entry: &serde_json::Value) -> Option<Vec<String>> {
    let list: Vec<String> = entry["languages"].as_array()?.iter().filter_map(|l| l.as_str()).filter(|l| !l.is_empty()).map(str::to_string).collect();
    (!list.is_empty()).then_some(list)
}

/// What a kit says of the versions: its games' `game.txt` (`versions=BEEP:<stem>,...`) and, when
/// the kit carries them, their `dumps.json` (the engine's `config/<game>/dumps.json`: each dump's
/// `game_code`, `stem`, `old_stem`, `region`, `title`, `subtitle`, `sha1`, `size`, `supported`).
/// A version the launcher knows takes the kit's file name (its old name is renamed at startup,
/// rename.rs) and engine game; a version it does not know is added, with its dumps.
pub fn load_kit(dir: &Path) {
    REGISTRY.load_kit(dir);
}

/// `load_kit` without touching the registry (pure owned data, zero `Box::leak`).
fn merge_kit(dir: &Path) -> (Vec<OwnedVersion>, Vec<OwnedKnown>) {
    let mut out: Vec<OwnedVersion> = BUILTIN.iter().map(OwnedVersion::from_static).collect();
    let mut dumps: Vec<OwnedKnown> = KNOWN.iter().map(OwnedKnown::from_static).collect();
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let top = read(&dir.join("game.txt"));
    let mut games: Vec<(String, std::path::PathBuf)> = kit_value(&top, "games")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(|g| (g.to_string(), dir.join("games").join(g)))
        .collect();
    if games.is_empty() {
        games.push((kit_value(&top, "game").filter(|g| !g.is_empty()).unwrap_or("ie2fr").to_string(), dir.to_path_buf()));
    }
    for (config, files) in games {
        let text = read(&files.join("game.txt"));
        let config = kit_value(&text, "game").filter(|g| !g.is_empty()).map(str::to_string).unwrap_or(config);
        let catalog: serde_json::Value = serde_json::from_str(&read(&files.join("dumps.json"))).unwrap_or_default();
        let canonical = catalog["canonical"].as_str().unwrap_or("retail").to_string();
        // The versions of game.txt (code:stem), then those of dumps.json.
        let mut found: Vec<(String, String, Option<&serde_json::Value>)> = kit_value(&text, "versions")
            .unwrap_or_default()
            .split(',')
            .filter_map(|e| e.split_once(':'))
            .map(|(c, s)| (c.trim().to_string(), s.trim().to_string(), None))
            .filter(|(c, s, _)| c.len() == 4 && !s.is_empty())
            .collect();
        for d in catalog["dumps"].as_array().into_iter().flatten() {
            let Some(code) = d["game_code"].as_str().filter(|c| c.len() == 4) else { continue };
            let stem = d["stem"].as_str().unwrap_or_default().to_string();
            match found.iter_mut().find(|f| f.0 == code) {
                Some(f) => f.2 = Some(d),
                None => found.push((code.to_string(), stem, Some(d))),
            }
            // A dump the launcher knows takes the kit's word on its support (the kit that plays
            // the Japanese cartridge lists it as supported).
            if let Some(k) = dumps.iter_mut().find(|k| d["sha1"].as_str() == Some(k.sha1.as_str())) {
                k.supported = d["supported"].as_bool().unwrap_or(true);
            } else if let Some(sha1) = d["sha1"].as_str() {
                let variant = d["variant"].as_str().unwrap_or("retail").to_string();
                let region = d["region"].as_str().unwrap_or_default().to_string();
                dumps.push(OwnedKnown {
                    sha1: sha1.to_string(),
                    size: d["size"].as_u64().unwrap_or(0),
                    variant,
                    region,
                    supported: d["supported"].as_bool().unwrap_or(true),
                    code: code.to_string(),
                });
            }
        }
        for (code, stem, entry) in found {
            let stem = if stem.is_empty() { code.to_ascii_lowercase() } else { stem };
            match out.iter_mut().find(|v| v.code == code) {
                Some(v) => {
                    if v.stem != stem {
                        // The kit names it otherwise: the launcher's name becomes the old one.
                        v.old_stem = v.stem.clone();
                        v.stem = stem;
                    }
                    if v.config != config {
                        v.config = config.clone();
                    }
                    if let Some(variant) = entry.and_then(|e| e["variant"].as_str()) {
                        v.canonical = variant == canonical;
                    }
                    if let Some(languages) = entry.and_then(languages_of) {
                        v.languages = languages;
                    }
                }
                None => {
                    let e = entry.cloned().unwrap_or_default();
                    let region = region_name(e["region"].as_str().unwrap_or_default()).unwrap_or_else(|| region_of_code(&code)).to_string();
                    // The series of the versions with the same first three letters (BEE, YEE),
                    // not the engine game's name (ie2en is IE2).
                    let game = out
                        .iter()
                        .find(|v| v.code.get(..3) == code.get(..3))
                        .map(|v| v.game.clone())
                        .unwrap_or_else(|| if code.starts_with('Y') { "ie1".into() } else { "ie2".into() });
                    let title = [e["title"].as_str(), catalog["title"].as_str()].into_iter().flatten().find(|t| !t.is_empty()).unwrap_or("Inazuma Eleven").to_string();
                    let saves = if region == "JP" { format!("{game}jp") } else { game.clone() };
                    let id = code.to_ascii_lowercase();
                    let old = e["old_stem"].as_str().map(str::to_string).unwrap_or_else(|| stem.clone());
                    out.push(OwnedVersion {
                        code,
                        stem,
                        old_stem: old,
                        id,
                        game,
                        config: config.clone(),
                        region,
                        title,
                        saves,
                        editor: false,
                        canonical: e["variant"].as_str().is_none_or(|v| v == canonical),
                        languages: languages_of(&e).unwrap_or_default(),
                        platform: "nds".into(),
                    });
                }
            }
        }
    }
    (out, dumps)
}

/// The game code of IE2 Fire Storm, the first version.
pub const GAME_CODE: &[u8; 4] = b"BEEF";
/// The game code of Inazuma Eleven 1 (French cartridge).
pub const IE1_CODE: &str = "YEEF";

/// The versions of the same series as `v` (IE2's four, IE1's four).
#[cfg(test)]
fn same_game(v: &Version) -> impl Iterator<Item = &'static Version> + '_ {
    versions().iter().filter(move |x| x.game == v.game)
}

/// The versions played by the same engine game as `v` (Fire Storm and Blizzard of one region):
/// they share their tables, so one's cartridge stands in for the other's.
pub fn same_config(v: &Version) -> impl Iterator<Item = &'static Version> + '_ {
    versions().iter().filter(move |x| x.config == v.config)
}

/// The copy of a version's cartridge, in `cartridge/`: `ie2firestorm.nds`, `ie1.nds`, `ie3ogre.3ds`.
pub fn file(v: &Version) -> String {
    if v.is_3ds() { format!("{}.3ds", v.stem) } else { format!("{}.nds", v.stem) }
}

/// Whether `path` looks like a 3DS cartridge dump (`.3ds` / `.cci` extension, or `NCSD` magic at
/// offset `0x100`). Never reads more than 4 bytes so 1.6 GiB dumps stay out of RAM.
pub fn is_3ds_file(path: &Path) -> bool {
    if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("3ds") || e.eq_ignore_ascii_case("cci")) {
        return true;
    }
    use std::io::{Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut magic = [0u8; 4];
    f.seek(SeekFrom::Start(0x100)).is_ok() && f.read_exact(&mut magic).is_ok() && &magic == b"NCSD"
}

// ---------- lightweight cartridge metadata disk cache (meta.json, LCH-I-01) ----------

/// Lightweight identification metadata for a cartridge file, cached on disk in `meta.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CartridgeMeta {
    /// Four-letter game code (`BEEF`, `YEEF`, `AXGP`, ...).
    pub code: String,
    /// Cartridge title (from the launcher version registry or NDS header fallback).
    pub title: String,
    /// Region badge (`FR`, `EU`, `IT`, `JP`, ...).
    pub region: String,
    /// Languages of the cartridge's text (ISO 639-1 codes).
    pub languages: Vec<String>,
    /// Container format (`"nds"` or `"3ds"`).
    pub format: String,
}

impl CartridgeMeta {
    pub fn from_version(v: &Version) -> Self {
        CartridgeMeta {
            code: v.code.to_string(),
            title: v.title.to_string(),
            region: v.region.to_string(),
            languages: v.languages.iter().map(|s| (*s).to_string()).collect(),
            format: v.platform.to_string(),
        }
    }
}

const META_CACHE_VERSION: u32 = 1;
const MAX_META_ENTRIES: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedMetaEntry {
    size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    meta: CartridgeMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetaCacheFile {
    version: u32,
    entries: BTreeMap<String, CachedMetaEntry>,
}

impl Default for MetaCacheFile {
    fn default() -> Self {
        Self { version: META_CACHE_VERSION, entries: BTreeMap::new() }
    }
}

struct FileFingerprint {
    canonical_path: String,
    size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
}

static META_CACHE_LOCK: Mutex<()> = Mutex::new(());
static META_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn system_time_parts(t: std::time::SystemTime) -> (i64, u32) {
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
        Err(e) => {
            let d = e.duration();
            (-(d.as_secs() as i64), d.subsec_nanos())
        }
    }
}

fn file_fingerprint(path: &Path) -> Result<FileFingerprint, String> {
    let meta = std::fs::metadata(path).map_err(|e| String::from(fail("prepare.cartridgeReadFailed").detail(e)))?;
    let modified = meta.modified().map_err(|e| String::from(fail("prepare.cartridgeReadFailed").detail(e)))?;
    let (mtime_secs, mtime_nanos) = system_time_parts(modified);
    let canonical = std::fs::canonicalize(path).or_else(|_| std::path::absolute(path)).unwrap_or_else(|_| path.to_path_buf());
    Ok(FileFingerprint {
        canonical_path: canonical.to_string_lossy().into_owned(),
        size: meta.len(),
        mtime_secs,
        mtime_nanos,
    })
}

fn read_meta_cache(cache_path: &Path) -> MetaCacheFile {
    let Ok(raw) = std::fs::read_to_string(cache_path) else {
        return MetaCacheFile::default();
    };
    match serde_json::from_str::<MetaCacheFile>(&raw) {
        Ok(file) if file.version == META_CACHE_VERSION => file,
        _ => MetaCacheFile::default(),
    }
}

fn write_meta_cache_atomic(cache_path: &Path, cache: &MetaCacheFile) -> std::io::Result<()> {
    if let Some(dir) = cache_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(cache).map_err(std::io::Error::other)?;
    let seq = META_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = cache_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "meta.json".into());
    let tmp = cache_path.with_file_name(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    std::fs::write(&tmp, &bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    match std::fs::rename(&tmp, cache_path) {
        Ok(()) => Ok(()),
        Err(_) if cfg!(windows) && cache_path.exists() => {
            let _ = std::fs::remove_file(cache_path);
            std::fs::rename(&tmp, cache_path).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn trim_meta_cache(cache: &mut MetaCacheFile, keep_key: &str) {
    if cache.entries.len() <= MAX_META_ENTRIES {
        return;
    }
    cache.entries.retain(|k, _| k == keep_key || Path::new(k).is_file());
    while cache.entries.len() > MAX_META_ENTRIES {
        let Some(victim) = cache.entries.keys().find(|k| k.as_str() != keep_key).cloned() else { break };
        cache.entries.remove(&victim);
    }
}

/// Identifies a Nintendo DS cartridge by reading only its 512-byte header (never loading 256 MiB).
pub fn inspect_nds_meta(path: &Path) -> Result<CartridgeMeta, String> {
    let mut f = std::fs::File::open(path).map_err(|e| String::from(fail("prepare.cartridgeReadFailed").detail(e)))?;
    let len = f.metadata().map_err(|e| String::from(fail("prepare.cartridgeReadFailed").detail(e)))?.len();
    if len < crate::nds::HEADER_SIZE as u64 {
        return Err(fail("cartridge.notNds").into());
    }
    let mut hdr = [0u8; crate::nds::HEADER_SIZE];
    f.read_exact(&mut hdr).map_err(|e| String::from(fail("prepare.cartridgeReadFailed").detail(e)))?;
    let code_bytes = &hdr[0x0C..0x10];
    if !code_bytes.iter().all(|b| b.is_ascii_alphanumeric()) {
        return Err(fail("cartridge.notNds").into());
    }
    let code = String::from_utf8_lossy(code_bytes).into_owned();
    if let Some(v) = version_of(&code) {
        return Ok(CartridgeMeta::from_version(v));
    }
    let title = String::from_utf8_lossy(&hdr[0..12]).trim_end_matches('\0').trim().to_string();
    Ok(CartridgeMeta {
        region: region_of_code(&code).to_string(),
        code,
        title,
        languages: Vec::new(),
        format: "nds".into(),
    })
}

/// Identifies a DS or 3DS cartridge by reading only its headers.
pub fn inspect_meta(path: &Path) -> Result<CartridgeMeta, String> {
    if is_3ds_file(path) {
        crate::cartridge_3ds::inspect_meta(path)
    } else {
        inspect_nds_meta(path)
    }
}

/// Identifies `rom_path` through the lightweight `meta.json` disk cache indexed by
/// `(canonical_path, size, mtime_secs, mtime_nanos)`. On a matching entry, returns immediately
/// without calling `inspect` or re-reading the file; invalidates automatically when size or mtime
/// changes and recovers cleanly if `meta.json` is missing or corrupted.
pub fn identify_cached_with<F>(cache_path: &Path, rom_path: &Path, inspect: F) -> Result<CartridgeMeta, String>
where
    F: FnOnce(&Path) -> Result<CartridgeMeta, String>,
{
    let fp = file_fingerprint(rom_path)?;
    {
        let _guard = META_CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let cache = read_meta_cache(cache_path);
        if let Some(entry) = cache.entries.get(&fp.canonical_path) {
            if entry.size == fp.size && entry.mtime_secs == fp.mtime_secs && entry.mtime_nanos == fp.mtime_nanos {
                return Ok(entry.meta.clone());
            }
        }
    }

    let meta = inspect(rom_path)?;

    {
        let _guard = META_CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut cache = read_meta_cache(cache_path);
        cache.entries.insert(
            fp.canonical_path.clone(),
            CachedMetaEntry {
                size: fp.size,
                mtime_secs: fp.mtime_secs,
                mtime_nanos: fp.mtime_nanos,
                meta: meta.clone(),
            },
        );
        trim_meta_cache(&mut cache, &fp.canonical_path);
        let _ = write_meta_cache_atomic(cache_path, &cache);
    }

    Ok(meta)
}

/// Identifies `rom_path` (DS or 3DS) using the `meta.json` disk cache.
pub fn identify_cached(cache_path: &Path, rom_path: &Path) -> Result<CartridgeMeta, String> {
    identify_cached_with(cache_path, rom_path, inspect_meta)
}

/// Stores already-verified cartridge metadata in `meta.json` without re-reading the cartridge.
pub fn record_cached_meta(cache_path: &Path, rom_path: &Path, meta: CartridgeMeta) {
    let Ok(fp) = file_fingerprint(rom_path) else { return };
    let _guard = META_CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = read_meta_cache(cache_path);
    let next = CachedMetaEntry {
        size: fp.size,
        mtime_secs: fp.mtime_secs,
        mtime_nanos: fp.mtime_nanos,
        meta,
    };
    if cache.entries.get(&fp.canonical_path) == Some(&next) {
        return;
    }
    cache.entries.insert(fp.canonical_path.clone(), next);
    trim_meta_cache(&mut cache, &fp.canonical_path);
    let _ = write_meta_cache_atomic(cache_path, &cache);
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub sha1: String,
    pub region: String,
    /// The version's game code.
    pub code: String,
}

fn load32(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0)
}

/// Recognises the cartridge; a clear message if it is not the right one.
pub fn check(rom: &[u8], progress: &mut dyn FnMut(f64)) -> Result<Checked, String> {
    if rom.len() < 0x4000 {
        return Err(fail("cartridge.notNds").into());
    }
    let code = &rom[0x0C..0x10];
    if !versions().iter().any(|v| v.code.as_bytes() == code) {
        let name = String::from_utf8_lossy(&rom[0..12]).trim_end_matches('\0').trim().to_string();
        return Err(fail("cartridge.wrongGame").with("name", name).with("code", String::from_utf8_lossy(code)).into());
    }
    let mut sha = sha1_smol::Sha1::new();
    for (i, chunk) in rom.chunks(8 << 20).enumerate() {
        sha.update(chunk);
        progress(((i + 1) * (8 << 20)).min(rom.len()) as f64 / rom.len() as f64);
    }
    let sha1 = sha.digest().to_string();
    let dumps = known_dumps();
    match dumps.iter().find(|k| k.sha1 == sha1) {
        Some(k) if k.supported => Ok(Checked { sha1, region: k.region.into(), code: k.code.into() }),
        // A cartridge the launcher knows, of a region no game plays yet.
        Some(k) if version_of(k.code).is_some_and(|v| !supported(v)) => {
            let v = version_of(k.code).unwrap();
            Err(fail("cartridge.notSupported").with("title", v.title).with("region", v.region).with("language", languages_text(v)).with("code", v.code).into())
        }
        Some(k) => Err(fail("cartridge.modified").with("variant", k.variant).into()),
        None => {
            // The dump expected for this game code (another region's code: its own).
            let code = String::from_utf8_lossy(code).to_string();
            let expected = dumps.iter().find(|k| k.code == code).unwrap_or(&dumps[0]).sha1;
            Err(fail("cartridge.unknown").with("sha1", sha1).with("expected", expected).into())
        }
    }
}

/// Copies the cartridge to `dir/<stem>.nds` (`ie2firestorm.nds`, `ie2blizzard.nds`; through a temporary
/// file). Nothing if it is already there.
pub fn copy_in(dir: &Path, from: &Path, rom: &[u8], v: &Version) -> Result<PathBuf, String> {
    let to = dir.join(file(v));
    if std::fs::canonicalize(from).ok().is_some_and(|f| std::fs::canonicalize(&to).ok() == Some(f)) {
        return Ok(to);
    }
    std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    let tmp = to.with_extension("nds.tmp");
    std::fs::write(&tmp, rom).map_err(|e| fail("cartridge.copyDiskFull").detail(e))?;
    std::fs::rename(&tmp, &to).map_err(|e| fail("cartridge.copyFailed").detail(e))?;
    Ok(to)
}

const ALIGN: u64 = 0x1000;
const MERGE_GAP: u64 = 0x1000;

fn align_up(v: u64) -> u64 {
    v.div_ceil(ALIGN) * ALIGN
}

/// The areas the game may read, sorted and merged (the runtime's `rom_ranges`).
fn rom_ranges(rom: &[u8]) -> Vec<(u64, u64)> {
    let size = rom.len() as u64;
    let mut spans: Vec<(u64, u64)> = vec![(0, 0x4000)];
    for at in [0x20usize, 0x30, 0x40, 0x48, 0x50, 0x58] {
        let off = load32(rom, at) as u64;
        let len = load32(rom, at + if at < 0x40 { 0x0C } else { 4 }) as u64;
        if len != 0 {
            spans.push((off, off + len));
        }
    }
    let banner = load32(rom, 0x68) as u64;
    if banner != 0 {
        spans.push((banner, banner + 0x1240));
    }
    let (fat, fat_size) = (load32(rom, 0x48) as u64, load32(rom, 0x4C) as u64);
    let mut i = 0;
    while i + 8 <= fat_size && fat + i + 8 <= size {
        let (start, end) = (load32(rom, (fat + i) as usize) as u64, load32(rom, (fat + i + 4) as usize) as u64);
        if end > start {
            spans.push((start, end));
        }
        i += 8;
    }
    spans.sort();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (start, end) in spans {
        let end = end.min(size);
        if start >= end {
            continue;
        }
        match merged.last_mut() {
            Some(last) if start <= last.1 + MERGE_GAP => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Writes the data pack (through a temporary file).
pub fn write_pak(rom: &[u8], sha1: &str, path: &Path, progress: &mut dyn FnMut(f64)) -> Result<(), String> {
    let ranges = rom_ranges(rom);
    let mut pos = align_up(0x38 + 24 * ranges.len() as u64);
    let mut head = vec![0u8; pos as usize];
    head[0..8].copy_from_slice(b"NTRPAK\0\0");
    head[8..12].copy_from_slice(&1u32.to_le_bytes());
    head[0x0C..0x10].copy_from_slice(&rom[0x0C..0x10]);
    for i in 0..20 {
        head[0x10 + i] = u8::from_str_radix(&sha1[2 * i..2 * i + 2], 16).map_err(|_| fail("cartridge.badSha1"))?;
    }
    head[0x28..0x30].copy_from_slice(&(rom.len() as u64).to_le_bytes());
    head[0x30..0x34].copy_from_slice(&(ranges.len() as u32).to_le_bytes());
    let mut total = 0u64;
    for (i, (start, end)) in ranges.iter().enumerate() {
        let at = 0x38 + 24 * i;
        head[at..at + 8].copy_from_slice(&start.to_le_bytes());
        head[at + 8..at + 16].copy_from_slice(&(end - start).to_le_bytes());
        head[at + 16..at + 24].copy_from_slice(&pos.to_le_bytes());
        pos = align_up(pos + end - start);
        total += end - start;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    }
    let tmp = path.with_extension("pak.tmp");
    let mut write = || -> std::io::Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        f.write_all(&head)?;
        let zeros = [0u8; ALIGN as usize];
        let mut written = 0u64;
        for &(start, end) in &ranges {
            for chunk in rom[start as usize..end as usize].chunks(8 << 20) {
                f.write_all(chunk)?;
                written += chunk.len() as u64;
                progress(written as f64 / total as f64);
            }
            let pad = (align_up(end - start) - (end - start)) as usize;
            f.write_all(&zeros[..pad])?;
        }
        f.flush()
    };
    if let Err(e) = write().and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeDiskFull").with("path", path.display()).detail(e).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn saves_of_every_region() {
        assert_eq!(version_of_save("BEEF").map(|v| v.id), Some("fire"));
        assert_eq!(version_of_save("BEEP").map(|v| v.id), Some("fireEu"));
        assert_eq!(version_of_save("BEBS").map(|v| v.id), Some("iceEs"));
        assert_eq!(version_of_save("BEBI").map(|v| v.id), Some("iceIt"));
        assert_eq!(version_of_save("YEES").map(|v| v.id), Some("ie1Es"));
        // A region without a version of its own: the first one of its game with its layout.
        assert_eq!(version_of_save("BEBD").map(|v| v.id), Some("ice"));
        assert_eq!(version_of_save("YEED").map(|v| v.id), Some("ie1"));
        // The Japanese saves go with a Japanese version only.
        assert!(version_of_save("BEBJ").is_none());
        assert_eq!(version_of_save("YEEJ").map(|v| (v.id, v.saves)), Some(("ie1Jp", "ie1jp")));
        assert_eq!(version_of_save("YEEF").map(|v| (v.id, v.game)), Some(("ie1", "ie1")));
        assert!(version_of_save("BOEJ").is_none());
        assert!(version_of_save("").is_none());
        // The European cartridges share their saves; IE1's Japanese one has its own.
        let group = |c: &str| version_of(c).unwrap().saves;
        assert!(["BEEF", "BEBF", "BEEP", "BEBP", "BEES", "BEBS", "BEEI", "BEBI"].iter().all(|c| group(c) == "ie2"));
        assert!(["YEEF", "YEEP", "YEEI", "YEES"].iter().all(|c| group(c) == "ie1"));
        assert_eq!(group("YEEJ"), "ie1jp");
    }

    /// Every cartridge the owner has: its code gives its version, region, engine game and files.
    #[test]
    fn regions() {
        let rows: Vec<_> = BUILTIN.iter().map(|v| (v.code, v.region, v.config, v.stem)).collect();
        assert_eq!(
            rows,
            [
                ("BEEF", "FR", "ie2fr", "ie2firestorm"),
                ("BEBF", "FR", "ie2fr", "ie2blizzard"),
                ("BEEP", "EU", "ie2en", "ie2firestorm-en"),
                ("BEBP", "EU", "ie2en", "ie2blizzard-en"),
                ("BEES", "ES", "ie2es", "ie2firestorm-es"),
                ("BEBS", "ES", "ie2es", "ie2blizzard-es"),
                ("BEEI", "IT", "ie2it", "ie2firestorm-it"),
                ("BEBI", "IT", "ie2it", "ie2blizzard-it"),
                ("YEEF", "FR", "ie1", "ie1"),
                ("YEEP", "EU", "ie1en", "ie1en"),
                ("YEEI", "IT", "ie1it", "ie1it"),
                ("YEES", "ES", "ie1es", "ie1es"),
                ("YEEJ", "JP", "ie1jp", "ie1jp"),
                ("AXGP", "EU", "ie3_eur", "ie3ogre"),
                ("AXGZ", "EU", "ie3_eur", "ie3ogre-esit"),
                ("AXBP", "EU", "ie3_eur", "ie3bomb"),
                ("AXBZ", "EU", "ie3_eur", "ie3bomb-esit"),
                ("AXSP", "EU", "ie3_eur", "ie3spark"),
                ("AXSZ", "EU", "ie3_eur", "ie3spark-esit"),
            ]
        );
        for v in BUILTIN {
            assert_eq!(region_of_code(v.code), v.region, "{}", v.code);
            // Each DS code has exactly one recognised dump; editors cover all 12 European DS cartridges.
            if !v.is_3ds() {
                assert_eq!(KNOWN.iter().filter(|k| k.code == v.code).count(), 1, "{}", v.code);
            }
            assert_eq!(
                v.editor,
                matches!(
                    v.code,
                    "BEEF" | "BEBF" | "BEEP" | "BEBP" | "BEES" | "BEBS" | "BEEI" | "BEBI" | "YEEF" | "YEEP" | "YEEI" | "YEES"
                ),
                "{}",
                v.code
            );
        }
        // One canonical dump per engine game (the others need code_variants.tsv).
        for c in ["ie2fr", "ie2en", "ie2es", "ie2it", "ie1", "ie1en", "ie1it", "ie1es", "ie1jp", "ie3_eur"] {
            assert_eq!(BUILTIN.iter().filter(|v| v.config == c && v.canonical).count(), 1, "{c}");
        }
        assert_eq!(same_config(version_of("BEBP").unwrap()).map(|v| v.code).collect::<Vec<_>>(), ["BEEP", "BEBP"]);
        assert_eq!(same_config(version_of("BEBS").unwrap()).map(|v| v.code).collect::<Vec<_>>(), ["BEES", "BEBS"]);
        assert_eq!(same_config(version_of("BEBI").unwrap()).map(|v| v.code).collect::<Vec<_>>(), ["BEEI", "BEBI"]);
        assert_eq!(
            same_config(version_of("AXGP").unwrap()).map(|v| v.code).collect::<Vec<_>>(),
            ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"]
        );
        assert!(version_of("AXGP").unwrap().is_3ds() && version_of("AXGZ").unwrap().is_3ds() && !version_of("BEEF").unwrap().is_3ds());
        assert_eq!(KNOWN.iter().find(|k| k.code == "YEEJ").map(|k| k.size), Some(134_217_728));
    }

    #[test]
    fn detects_3ds_files() {
        assert!(is_3ds_file(Path::new("game.3ds")));
        assert!(is_3ds_file(Path::new("GAME.CCI")));
        assert!(!is_3ds_file(Path::new("nonexistent.nds")));
        let p = std::env::temp_dir().join(format!("ie-ncsd-magic-{}.bin", std::process::id()));
        let mut head = vec![0u8; 0x200];
        head[0x100..0x104].copy_from_slice(b"NCSD");
        std::fs::write(&p, &head).unwrap();
        assert!(is_3ds_file(&p));
        head[0x100..0x104].copy_from_slice(b"NOPE");
        std::fs::write(&p, &head).unwrap();
        assert!(!is_3ds_file(&p));
        let _ = std::fs::remove_file(&p);
    }

    /// All 19 built-in versions are supported; a kit's dumps.json can still mark a dump unsupported or supported.
    #[test]
    fn all_builtin_supported_and_kit_overrides() {
        assert!(BUILTIN.iter().all(supported));
        let d = std::env::temp_dir().join(format!("ie-kit-jp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("games/ie1jp")).unwrap();
        std::fs::write(d.join("game.txt"), "game=ie2fr\nstem=ie2\ngames=ie1jp\n").unwrap();
        std::fs::write(d.join("games/ie1jp/game.txt"), "game=ie1jp\nstem=ie1jp\nversions=YEEJ:ie1jp\n").unwrap();
        std::fs::write(d.join("games/ie1jp/dumps.json"), r#"{"short_name": "ie1jp", "dumps": [{"variant": "retail", "region": "JPN", "game_code": "YEEJ", "stem": "ie1jp", "sha1": "e74f1ccb2e948dea1f094a89df6247ce4fd631da", "size": 134217728, "supported": false}]}"#).unwrap();
        let (v, k) = merge_kit(&d);
        assert!(matches_versions(BUILTIN, &v));
        assert!(!k.iter().find(|x| x.code == "YEEJ").unwrap().supported);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A kit's game.txt and dumps.json: renamed files, a new region, new dumps.
    #[test]
    fn kit_versions() {
        let d = std::env::temp_dir().join(format!("ie-kit-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("games/ie2en")).unwrap();
        std::fs::create_dir_all(d.join("games/ie2fr")).unwrap();
        std::fs::write(d.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard,BEEP:ie2fs_en\ngames=ie2fr,ie2en\n").unwrap();
        std::fs::write(d.join("games/ie2fr/game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        std::fs::write(d.join("games/ie2en/game.txt"), "game=ie2en\nstem=ie2en\nversions=BEEP:ie2fs_en,BEBP:ie2bz_en,BEED:ie2fs_de\n").unwrap();
        // The engine's format (config/ie2en/dumps.json): its short_name is the engine game's.
        let dumps = r#"{"short_name": "ie2en", "canonical": "retail", "title": "Inazuma Eleven 2: Firestorm", "dumps": [
            {"variant": "retail", "region": "EUR", "languages": ["en"], "game_code": "BEEP", "stem": "ie2fs_en", "sha1": "e4fc850fb5e574d5cce7b33ea333a4851eaea061", "size": 268435456},
            {"variant": "blizzard", "region": "EUR", "languages": ["en"], "game_code": "BEBP", "stem": "ie2bz_en", "sha1": "18f2efd017f9e17779dbbb2c6834fd5e46b7459c", "size": 268435456},
            {"variant": "retail", "region": "DEU", "languages": ["de"], "game_code": "BEED", "stem": "ie2fs_de", "title": "Inazuma Eleven 2: Feuersturm", "sha1": "00112233445566778899aabbccddeeff00112233", "size": 268435456}
        ]}"#;
        std::fs::write(d.join("games/ie2en/dumps.json"), dumps).unwrap();
        let (v, k) = merge_kit(&d);
        let get = |c: &str| v.iter().find(|x| x.code == c).unwrap();
        // The French ones as they were; the European ones under the kit's names (the launcher's
        // become the old names, renamed at startup).
        assert!(get("BEEF").matches(&BUILTIN[0]));
        assert_eq!((get("BEEP").stem.as_str(), get("BEEP").old_stem.as_str(), get("BEEP").config.as_str()), ("ie2fs_en", "ie2firestorm-en", "ie2en"));
        assert_eq!((get("BEBP").stem.as_str(), get("BEBP").canonical), ("ie2bz_en", false));
        // A region the launcher does not know: added, with its title and dump.
        let de = get("BEED");
        assert_eq!(
            (de.stem.as_str(), de.region.as_str(), de.game.as_str(), de.config.as_str(), de.title.as_str(), de.saves.as_str(), de.editor),
            ("ie2fs_de", "DE", "ie2", "ie2en", "Inazuma Eleven 2: Feuersturm", "ie2", false)
        );
        assert!(k.iter().any(|x| x.code == "BEED" && x.supported));
        assert_eq!(k.len(), KNOWN.len() + 1);
        assert_eq!((region_name("EUR-FR"), region_name("JPN"), region_name("XYZ")), (Some("FR"), Some("JP"), None));
        // The engine's own names and dumps change nothing either.
        std::fs::write(d.join("games/ie2en/game.txt"), "game=ie2en\nstem=ie2en\nversions=BEEP:ie2firestorm-en,BEBP:ie2blizzard-en\n").unwrap();
        std::fs::write(d.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard,BEEP:ie2firestorm-en,BEBP:ie2blizzard-en\ngames=ie2fr,ie2en\n").unwrap();
        std::fs::write(d.join("games/ie2en/dumps.json"), dumps.replace("ie2fs_en", "ie2firestorm-en").replace("ie2bz_en", "ie2blizzard-en")).unwrap();
        let (v, _) = merge_kit(&d);
        assert!(matches_versions(BUILTIN, &v[..BUILTIN.len()]));
        // A kit that says nothing new changes nothing.
        std::fs::remove_dir_all(d.join("games")).unwrap();
        std::fs::write(d.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        let (v, k) = merge_kit(&d);
        assert!(matches_versions(BUILTIN, &v) && matches_known(KNOWN, &k));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn load_kit_bounded_cache_avoids_repeated_leaks() {
        let d = std::env::temp_dir().join(format!("ie-kit-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let kit_std = d.join("std");
        let kit_de = d.join("de");
        std::fs::create_dir_all(kit_std.join("games/ie2fr")).unwrap();
        std::fs::write(kit_std.join("game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\ngames=ie2fr\n").unwrap();
        std::fs::write(kit_std.join("games/ie2fr/game.txt"), "game=ie2fr\nstem=ie2\nversions=BEEF:ie2firestorm,BEBF:ie2blizzard\n").unwrap();
        std::fs::write(kit_std.join("games/ie2fr/dumps.json"), r#"{"short_name":"ie2fr","dumps":[{"variant":"retail","region":"FRA","languages":["fr"],"game_code":"BEEF","stem":"ie2firestorm","sha1":"233487cc3526194a40cc0f83e6b69b771c48eb31","size":268435456}]}"#).unwrap();

        std::fs::create_dir_all(kit_de.join("games/ie2de")).unwrap();
        std::fs::write(kit_de.join("game.txt"), "game=ie2fr\nstem=ie2\ngames=ie2de\n").unwrap();
        std::fs::write(kit_de.join("games/ie2de/game.txt"), "game=ie2de\nstem=ie2de\nversions=BEED:ie2fs_de\n").unwrap();
        std::fs::write(kit_de.join("games/ie2de/dumps.json"), r#"{"short_name":"ie2de","dumps":[{"variant":"retail","region":"DEU","languages":["de"],"game_code":"BEED","stem":"ie2fs_de","title":"IE2 DE","sha1":"1111222233334444555566667777888899990000","size":268435456}]}"#).unwrap();

        let reg = KitRegistry::new();
        // Repeated opens of a built-in kit never intern a single string or snapshot.
        for _ in 0..20 {
            reg.load_kit(&kit_std);
        }
        assert_eq!(reg.stats(), (0, 0, 0));
        assert_eq!(reg.versions(), BUILTIN);

        // Loading a custom kit interns once; repeating or alternating between kits does not grow.
        reg.load_kit(&kit_de);
        let after_first = reg.stats();
        assert_eq!(after_first.2, 1);
        assert!(reg.versions().iter().any(|v| v.code == "BEED"));
        for _ in 0..20 {
            reg.load_kit(&kit_de);
            reg.load_kit(&kit_std);
            assert_eq!(reg.versions(), BUILTIN);
            reg.load_kit(&kit_de);
        }
        assert_eq!(reg.stats(), after_first, "repeated kit loads must not allocate additional static entries");
        std::fs::remove_dir_all(&d).unwrap();
    }

    use super::*;
    use crate::error::code_of;

    /// A small "cartridge": header, ARM9 and two files in the FAT.
    fn rom() -> Vec<u8> {
        let mut r = vec![0u8; 0x20000];
        r[0..9].copy_from_slice(b"INAZUMA11");
        r[0x0C..0x10].copy_from_slice(GAME_CODE);
        r[0x20..0x24].copy_from_slice(&0x4000u32.to_le_bytes()); // ARM9 at 0x4000
        r[0x2C..0x30].copy_from_slice(&0x100u32.to_le_bytes()); // of 0x100 bytes
        r[0x48..0x4C].copy_from_slice(&0x5000u32.to_le_bytes()); // FAT at 0x5000
        r[0x4C..0x50].copy_from_slice(&16u32.to_le_bytes());
        for (i, (s, e)) in [(0x8000u32, 0x8100u32), (0x10000, 0x10010)].iter().enumerate() {
            r[0x5000 + 8 * i..0x5004 + 8 * i].copy_from_slice(&s.to_le_bytes());
            r[0x5004 + 8 * i..0x5008 + 8 * i].copy_from_slice(&e.to_le_bytes());
        }
        for (i, b) in r.iter_mut().enumerate().skip(0x8000) {
            *b = (i % 251) as u8;
        }
        r
    }

    #[test]
    fn ranges() {
        // Header + ARM9 + FAT merged (gap ≤ 4 KiB), then the two files.
        assert_eq!(rom_ranges(&rom()), vec![(0, 0x5010), (0x8000, 0x8100), (0x10000, 0x10010)]);
    }

    #[test]
    fn recognize() {
        let r = rom();
        let mut p = |_| {};
        assert_eq!(code_of(&check(&r, &mut p).unwrap_err()).as_deref(), Some("cartridge.unknown"));
        let mut other = r.clone();
        other[0x0C..0x10].copy_from_slice(b"BOEJ");
        assert_eq!(code_of(&check(&other, &mut p).unwrap_err()).as_deref(), Some("cartridge.wrongGame"));
        assert!(check(&[0u8; 10], &mut p).is_err());
        // Tempête de Glace's code is IE2's too: an unknown dump of it, not another game.
        other[0x0C..0x10].copy_from_slice(b"BEBF");
        assert_eq!(code_of(&check(&other, &mut p).unwrap_err()).as_deref(), Some("cartridge.unknown"));
        // Inazuma Eleven 1 is recognised too: an unknown dump of it.
        other[0x0C..0x10].copy_from_slice(b"YEEF");
        assert_eq!(code_of(&check(&other, &mut p).unwrap_err()).as_deref(), Some("cartridge.unknown"));
    }

    #[test]
    fn versions() {
        assert_eq!(version_of("BEBF").map(|v| (v.stem, v.id)), Some(("ie2blizzard", "ice")));
        assert_eq!(version_of("BEEF").map(|v| file(v)).as_deref(), Some("ie2firestorm.nds"));
        assert!(version_of("BOEJ").is_none());
        // Every known dump belongs to a version; each version has its own files.
        assert!(KNOWN.iter().all(|k| version_of(k.code).is_some()));
        let stems: std::collections::HashSet<_> = BUILTIN.iter().map(|v| v.stem).collect();
        assert_eq!(stems.len(), BUILTIN.len());
        assert_eq!(BUILTIN[0].code.as_bytes(), GAME_CODE);
        // IE1 is its own game: its own files, executable, and no IE2 version beside it.
        let ie1 = version_of(IE1_CODE).unwrap();
        assert_eq!((file(ie1).as_str(), ie1.game), ("ie1.nds", "ie1"));
        assert_eq!(same_game(ie1).map(|v| v.code).collect::<Vec<_>>(), ["YEEF", "YEEP", "YEEI", "YEES", "YEEJ"]);
        assert_eq!(same_game(&BUILTIN[1]).map(|v| v.code).collect::<Vec<_>>(), ["BEEF", "BEBF", "BEEP", "BEBP", "BEES", "BEBS", "BEEI", "BEBI"]);
        assert_eq!(same_config(&BUILTIN[1]).map(|v| v.code).collect::<Vec<_>>(), ["BEEF", "BEBF"]);
    }

    #[test]
    fn pak() {
        let r = rom();
        let d = std::env::temp_dir().join(format!("ie-pak-{}", std::process::id()));
        let path = d.join("ie2firestorm.pak");
        let sha = sha1_smol::Sha1::from(&r).digest().to_string();
        write_pak(&r, &sha, &path, &mut |_| {}).unwrap();
        let pak = std::fs::read(&path).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(&pak[0..6], b"NTRPAK");
        assert_eq!(&pak[0x0C..0x10], GAME_CODE);
        assert_eq!(load32(&pak, 0x30), 3);
        // 4 KiB header, then each area aligned: 0x5010 → 0x6000, 0x100 → 0x1000, 0x10 → 0x1000.
        assert_eq!(pak.len(), 0x1000 + 0x6000 + 0x1000 + 0x1000);
        assert_eq!(&pak[0x7000..0x7100], &r[0x8000..0x8100]);
    }

    /// With the real cartridge (on the developer's machine only): the pack is the runtime's.
    /// `IE_TEST_ROM=…/ie2.nds IE_TEST_PAK=…/ie2fr.pak cargo test real_cartridge -- --ignored`
    /// (a Tempête de Glace cartridge too, with its package: `IE_TEST_CODE=BEBF`).
    #[test]
    #[ignore]
    fn real_cartridge() {
        let rom = std::fs::read(std::env::var("IE_TEST_ROM").unwrap()).unwrap();
        let c = check(&rom, &mut |_| {}).unwrap();
        assert_eq!(c.code, std::env::var("IE_TEST_CODE").unwrap_or_else(|_| "BEEF".into()));
        let out = std::env::temp_dir().join("ie-real.pak");
        write_pak(&rom, &c.sha1, &out, &mut |_| {}).unwrap();
        let same = std::fs::read(&out).unwrap() == std::fs::read(std::env::var("IE_TEST_PAK").unwrap()).unwrap();
        std::fs::remove_file(&out).unwrap();
        assert!(same, "the pack differs from the runtime's");
    }

    #[test]
    fn meta_cache_hits_without_rereading_unchanged_file() {
        let dir = std::env::temp_dir().join(format!("ie-meta-hit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("meta.json");
        let rom_path = dir.join("ie2firestorm.nds");
        std::fs::write(&rom_path, rom()).unwrap();

        let reads = std::cell::Cell::new(0usize);
        let first = identify_cached_with(&cache, &rom_path, |p| {
            reads.set(reads.get() + 1);
            inspect_nds_meta(p)
        })
        .unwrap();
        assert_eq!(reads.get(), 1);
        assert_eq!(first.code, "BEEF");
        assert_eq!(first.region, "FR");
        assert_eq!(first.format, "nds");
        assert_eq!(first.languages, vec!["fr"]);
        assert!(cache.is_file());

        // Second lookup on the unchanged file must hit meta.json without invoking the reader.
        let second = identify_cached_with(&cache, &rom_path, |_| {
            reads.set(reads.get() + 1);
            panic!("cache hit must not re-read unchanged cartridge")
        })
        .unwrap();
        assert_eq!(reads.get(), 1);
        assert_eq!(second, first);

        // Verify meta.json persists canonical path, size, mtime_secs, mtime_nanos, and metadata.
        let parsed: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&cache).unwrap()).unwrap();
        let canon = std::fs::canonicalize(&rom_path).unwrap().to_string_lossy().into_owned();
        let entry = &parsed["entries"][&canon];
        assert_eq!(entry["size"].as_u64(), Some(rom().len() as u64));
        assert!(entry["mtimeSecs"].is_i64() && entry["mtimeNanos"].is_u64());
        assert_eq!(entry["meta"]["code"].as_str(), Some("BEEF"));
        assert_eq!(entry["meta"]["format"].as_str(), Some("nds"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn meta_cache_invalidates_on_size_or_mtime_change() {
        use std::time::{Duration, SystemTime};

        let dir = std::env::temp_dir().join(format!("ie-meta-inval-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("meta.json");
        let rom_path = dir.join("cart.nds");
        let base_rom = rom();
        std::fs::write(&rom_path, &base_rom).unwrap();
        let t1 = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 111_000_000);
        std::fs::OpenOptions::new().write(true).open(&rom_path).unwrap().set_modified(t1).unwrap();

        let reads = std::cell::Cell::new(0usize);
        let first = identify_cached_with(&cache, &rom_path, |p| {
            reads.set(reads.get() + 1);
            inspect_nds_meta(p)
        })
        .unwrap();
        assert_eq!((reads.get(), first.code.as_str()), (1, "BEEF"));

        // 1. Same file size, modified content + mtime -> must invalidate and re-read.
        let mut blizzard = base_rom.clone();
        blizzard[0x0C..0x10].copy_from_slice(b"BEBF");
        assert_eq!(blizzard.len(), base_rom.len());
        std::fs::write(&rom_path, &blizzard).unwrap();
        let t2 = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_005, 222_000_000);
        std::fs::OpenOptions::new().write(true).open(&rom_path).unwrap().set_modified(t2).unwrap();

        let second = identify_cached_with(&cache, &rom_path, |p| {
            reads.set(reads.get() + 1);
            inspect_nds_meta(p)
        })
        .unwrap();
        assert_eq!((reads.get(), second.code.as_str()), (2, "BEBF"));

        // 2. Changed file size (even with restored mtime) -> must invalidate and re-read.
        let mut ie1 = base_rom.clone();
        ie1[0x0C..0x10].copy_from_slice(b"YEEF");
        ie1.extend_from_slice(&[0u8; 64]);
        std::fs::write(&rom_path, &ie1).unwrap();
        std::fs::OpenOptions::new().write(true).open(&rom_path).unwrap().set_modified(t2).unwrap();

        let third = identify_cached_with(&cache, &rom_path, |p| {
            reads.set(reads.get() + 1);
            inspect_nds_meta(p)
        })
        .unwrap();
        assert_eq!((reads.get(), third.code.as_str(), third.region.as_str()), (3, "YEEF", "FR"));

        // No temporary files left behind after atomic writes.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "atomic write left temporary files behind: {leftovers:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn meta_cache_recovers_from_corrupted_file() {
        let dir = std::env::temp_dir().join(format!("ie-meta-corrupt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("meta.json");
        let rom_path = dir.join("ie1it.nds");
        let mut it_rom = rom();
        it_rom[0x0C..0x10].copy_from_slice(b"YEEI");
        std::fs::write(&rom_path, &it_rom).unwrap();

        for corrupt in [
            "{not valid json",
            "",
            "[]",
            r#"{"version": 999, "entries": {}}"#,
            r#"{"version": 1, "entries": "broken"}"#,
        ] {
            std::fs::write(&cache, corrupt).unwrap();
            let meta = identify_cached(&cache, &rom_path).unwrap();
            assert_eq!(meta.code, "YEEI");
            assert_eq!(meta.region, "IT");
            assert_eq!(meta.languages, vec!["it"]);
            assert_eq!(meta.format, "nds");
            // Cache file must be atomically rewritten into valid JSON.
            let repaired: MetaCacheFile = serde_json::from_str(&std::fs::read_to_string(&cache).unwrap()).unwrap();
            assert_eq!(repaired.version, META_CACHE_VERSION);
            assert_eq!(repaired.entries.len(), 1);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
