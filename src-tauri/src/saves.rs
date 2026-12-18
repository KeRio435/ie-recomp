//! IE2 saves: the same summary as the C++ port (`runtime/src/savedata.cpp`, `read_ie2`), read
//! directly by the launcher (roadmap 2.3.e-4).
//!
//! Format (no game data here, only where the fields are):
//!   0x00  CRC32 of bytes 4..0x3F, then "INAZUMA2_" and the game code (at 0x14: BEEF for
//!         Tempête de Feu, BEBF for Tempête de Glace, other letters at the end for the other
//!         regions). Every version and region has the same save format and game data: the
//!         launcher lists every IE2 save under both versions, and the interface tags those made
//!         by another cartridge.
//!   0x40  CRC32 of bytes 0x44..0xBF, then at 0x50: play time in frames (u32),
//!         chapter, level, ?, roster size; player name at 0x5C (Shift-JIS), team at 0x74
//! Chapter: 1 to 10 as is; beyond that, the story is finished (the game shows 10 and a bolt).
//!
//! Inazuma Eleven 1 keeps this layout ("INAZUMA_11_EU" at 4, YEEF at 0x14; the engine's
//! `read_save_data`, checked on a YEEF save): its saves are listed only under IE1, IE2's only
//! under IE2.

use crate::error::fail;
use serde::Serialize;
use std::path::Path;

pub const SAVE_SIZE: usize = 0x10000;
const MAX_IMPORT_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// An IE2 save.
    pub valid: bool,
    /// Valid, but the game was never saved.
    pub empty: bool,
    /// Valid, but unreadable (wrong checksum).
    pub unknown: bool,
    /// The game code of the version that made it (`BEEF`, `BEBF`).
    pub code: String,
    pub play_frames: u32,
    pub chapter: u8,
    pub finished: bool,
    pub level: u8,
    pub members: u8,
    pub player: String,
    pub team: String,
}

fn u32le(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// European IE1/IE2 1-byte letters (`0xA1`–`0xDF`, matching `config/ie2fr/charset.tsv` and
/// `NTR_CHARSET_HIGH`). Slot `0xB0` has no glyph in `FONT12` (`None`).
const EU_CHARSET_HIGH: [Option<char>; 63] = [
    Some('Ù'), Some('Ú'), Some('Û'), Some('Ü'), Some('¿'), Some('Í'), Some('Ï'), Some('Ð'), // A1..A8
    Some('Ñ'), Some('Ò'), Some('Ó'), Some('Ô'), Some('Õ'), Some('Ö'), Some('Ø'), None,      // A9..B0
    Some('à'), Some('á'), Some('â'), Some('ã'), Some('ä'), Some('œ'), Some('æ'), Some('ç'), // B1..B8
    Some('è'), Some('é'), Some('ê'), Some('ë'), Some('ì'), Some('í'), Some('î'), Some('ï'), // B9..C0
    Some('ð'), Some('ñ'), Some('ò'), Some('ó'), Some('ô'), Some('õ'), Some('ö'), Some('„'), // C1..C8
    Some('ù'), Some('ú'), Some('û'), Some('ü'), Some('ý'), Some('€'), Some('ÿ'), Some('À'), // C9..D0
    Some('Á'), Some('Â'), Some('Ã'), Some('Ä'), Some('Œ'), Some('Æ'), Some('Ç'), Some('È'), // D1..D8
    Some('É'), Some('Ê'), Some('Ë'), Some('Ì'), Some('Î'), Some('Ý'), Some('¡'),            // D9..DF
];

fn normalize_fullwidth(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Returns true for European DS game codes (`YEEF`/`YEEP`/`YEEI`/`YEES`/`YEED`,
/// `BEEF`/`BEBF`/`BEEP`/`BEBP`/`BEES`/`BEBS`/`BEEI`/`BEBI`/`BEED`/`BEBD`, etc.),
/// where bytes `0xA1`–`0xDF` encode Latin accented letters instead of half-width katakana.
pub(crate) fn is_european_code(code: &str) -> bool {
    matches!(
        code.as_bytes().get(3),
        Some(b'F' | b'P' | b'I' | b'S' | b'D' | b'H' | b'X' | b'Y' | b'Z')
    )
}

/// Pure Shift-JIS decoding (used for Japanese saves); full-width letters and digits become ASCII.
pub(crate) fn from_sjis(raw: &[u8]) -> String {
    let len = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&raw[..len]);
    normalize_fullwidth(&text)
}

/// Decodes a European DS save string: ASCII, 1-byte `0xA1`–`0xDF` European letters
/// (`EU_CHARSET_HIGH`), and 2-byte Shift-JIS sequences (e.g. full-width ASCII letters).
fn from_eu_text(raw: &[u8]) -> String {
    let bytes = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else if (0xA1..=0xDF).contains(&b) {
            if let Some(ch) = EU_CHARSET_HIGH[(b - 0xA1) as usize] {
                out.push(ch);
            }
            i += 1;
        } else if matches!(b, 0x81..=0x9F | 0xE0..=0xFC) && i + 1 < bytes.len() {
            let (chunk, _, _) = encoding_rs::SHIFT_JIS.decode(&bytes[i..i + 2]);
            out.push_str(&chunk);
            i += 2;
        } else {
            let (chunk, _, _) = encoding_rs::SHIFT_JIS.decode(&bytes[i..i + 1]);
            out.push_str(&chunk);
            i += 1;
        }
    }
    normalize_fullwidth(&out)
}

/// Decodes a player or team name from a save file according to its cartridge game code.
pub(crate) fn from_save_text(raw: &[u8], code: &str) -> String {
    if is_european_code(code) {
        from_eu_text(raw)
    } else {
        from_sjis(raw)
    }
}

const SAVE_VERSION: u32 = 0x1915_0A04;
const SUMMARY_OFFSET: usize = 0x40;
const SUMMARY_SIZE: usize = 0x80;
/// Japanese IE1 (2008, YEEJ, magic `INAZUMA_ELEVEN\0`) stores three 0x5540-byte save slots at
/// 0x0040, 0x5580, and 0xAAC0 (`0x40 + 3 * 0x5540 == 0x10000`) with active flags at `0x24..0x27`.
const YEEJ_SLOTS: usize = 3;
const YEEJ_SLOT_STRIDE: usize = 0x5540;
const YEEJ_SAVE_COUNT: usize = 0x54;
const YEEJ_TEAM_LEN: usize = 32;
const EU_TEAM_LEN: usize = 16;

fn populate_summary(s: &mut Summary, block: &[u8], team_len: usize) {
    s.empty = false;
    s.unknown = false;
    s.play_frames = u32le(block, 0x10);
    s.chapter = block[0x14].min(10);
    s.finished = block[0x14] > 10;
    s.level = block[0x15];
    s.members = block[0x17];
    s.player = from_save_text(&block[0x1C..0x1C + 24], &s.code);
    s.team = from_save_text(&block[0x34..0x34 + team_len], &s.code);
}

pub fn read(data: &[u8]) -> Summary {
    let mut s = Summary { empty: true, ..Default::default() };
    if data.len() < SAVE_SIZE {
        return s;
    }
    let is_yeej = &data[4..19] == b"INAZUMA_ELEVEN\0";
    let is_ie1_eu = &data[4..14] == b"INAZUMA_11";
    let is_ie2 = &data[4..13] == b"INAZUMA2_";
    if !(is_ie2 || is_ie1_eu || is_yeej) {
        return s;
    }
    s.valid = true;
    s.code = String::from_utf8_lossy(&data[0x14..0x18]).into_owned();
    let has_real_header = u32le(data, 0x18) == SAVE_VERSION && u32le(data, 0x1C) == SUMMARY_OFFSET as u32;

    if is_yeej {
        let any_flag = data[0x24..0x24 + YEEJ_SLOTS].iter().any(|&f| f != 0);
        if has_real_header && !any_flag {
            return s; // formatted header with all three slots empty or deleted
        }
        let mut best: Option<((u32, u32), &[u8])> = None;
        let mut saw_bad = false;
        for slot in 0..YEEJ_SLOTS {
            if (has_real_header || any_flag) && data[0x24 + slot] == 0 {
                continue;
            }
            let off = SUMMARY_OFFSET + slot * YEEJ_SLOT_STRIDE;
            let block = &data[off..off + SUMMARY_SIZE];
            if block.iter().all(|&b| b == 0xFF) {
                continue;
            }
            if u32le(block, 0) != crc32fast::hash(&block[4..]) {
                saw_bad = true;
                continue;
            }
            let rank = (u32le(block, YEEJ_SAVE_COUNT), u32le(block, 0x10));
            if best.is_none_or(|(prev, _)| rank > prev) {
                best = Some((rank, block));
            }
        }
        if let Some((_, block)) = best {
            populate_summary(&mut s, block, YEEJ_TEAM_LEN);
        } else if saw_bad {
            s.unknown = true;
        }
        return s;
    }

    if has_real_header && data[0x24] == 0 {
        return s; // never saved or deleted in-game
    }
    let block = &data[SUMMARY_OFFSET..SUMMARY_OFFSET + SUMMARY_SIZE];
    if block.iter().all(|&b| b == 0xFF) {
        return s; // never saved
    }
    if u32le(block, 0) != crc32fast::hash(&block[4..]) {
        s.unknown = true;
        return s;
    }
    populate_summary(&mut s, block, EU_TEAM_LEN);
    s
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFile {
    /// The file name, used as the identifier.
    pub id: String,
    /// Date of the last change, in milliseconds since 1970.
    pub modified: u64,
    /// The name given by the player and the copy number (beside it, in `<name>-<n>.label.json`).
    #[serde(flatten)]
    pub label: Label,
    #[serde(flatten)]
    pub summary: Summary,
    /// Permanent origin marks (decision 0011: modified / imported, in `<name>-<n>.marks.json`).
    pub marks: Marks,
    /// Unlocked achievement identifiers read from a 3DS edition's `achievements.json` (absent for DS).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlocked_achievements: Vec<String>,
}

/// Permanent origin marks of a save (decision 0011): once marked `modified` (save editor or
/// mods) or `imported` (brought in from outside), the mark never goes away and follows every
/// copy made from that save. Kept in `<name>-<n>.marks.json`, separate from `.sav` (raw chip
/// image, decision 0004) and `.label.json` (checked strictly by `ie-save`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marks {
    #[serde(default)]
    pub modified: bool,
    #[serde(default)]
    pub imported: bool,
}

impl Marks {
    pub fn is_empty(self) -> bool {
        !self.modified && !self.imported
    }

    /// Monotonic union: once a mark is set, it is never cleared.
    pub fn merge(self, other: Marks) -> Marks {
        Marks { modified: self.modified || other.modified, imported: self.imported || other.imported }
    }
}

/// What the save is called on screen. Without a name, the launcher shows "PLAYER · Chapter N";
/// `copy` adds "(Copy)", "(Copy 2)"… Kept next to the .sav, never inside: the game overwrites the
/// .sav at each save and its checksum must stay right.
#[derive(Debug, Default, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<u32>,
}

