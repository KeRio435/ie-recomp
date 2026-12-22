//! Mods (roadmap 2.3.e-4): one folder or `.zip` per mod in `mods/`, described by its `mod.ini`
//! (`[mod] name, version, author, description`), like the old launcher (`launcher/mods.cpp`,
//! format in ie2-recomp's `docs/modding/MODS.md`). The enabled mods and their order are in
//! `ie2firestorm.ini`: `[mods] enabled = a,b.zip` (the name of the folder or .zip).

use crate::error::fail;
use crate::game;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModInfo {
    /// The name of the folder or .zip in `mods/`, used as the identifier.
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub enabled: bool,
    /// Comes with the game (the kit's mods/): enabled the first time, never uninstalled.
    pub builtin: bool,
    /// A translation of the game's text (`type = translation` in mod.ini): its language code ("en"), or "".
    pub language: String,
    /// The versions it is made for (`game` in mod.ini: "BEEF", "BEBF", "YEEF"); empty: every version of IE2.
    pub games: Vec<String>,
    /// Enabled, and another enabled mod replaces some of the same files (`conflicts`).
    pub conflicts: Vec<Conflict>,
    /// Made by the launcher's randomizer (its `randomizer.json`): the seed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub randomizer: Option<String>,
    /// A native mod (code: `mod.json` and a library, native_mods.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native: Option<crate::native_mods::NativeMod>,
}

/// Two enabled mods replace the same files: the game takes the one later in the list
/// (`[mods] enabled`, the engine's `resolve` in runtime/src/mods.cpp).
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// The other mod.
    pub id: String,
    pub name: String,
    /// What both replace, as in the mod ("data_iz/logic/x.bin", "overlays/ov012.bin",
    /// "hd/textures/x.png", "romfs/ie3_a.fa", "include/x.bin", "music/x.wav", "arm9.bin"), in lower case;
    /// at most `MAX_FILES`.
    pub files: Vec<String>,
    /// How many there are in all.
    pub count: usize,
    /// This mod's files are the ones the game uses (it comes later in the list).
    pub wins: bool,
}

/// The files listed for a conflict; the others are only counted.
const MAX_FILES: usize = 30;

/// What a mod replaces in the game, as the engine reads it: `files/<path>` and `overlays/ovNNN.bin`
/// (or their `.bps` patch), HD textures (`hd/textures/` or 3DS `textures/`, normalized to
/// `hd/textures/` so cross-layout packs detect conflicts), 3DS `romfs/` and `include/`, music, and
/// the data of the main program (`arm9.bin.bps` at the root, only ever a patch); the path from the mod's root, in lower case, without `.bps`. A `.zip`'s root is where its
/// mod.ini is.
pub fn replaced(path: &Path, zip: bool) -> std::collections::BTreeSet<String> {
    let mut entries: Vec<String> = Vec::new();
    if zip {
        let Some(mut archive) = std::fs::File::open(path).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return Default::default() };
        let names: Vec<String> = archive.file_names().map(String::from).collect();
        let root = names.iter().filter(|n| *n == "mod.ini" || (n.ends_with("/mod.ini") && n.matches('/').count() == 1)).min_by_key(|n| n.len()).map(|n| n[..n.len() - "mod.ini".len()].to_string()).unwrap_or_default();
        for i in 0..archive.len() {
            if let Ok(f) = archive.by_index(i) {
                if f.is_file() {
                    if let Some(rel) = f.name().strip_prefix(root.as_str()) {
                        entries.push(rel.to_string());
                    }
                }
            }
        }
    } else {
        fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = format!("{rel}{}", e.file_name().to_string_lossy());
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(&e.path(), &format!("{name}/"), out);
                } else {
                    out.push(name);
                }
            }
        }
        walk(path, "", &mut entries);
    }
    entries
        .into_iter()
        .map(|e| e.replace('\\', "/").to_lowercase())
        .filter(|e| e == "arm9.bin.bps" || ["files/", "overlays/", "hd/textures/", "textures/", "romfs/", "include/", "music/"].iter().any(|p| e.starts_with(p)))
        .map(|e| {
            let e = e.strip_suffix(".bps").map(String::from).unwrap_or(e);
            if let Some(rest) = e.strip_prefix("files/") {
                rest.to_string()
            } else if let Some(rest) = e.strip_prefix("textures/") {
                format!("hd/textures/{rest}")
            } else {
                e
            }
        })
        .collect()
}

/// Fills `conflicts` of the enabled mods of `list` (in `enabled` order).
fn find_conflicts(root: &Path, list: &mut [ModInfo], enabled: &[String]) {
    let order: Vec<usize> = enabled.iter().filter_map(|id| list.iter().position(|m| m.id == *id)).collect();
    let sets: Vec<std::collections::BTreeSet<String>> = order.iter().map(|&i| replaced(&root.join("mods").join(&list[i].id), is_zip(&list[i].id))).collect();
    for (a, &i) in order.iter().enumerate() {
        let mut found = Vec::new();
        for (b, &j) in order.iter().enumerate() {
            if a == b {
                continue;
            }
            let both: Vec<String> = sets[a].intersection(&sets[b]).cloned().collect();
            if !both.is_empty() {
                found.push(Conflict { id: list[j].id.clone(), name: list[j].name.clone(), count: both.len(), files: both.into_iter().take(MAX_FILES).collect(), wins: a > b });
            }
        }
        list[i].conflicts = found;
    }
}

/// Sort key without capitals or accents ("Écho" before "Zulu").
fn sort_key(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn is_zip(name: &str) -> bool {
    name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".zip")
}

/// Maximum size of a `mod.ini` read from a .zip (guards against zip bombs).
const MAX_MOD_INI_BYTES: u64 = 64 * 1024;
/// Maximum number of entries unpacked from a 3DS `.zip` mod.
const MAX_ZIP_MOD_ENTRIES: usize = 16_384;
/// Maximum uncompressed bytes unpacked from a 3DS `.zip` mod (1 GiB).
const MAX_ZIP_MOD_BYTES: u64 = 1024 * 1024 * 1024;

/// A plain mod entry name inside `mods/` (not empty, not hidden/dot-prefixed, no separators or `..`).
fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\']) && !id.contains("..")
}