fn label_of(path: &Path) -> std::path::PathBuf {
    path.with_extension("label.json")
}

fn read_label(path: &Path) -> Label {
    std::fs::read_to_string(label_of(path)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_label(path: &Path, l: &Label) -> Result<(), String> {
    let file = label_of(path);
    if *l == Label::default() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    std::fs::write(&file, serde_json::to_string_pretty(l).unwrap()).map_err(|e| fail("saves.labelFailed").detail(e).into())
}

pub fn marks_of(path: &Path) -> std::path::PathBuf {
    path.with_extension("marks.json")
}

pub fn read_marks(path: &Path) -> Marks {
    std::fs::read_to_string(marks_of(path)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Persists save marks monotonically: existing true flags are never cleared (decision 0011).
pub fn write_marks(path: &Path, marks: Marks) -> Result<Marks, String> {
    let merged = read_marks(path).merge(marks);
    if merged.is_empty() {
        return Ok(merged);
    }
    std::fs::write(marks_of(path), serde_json::to_string_pretty(&merged).unwrap())
        .map_err(|e| fail("saves.marksFailed").detail(e))?;
    Ok(merged)
}

/// Permanently marks a save as modified (save editor, mods; decision 0011).
pub fn mark_modified(path: &Path) -> Result<Marks, String> {
    write_marks(path, Marks { modified: true, imported: false })
}

/// Permanently marks a save as imported from outside (decision 0011).
pub fn mark_imported(path: &Path) -> Result<Marks, String> {
    write_marks(path, Marks { modified: false, imported: true })
}

/// Latest modification time (ms since 1970) among regular files in `dir` (recursively); None if empty.
fn folder_modified(dir: &Path) -> Option<u64> {
    let mut latest: Option<u64> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                let m = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
                latest = Some(latest.map_or(m, |prev| prev.max(m)));
            }
        }
    }
    latest
}

const MAX_ACHIEVEMENTS_BYTES: u64 = 256 * 1024;

#[derive(serde::Deserialize)]
struct AchievementsStateEntry {
    id: String,
    #[serde(default)]
    unlocked: bool,
}

#[derive(serde::Deserialize)]
struct AchievementsStateFile {
    #[serde(default)]
    achievements: Vec<AchievementsStateEntry>,
}

/// Reads unlocked achievement IDs from a 3DS edition's `saves/<stem>/achievements.json`.
/// Missing, symlinked, oversized, or malformed files return an empty list without failing.
fn read_3ds_achievements(folder: &Path) -> Vec<String> {
    let path = folder.join("achievements.json");
    let Ok(meta) = std::fs::symlink_metadata(&path) else { return Vec::new() };
    if !meta.file_type().is_file() || meta.len() > MAX_ACHIEVEMENTS_BYTES {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new() };
    let Ok(parsed) = serde_json::from_str::<AchievementsStateFile>(&text) else { return Vec::new() };
    let mut unlocked = Vec::new();
    for entry in parsed.achievements {
        if entry.unlocked && !entry.id.is_empty() && !unlocked.contains(&entry.id) {
            unlocked.push(entry.id);
        }
    }
    unlocked
}

/// The saves of a version (its game code): those of every version with the same save layout
/// (`Version::saves`), or a single summary entry when a 3DS version's save folder has files.
pub fn list_for(dir: &Path, code: &str) -> Vec<SaveFile> {
    if let Some(v) = crate::cartridge::version_of(code).filter(|v| v.is_3ds()) {
        let folder = dir.join(v.stem);
        let Some(modified) = folder_modified(&folder) else { return Vec::new() };
        let unlocked_achievements = read_3ds_achievements(&folder);
        return vec![SaveFile {
            id: v.stem.to_string(),
            modified,
            label: read_label(&folder),
            marks: read_marks(&folder),
            unlocked_achievements,
            summary: Summary {
                valid: true,
                empty: false,
                unknown: false,
                code: v.code.to_string(),
                player: v.title.to_string(),
                ..Default::default()
            },
        }];
    }
    // A Fire Storm save plays in Blizzard and the reverse (checked: a BEEF save continues its
    // story in the Blizzard game), and the European cartridges share their layout, so a save
    // only has to be of the same game (IE2 or IE1) and not Japanese for a European cartridge.
    let Some(group) = crate::cartridge::version_of_save(code).map(|v| v.saves) else { return Vec::new() };
    list(dir).into_iter().filter(|s| crate::cartridge::version_of_save(&s.summary.code).is_some_and(|v| v.saves == group)).collect()
}

/// The `.sav` saves of a folder (unreadable files or those of another game are ignored).
pub fn list(dir: &Path) -> Vec<SaveFile> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<SaveFile> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("sav")))
        .filter_map(|e| {
            let ft = e.file_type().ok()?;
            if !ft.is_file() {
                return None;
            }
            let meta = e.metadata().ok()?;
            if meta.len() < SAVE_SIZE as u64 || meta.len() > MAX_IMPORT_BYTES {
                return None;
            }
            let data = std::fs::read(e.path()).ok()?;
            let summary = read(&data);
            if !summary.valid || summary.empty {
                return None;
            }
            let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
            Some(SaveFile {
                id: e.file_name().to_string_lossy().into_owned(),
                modified,
                label: read_label(&e.path()),
                summary,
                marks: read_marks(&e.path()),
                unlocked_achievements: Vec::new(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

// ---------- managing the files: same rules as the old launcher (launcher/saves.cpp) ----------
// Each save is called "<name>-<n>.sav": the name in lowercase ASCII (letters and digits), n the
// first free number. Its achievements are in "<name>-<n>.achievements.json", beside it: they
// follow the save when it is copied. A deleted save goes to saves/deleted/ (it can be put back
// by hand): nothing is erased for good.

/// The file name made from a name ("Mark" → "mark"), empty if nothing is left.
pub fn file_name_for(name: &str) -> String {
    name.chars()
        .filter_map(|c| {
            let c = match c {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
                'ç' | 'Ç' => 'c',
                'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
                'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
                'ñ' | 'Ñ' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
                'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
                'ý' | 'ÿ' | 'Ý' => 'y',
                c => c,
            };
            c.is_ascii_alphanumeric().then(|| c.to_ascii_lowercase())
        })
        .collect()
}

/// "mark-2" → "mark"; a name without a number stays as is.
fn base_of(stem: &str) -> &str {
    match stem.rsplit_once('-') {
        Some((b, n)) if !b.is_empty() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => b,
        _ => stem,
    }
}

/// "<base>-<n>.sav" with the first free n in the folder.
pub fn free_name(dir: &Path, base: &str) -> String {
    let base = if base.is_empty() { "save" } else { base };
    (1..).map(|n| format!("{base}-{n}.sav")).find(|f| !dir.join(f).exists()).unwrap()
}

fn achievements_of(path: &Path) -> std::path::PathBuf {
    path.with_extension("achievements.json")
}

/// A plain file name in `saves/` (no empty string, leading dot, path separators, or `..` segments).
pub fn valid_name(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\']) && !id.contains("..")
}

/// A plain non-symlink file canonically located directly inside `dir` (no path, no "..").
fn checked(dir: &Path, id: &str) -> Result<std::path::PathBuf, String> {
    if !valid_name(id) {
        return Err(fail("saves.notASave").with("id", id).into());
    }
    let path = dir.join(id);
    if path.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(true) || !path.is_file() {
        return Err(fail("saves.notASave").with("id", id).into());
    }
    let canon_dir = std::fs::canonicalize(dir).map_err(|_| fail("saves.notASave").with("id", id))?;
    let canon_path = std::fs::canonicalize(&path).map_err(|_| fail("saves.notASave").with("id", id))?;
    if canon_path.parent() != Some(canon_dir.as_path()) {
        return Err(fail("saves.notASave").with("id", id).into());
    }
    Ok(path)
}

/// Copies a save (and its achievements and permanent marks) under a new free name; returns that name.
fn copy_in(dir: &Path, from: &Path, base: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = free_name(dir, base);
    let to = dir.join(&name);
    std::fs::copy(from, &to).map_err(|e| fail("saves.copyFailed").detail(e))?;
    copy_sidecars(from, &to);
    Ok(name)
}

/// Writes normalized save bytes (and copies adjacent achievements/marks) under a new free name.
fn write_in(dir: &Path, from: &Path, bytes: &[u8], base: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = free_name(dir, base);
    let to = dir.join(&name);
    std::fs::write(&to, bytes).map_err(|e| fail("saves.copyFailed").detail(e))?;
    copy_sidecars(from, &to);
    Ok(name)
}

fn copy_sidecars(from: &Path, to: &Path) {
    let ach = achievements_of(from);
    if ach.is_file() {
        let _ = std::fs::copy(&ach, achievements_of(to));
    }
    let marks = read_marks(from);
    if !marks.is_empty() {
        let _ = write_marks(to, marks);
    }
}

/// Returns true when trailing bytes past the 64 KiB DS EEPROM chip image are safe to strip
/// (flashcard 0x00/0xFF padding or DeSmuME's `.dsv` savedata footer).
fn has_strippable_trailer(data: &[u8]) -> bool {
    if data.len() <= SAVE_SIZE {
        return false;
    }
    let tail = &data[SAVE_SIZE..];
    tail.iter().all(|&b| b == 0xFF || b == 0x00) || tail.starts_with(b"|<--Snip")
}

/// Imports a save chosen by the player and permanently marks it as imported (decision 0011).
/// Refuses non-saves, empty/never-saved chips, damaged checksums, and (when `expected_code` is
/// given) saves belonging to a different game or save layout (e.g. EU IE1 vs JP IE1, or IE1 vs IE2).
pub fn import_for(dir: &Path, from: &Path, expected_code: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(from).map_err(|e| fail("fs.readFailed").with("path", from.display()).detail(e))?;
    if !meta.is_file() || meta.len() > MAX_IMPORT_BYTES {
        return Err(fail("saves.notIe2").into());
    }
    let data = std::fs::read(from).map_err(|e| fail("fs.readFailed").with("path", from.display()).detail(e))?;
    let s = read(&data);
    if !s.valid {
        return Err(fail("saves.notIe2").into());
    }
    let Some(imported_v) = crate::cartridge::version_of_save(&s.code) else {
        return Err(fail("saves.notIe2").into());
    };
    if s.unknown {
        return Err(fail("saves.corrupt").into());
    }
    if s.empty {
        return Err(fail("saves.empty").into());
    }
    if let Some(expected) = expected_code {
        if let Some(cur_v) = crate::cartridge::version_of_save(expected) {
            if imported_v.saves != cur_v.saves {
                return Err(fail("saves.otherGame")
                    .with("game", imported_v.title)
                    .with("region", imported_v.region)
                    .with("code", &s.code)
                    .into());
            }
        }
    }
    let stem = from.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let base = Some(file_name_for(&s.player)).filter(|b| !b.is_empty()).unwrap_or_else(|| file_name_for(base_of(&stem)));
    let name = if has_strippable_trailer(&data) {
        write_in(dir, from, &data[..SAVE_SIZE], &base)?
    } else {
        copy_in(dir, from, &base)?
    };
    mark_imported(&dir.join(&name))?;
    Ok(name)
}

/// Imports a save of any supported game and permanently marks it as imported (decision 0011).
pub fn import(dir: &Path, from: &Path) -> Result<String, String> {
    import_for(dir, from, None)
}

/// A copy of the save, under the first free number ("mark-1" → "mark-2").
/// It keeps the original's name with the first free copy number among the saves with the same
/// name: the copy of a copy becomes "(Copy 2)", not "(Copy) (Copy)".
pub fn duplicate(dir: &Path, id: &str) -> Result<String, String> {
    let from = checked(dir, id)?;
    let stem = from.file_stem().unwrap().to_string_lossy().into_owned();
    let label = read_label(&from);
    // Without a given name, the saves of the same player count.
    let key = |f: &SaveFile| match &f.label.name {
        Some(n) => format!("name:{n}"),
        None => format!("player:{}", f.summary.player),
    };
    let all = list(dir);
    let mine = all.iter().find(|f| f.id == id).map(key).unwrap_or_default();
    let used: Vec<u32> = all.iter().filter(|f| key(f) == mine).filter_map(|f| f.label.copy).collect();
    let copy = (1..).find(|n| !used.contains(n)).unwrap();
    let name = copy_in(dir, &from, &file_name_for(base_of(&stem)))?;
    write_label(&dir.join(&name), &Label { name: label.name, copy: Some(copy) })?;
    Ok(name)
}

/// Names the save; an empty name restores the original name. It is no longer a "copy".
pub fn rename(dir: &Path, id: &str, name: &str) -> Result<(), String> {
    let path = checked(dir, id)?;
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    write_label(&path, &Label { name: (!name.is_empty()).then_some(name), copy: None })
}

/// Copies the save where the player chose (`.sav` only; rejects traversal, symlinks, and directories).
pub fn export(dir: &Path, id: &str, to: &Path) -> Result<(), String> {
    let from = checked(dir, id)?;
    if to.as_os_str().is_empty()
        || to.components().any(|c| matches!(c, std::path::Component::ParentDir))
        || !to.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("sav"))
        || to.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink() || m.is_dir())
    {
        return Err(fail("saves.exportFailed").with("path", to.display()).detail("invalid export path").into());
    }
    std::fs::copy(&from, to).map(|_| ()).map_err(|e| fail("saves.exportFailed").with("path", to.display()).detail(e).into())
}

/// Sets the save (and its achievements) aside in saves/deleted/.
pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    let from = checked(dir, id)?;
    let bin = dir.join("deleted");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let stem = from.file_stem().unwrap().to_string_lossy().into_owned();
    let name = (0..).map(|n| if n == 0 { format!("{stem}.sav") } else { format!("{stem}.{n}.sav") }).find(|f| !bin.join(f).exists()).unwrap();
    let to = bin.join(&name);
    std::fs::rename(&from, &to).map_err(|e| fail("saves.deleteFailed").with("id", id).detail(e))?;
    for (side, dest) in [
        (achievements_of(&from), achievements_of(&to)),
        (label_of(&from), label_of(&to)),
        (marks_of(&from), marks_of(&to)),
    ] {
        if side.is_file() {
            let _ = std::fs::rename(&side, &dest);
        }
    }
    Ok(())
}

/// The saves set aside in `deleted/` of a version's game (as `list_for`), most recent first.
pub fn list_deleted(dir: &Path, code: &str) -> Vec<SaveFile> {
    if crate::cartridge::version_of(code).is_some_and(|v| v.is_3ds()) {
        return Vec::new();
    }
    list_for(&dir.join("deleted"), code)
}

/// "mark-1.2" (the second "mark-1" set aside) → "mark-1"; a stem without such a number stays as is.
fn original_stem(stem: &str) -> &str {
    match stem.rsplit_once('.') {
        Some((b, n)) if !b.is_empty() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => b,
        _ => stem,
    }
}

/// Puts a save set aside by `remove` back in the folder, with its name, achievements and permanent
/// marks: under its first name when it is free, else under a new free one (an existing save is
/// never replaced). Returns its name in the folder.
pub fn restore(dir: &Path, id: &str) -> Result<String, String> {
    let bin = dir.join("deleted");
    let from = checked(&bin, id).map_err(|_| fail("saves.notDeleted").with("id", id))?;
    let stem = from.file_stem().unwrap().to_string_lossy().into_owned();
    let first = format!("{}.sav", original_stem(&stem));
    let name = if dir.join(&first).exists() { free_name(dir, base_of(original_stem(&stem))) } else { first };
    let to = dir.join(&name);
    std::fs::rename(&from, &to).map_err(|e| fail("saves.restoreFailed").with("id", id).detail(e))?;
    for (side, back) in [(achievements_of(&from), achievements_of(&to)), (label_of(&from), label_of(&to)), (marks_of(&from), marks_of(&to))] {
        if side.is_file() && !back.exists() {
            let _ = std::fs::rename(&side, &back);
        }
    }
    Ok(name)
}

/// A made-up IE2 save, for the other modules' tests.
#[cfg(test)]
pub fn tests_save() -> Vec<u8> {
    tests::save(Some(4), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::code_of;

    /// A save made by the test: only the format, like `test_ie2_save_info.py`.
    pub(crate) fn save(chapter: Option<u8>, good_crc: bool) -> Vec<u8> {
        let mut d = vec![0xFFu8; SAVE_SIZE];
        d[4..0x40].fill(0);
        d[4..0x18].copy_from_slice(b"INAZUMA2_12_EU\0\0BEEF");
        let c = crc32fast::hash(&d[4..0x40]);
        d[0..4].copy_from_slice(&c.to_le_bytes());
        let Some(chapter) = chapter else { return d };
        d[0x40..0xC0].fill(0);
        d[0x50..0x54].copy_from_slice(&266_922u32.to_le_bytes());
        d[0x54..0x58].copy_from_slice(&[chapter, 7, 1, 9]);
        // "MARK" in full-width letters (Shift-JIS), as the game writes them.
        d[0x5C..0x64].copy_from_slice(&[0x82, 0x6C, 0x82, 0x60, 0x82, 0x71, 0x82, 0x6A]);
        d[0x74..0x7A].copy_from_slice(b"Raimon");
        let c = crc32fast::hash(&d[0x44..0xC0]) ^ if good_crc { 0 } else { 1 };
        d[0x40..0x44].copy_from_slice(&c.to_le_bytes());
        d
    }

    #[test]
    fn summary() {
        let s = read(&save(Some(5), true));
        assert!(s.valid && !s.empty && !s.unknown);
        assert_eq!((s.chapter, s.level, s.members, s.play_frames), (5, 7, 9, 266_922));
        assert_eq!((s.player.as_str(), s.team.as_str()), ("MARK", "Raimon"));
        assert!(!s.finished);
    }

    #[test]
    fn story_finished() {
        let s = read(&save(Some(11), true));
        assert_eq!((s.chapter, s.finished), (10, true));
        assert_eq!(read(&save(Some(10), true)).finished, false);
    }

    #[test]
    fn never_saved() {
        let s = read(&save(None, true));
        assert!(s.valid && s.empty);
    }

    #[test]
    fn bad_checksum() {
        let s = read(&save(Some(3), false));
        assert!(s.valid && s.unknown && s.empty);
        assert_eq!(s.chapter, 0);
    }

    #[test]
    fn other_file() {
        assert!(!read(&[0u8; 100]).valid);
        assert!(!read(&vec![0u8; SAVE_SIZE]).valid);
    }

    #[test]
    fn folder() {
        let dir = std::env::temp_dir().join(format!("ie2-saves-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.sav"), save(Some(3), true)).unwrap();
        std::fs::write(dir.join("empty.sav"), save(None, true)).unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        let l = list(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].id.as_str(), l[0].summary.chapter), ("a.sav", 3));
    }

    /// Both versions list every IE2 save, by the game code inside them.
    #[test]
    fn folder_per_version() {
        let dir = std::env::temp_dir().join(format!("ie2-saves-ice-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ice = save(Some(5), true);
        ice[0x14..0x18].copy_from_slice(b"BEBF");
        std::fs::write(dir.join("ie2blizzard.sav"), ice).unwrap();
        std::fs::write(dir.join("ie2firestorm.sav"), save(Some(3), true)).unwrap();
        let mut spanish_ice = tests_save();
        spanish_ice[0x14..0x18].copy_from_slice(b"BEBS");
        std::fs::write(dir.join("es.sav"), &spanish_ice).unwrap();
        let (fire, ice) = (list_for(&dir, "BEEF"), list_for(&dir, "BEBF"));
        let mut other_game = tests_save();
        other_game[0x14..0x18].copy_from_slice(b"BOEJ");
        std::fs::write(dir.join("ie3.sav"), &other_game).unwrap();
        // An IE1 save: the same layout, its own magic and game code.
        let mut ie1 = save(Some(2), true);
        ie1[4..0x18].copy_from_slice(b"INAZUMA_11_EU\0\0\0YEEF");
        std::fs::write(dir.join("ie1.sav"), &ie1).unwrap();
        let first = list_for(&dir, "YEEF");
        let ids = |l: &[SaveFile]| {
            let mut v: Vec<String> = l.iter().map(|s| s.id.clone()).collect();
            v.sort();
            v
        };
        let unknown = list_for(&dir, "BOEJ");
        std::fs::remove_dir_all(&dir).unwrap();
        // Every IE2 save, whatever its version and region, under both versions; nothing else.
        assert_eq!(ids(&fire), ["es.sav", "ie2blizzard.sav", "ie2firestorm.sav"]);
        assert_eq!(ids(&ice), ids(&fire));
        assert!(unknown.is_empty());
        // IE1 lists its own saves only, and IE2 never lists them.
        assert_eq!(ids(&first), ["ie1.sav"]);
        assert_eq!((first[0].summary.chapter, first[0].summary.code.as_str(), first[0].summary.player.as_str()), (2, "YEEF", "MARK"));
        let own = ice.iter().find(|s| s.id == "ie2blizzard.sav").unwrap();
        assert_eq!((own.summary.chapter, own.summary.code.as_str()), (5, "BEBF"));
    }

    #[test]
    fn names() {
        assert_eq!(file_name_for("Mark Évans"), "markevans");
        assert_eq!(file_name_for("ナ"), "");
        assert_eq!(base_of("mark-12"), "mark");
        assert_eq!(base_of("ma-rk"), "ma-rk");
        assert_eq!(base_of("blizzard"), "blizzard");
    }

    /// A deleted save comes back with its name and achievements, never over another save.
    #[test]
    fn delete_and_restore() {
        let dir = std::env::temp_dir().join(format!("ie2-saves-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = save(Some(3), true);
        std::fs::write(dir.join("mark-1.sav"), &data).unwrap();
        std::fs::write(dir.join("mark-1.achievements.json"), b"{}").unwrap();
        rename(&dir, "mark-1.sav", "Before the final").unwrap();
        remove(&dir, "mark-1.sav").unwrap();
        // Another save takes the name, and is deleted too.
        std::fs::write(dir.join("mark-1.sav"), &data).unwrap();
        remove(&dir, "mark-1.sav").unwrap();
        let ids: Vec<String> = list_deleted(&dir, "BEEF").into_iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&"mark-1.sav".to_string()) && ids.contains(&"mark-1.1.sav".to_string()));
        assert!(list_deleted(&dir, "YEEF").is_empty());
        assert_eq!(restore(&dir, "mark-1.sav").unwrap(), "mark-1.sav");
        assert!(dir.join("mark-1.achievements.json").is_file());
        assert_eq!(read_label(&dir.join("mark-1.sav")).name.as_deref(), Some("Before the final"));
        // Its first name is taken: a new one.
        assert_eq!(restore(&dir, "mark-1.1.sav").unwrap(), "mark-2.sav");
        assert!(list_deleted(&dir, "BEEF").is_empty());
        assert_eq!(code_of(&restore(&dir, "mark-1.sav").unwrap_err()).as_deref(), Some("saves.notDeleted"));
        assert!(restore(&dir, "../mark-1.sav").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn import_duplicate_export_delete() {
        let root = std::env::temp_dir().join(format!("ie2-manage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        let src = root.join("My Game.sav");
        std::fs::write(&src, save(Some(4), true)).unwrap();
        std::fs::write(root.join("My Game.achievements.json"), b"{}").unwrap();
        std::fs::write(root.join("other.sav"), b"not a save").unwrap();

        // The name comes from the player ("MARK"); the achievements follow.
        assert_eq!(import(&dir, &src).unwrap(), "mark-1.sav");
        assert!(dir.join("mark-1.achievements.json").is_file());
        assert!(import(&dir, &root.join("other.sav")).is_err());

        assert_eq!(duplicate(&dir, "mark-1.sav").unwrap(), "mark-2.sav");
        assert!(duplicate(&dir, "../My Game.sav").is_err());

        export(&dir, "mark-2.sav", &root.join("copy.sav")).unwrap();
        assert_eq!(std::fs::read(root.join("copy.sav")).unwrap(), save(Some(4), true));

        // Names: the copy of a copy takes the next number; renaming makes it a separate save.
        assert_eq!(read_label(&dir.join("mark-2.sav")), Label { name: None, copy: Some(1) });
        assert_eq!(duplicate(&dir, "mark-2.sav").unwrap(), "mark-3.sav");
        assert_eq!(read_label(&dir.join("mark-3.sav")).copy, Some(2));
        rename(&dir, "mark-3.sav", "  Before the final ").unwrap();
        assert_eq!(read_label(&dir.join("mark-3.sav")), Label { name: Some("Before the final".into()), copy: None });
        duplicate(&dir, "mark-3.sav").unwrap();
        assert_eq!(read_label(&dir.join("mark-4.sav")), Label { name: Some("Before the final".into()), copy: Some(1) });
        rename(&dir, "mark-4.sav", "").unwrap();
        assert!(!dir.join("mark-4.label.json").exists());
        remove(&dir, "mark-3.sav").unwrap();
        assert!(dir.join("deleted/mark-3.label.json").is_file());
        remove(&dir, "mark-4.sav").unwrap();

        remove(&dir, "mark-1.sav").unwrap();
        remove(&dir, "mark-2.sav").unwrap();
        duplicate(&dir, "mark-2.sav").unwrap_err();
        let kept: Vec<String> = std::fs::read_dir(dir.join("deleted")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        let ids: Vec<String> = list(&dir).into_iter().map(|s| s.id).collect();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(ids.is_empty());
        assert_eq!(kept.len(), 14); // mark-1..4 with achievements and permanent marks, plus labels of mark-2 and mark-3
    }

    #[test]
    fn permanent_marks_follow_copies_and_never_clear() {
        let root = std::env::temp_dir().join(format!("ie-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        let src = root.join("external.sav");
        std::fs::write(&src, save(Some(4), true)).unwrap();

        let id = import(&dir, &src).unwrap();
        assert_eq!(read_marks(&dir.join(&id)), Marks { modified: false, imported: true });
        // Label stays strictly name/copy only (compatible with ie-save::check_label).
        assert!(!label_of(&dir.join(&id)).exists());

        mark_modified(&dir.join(&id)).unwrap();
        assert_eq!(read_marks(&dir.join(&id)), Marks { modified: true, imported: true });
        // Writing weaker marks never clears existing true marks.
        assert_eq!(write_marks(&dir.join(&id), Marks::default()).unwrap(), Marks { modified: true, imported: true });

        // Duplicating inherits both permanent marks; delete + restore keeps them too.
        let copy = duplicate(&dir, &id).unwrap();
        assert_eq!(read_marks(&dir.join(&copy)), Marks { modified: true, imported: true });
        remove(&dir, &copy).unwrap();
        let back = restore(&dir, &copy).unwrap();
        assert_eq!(read_marks(&dir.join(&back)), Marks { modified: true, imported: true });
        let listed = list(&dir);
        assert!(listed.iter().all(|s| s.marks == Marks { modified: true, imported: true }));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn folder_3ds_summary() {
        let dir = std::env::temp_dir().join(format!("ie-saves-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ie3ogre/save")).unwrap();
        // Empty save directory: no entry yet.
        assert!(list_for(&dir, "AXGP").is_empty());
        // Once the game writes save files, a single summary entry appears.
        std::fs::write(dir.join("ie3ogre/save/ie3.sav"), b"data").unwrap();
        let got = list_for(&dir, "AXGP");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "ie3ogre");
        assert_eq!(got[0].summary.code, "AXGP");
        assert!(got[0].summary.valid && !got[0].summary.empty);
        assert!(list_for(&dir, "AXBP").is_empty());
        assert!(list_deleted(&dir, "AXGP").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn folder_3ds_achievements_json() {
        let dir = std::env::temp_dir().join(format!("ie-saves-3ds-ach-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("ie3ogre");
        std::fs::create_dir_all(&folder).unwrap();

        // Valid state file matching ie-recomp-engine-3ds format (even before an in-game save exists).
        let json = r#"{
  "version": 1,
  "achievements": [
    {"id": "first_launch", "unlocked": true, "unlocked_at": "2026-12-17 12:00:00"},
    {"id": "kickoff_story", "unlocked": false, "unlocked_at": null},
    {"id": "photographer", "unlocked": true, "unlocked_at": "2026-12-17 12:05:00"},
    {"id": "first_launch", "unlocked": true, "unlocked_at": "2026-12-17 12:00:00"}
  ]
}"#;
        std::fs::write(folder.join("achievements.json"), json).unwrap();
        let got = list_for(&dir, "AXGP");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].unlocked_achievements, vec!["first_launch".to_string(), "photographer".to_string()]);

        // Corrupt JSON gracefully falls back to an empty list.
        std::fs::write(folder.join("achievements.json"), b"{not valid json").unwrap();
        let got = list_for(&dir, "AXGP");
        assert_eq!(got.len(), 1);
        assert!(got[0].unlocked_achievements.is_empty());

        // Oversized file (> MAX_ACHIEVEMENTS_BYTES) is skipped safely.
        let f = std::fs::File::create(folder.join("achievements.json")).unwrap();
        f.set_len(MAX_ACHIEVEMENTS_BYTES + 1).unwrap();
        drop(f);
        assert!(read_3ds_achievements(&folder).is_empty());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn valid_names_and_dotted_remove_and_import_cap() {
        for bad in ["", ".", "..", ".sav", ".hidden.sav", "../launcher.json", "a/b.sav", "a\\b.sav", "a..b.sav"] {
            assert!(!valid_name(bad), "should reject {bad:?}");
        }
        for ok in ["mark-1.sav", "mark.1.sav", "ie2firestorm.sav"] {
            assert!(valid_name(ok), "should accept {ok:?}");
        }
        let root = std::env::temp_dir().join(format!("ie2-saves-sec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        // Dotted save name keeps its achievements and label intact on remove + restore, even on collision.
        std::fs::write(dir.join("mark.v1.sav"), save(Some(3), true)).unwrap();
        std::fs::write(dir.join("mark.v1.achievements.json"), b"{}").unwrap();
        rename(&dir, "mark.v1.sav", "Dotted").unwrap();
        remove(&dir, "mark.v1.sav").unwrap();
        assert!(dir.join("deleted/mark.v1.achievements.json").is_file());
        assert!(dir.join("deleted/mark.v1.label.json").is_file());
        std::fs::write(dir.join("mark.v1.sav"), save(Some(4), true)).unwrap();
        std::fs::write(dir.join("mark.v1.achievements.json"), b"{}").unwrap();
        remove(&dir, "mark.v1.sav").unwrap();
        assert!(dir.join("deleted/mark.v1.1.sav").is_file());
        assert!(dir.join("deleted/mark.v1.1.achievements.json").is_file());
        assert_eq!(restore(&dir, "mark.v1.sav").unwrap(), "mark.v1.sav");
        assert!(dir.join("mark.v1.achievements.json").is_file());
        assert_eq!(read_label(&dir.join("mark.v1.sav")).name.as_deref(), Some("Dotted"));
        assert_eq!(restore(&dir, "mark.v1.1.sav").unwrap(), "mark.v1-1.sav");
        // Oversized file (> 4 MiB) is rejected before reading by both import and list.
        let huge = dir.join("huge.sav");
        let f = std::fs::File::create(&huge).unwrap();
        f.set_len(MAX_IMPORT_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(code_of(&import(&dir, &huge).unwrap_err()).as_deref(), Some("saves.notIe2"));
        assert!(!list(&dir).iter().any(|s| s.id == "huge.sav"));
        let _ = std::fs::remove_file(&huge);
        // Directory import and unsafe export targets (non-.sav, parent traversal, symlink) are rejected.
        assert_eq!(code_of(&import(&dir, &root).unwrap_err()).as_deref(), Some("saves.notIe2"));
        assert!(export(&dir, "mark.v1.sav", &root.join("bad.exe")).is_err());
        assert!(export(&dir, "mark.v1.sav", &root.join("../escape.sav")).is_err());
        #[cfg(unix)]
        {
            let outside = root.join("outside.sav");
            std::fs::write(&outside, save(Some(3), true)).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("sym.sav")).unwrap();
            assert!(export(&dir, "sym.sav", &root.join("out.sav")).is_err());
            assert!(remove(&dir, "sym.sav").is_err());
            let out_link = root.join("link.sav");
            std::os::unix::fs::symlink(&outside, &out_link).unwrap();
            assert!(export(&dir, "mark.v1.sav", &out_link).is_err());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn european_and_japanese_save_name_decoding() {
        fn make_named_save(magic: &[u8], code: &[u8; 4], player: &[u8], team: &[u8]) -> Vec<u8> {
            let mut d = vec![0xFFu8; SAVE_SIZE];
            d[4..0x40].fill(0);
            d[4..4 + magic.len()].copy_from_slice(magic);
            d[0x14..0x18].copy_from_slice(code);
            let h = crc32fast::hash(&d[4..0x40]);
            d[0..4].copy_from_slice(&h.to_le_bytes());
            d[0x40..0xC0].fill(0);
            d[0x50..0x54].copy_from_slice(&3600u32.to_le_bytes());
            d[0x54..0x58].copy_from_slice(&[3, 12, 0, 14]);
            d[0x5C..0x5C + player.len()].copy_from_slice(player);
            d[0x74..0x74 + team.len()].copy_from_slice(team);
            let c = crc32fast::hash(&d[0x44..0xC0]);
            d[0x40..0x44].copy_from_slice(&c.to_le_bytes());
            d
        }

        // Spanish: ñ (0xC2), ¡ (0xDF), ¿ (0xA5), á (0xB2), é (0xBA), í (0xBE), ó (0xC4), ú (0xCA)
        let es1 = read(&make_named_save(b"INAZUMA_11_EU", b"YEES", b"Pe\xC2a", b"\xDFGol!"));
        assert_eq!((es1.player.as_str(), es1.team.as_str()), ("Peña", "¡Gol!"));
        let es2 = read(&make_named_save(b"INAZUMA2_12_EU", b"BEES", b"I\xC2aki", b"\xA5Qu\xBA?"));
        assert_eq!((es2.player.as_str(), es2.team.as_str()), ("Iñaki", "¿Qué?"));
        assert_eq!(from_save_text(b"\xA9\xD1\xB2\xBA\xBE\xC4\xCA\xCC", "BEBS"), "ÑÁáéíóúü");

        // French: É (0xD9), œ (0xB6), ç (0xB8), è (0xB9), À (0xD0), Œ (0xD5)
        let fr = read(&make_named_save(b"INAZUMA2_12_EU", b"BEEF", b"\xD9clair", b"C\xB6ur"));
        assert_eq!((fr.player.as_str(), fr.team.as_str()), ("Éclair", "Cœur"));
        assert_eq!(from_save_text(b"Gar\xB8on \xD5il", "YEEF"), "Garçon Œil");

        // Italian: à (0xB1), ò (0xC3), ì (0xBD), ù (0xC9), è (0xB9)
        let it = read(&make_named_save(b"INAZUMA_11_EU", b"YEEI", b"Citt\xB1", b"Per\xC3"));
        assert_eq!((it.player.as_str(), it.team.as_str()), ("Città", "Però"));
        assert_eq!(from_save_text(b"Cos\xBD pi\xC9", "BEEI"), "Così più");

        // German: ü (0xCC), ö (0xC7), ä (0xB5), Ü (0xA4), Ö (0xAE), Ä (0xD4), „ (0xC8)
        // (Note: DS FONT12 European table 0xA1..0xDF maps 0xDF to '¡' and leaves 0xB0 empty.)
        let de = read(&make_named_save(b"INAZUMA2_12_EU", b"BEED", b"M\xCCller", b"Gr\xC7sse"));
        assert_eq!((de.player.as_str(), de.team.as_str()), ("Müller", "Grösse"));
        assert_eq!(from_save_text(b"J\xB5ger \xA4\xAE\xD4", "YEED"), "Jäger ÜÖÄ");

        // European saves still decode 2-byte Shift-JIS (e.g. full-width ASCII) alongside 1-byte letters,
        // and cleanly skip unmapped slot 0xB0.
        assert_eq!(from_save_text(&[0x82, 0x6C, 0xBA, 0xB0, 0x82, 0x6B], "BEEP"), "MéL");

        // Japanese saves (YEEJ) use "INAZUMA_ELEVEN\0" and keep pure Shift-JIS: kanji, full-width kana,
        // and half-width katakana. "INAZUMA_ELEVEN3" (IE3 DS) must remain rejected.
        let jp_kanji = [0x89, 0x7E, 0x93, 0xB0]; // 円堂 (trail byte 0xB0 must stay part of 2-byte SJIS)
        let jp_half_kana = [0xB2, 0xC5, 0xBD, 0xDE, 0xCF]; // ｲﾅｽﾞﾏ (0xA1..0xDF stays half-width kana)
        let jp = read(&make_named_save(b"INAZUMA_ELEVEN\0", b"YEEJ", &jp_kanji, &jp_half_kana));
        assert!(jp.valid && !jp.empty);
        assert_eq!((jp.player.as_str(), jp.team.as_str()), ("円堂", "ｲﾅｽﾞﾏ"));
        let ie3_ds = read(&make_named_save(b"INAZUMA_ELEVEN3", b"BOEJ", &jp_kanji, &jp_half_kana));
        assert!(!ie3_ds.valid && ie3_ds.empty);
    }

    /// Builds a realistic Japanese IE1 (`YEEJ`, `INAZUMA_ELEVEN\0\0`) 3-slot EEPROM image with
    /// active flags at `0x24..0x27` and slot summaries at `0x0040`, `0x5580`, and `0xAAC0`.
    fn make_yeej_save(slots: [(bool, Option<(u32, u32, u8, &[u8], &[u8], bool)>); 3]) -> Vec<u8> {
        let mut d = vec![0xFFu8; SAVE_SIZE];
        d[4..0x40].fill(0);
        d[4..0x14].copy_from_slice(b"INAZUMA_ELEVEN\0\0");
        d[0x14..0x18].copy_from_slice(b"YEEJ");
        d[0x18..0x1C].copy_from_slice(&SAVE_VERSION.to_le_bytes());
        d[0x1C..0x20].copy_from_slice(&(SUMMARY_OFFSET as u32).to_le_bytes());
        for (i, (flag, data)) in slots.into_iter().enumerate() {
            d[0x24 + i] = u8::from(flag);
            if let Some((save_count, frames, chapter, player, team, good_crc)) = data {
                let off = SUMMARY_OFFSET + i * YEEJ_SLOT_STRIDE;
                d[off..off + SUMMARY_SIZE].fill(0);
                d[off + 0x08..off + 0x0C].copy_from_slice(&SAVE_VERSION.to_le_bytes());
                d[off + 0x10..off + 0x14].copy_from_slice(&frames.to_le_bytes());
                d[off + 0x14..off + 0x18].copy_from_slice(&[chapter, 9, 1, 11]);
                d[off + 0x1C..off + 0x1C + player.len()].copy_from_slice(player);
                d[off + 0x34..off + 0x34 + team.len()].copy_from_slice(team);
                d[off + YEEJ_SAVE_COUNT..off + YEEJ_SAVE_COUNT + 4].copy_from_slice(&save_count.to_le_bytes());
                let crc = crc32fast::hash(&d[off + 4..off + SUMMARY_SIZE]) ^ u32::from(!good_crc);
                d[off..off + 4].copy_from_slice(&crc.to_le_bytes());
            }
        }
        let hcrc = crc32fast::hash(&d[4..0x40]);
        d[0..4].copy_from_slice(&hcrc.to_le_bytes());
        d
    }

    #[test]
    fn yeej_three_slot_layout_and_long_area_names() {
        // Shift-JIS "円堂" and 20-byte (> 16 B) area name "サークル棟エリア２Ｆ".
        let endo = [0x89, 0x7E, 0x93, 0xB0];
        let area_20 = [
            0x83, 0x54, 0x81, 0x5B, 0x83, 0x4E, 0x83, 0x8B, 0x93, 0x8F, // サークル棟
            0x83, 0x47, 0x83, 0x8A, 0x83, 0x41, 0x82, 0x51, 0x82, 0x65, // エリア２Ｆ
        ];
        let area_short = [0x89, 0xCD, 0x90, 0xEC, 0x95, 0x7E]; // 河川敷

        // 1. Slot 2 only (Slot 1 is 0xFF): must be readable and non-empty.
        let slot2 = make_yeej_save([
            (false, None),
            (true, Some((1, 7200, 2, &endo, &area_20, true))),
            (false, None),
        ]);
        let s2 = read(&slot2);
        assert!(s2.valid && !s2.empty && !s2.unknown);
        assert_eq!((s2.code.as_str(), s2.chapter, s2.play_frames), ("YEEJ", 2, 7200));
        assert_eq!((s2.player.as_str(), s2.team.as_str()), ("円堂", "サークル棟エリア2F"));

        // 2. Slot 3 only: also detected cleanly.
        let slot3 = make_yeej_save([
            (false, None),
            (false, None),
            (true, Some((3, 14_400, 4, &endo, &area_short, true))),
        ]);
        let s3 = read(&slot3);
        assert!(s3.valid && !s3.empty && !s3.unknown);
        assert_eq!((s3.chapter, s3.team.as_str()), (4, "河川敷"));

        // 3. Slot 1 deleted in-game (flag cleared to 0 while stale bytes remain), Slot 2 active:
        //    must ignore deleted Slot 1 and show Slot 2.
        let deleted_slot1 = make_yeej_save([
            (false, Some((99, 999_999, 10, b"OLD", &area_short, true))),
            (true, Some((2, 3600, 1, &endo, &area_20, true))),
            (false, None),
        ]);
        let sd = read(&deleted_slot1);
        assert!(sd.valid && !sd.empty && !sd.unknown);
        assert_eq!((sd.chapter, sd.player.as_str()), (1, "円堂"));

        // 4. Multiple active slots: picks the one with the highest (save_count, play_frames).
        let multi = make_yeej_save([
            (true, Some((2, 50_000, 3, b"FIRST", &area_short, true))),
            (true, Some((5, 10_000, 6, &endo, &area_20, true))),
            (true, Some((5, 25_000, 7, b"NEWEST", &area_short, true))),
        ]);
        let sm = read(&multi);
        assert!(sm.valid && !sm.empty && !sm.unknown);
        assert_eq!((sm.chapter, sm.player.as_str(), sm.play_frames), (7, "NEWEST", 25_000));

        // 5. All 3 flags cleared in a real header: empty even if stale slot bytes remain.
        let all_deleted = make_yeej_save([
            (false, Some((1, 3600, 1, &endo, &area_short, true))),
            (false, None),
            (false, None),
        ]);
        let sa = read(&all_deleted);
        assert!(sa.valid && sa.empty && !sa.unknown);

        // 6. Active slot with bad CRC32: flagged as unknown (damaged), not valid data.
        let bad_slot = make_yeej_save([
            (false, None),
            (true, Some((1, 3600, 1, &endo, &area_short, false))),
            (false, None),
        ]);
        let sb = read(&bad_slot);
        assert!(sb.valid && sb.empty && sb.unknown);
    }

    #[test]
    fn ie1_all_regions_and_import_for_guards_and_trailer_normalization() {
        let root = std::env::temp_dir().join(format!("ie1-import-guards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();

        let make_ie1_eu = |code: &[u8; 4], active: bool, good_crc: bool| -> Vec<u8> {
            let mut d = vec![0xFFu8; SAVE_SIZE];
            d[4..0x40].fill(0);
            d[4..0x14].copy_from_slice(b"INAZUMA_11_EU\0\0\0");
            d[0x14..0x18].copy_from_slice(code);
            d[0x18..0x1C].copy_from_slice(&SAVE_VERSION.to_le_bytes());
            d[0x1C..0x20].copy_from_slice(&(SUMMARY_OFFSET as u32).to_le_bytes());
            d[0x24] = u8::from(active);
            let hcrc = crc32fast::hash(&d[4..0x40]);
            d[0..4].copy_from_slice(&hcrc.to_le_bytes());
            if active {
                d[0x40..0xC0].fill(0);
                d[0x50..0x54].copy_from_slice(&6937u32.to_le_bytes());
                d[0x54..0x58].copy_from_slice(&[1, 1, 1, 1]);
                d[0x5C..0x60].copy_from_slice(b"Mark");
                d[0x74..0x7A].copy_from_slice(b"Raimon");
                let scrc = crc32fast::hash(&d[0x44..0xC0]) ^ u32::from(!good_crc);
                d[0x40..0x44].copy_from_slice(&scrc.to_le_bytes());
            }
            d
        };

        // All 4 European IE1 versions share the `ie1` save group; YEEJ stays in `ie1jp`.
        for code in [b"YEEF", b"YEEP", b"YEEI", b"YEES"] {
            let raw = make_ie1_eu(code, true, true);
            let src = root.join(format!("{}.sav", std::str::from_utf8(code).unwrap()));
            std::fs::write(&src, &raw).unwrap();
            let id = import_for(&dir, &src, Some("YEEF")).unwrap();
            assert!(list_for(&dir, "YEEF").iter().any(|s| s.id == id));
            assert!(list_for(&dir, "YEEJ").iter().all(|s| s.id != id));
            assert!(list_for(&dir, "BEEF").iter().all(|s| s.id != id));
        }

        // Cross-game / cross-layout imports are rejected cleanly instead of imported-and-hidden.
        let yeef_src = root.join("YEEF.sav");
        assert_eq!(code_of(&import_for(&dir, &yeef_src, Some("YEEJ")).unwrap_err()).as_deref(), Some("saves.otherGame"));
        assert_eq!(code_of(&import_for(&dir, &yeef_src, Some("BEEF")).unwrap_err()).as_deref(), Some("saves.otherGame"));

        // YEEJ Slot 2 save imports cleanly when on YEEJ and appears in list_for("YEEJ"),
        // while being rejected when on YEEF or BEEF.
        let yeej_slot2 = make_yeej_save([
            (false, None),
            (true, Some((1, 6964, 1, &[0x82, 0xA0], &[0x83, 0x54, 0x81, 0x5B], true))),
            (false, None),
        ]);
        let yeej_src = root.join("yeej_slot2.sav");
        std::fs::write(&yeej_src, &yeej_slot2).unwrap();
        assert_eq!(code_of(&import_for(&dir, &yeej_src, Some("YEEF")).unwrap_err()).as_deref(), Some("saves.otherGame"));
        assert_eq!(code_of(&import_for(&dir, &yeej_src, Some("BEEF")).unwrap_err()).as_deref(), Some("saves.otherGame"));
        let jp_id = import_for(&dir, &yeej_src, Some("YEEJ")).unwrap();
        assert_eq!(list_for(&dir, "YEEJ").len(), 1);
        assert_eq!(list_for(&dir, "YEEJ")[0].id, jp_id);

        // Blank (never-saved) and damaged-checksum saves are rejected on import.
        let blank_src = root.join("blank.sav");
        std::fs::write(&blank_src, make_ie1_eu(b"YEEF", false, true)).unwrap();
        assert_eq!(code_of(&import_for(&dir, &blank_src, Some("YEEF")).unwrap_err()).as_deref(), Some("saves.empty"));
        assert_eq!(code_of(&import(&dir, &blank_src).unwrap_err()).as_deref(), Some("saves.empty"));

        let corrupt_src = root.join("corrupt.sav");
        std::fs::write(&corrupt_src, make_ie1_eu(b"YEEF", true, false)).unwrap();
        assert_eq!(code_of(&import_for(&dir, &corrupt_src, Some("YEEF")).unwrap_err()).as_deref(), Some("saves.corrupt"));
        assert_eq!(code_of(&import(&dir, &corrupt_src).unwrap_err()).as_deref(), Some("saves.corrupt"));

        // 512 KiB flashcard-padded .sav and DeSmuME .dsv-tailed .sav are normalized to 64 KiB on import.
        let mut padded = make_ie1_eu(b"YEEP", true, true);
        padded.resize(512 * 1024, 0xFF);
        let padded_src = root.join("flashcard.sav");
        std::fs::write(&padded_src, &padded).unwrap();
        let pad_id = import_for(&dir, &padded_src, Some("YEEP")).unwrap();
        assert_eq!(std::fs::metadata(dir.join(&pad_id)).unwrap().len(), SAVE_SIZE as u64);

        let mut dsv = make_ie1_eu(b"YEEI", true, true);
        dsv.extend_from_slice(b"|<--Snip above here to create a raw sav by excluding this DeSmuME savedata footer:00000001\0");
        let dsv_src = root.join("desmume.sav");
        std::fs::write(&dsv_src, &dsv).unwrap();
        let dsv_id = import_for(&dir, &dsv_src, Some("YEEI")).unwrap();
        assert_eq!(std::fs::metadata(dir.join(&dsv_id)).unwrap().len(), SAVE_SIZE as u64);

        let _ = std::fs::remove_dir_all(&root);
    }
}