/// The text of `mod.ini`: at the root of the folder, or in a .zip (at its root or in its only folder).
fn read_mod_ini(path: &Path, zip: bool) -> Option<String> {
    if !zip {
        return std::fs::read_to_string(path.join("mod.ini")).ok();
    }
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let name = archive
        .file_names()
        .filter(|n| *n == "mod.ini" || (n.ends_with("/mod.ini") && n.matches('/').count() == 1))
        .min_by_key(|n| n.len())?
        .to_string();
    let mut text = String::new();
    archive.by_name(&name).ok()?.take(MAX_MOD_INI_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The enabled mods, in their order (`[mods] enabled` in `ie2firestorm.ini`).
pub fn enabled_list(root: &Path) -> Vec<String> {
    enabled_in(&game::ini(root))
}

/// The `[mods] enabled` list of one version's settings file.
fn enabled_in(ini: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(ini).unwrap_or_default();
    game::ini_get(&text, "mods", "enabled")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The mods in `mods/` made for the game played (IE2, IE1 or IE3 3DS, `fits_game`): first the
/// enabled ones in their order, then the others by name.
pub fn list(root: &Path) -> Vec<ModInfo> {
    list_for(root, game::version())
}

/// Version-explicit [`list`] that reads `v`'s INI without depending on global `game::version()`.
pub fn list_for(root: &Path, v: &crate::cartridge::Version) -> Vec<ModInfo> {
    let enabled = enabled_in(&game::ini_of(root, v));
    let mut out: Vec<ModInfo> = list_all_for(root, v).into_iter().filter(|m| fits_game(&m.games, v)).collect();
    find_conflicts(root, &mut out, &enabled);
    check_native_dependencies(&mut out);
    out
}

/// Fills the state of each native mod's dependencies from the other native mods of the list.
fn check_native_dependencies(list: &mut [ModInfo]) {
    let natives: Vec<(String, String, bool)> = list.iter().filter_map(|m| m.native.as_ref().filter(|n| !n.id.is_empty()).map(|n| (n.id.clone(), n.version.clone(), m.enabled))).collect();
    for m in list.iter_mut() {
        if let Some(n) = m.native.as_mut() {
            crate::native_mods::check_dependencies(n, &natives, newer_version);
        }
    }
}

/// Applies the kit's native-mod API version (`native_mods::kit_api_version`) to every native mod.
pub fn check_native_kit(list: &mut [ModInfo], kit: Option<u32>) {
    for n in list.iter_mut().filter_map(|m| m.native.as_mut()) {
        crate::native_mods::check_kit(n, kit);
    }
}

/// Why a native mod cannot be enabled here (`native.problem`), or None.
pub fn native_problem(root: &Path, v: &crate::cartridge::Version, id: &str, kit: Option<u32>) -> Option<String> {
    let mut list = list_for(root, v);
    list.retain(|m| m.id == id);
    check_native_kit(&mut list, kit);
    list.into_iter().next()?.native?.problem
}

/// A `.zip` holds a `mod.json` beside its `mod.ini` (a native mod that must be unpacked).
fn zip_has_manifest(path: &Path) -> bool {
    let Some(archive) = std::fs::File::open(path).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return false };
    let names: Vec<&str> = archive.file_names().collect();
    let Some(ini) = names.iter().filter(|n| **n == "mod.ini" || (n.ends_with("/mod.ini") && n.matches('/').count() == 1)).min_by_key(|n| n.len()) else { return false };
    let manifest = format!("{}mod.json", &ini[..ini.len() - "mod.ini".len()]);
    names.contains(&manifest.as_str())
}

/// The manifest of a native mod still in its `.zip` (what it says, not whether its library is there).
fn zip_manifest(path: &Path) -> Option<crate::native_mods::NativeMod> {
    if !zip_has_manifest(path) {
        return None;
    }
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let name = archive.file_names().filter(|n| *n == "mod.json" || (n.ends_with("/mod.json") && n.matches('/').count() == 1)).min_by_key(|n| n.len())?.to_string();
    let mut bytes = Vec::new();
    archive.by_name(&name).ok()?.take(MAX_MOD_INI_BYTES * 4).read_to_end(&mut bytes).ok()?;
    Some(crate::native_mods::parse(&bytes, crate::native_mods::platform(), |_| None))
}

/// Moves an enabled mod one place earlier (`step` -1) or later (1) in the load order: of two
/// mods that replace the same file, the game takes the later one.
pub fn move_enabled(root: &Path, id: &str, step: i32) -> Result<(), String> {
    move_enabled_for(root, game::version(), id, step)
}

/// Version-explicit [`move_enabled`] operating on `v`'s INI file.
pub fn move_enabled_for(root: &Path, v: &crate::cartridge::Version, id: &str, step: i32) -> Result<(), String> {
    let ini = game::ini_of(root, v);
    let mut enabled = enabled_in(&ini);
    let Some(at) = enabled.iter().position(|e| e == id) else { return Err(fail("mods.notEnabled").with("id", id).into()) };
    let to = at as i64 + step.signum() as i64;
    if to < 0 || to >= enabled.len() as i64 {
        return Ok(());
    }
    enabled.swap(at, to as usize);
    write_enabled_in(&ini, &enabled)
}

/// Every mod in `mods/`, whatever its game.
pub fn list_all(root: &Path) -> Vec<ModInfo> {
    list_all_for(root, game::version())
}

/// Version-explicit [`list_all`] using `v`'s `[mods] enabled` list for ordering and enabled flags.
pub fn list_all_for(root: &Path, v: &crate::cartridge::Version) -> Vec<ModInfo> {
    let enabled = enabled_in(&game::ini_of(root, v));
    let Ok(entries) = std::fs::read_dir(root.join("mods")) else { return Vec::new() };
    let mut out: Vec<ModInfo> = entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let zip = is_zip(&id);
            let dir = e.file_type().ok()?.is_dir();
            if (!zip && !dir) || id.contains(',') || id.starts_with('.') {
                return None;
            }
            let text = read_mod_ini(&e.path(), zip)?; // without mod.ini, it is not a mod
            let get = |k: &str| game::ini_get(&text, "mod", k).unwrap_or_default();
            let name = Some(get("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
            let language = if get("type") == "translation" { get("language") } else { String::new() };
            let randomizer = if zip { None } else { crate::randomizer::manifest_of(&e.path()).map(|m| m.seed) };
            let native = if zip { zip_has_manifest(&e.path()).then(|| crate::native_mods::zipped(&id)) } else { crate::native_mods::read_folder(&e.path(), crate::native_mods::platform()) };
            let games = games_of(&get("game"), native.as_ref());
            Some(ModInfo { enabled: enabled.contains(&id), name, version: get("version"), author: get("author"), description: get("description"), id, builtin: false, language, games, conflicts: Vec::new(), randomizer, native })
        })
        .collect();
    out.sort_by_key(|m| (enabled.iter().position(|e| *e == m.id).unwrap_or(usize::MAX), sort_key(&m.name)));
    out
}

/// Enables or disables a mod: the list in the version's INI is rewritten (an enabled mod goes last).
pub fn set_enabled(root: &Path, id: &str, on: bool) -> Result<(), String> {
    set_enabled_for(root, game::version(), id, on)
}

/// Version-explicit [`set_enabled`] operating on `v`'s INI file.
pub fn set_enabled_for(root: &Path, v: &crate::cartridge::Version, id: &str, on: bool) -> Result<(), String> {
    let Some(m) = list_for(root, v).into_iter().find(|m| m.id == id) else {
        return Err(fail("mods.notInFolder").with("id", id).into());
    };
    if on {
        if let Some(problem) = m.native.and_then(|n| n.problem) {
            return Err(fail("mods.nativeBlocked").with("id", id).with("problem", problem).into());
        }
    }
    let ini = game::ini_of(root, v);
    let mut enabled = enabled_in(&ini);
    enabled.retain(|e| e != id);
    if on {
        enabled.push(id.to_string());
    }
    write_enabled_in(&ini, &enabled)
}

// ---------- installing and uninstalling: same rules as the old launcher (launcher/mods.cpp) ----------
// Installing copies the folder or .zip into mods/ (the original is not touched). A mod.ini is
// required, and its `game` (if given) must name a version of the game played (BEEF Firestorm,
// BEBF Blizzard: "BEEF, BEBF" for both; YEEF for IE1; AXGP... for IE3 3DS; the game turns off a
// mod made for another version). The other copies of the same mod (same name in mod.ini, version
// not newer) give it their place in the list. On 3DS, `.zip` mods are unpacked into a folder in
// `mods/` because the 3DS engine loads mod directories; DS `.zip` mods stay `.zip`, but native ones
// (a library is loaded from a folder only).
// Uninstalling sets the mod aside in mods/.deleted/ (nothing is erased for good).

/// `game` of a mod.ini fits a game the launcher knows: empty (any version of IE2) or a list
/// naming one of its versions (IE2's, IE1's or IE3 3DS's).
pub fn fits_ie2(game: &str) -> bool {
    let codes = codes(game);
    codes.is_empty() || codes.iter().any(|c| crate::cartridge::version_of(c).is_some())
}

/// A mod's game codes fit the game of version `v`: one of them is a version played by the same
/// engine game (Firestorm and Blizzard of one region, or all 6 EU IE3 3DS editions:
/// `Version::config`), or there are none and `v` is IE2 (every mod made before IE1 was supported
/// is IE2's). An IE2 mod is never shown nor enabled for IE1 or IE3, nor the reverse; a mod of the
/// French cartridges is not one of the European ones (its text, its addresses).
pub fn fits_game(games: &[String], v: &crate::cartridge::Version) -> bool {
    if games.is_empty() {
        return v.game == crate::cartridge::versions()[0].game;
    }
    games.iter().any(|c| crate::cartridge::version_of(c).is_some_and(|x| x.config == v.config))
}

/// The game codes of a `game` line ("BEEF, BEBF"), as the game reads them (runtime/src/mods.cpp).
fn codes(game: &str) -> Vec<&str> {
    game.split(|c: char| ",; \t".contains(c)).filter(|c| !c.is_empty()).collect()
}

/// The game codes of a mod: its mod.ini's `game`. Empty there, a native mod says them in
/// `mod.json` (`games`), and with none there either it runs on every DS game, as the engine loads
/// it (an empty `game` means IE2 only for the data mods, which are older than IE1's support).
fn games_of(game: &str, native: Option<&crate::native_mods::NativeMod>) -> Vec<String> {
    let named: Vec<String> = codes(game).into_iter().map(String::from).collect();
    match native {
        Some(n) if named.is_empty() && !n.games.is_empty() => n.games.clone(),
        Some(_) if named.is_empty() => crate::cartridge::versions().iter().filter(|v| !v.is_3ds()).map(|v| v.code.to_string()).collect(),
        _ => named,
    }
}

/// A folder name without forbidden characters or commas (the mod list is comma-separated).
fn folder_name(s: &str) -> String {
    let mut out: String = s.chars().map(|c| if ",/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    // "5421 - Name": the number from a list of releases means nothing.
    if let Some(i) = out.find(|c: char| !c.is_ascii_digit()) {
        if i > 0 && out[i..].starts_with(" - ") {
            out = out[i + 3..].to_string();
        }
    }
    out.chars().take(96).collect::<String>().trim().to_string()
}

/// a is a newer version than b ("1.10" > "1.9").
fn newer_version(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.split('.').map(String::from).collect::<Vec<_>>();
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let x = pa.get(i).map_or("0", |s| s.as_str());
        let y = pb.get(i).map_or("0", |s| s.as_str());
        match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(m), Ok(n)) if m != n => return m > n,
            (Ok(_), Ok(_)) => {}
            _ if x != y => return x > y,
            _ => {}
        }
    }
    false
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let ft = e.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let target = to.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

/// Validates a relative path from a `.zip` archive (no traversal, no absolute path, no drive prefix).
fn safe_zip_rel(raw: &str) -> std::io::Result<PathBuf> {
    let norm = raw.replace('\\', "/");
    if norm.contains('\0') || norm.contains(':') || norm.starts_with('/') {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "unsafe zip entry path"));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(&norm).components() {
        match comp {
            std::path::Component::Normal(c) => out.push(c),
            _ => return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "unsafe zip entry path")),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "empty zip entry path"));
    }
    Ok(out)
}

/// Safely unpacks a `.zip` mod into directory `to` (stripping a single wrapper folder around
/// `mod.ini`, skipping symlinks, guarding against zip-slip and zip bombs) for 3DS mods.
fn extract_zip_mod(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(from)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if archive.len() > MAX_ZIP_MOD_ENTRIES {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "zip mod has too many entries"));
    }
    let names: Vec<String> = archive.file_names().map(String::from).collect();
    let root = names
        .iter()
        .filter(|n| *n == "mod.ini" || (n.ends_with("/mod.ini") && n.matches('/').count() == 1))
        .min_by_key(|n| n.len())
        .map(|n| n[..n.len() - "mod.ini".len()].to_string())
        .unwrap_or_default();
    std::fs::create_dir_all(to)?;
    let mut total_bytes: u64 = 0;
    for i in 0..archive.len() {
        let f = archive.by_index(i).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let raw_name = f.name().to_string();
        let trimmed = raw_name.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() {
            continue;
        }
        // Reject path traversal anywhere in the archive before ignoring directories or wrapper siblings.
        let _ = safe_zip_rel(trimmed)?;
        if f.is_dir() || f.unix_mode().is_some_and(|m| (m & 0o170000) == 0o120000) {
            continue;
        }
        let norm = raw_name.replace('\\', "/");
        let Some(rel_str) = norm.strip_prefix(root.as_str()) else {
            continue;
        };
        if rel_str.is_empty() {
            continue;
        }
        let rel = safe_zip_rel(rel_str)?;
        let dst = to.join(&rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let remaining = MAX_ZIP_MOD_BYTES.saturating_sub(total_bytes);
        let mut limited = f.take(remaining.saturating_add(1));
        let mut out_file = std::fs::File::create(&dst)?;
        let written = std::io::copy(&mut limited, &mut out_file)?;
        if written > remaining {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "zip mod exceeds size limit"));
        }
        total_bytes += written;
    }
    Ok(())
}

/// The language of the game's text (roadmap 4.2.b): the translation mod `id` is enabled and
/// the other translations turned off; `None` turns them all off (the cartridge's own text).
pub fn set_translation(root: &Path, id: Option<&str>) -> Result<(), String> {
    set_translation_for(root, game::version(), id)
}

/// Version-explicit [`set_translation`] operating on `v`'s INI file.
pub fn set_translation_for(root: &Path, v: &crate::cartridge::Version, id: Option<&str>) -> Result<(), String> {
    let all = list_for(root, v);
    if let Some(id) = id {
        if !all.iter().any(|m| m.id == id && !m.language.is_empty()) {
            return Err(fail("mods.notInFolder").with("id", id).into());
        }
    }
    let others: Vec<&str> = all.iter().filter(|m| !m.language.is_empty() && Some(m.id.as_str()) != id).map(|m| m.id.as_str()).collect();
    let ini = game::ini_of(root, v);
    let mut enabled = enabled_in(&ini);
    enabled.retain(|e| !others.contains(&e.as_str()));
    if let Some(id) = id {
        if !enabled.iter().any(|e| e == id) {
            enabled.push(id.to_string());
        }
    }
    write_enabled_in(&ini, &enabled)
}

fn set_aside(mods: &Path, id: &str) -> Result<(), String> {
    let bin = mods.join(".deleted");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let name = (0..).map(|n| if n == 0 { id.to_string() } else { format!("{n}-{id}") }).find(|f| !bin.join(f).exists()).unwrap();
    std::fs::rename(mods.join(id), bin.join(name)).map_err(|e| fail("mods.removeFailed").with("id", id).detail(e).into())
}

fn write_enabled_in(path: &Path, list: &[String]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    std::fs::write(path, game::ini_set(&text, "mods", "enabled", &list.join(","))).map_err(|e| fail("fs.writeFailed").with("path", path.display()).detail(e).into())
}

/// What the installation did, for the message on screen.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub name: String,
    /// A version of the same mod was already there: it is replaced.
    pub replaced: bool,
}

pub fn install(root: &Path, from: &Path) -> Result<Installed, String> {
    install_for(root, game::version(), from)
}

/// Version-explicit [`install`] targeting `v` without depending on global `game::version()`.
pub fn install_for(root: &Path, v: &crate::cartridge::Version, from: &Path) -> Result<Installed, String> {
    let file = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = from.is_dir();
    if !dir && !is_zip(&file) {
        return Err(fail("mods.notAMod").into());
    }
    let text = read_mod_ini(from, !dir).ok_or_else(|| fail("mods.noModIni").with("file", &file))?;
    let game = game::ini_get(&text, "mod", "game").unwrap_or_default();
    // A mod of the other game (IE1 while IE2 is played, or IE2 while IE3 is played) would be installed but never shown.
    let native = if dir { crate::native_mods::read_folder(from, crate::native_mods::platform()) } else { zip_manifest(from) };
    // The game loads a library from a folder only: a native mod shared as a .zip is unpacked.
    let unpack = !dir && (v.is_3ds() || native.is_some());
    let mine = games_of(&game, native.as_ref());
    if !fits_ie2(&game) || !fits_game(&mine, v) {
        return Err(fail("mods.otherGame").with("game", game).into());
    }
    let id = if dir {
        folder_name(&file)
    } else {
        let stem = folder_name(from.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default().as_ref());
        if stem.is_empty() {
            String::new()
        } else if unpack {
            stem
        } else {
            format!("{stem}.zip")
        }
    };
    if !valid_id(&id) {
        return Err(fail("mods.notAMod").into());
    }
    let mods = root.join("mods");
    let target = mods.join(&id);
    if target.exists() && std::fs::canonicalize(&target).ok() == std::fs::canonicalize(from).ok() {
        return Err(fail("mods.alreadyThere").with("id", id).into());
    }
    std::fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
    let tmp = mods.join(".copy");
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let copied = if dir {
        copy_dir(from, &tmp)
    } else if unpack {
        extract_zip_mod(from, &tmp)
    } else {
        std::fs::copy(from, &tmp).map(|_| ())
    };
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("mods.copyFailed").detail(e).into());
    }
    let mut replaced = target.exists();
    if replaced {
        set_aside(&mods, &id)?;
    }
    std::fs::rename(&tmp, &target).map_err(|e| fail("mods.copyFailed").detail(e))?;

    // The other copies of the same mod give it their place.
    let all = list_for(root, v);
    let added = all.iter().find(|m| m.id == id).ok_or(fail("mods.unreadable"))?;
    let (name, version) = (added.name.clone(), added.version.clone());
    let ini = game::ini_of(root, v);
    let mut enabled = enabled_in(&ini);
    for old in all.iter().filter(|m| m.id != id && m.name == name && !newer_version(&m.version, &version)) {
        set_aside(&mods, &old.id)?;
        replaced = true;
        if let Some(i) = enabled.iter().position(|e| *e == old.id) {
            if enabled.contains(&id) {
                enabled.remove(i);
            } else {
                enabled[i] = id.clone();
            }
        }
    }
    write_enabled_in(&ini, &enabled)?;
    Ok(Installed { id, name, replaced })
}

// ---------- the mods that come with the game ----------
// The kit brings some mods: each game's in games/<config>/mods/<name>/ (the European IE2's
// TexteHD-en beside the French IE2's TexteHD), the main game's also in mods/ at the kit's top
// (older kits have only that one). They are all copied into the player's mods/ (one folder for
// every version, each mod saying its games in mod.ini) at each kit (a newer kit replaces them),
// enabled the first time the launcher plays a version they are made for (`seen`, in
// launcher.json: "<id>@<stem>"; a player who turns one off keeps it off), and they cannot be
// uninstalled. A bare "<id>" in `seen` was written by launchers up to 0.1.31, which enabled the
// mod in one version only: it counts as seen for every version.

/// The folders of the kit holding the mods of its games: `mods/` at its top, then
/// `games/<config>/mods/` of each game.
pub fn kit_mod_dirs(sdk: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![sdk.join("mods")];
    let mut games: Vec<PathBuf> = std::fs::read_dir(sdk.join("games")).into_iter().flatten().flatten().map(|e| e.path().join("mods")).filter(|p| p.is_dir()).collect();
    games.sort();
    dirs.extend(games);
    dirs
}

/// The mods of the kit, by name, with their folder in the kit. The first folder giving a name
/// wins (the engine's tools/release.py refuses two games with a mod of the same name).
pub fn builtin_mods(kit_dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for dir in kit_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut found: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter(|e| e.path().join("mod.ini").is_file())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(id, _)| !id.contains(',') && !id.starts_with('.'))
            .collect();
        found.sort();
        for (id, path) in found {
            if !out.iter().any(|(o, _)| o.eq_ignore_ascii_case(&id)) {
                out.push((id, path));
            }
        }
    }
    out.sort();
    out
}

/// The names of the kit's mods.
pub fn builtin_ids(kit_dirs: &[PathBuf]) -> Vec<String> {
    builtin_mods(kit_dirs).into_iter().map(|(id, _)| id).collect()
}

/// Serializes built-in mod synchronization so startup and launch calls never race on `.copy-*`.
static SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Returns true if two regular files have identical lengths and byte contents.
fn files_identical(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) else {
        return false;
    };
    if !ma.is_file() || !mb.is_file() || ma.len() != mb.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let mut ba = [0u8; 64 * 1024];
    let mut bb = [0u8; 64 * 1024];
    loop {
        let Ok(na) = fa.read(&mut ba) else { return false };
        if na == 0 {
            let Ok(nb) = fb.read(&mut bb[..1]) else { return false };
            return nb == 0;
        }
        if fb.read_exact(&mut bb[..na]).is_err() || ba[..na] != bb[..na] {
            return false;
        }
    }
}

/// Returns true if `dst` already matches every non-symlink directory and file in `src` (no extra
/// files, no symlinks in `dst`, identical sizes and contents).
fn dirs_identical(src: &Path, dst: &Path) -> bool {
    let (Ok(ms), Ok(md)) = (std::fs::symlink_metadata(src), std::fs::symlink_metadata(dst)) else {
        return false;
    };
    if !ms.is_dir() || !md.is_dir() {
        return false;
    }
    let (Ok(rs), Ok(rd)) = (std::fs::read_dir(src), std::fs::read_dir(dst)) else {
        return false;
    };
    let mut src_entries: std::collections::BTreeMap<std::ffi::OsString, (std::fs::FileType, PathBuf)> = std::collections::BTreeMap::new();
    for entry in rs {
        let Ok(entry) = entry else { return false };
        let Ok(ft) = entry.file_type() else { return false };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() || ft.is_file() {
            src_entries.insert(entry.file_name(), (ft, entry.path()));
        }
    }
    let mut dst_count = 0usize;
    for entry in rd {
        let Ok(entry) = entry else { return false };
        let Ok(ft) = entry.file_type() else { return false };
        if ft.is_symlink() {
            return false;
        }
        let name = entry.file_name();
        let Some((src_ft, src_path)) = src_entries.get(&name) else {
            return false;
        };
        if src_ft.is_dir() != ft.is_dir() || src_ft.is_file() != ft.is_file() {
            return false;
        }
        if ft.is_dir() {
            if !dirs_identical(src_path, &entry.path()) {
                return false;
            }
        } else if !files_identical(src_path, &entry.path()) {
            return false;
        }
        dst_count += 1;
    }
    dst_count == src_entries.len()
}

/// Copies the kit's mods into mods/ (only when files differ) and enables, for the version `v`,
/// the ones made for it that it never had; returns whether `seen` changed.
pub fn sync_builtin(root: &Path, kit_dirs: &[PathBuf], v: &crate::cartridge::Version, seen: &mut Vec<String>) -> Result<bool, String> {
    let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let builtin = builtin_mods(kit_dirs);
    if builtin.is_empty() {
        return Ok(false);
    }
    let mods = root.join("mods");
    std::fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
    for (id, from) in &builtin {
        let target = mods.join(id);
        if dirs_identical(from, &target) {
            continue;
        }
        let tmp = mods.join(format!(".copy-{id}"));
        let backup = mods.join(format!(".old-{id}"));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_dir_all(&backup);
        if let Err(e) = copy_dir(from, &tmp) {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(fail("mods.copyFailed").detail(e).into());
        }
        let had_target = target.symlink_metadata().is_ok();
        if had_target {
            if target.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink() || m.is_file()) {
                let _ = std::fs::remove_file(&target);
            } else if std::fs::rename(&target, &backup).is_err() {
                let _ = std::fs::remove_dir_all(&target);
            }
        }
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_dir_all(&tmp);
            if backup.exists() {
                let _ = std::fs::rename(&backup, &target);
            }
            return Err(fail("mods.copyFailed").detail(e).into());
        }
        let _ = std::fs::remove_dir_all(&backup);
    }
    let ini = game::ini_of(root, v);
    let mut enabled = enabled_in(&ini);
    let mut changed = false;
    for (id, from) in &builtin {
        let key = format!("{id}@{}", v.stem);
        if seen.contains(id) || seen.contains(&key) {
            continue;
        }
        let text = read_mod_ini(from, false).unwrap_or_default();
        let games: Vec<String> = codes(&game::ini_get(&text, "mod", "game").unwrap_or_default()).into_iter().map(String::from).collect();
        if !fits_game(&games, v) {
            continue;
        }
        if !enabled.contains(id) {
            enabled.push(id.clone());
        }
        seen.push(key);
        changed = true;
    }
    if changed {
        write_enabled_in(&ini, &enabled)?;
    }
    Ok(changed)
}

/// The mods set aside in `mods/.deleted/` (uninstalled, or replaced by a newer version) made for
/// the game played, by name. Their id is their name there.
pub fn list_deleted(root: &Path) -> Vec<ModInfo> {
    list_deleted_for(root, game::version())
}

/// Version-explicit [`list_deleted`] filtered for `v`.
pub fn list_deleted_for(root: &Path, v: &crate::cartridge::Version) -> Vec<ModInfo> {
    let bin = root.join("mods").join(".deleted");
    let mut out: Vec<ModInfo> = std::fs::read_dir(&bin)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let zip = is_zip(&id);
            if (!zip && !e.file_type().ok()?.is_dir()) || id.starts_with('.') {
                return None;
            }
            let text = read_mod_ini(&e.path(), zip)?;
            let get = |k: &str| game::ini_get(&text, "mod", k).unwrap_or_default();
            let games: Vec<String> = codes(&get("game")).into_iter().map(String::from).collect();
            let name = Some(get("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| first_name(&id).to_string());
            Some(ModInfo { name, version: get("version"), author: get("author"), description: get("description"), id, games, ..Default::default() })
        })
        .filter(|m| fits_game(&m.games, v))
        .collect();
    out.sort_by_key(|m| (sort_key(&m.name), m.id.clone()));
    out
}

/// The name a mod had before `set_aside` ("2-elite-pack" → "elite-pack").
fn first_name(id: &str) -> &str {
    match id.split_once('-') {
        Some((n, rest)) if !n.is_empty() && !rest.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => rest,
        _ => id,
    }
}

/// Puts a set-aside mod back in `mods/`, turned off, under its first name, or "<name>-2"…
/// ("<name>-2.zip") when it is taken: never over another mod. Returns its id.
pub fn restore(root: &Path, id: &str) -> Result<String, String> {
    restore_for(root, game::version(), id)
}

/// Version-explicit [`restore`] operating on `v`.
pub fn restore_for(root: &Path, v: &crate::cartridge::Version, id: &str) -> Result<String, String> {
    let mods = root.join("mods");
    if !valid_id(id) || !list_deleted_for(root, v).iter().any(|m| m.id == id) {
        return Err(fail("mods.notDeleted").with("id", id).into());
    }
    let first = first_name(id);
    let (stem, ext) = if is_zip(first) { (&first[..first.len() - 4], &first[first.len() - 4..]) } else { (first, "") };
    let name = (1..).map(|n| if n == 1 { first.to_string() } else { format!("{stem}-{n}{ext}") }).find(|n| !mods.join(n).exists()).unwrap();
    std::fs::rename(mods.join(".deleted").join(id), mods.join(&name)).map_err(|e| fail("mods.restoreFailed").with("id", id).detail(e))?;
    Ok(name)
}

pub fn uninstall(root: &Path, id: &str) -> Result<(), String> {
    uninstall_for(root, game::version(), id)
}

/// Version-explicit [`uninstall`] operating on `v`'s INI file.
pub fn uninstall_for(root: &Path, v: &crate::cartridge::Version, id: &str) -> Result<(), String> {
    if !valid_id(id) || !root.join("mods").join(id).exists() {
        return Err(fail("mods.notInFolder").with("id", id).into());
    }
    set_aside(&root.join("mods"), id)?;
    let ini = game::ini_of(root, v);
    let mut enabled = enabled_in(&ini);
    enabled.retain(|e| e != id);
    write_enabled_in(&ini, &enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::code_of;
    use std::io::Write;

    /// A kit as tools/release.py lays it out: the main game's mods at the top and in
    /// games/ie2fr/mods, the European IE2's in games/ie2en/mods.
    fn kit_with_two_games(r: &Path) -> std::path::PathBuf {
        let kit = r.join("sdk");
        for dir in [kit.join("mods/TexteHD"), kit.join("games/ie2fr/mods/TexteHD")] {
            std::fs::create_dir_all(dir.join("hd")).unwrap();
            std::fs::write(dir.join("mod.ini"), "[mod]\nname = Texte HD (police au choix)\nversion = 1.1\ngame = BEEF, BEBF\n").unwrap();
            std::fs::write(dir.join("hd/fonts.json"), "{}").unwrap();
        }
        let en = kit.join("games/ie2en/mods/TexteHD-en");
        std::fs::create_dir_all(en.join("hd")).unwrap();
        std::fs::write(en.join("mod.ini"), "[mod]\nname = HD text (choose a font)\nversion = 1.1\ngame = BEEP, BEBP\n").unwrap();
        std::fs::write(en.join("hd/fonts.json"), "{}").unwrap();
        std::fs::create_dir_all(kit.join("games/ie1")).unwrap();  // a game without mods
        kit
    }

    fn version(code: &str) -> &'static crate::cartridge::Version {
        crate::cartridge::version_of(code).unwrap()
    }

    fn enabled_of(r: &Path, code: &str) -> Vec<String> {
        enabled_in(&game::ini_of(r, version(code)))
    }

    #[test]
    fn builtin_mods_copied_and_enabled_once() {
        let r = root("builtin");
        let kit = kit_with_two_games(&r);
        let dirs = kit_mod_dirs(&kit);
        assert_eq!(builtin_ids(&dirs), vec!["TexteHD".to_string(), "TexteHD-en".to_string()]);
        let mut seen = Vec::new();
        assert!(sync_builtin(&r, &dirs, version("BEEF"), &mut seen).unwrap());
        // Every game's mods are copied, each enabled only for the versions it is made for.
        assert!(r.join("mods/TexteHD/hd/fonts.json").is_file());
        assert!(r.join("mods/TexteHD-en/hd/fonts.json").is_file());
        assert_eq!(enabled_of(&r, "BEEF"), vec!["TexteHD".to_string()]);
        assert!(sync_builtin(&r, &dirs, version("BEEP"), &mut seen).unwrap());
        assert_eq!(enabled_of(&r, "BEEP"), vec!["TexteHD-en".to_string()]);
        assert!(sync_builtin(&r, &dirs, version("BEBF"), &mut seen).unwrap());
        assert_eq!(enabled_of(&r, "BEBF"), vec!["TexteHD".to_string()]);
        // IE1 has no built-in mod: nothing enabled there.
        assert!(!sync_builtin(&r, &dirs, version("YEEF"), &mut seen).unwrap());
        assert!(enabled_of(&r, "YEEF").is_empty());
        assert_eq!(seen, vec!["TexteHD@ie2firestorm", "TexteHD-en@ie2firestorm-en", "TexteHD@ie2blizzard"]);
        // Turned off by the player: it stays off at the next kit.
        std::fs::write(game::ini_of(&r, version("BEEP")), "[mods]\nenabled =\n").unwrap();
        assert!(!sync_builtin(&r, &dirs, version("BEEP"), &mut seen).unwrap());
        assert!(enabled_of(&r, "BEEP").is_empty());
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn builtin_mods_seen_by_older_launchers_stay_as_they_are() {
        let r = root("builtin-old");
        let kit = kit_with_two_games(&r);
        let dirs = kit_mod_dirs(&kit);
        // Launcher 0.1.31 enabled TexteHD once, in one version, and the player turned it off.
        let mut seen = vec!["TexteHD".to_string()];
        assert!(sync_builtin(&r, &dirs, version("BEBF"), &mut seen).is_ok());
        assert!(enabled_of(&r, "BEBF").is_empty());
        // The European mod is new to it: enabled.
        assert!(sync_builtin(&r, &dirs, version("BEBP"), &mut seen).unwrap());
        assert_eq!(enabled_of(&r, "BEBP"), vec!["TexteHD-en".to_string()]);
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn older_kit_with_only_the_top_mods() {
        let r = root("builtin-top");
        let kit = r.join("sdk");
        std::fs::create_dir_all(kit.join("mods/TexteHD")).unwrap();
        std::fs::write(kit.join("mods/TexteHD/mod.ini"), "[mod]\nname = Texte HD\ngame = BEEF, BEBF\n").unwrap();
        let dirs = kit_mod_dirs(&kit);
        assert_eq!(builtin_ids(&dirs), vec!["TexteHD".to_string()]);
        let mut seen = Vec::new();
        assert!(sync_builtin(&r, &dirs, version("BEEF"), &mut seen).unwrap());
        assert_eq!(enabled_of(&r, "BEEF"), vec!["TexteHD".to_string()]);
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn native_mods_listed_checked_and_refused() {
        let r = root("native");
        let os = crate::native_mods::platform();
        let ini = "[mod]\nname = Native\nversion = 1.0\ngame = YEEF\n";
        folder_mod(&r, "base", ini);
        std::fs::write(r.join("mods/base/mod.json"), format!(r#"{{"id":"base","version":"1.0","api_version":1,"library":{{"{os}":"native/base.bin"}},"hooks":["FS_OpenFileEx"]}}"#)).unwrap();
        std::fs::create_dir_all(r.join("mods/base/native")).unwrap();
        std::fs::write(r.join("mods/base/native/base.bin"), b"lib").unwrap();
        folder_mod(&r, "needs", ini);
        std::fs::write(r.join("mods/needs/mod.json"), format!(r#"{{"id":"needs","api_version":1,"library":{{"{os}":"native/x.bin"}},"dependencies":[{{"id":"base","version":"1.0"}}]}}"#)).unwrap();
        let v = version("YEEF");
        let list = list_for(&r, v);
        let base = list.iter().find(|m| m.id == "base").unwrap().native.clone().unwrap();
        assert_eq!(base.problem, None);
        assert_eq!(base.hooks[0].targets, vec!["FS_OpenFileEx".to_string()]);
        let needs = list.iter().find(|m| m.id == "needs").unwrap().native.clone().unwrap();
        assert_eq!(needs.problem.as_deref(), Some("libraryMissing"));
        assert_eq!(needs.dependencies[0].state, "disabled");
        // The library of this OS is missing: it cannot be enabled.
        let e = set_enabled_for(&r, v, "needs", true).unwrap_err();
        assert_eq!(code_of(&e).as_deref(), Some("mods.nativeBlocked"));
        set_enabled_for(&r, v, "base", true).unwrap();
        assert_eq!(list_for(&r, v).iter().find(|m| m.id == "needs").unwrap().native.as_ref().unwrap().dependencies[0].state, "ok");
        // A mod made for a newer game than the kit.
        assert_eq!(native_problem(&r, v, "base", Some(0)).as_deref(), Some("kitTooOld"));
        assert_eq!(native_problem(&r, v, "base", Some(1)), None);
        // No `game` in mod.ini: the cartridges of mod.json, or every DS game when it names none.
        folder_mod(&r, "any", "[mod]\nname = Any\ngame =\n");
        std::fs::write(r.join("mods/any/mod.json"), r#"{"id":"any","api_version":1,"games":[]}"#).unwrap();
        folder_mod(&r, "ie1-only", "[mod]\nname = IE1 only\n");
        std::fs::write(r.join("mods/ie1-only/mod.json"), r#"{"id":"ie1-only","api_version":1,"games":["YEEF"]}"#).unwrap();
        let shown = |code: &str| list_for(&r, version(code)).into_iter().map(|m| m.id).filter(|id| ["any", "ie1-only"].contains(&id.as_str())).collect::<Vec<_>>();
        assert_eq!(shown("YEEF"), ["any", "ie1-only"]);
        assert_eq!(shown("BEEF"), ["any"]);
        assert!(shown("AXGP").is_empty(), "the 3DS engine has no native mods");
        // Shared as a .zip, a native mod is unpacked, so it runs; the copy in place is replaced by it.
        let z = r.join("Shared Mod.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
        for (name, text) in [("m/mod.ini", "[mod]\nname = Shared\n".to_string()), ("m/mod.json", format!(r#"{{"id":"shared","api_version":1,"games":["YEEF"],"library":{{"{os}":"native/s.bin"}}}}"#)), ("m/native/s.bin", "lib".to_string())] {
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(text.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        assert_eq!(install_for(&r, v, &z).unwrap().id, "Shared Mod");
        assert!(r.join("mods/Shared Mod/native/s.bin").is_file());
        set_enabled_for(&r, v, "Shared Mod", true).unwrap();
        std::fs::remove_dir_all(&r).unwrap();
    }

    fn root(name: &str) -> std::path::PathBuf {
        let r = std::env::temp_dir().join(format!("ie2-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("mods")).unwrap();
        r
    }

    fn folder_mod(root: &Path, id: &str, ini: &str) {
        std::fs::create_dir_all(root.join("mods").join(id)).unwrap();
        std::fs::write(root.join("mods").join(id).join("mod.ini"), ini).unwrap();
    }

    fn zip_mod(root: &Path, id: &str, inner: &str, ini: &str) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(root.join("mods").join(id)).unwrap());
        z.start_file(inner, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(ini.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn list_mods() {
        let r = root("list");
        folder_mod(&r, "elite-pack", "[mod]\nname = Élite pack\nversion = 1.2\nauthor = Community\ndescription = More pitch.\n");
        zip_mod(&r, "font-hd.zip", "font-hd/mod.ini", "[mod]\nname = Font HD\nversion = 0.4\n");
        folder_mod(&r, "no-name", "[mod]\nversion = 1\n");
        std::fs::create_dir_all(r.join("mods").join("not-a-mod")).unwrap();
        std::fs::write(r.join("ie2firestorm.ini"), "[mods]\nenabled = font-hd.zip, absent\n").unwrap();
        let l = list(&r);
        std::fs::remove_dir_all(&r).unwrap();
        let ids: Vec<&str> = l.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["font-hd.zip", "elite-pack", "no-name"]);
        assert!(l[0].enabled && !l[1].enabled);
        assert_eq!((l[0].name.as_str(), l[0].version.as_str()), ("Font HD", "0.4"));
        assert_eq!((l[1].author.as_str(), l[1].description.as_str()), ("Community", "More pitch."));
        assert_eq!(l[2].name, "no-name");
    }

    #[test]
    fn one_translation_at_a_time() {
        let r = root("translation");
        folder_mod(&r, "english", "[mod]\nname = English\ntype = translation\nlanguage = en\n");
        folder_mod(&r, "espanol", "[mod]\nname = Español\ntype = translation\nlanguage = es\n");
        folder_mod(&r, "hd", "[mod]\nname = HD\n");
        std::fs::write(r.join("ie2firestorm.ini"), "[mods]\nenabled = hd,espanol\n").unwrap();
        assert_eq!(list(&r).iter().find(|m| m.id == "english").unwrap().language, "en");
        assert_eq!(list(&r).iter().find(|m| m.id == "hd").unwrap().language, "");
        set_translation(&r, Some("english")).unwrap();
        assert_eq!(enabled_list(&r), ["hd", "english"]);
        set_translation(&r, None).unwrap();
        assert_eq!(enabled_list(&r), ["hd"]);
        assert!(set_translation(&r, Some("hd")).is_err());
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn enable_and_disable() {
        let r = root("enable");
        folder_mod(&r, "a", "[mod]\nname = A\n");
        zip_mod(&r, "b.zip", "mod.ini", "[mod]\nname = B\n");
        std::fs::write(r.join("ie2firestorm.ini"), "[game]\nsave = x.sav\n\n[mods]\nenabled =\n").unwrap();
        set_enabled(&r, "b.zip", true).unwrap();
        set_enabled(&r, "a", true).unwrap();
        assert_eq!(enabled_list(&r), ["b.zip", "a"]);
        set_enabled(&r, "b.zip", false).unwrap();
        assert_eq!(enabled_list(&r), ["a"]);
        assert!(set_enabled(&r, "unknown", true).is_err());
        let ini = std::fs::read_to_string(r.join("ie2firestorm.ini")).unwrap();
        std::fs::remove_dir_all(&r).unwrap();
        assert!(ini.contains("save = x.sav"));
    }

    /// Two enabled mods replacing the same file: each says so, and the later one wins; the order
    /// can be changed.
    #[test]
    fn conflicts_and_order() {
        let r = root("conflicts");
        folder_mod(&r, "a", "[mod]\nname = A\n");
        std::fs::create_dir_all(r.join("mods/a/files/data_iz/logic")).unwrap();
        std::fs::write(r.join("mods/a/files/data_iz/logic/Unit.dat"), b"x").unwrap();
        std::fs::write(r.join("mods/a/files/data_iz/logic/only-a.dat"), b"x").unwrap();
        std::fs::create_dir_all(r.join("mods/a/overlays")).unwrap();
        std::fs::write(r.join("mods/a/overlays/ov012.bin"), b"x").unwrap();
        std::fs::write(r.join("mods/a/readme.txt"), b"x").unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(r.join("mods/b.zip")).unwrap());
        for (name, data) in [("b/mod.ini", "[mod]\nname = B\n"), ("b/files/data_iz/logic/unit.dat.bps", "p"), ("b/overlays/ov012.bin.bps", "p"), ("b/readme.txt", "x")] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        folder_mod(&r, "c", "[mod]\nname = C\n");
        std::fs::create_dir_all(r.join("mods/c/files/data_iz/logic")).unwrap();
        std::fs::write(r.join("mods/c/files/data_iz/logic/unit.dat"), b"x").unwrap();
        assert_eq!(replaced(&r.join("mods/b.zip"), true).into_iter().collect::<Vec<_>>(), ["data_iz/logic/unit.dat", "overlays/ov012.bin"]);
        std::fs::write(r.join("ie2firestorm.ini"), "[mods]\nenabled = a,b.zip\n").unwrap();
        let l = list(&r);
        let get = |id: &str| l.iter().find(|m| m.id == id).unwrap();
        assert_eq!(get("a").conflicts, [Conflict { id: "b.zip".into(), name: "B".into(), files: vec!["data_iz/logic/unit.dat".into(), "overlays/ov012.bin".into()], count: 2, wins: false }]);
        assert!(get("b.zip").conflicts[0].wins);
        assert!(get("c").conflicts.is_empty(), "a mod turned off is not in conflict");
        move_enabled(&r, "b.zip", -1).unwrap();
        assert_eq!(enabled_list(&r), ["b.zip", "a"]);
        move_enabled(&r, "b.zip", -1).unwrap();
        assert_eq!(enabled_list(&r), ["b.zip", "a"]);
        assert!(list(&r).iter().find(|m| m.id == "a").unwrap().conflicts[0].wins);
        assert_eq!(code_of(&move_enabled(&r, "c", 1).unwrap_err()).as_deref(), Some("mods.notEnabled"));
        std::fs::remove_dir_all(&r).unwrap();
    }

    /// Two translations that both change the main program's texts (`arm9.bin.bps`): the game uses the
    /// later one, whole. The file only counts at the mod's root.
    #[test]
    fn main_program_conflict() {
        let r = root("main-program");
        folder_mod(&r, "a", "[mod]\nname = A\n");
        std::fs::write(r.join("mods/a/ARM9.bin.bps"), b"p").unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(r.join("mods/b.zip")).unwrap());
        for name in ["b/mod.ini", "b/arm9.bin.bps", "b/notes/arm9.bin.bps"] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"[mod]\nname = B\n").unwrap();
        }
        z.finish().unwrap();
        assert_eq!(replaced(&r.join("mods/b.zip"), true).into_iter().collect::<Vec<_>>(), ["arm9.bin"]);
        std::fs::write(r.join("ie2firestorm.ini"), "[mods]\nenabled = a,b.zip\n").unwrap();
        let l = list(&r);
        let a = l.iter().find(|m| m.id == "a").unwrap();
        assert_eq!(a.conflicts, [Conflict { id: "b.zip".into(), name: "B".into(), files: vec!["arm9.bin".into()], count: 1, wins: false }]);
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn restore_uninstalled() {
        let r = root("restore");
        folder_mod(&r, "hd", "[mod]\nname = HD\nversion = 1\n");
        folder_mod(&r, "ie1-only", "[mod]\nname = IE1\ngame = YEEF\n");
        uninstall(&r, "hd").unwrap();
        uninstall(&r, "ie1-only").unwrap();
        folder_mod(&r, "hd", "[mod]\nname = HD\nversion = 2\n");
        uninstall(&r, "hd").unwrap();
        let ids: Vec<String> = list_deleted(&r).into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["1-hd", "hd"], "IE1's mod is not listed under IE2");
        assert_eq!(restore(&r, "1-hd").unwrap(), "hd");
        assert_eq!(list(&r)[0].version, "2");
        assert!(!list(&r)[0].enabled);
        assert_eq!(restore(&r, "hd").unwrap(), "hd-2");
        assert_eq!(list(&r).len(), 2);
        assert_eq!(code_of(&restore(&r, "ie1-only").unwrap_err()).as_deref(), Some("mods.notDeleted"));
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn versions_and_names() {
        assert!(newer_version("1.10", "1.9"));
        assert!(!newer_version("1.0", "1"));
        assert!(newer_version("2.0b", "2.0a"));
        assert_eq!(folder_name("5421 - My mod, v2"), "My mod- v2");
    }

    #[test]
    fn mods_for_each_version() {
        assert!(fits_ie2(""));
        assert!(fits_ie2("BEEF"));
        assert!(fits_ie2("BEBF"));
        assert!(fits_ie2("BEEF, BEBF"));
        assert!(fits_ie2("BEBF;BOEJ"));
        assert!(!fits_ie2("BOEJ"));
        let r = root("games");
        folder_mod(&r, "both", "[mod]\nname = Both\ngame = BEEF, BEBF\n");
        folder_mod(&r, "any", "[mod]\nname = Any\n");
        let l = list(&r);
        assert_eq!(l.iter().find(|m| m.id == "both").unwrap().games, ["BEEF", "BEBF"]);
        assert!(l.iter().find(|m| m.id == "any").unwrap().games.is_empty());
    }

    /// IE1's mods (`game = YEEF`) are IE1's only; IE2's (or none named) are IE2's only.
    #[test]
    fn mods_of_each_game() {
        assert!(fits_ie2("YEEF"));
        let (fire, ice, ie1) = (&crate::cartridge::versions()[0], crate::cartridge::version_of("BEBF").unwrap(), crate::cartridge::version_of("YEEF").unwrap());
        let g = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(fits_game(&g(&[]), fire) && fits_game(&g(&[]), ice) && !fits_game(&g(&[]), ie1));
        assert!(fits_game(&g(&["YEEF"]), ie1) && !fits_game(&g(&["YEEF"]), fire));
        assert!(fits_game(&g(&["BEBF"]), fire) && !fits_game(&g(&["BEEF", "BEBF"]), ie1));
        assert!(!fits_game(&g(&["BOEJ"]), fire));
        let r = root("games-ie1");
        folder_mod(&r, "ie1-mod", "[mod]\nname = IE1\ngame = YEEF\n");
        folder_mod(&r, "ie2-mod", "[mod]\nname = IE2\n");
        let all = list_all(&r);
        std::fs::remove_dir_all(&r).unwrap();
        let ie1_list: Vec<_> = all.iter().filter(|m| fits_game(&m.games, ie1)).map(|m| m.id.as_str()).collect();
        let fire_list: Vec<_> = all.iter().filter(|m| fits_game(&m.games, fire)).map(|m| m.id.as_str()).collect();
        assert_eq!((ie1_list, fire_list), (vec!["ie1-mod"], vec!["ie2-mod"]));
    }

    #[test]
    fn install_replace_uninstall() {
        let r = root("install");
        let src = r.join("source");
        std::fs::create_dir_all(src.join("elite-pack").join("files")).unwrap();
        std::fs::write(src.join("elite-pack").join("mod.ini"), "[mod]\nname = Élite pack\nversion = 1.0\ngame = BEEF\n").unwrap();
        std::fs::write(src.join("elite-pack").join("files").join("a.bin"), b"x").unwrap();
        std::fs::create_dir_all(src.join("not-a-mod")).unwrap();
        std::fs::create_dir_all(src.join("ie3")).unwrap();
        std::fs::write(src.join("ie3").join("mod.ini"), "[mod]\nname = IE3\ngame = BOEJ\n").unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(src.join("mod-elite-pack-1.1.zip")).unwrap());
        z.start_file("mod.ini", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"[mod]\nname = \xc3\x89lite pack\nversion = 1.1\n").unwrap();
        z.finish().unwrap();

        let a = install(&r, &src.join("elite-pack")).unwrap();
        assert_eq!((a.id.as_str(), a.replaced), ("elite-pack", false));
        assert!(r.join("mods/elite-pack/files/a.bin").is_file());
        assert!(src.join("elite-pack/mod.ini").is_file()); // the original stays
        assert_eq!(code_of(&install(&r, &src.join("not-a-mod")).unwrap_err()).as_deref(), Some("mods.noModIni"));
        assert_eq!(code_of(&install(&r, &src.join("ie3")).unwrap_err()).as_deref(), Some("mods.otherGame"));

        // Version 1.1 as a .zip takes the place of 1.0, enabled.
        set_enabled(&r, "elite-pack", true).unwrap();
        let b = install(&r, &src.join("mod-elite-pack-1.1.zip")).unwrap();
        assert_eq!((b.id.as_str(), b.replaced), ("mod-elite-pack-1.1.zip", true));
        assert_eq!(enabled_list(&r), ["mod-elite-pack-1.1.zip"]);
        assert_eq!(list(&r).len(), 1);

        uninstall(&r, "mod-elite-pack-1.1.zip").unwrap();
        assert!(list(&r).is_empty() && enabled_list(&r).is_empty());
        assert!(uninstall(&r, ".deleted").is_err());
        let kept = std::fs::read_dir(r.join("mods/.deleted")).unwrap().count();
        std::fs::remove_dir_all(&r).unwrap();
        assert_eq!(kept, 2);
    }

    #[test]
    fn install_rejects_bad_ids_and_caps_zip_ini() {
        let r = root("sec");
        let src = r.join("source");
        // Dot-prefixed and double-dot folder names are rejected even with a valid mod.ini.
        for bad_dir in [".hidden", ".deleted", "bad..mod"] {
            let d = src.join(bad_dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("mod.ini"), "[mod]\nname = Bad\n").unwrap();
            assert_eq!(code_of(&install(&r, &d).unwrap_err()).as_deref(), Some("mods.notAMod"), "{bad_dir}");
        }
        // Dot-prefixed, empty-stem, and double-dot zip names are rejected.
        for bad_zip in [".hidden.zip", "   .zip", "bad..mod.zip"] {
            let p = src.join(bad_zip);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            z.start_file("mod.ini", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"[mod]\nname = Bad\n").unwrap();
            z.finish().unwrap();
            assert_eq!(code_of(&install(&r, &p).unwrap_err()).as_deref(), Some("mods.notAMod"), "{bad_zip}");
        }
        assert!(list(&r).is_empty());
        // Oversized mod.ini inside a zip is bounded to 64 KiB.
        let big = src.join("big-ini.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&big).unwrap());
            z.start_file("mod.ini", zip::write::SimpleFileOptions::default()).unwrap();
            let mut payload = String::from("[mod]\nname = Big\n; ");
            payload.extend(std::iter::repeat_n('a', 128 * 1024));
            z.write_all(payload.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let ini = read_mod_ini(&big, true).unwrap();
        assert_eq!(ini.len(), MAX_MOD_INI_BYTES as usize);
        assert_eq!(game::ini_get(&ini, "mod", "name").as_deref(), Some("Big"));
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn sync_builtin_skips_identical_files_and_updates_changed_ones() {
        let r = root("sync-idempotent");
        let sdk = r.join("sdk");
        let src_mod = sdk.join("mods/TexteHD");
        std::fs::create_dir_all(src_mod.join("sub")).unwrap();
        std::fs::write(src_mod.join("mod.ini"), "[mod]\nname = HD Text\ngame = BEEF, BEBF\n").unwrap();
        std::fs::write(src_mod.join("sub/data.bin"), b"abcdef").unwrap();

        let kits = kit_mod_dirs(&sdk);
        let fr = crate::cartridge::version_of("BEEF").unwrap();
        let mut seen = Vec::new();
        assert!(sync_builtin(&r, &kits, fr, &mut seen).unwrap());

        let dst_mod = r.join("mods/TexteHD");
        assert!(dirs_identical(&src_mod, &dst_mod));

        #[cfg(unix)]
        let inode_before = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(dst_mod.join("sub/data.bin")).unwrap().ino()
        };

        // Second sync with identical files must skip recopying completely.
        assert!(!sync_builtin(&r, &kits, fr, &mut seen).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(dst_mod.join("sub/data.bin")).unwrap().ino(), inode_before);
        }

        // Same size, different content -> detected and recopied.
        std::fs::write(src_mod.join("sub/data.bin"), b"abcxyz").unwrap();
        assert!(!dirs_identical(&src_mod, &dst_mod));
        assert!(!sync_builtin(&r, &kits, fr, &mut seen).unwrap());
        assert_eq!(std::fs::read(dst_mod.join("sub/data.bin")).unwrap(), b"abcxyz");

        // Extra stale file in target -> detected and cleaned up.
        std::fs::write(dst_mod.join("stale.tmp"), b"old").unwrap();
        assert!(!dirs_identical(&src_mod, &dst_mod));
        assert!(!sync_builtin(&r, &kits, fr, &mut seen).unwrap());
        assert!(!dst_mod.join("stale.tmp").exists());
        assert!(dirs_identical(&src_mod, &dst_mod));

        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn sync_builtin_serializes_concurrent_calls() {
        let r = root("sync-concurrent");
        let sdk = r.join("sdk");
        let src_mod = sdk.join("mods/TexteHD");
        std::fs::create_dir_all(&src_mod).unwrap();
        std::fs::write(src_mod.join("mod.ini"), "[mod]\nname = HD Text\ngame = BEEF, BEBF\n").unwrap();
        std::fs::write(src_mod.join("payload.bin"), vec![42u8; 8192]).unwrap();

        let kits = kit_mod_dirs(&sdk);
        let fr = crate::cartridge::version_of("BEEF").unwrap();
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let r = r.clone();
                let kits = kits.clone();
                std::thread::spawn(move || {
                    let mut seen = Vec::new();
                    sync_builtin(&r, &kits, fr, &mut seen).unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert!(dirs_identical(&src_mod, &r.join("mods/TexteHD")));
        assert!(!r.join("mods/.copy-TexteHD").exists());
        assert!(!r.join("mods/.old-TexteHD").exists());
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn ie3_3ds_folder_mods_cross_edition_conflicts_and_order() {
        let eu_codes = ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"];
        for code in eu_codes {
            assert!(fits_ie2(code), "{code} must be recognized");
        }
        assert!(fits_ie2("AXGP, AXGZ, AXBP, AXBZ, AXSP, AXSZ"));

        let ogre = version("AXGP");
        let fire = version("BEEF");
        let ie1 = version("YEEF");
        let g = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        // Cross-edition compatibility across all 6 European 3DS editions (`ie3_eur`), isolated from DS.
        for code in eu_codes {
            let v = version(code);
            assert!(fits_game(&g(&["AXGP"]), v), "AXGP mod must fit {code}");
            assert!(fits_game(&g(&eu_codes), v), "all-EU mod must fit {code}");
            assert!(!fits_game(&g(&[]), v), "empty game= stays IE2-only, not {code}");
            assert!(!fits_game(&g(&["BEEF"]), v), "IE2 mod must not fit {code}");
            assert!(!fits_game(&g(&["YEEF"]), v), "IE1 mod must not fit {code}");
        }
        assert!(!fits_game(&g(&["AXGP"]), fire));
        assert!(!fits_game(&g(&["AXGP"]), ie1));

        let r = root("ie3-folder-e2e");
        let src = r.join("source");

        // Pack A uses hd/textures/ + romfs/ + include/ with single game code AXGP.
        let pack_a = src.join("ie3-hd-pack");
        std::fs::create_dir_all(pack_a.join("hd/textures")).unwrap();
        std::fs::create_dir_all(pack_a.join("romfs")).unwrap();
        std::fs::create_dir_all(pack_a.join("include/data")).unwrap();
        std::fs::write(pack_a.join("mod.ini"), "[mod]\nname = IE3 HD Pack\nversion = 1.0\nauthor = Community\ngame = AXGP\n").unwrap();
        std::fs::write(pack_a.join("hd/textures/0123456789ABCDEF.png"), b"png-a").unwrap();
        std::fs::write(pack_a.join("hd/textures/aaaaaaaaaaaaaaaa.png"), b"png-only-a").unwrap();
        std::fs::write(pack_a.join("romfs/ie3_a.fa"), b"arc-a").unwrap();
        std::fs::write(pack_a.join("include/data/shared.bin"), b"inc-a").unwrap();
        std::fs::write(pack_a.join("readme.txt"), b"ignored").unwrap();

        // Pack B uses native 3DS textures/ + romfs/ + include/ listing all 6 EU editions.
        let pack_b = src.join("ie3-textures-pack");
        std::fs::create_dir_all(pack_b.join("textures")).unwrap();
        std::fs::create_dir_all(pack_b.join("romfs")).unwrap();
        std::fs::create_dir_all(pack_b.join("include/data")).unwrap();
        std::fs::write(
            pack_b.join("mod.ini"),
            "[mod]\nname = IE3 Textures Pack\nversion = 2.0\ngame = AXGP, AXGZ, AXBP, AXBZ, AXSP, AXSZ\n",
        )
        .unwrap();
        std::fs::write(pack_b.join("textures/0123456789abcdef.png"), b"png-b").unwrap();
        std::fs::write(pack_b.join("textures/bbbbbbbbbbbbbbbb.png"), b"png-only-b").unwrap();
        std::fs::write(pack_b.join("romfs/ie3_a.fa"), b"arc-b").unwrap();
        std::fs::write(pack_b.join("include/data/shared.bin"), b"inc-b").unwrap();

        // A DS mod installed alongside must be rejected when targeting IE3 3DS.
        let ds_mod = src.join("ds-only");
        std::fs::create_dir_all(&ds_mod).unwrap();
        std::fs::write(ds_mod.join("mod.ini"), "[mod]\nname = DS Only\ngame = BEEF\n").unwrap();
        assert_eq!(code_of(&install_for(&r, ogre, &ds_mod).unwrap_err()).as_deref(), Some("mods.otherGame"));

        // Install both IE3 3DS folder mods; existing [video] settings in ie3ogre.ini must survive.
        std::fs::write(r.join("ie3ogre.ini"), "[video]\nresolution_3d = 2\n").unwrap();
        let inst_a = install_for(&r, ogre, &pack_a).unwrap();
        let inst_b = install_for(&r, ogre, &pack_b).unwrap();
        assert_eq!((inst_a.id.as_str(), inst_a.replaced), ("ie3-hd-pack", false));
        assert_eq!((inst_b.id.as_str(), inst_b.replaced), ("ie3-textures-pack", false));

        // replaced() covers hd/textures/, textures/ (normalized to hd/textures/), romfs/, and include/.
        assert_eq!(
            replaced(&r.join("mods/ie3-textures-pack"), false).into_iter().collect::<Vec<_>>(),
            ["hd/textures/0123456789abcdef.png", "hd/textures/bbbbbbbbbbbbbbbb.png", "include/data/shared.bin", "romfs/ie3_a.fa"]
        );

        // Enable both on AXGP: [mods] enabled is written to ie3ogre.ini in enable order.
        set_enabled_for(&r, ogre, "ie3-hd-pack", true).unwrap();
        set_enabled_for(&r, ogre, "ie3-textures-pack", true).unwrap();
        let ogre_ini = std::fs::read_to_string(r.join("ie3ogre.ini")).unwrap();
        assert_eq!(game::ini_get(&ogre_ini, "video", "resolution_3d").as_deref(), Some("2"));
        assert_eq!(game::ini_get(&ogre_ini, "mods", "enabled").as_deref(), Some("ie3-hd-pack,ie3-textures-pack"));

        // Cross-layout hd/textures/ vs textures/ conflict plus romfs/ and include/ conflicts detected.
        let list_ogre = list_for(&r, ogre);
        let a = list_ogre.iter().find(|m| m.id == "ie3-hd-pack").unwrap();
        let b = list_ogre.iter().find(|m| m.id == "ie3-textures-pack").unwrap();
        assert_eq!(
            a.conflicts,
            [Conflict {
                id: "ie3-textures-pack".into(),
                name: "IE3 Textures Pack".into(),
                files: vec!["hd/textures/0123456789abcdef.png".into(), "include/data/shared.bin".into(), "romfs/ie3_a.fa".into()],
                count: 3,
                wins: false,
            }]
        );
        assert!(b.conflicts[0].wins);

        // Reorder so ie3-hd-pack comes later and wins.
        move_enabled_for(&r, ogre, "ie3-textures-pack", -1).unwrap();
        assert_eq!(enabled_of(&r, "AXGP"), ["ie3-textures-pack", "ie3-hd-pack"]);
        let list_after = list_for(&r, ogre);
        assert!(list_after.iter().find(|m| m.id == "ie3-hd-pack").unwrap().conflicts[0].wins);
        assert!(!list_after.iter().find(|m| m.id == "ie3-textures-pack").unwrap().conflicts[0].wins);

        // Other EU 3DS editions see both installed mods while keeping independent INI enabled lists.
        for code in ["AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"] {
            let other = version(code);
            let other_list = list_for(&r, other);
            assert_eq!(other_list.len(), 2, "{code} must list both EU 3DS mods");
            assert!(other_list.iter().all(|m| !m.enabled), "{code} starts with mods disabled");
        }
        set_enabled_for(&r, version("AXBZ"), "ie3-hd-pack", true).unwrap();
        assert_eq!(enabled_of(&r, "AXBZ"), ["ie3-hd-pack"]);
        assert_eq!(enabled_of(&r, "AXGP"), ["ie3-textures-pack", "ie3-hd-pack"]);

        // Disable, uninstall, list_deleted, and restore for AXGP.
        set_enabled_for(&r, ogre, "ie3-textures-pack", false).unwrap();
        assert_eq!(enabled_of(&r, "AXGP"), ["ie3-hd-pack"]);
        uninstall_for(&r, ogre, "ie3-hd-pack").unwrap();
        assert!(enabled_of(&r, "AXGP").is_empty());
        assert_eq!(list_deleted_for(&r, ogre).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["ie3-hd-pack"]);
        assert!(list_deleted_for(&r, fire).is_empty(), "3DS deleted mod must not appear under IE2");
        assert_eq!(restore_for(&r, ogre, "ie3-hd-pack").unwrap(), "ie3-hd-pack");
        assert!(!list_for(&r, ogre).iter().find(|m| m.id == "ie3-hd-pack").unwrap().enabled);

        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn ie3_3ds_zip_mod_unpacks_to_folder_and_blocks_traversal() {
        let r = root("ie3-zip-e2e");
        let src = r.join("source");
        std::fs::create_dir_all(&src).unwrap();
        let ogre = version("AXGP");

        // Build a .zip mod with a wrapper folder and __MACOSX junk.
        let zip_path = src.join("ie3-hd-zip.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            for (name, data) in [
                ("pack/mod.ini", "[mod]\nname = IE3 Zip HD\nversion = 1.0\ngame = AXGP\n"),
                ("pack/hd/textures/0123456789abcdef.png", "png-v1"),
                ("__MACOSX/pack/._mod.ini", "junk"),
            ] {
                z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }

        // On 3DS, installing a .zip unpacks cleanly into a folder so ie-recomp-engine-3ds can load it.
        let installed = install_for(&r, ogre, &zip_path).unwrap();
        assert_eq!(installed.id, "ie3-hd-zip");
        assert!(!installed.replaced);
        assert!(r.join("mods/ie3-hd-zip").is_dir());
        assert!(r.join("mods/ie3-hd-zip/mod.ini").is_file());
        assert_eq!(std::fs::read(r.join("mods/ie3-hd-zip/hd/textures/0123456789abcdef.png")).unwrap(), b"png-v1");
        assert!(!r.join("mods/ie3-hd-zip/__MACOSX").exists());

        set_enabled_for(&r, ogre, "ie3-hd-zip", true).unwrap();
        assert_eq!(enabled_of(&r, "AXGP"), ["ie3-hd-zip"]);

        // Upgrading via a newer .zip replaces the folder and keeps it enabled in ie3ogre.ini.
        let zip_v2 = src.join("ie3-hd-zip-1.1.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_v2).unwrap());
            for (name, data) in [
                ("mod.ini", "[mod]\nname = IE3 Zip HD\nversion = 1.1\ngame = AXGP\n"),
                ("textures/0123456789abcdef.png", "png-v2"),
            ] {
                z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        let upgraded = install_for(&r, ogre, &zip_v2).unwrap();
        assert_eq!((upgraded.id.as_str(), upgraded.replaced), ("ie3-hd-zip-1.1", true));
        assert!(r.join("mods/ie3-hd-zip-1.1/textures/0123456789abcdef.png").is_file());
        assert_eq!(enabled_of(&r, "AXGP"), ["ie3-hd-zip-1.1"]);

        // Path traversal inside a 3DS .zip must be rejected cleanly with no leftover .copy dir.
        let evil = src.join("evil-pack.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&evil).unwrap());
            for (name, data) in [
                ("mod.ini", "[mod]\nname = Evil\nversion = 1.0\ngame = AXGP\n"),
                ("../escape.png", "bad"),
            ] {
                z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        assert_eq!(code_of(&install_for(&r, ogre, &evil).unwrap_err()).as_deref(), Some("mods.copyFailed"));
        assert!(!r.join("mods/.copy").exists());
        assert!(!r.join("mods/evil-pack").exists());
        assert!(!r.join("mods/escape.png").exists());

        std::fs::remove_dir_all(&r).unwrap();
    }
}
