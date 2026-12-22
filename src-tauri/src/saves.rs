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
    /// A recognised Inazuma Eleven save container.
    pub valid: bool,
    /// Valid, but the game was never saved.
    pub empty: bool,
    /// Valid, but unreadable (wrong checksum).
    pub unknown: bool,
    /// The game code of the version that made it (`BEEF`, `BEBF`, `YEEF`, `AXGP`…).
    pub code: String,
    pub play_frames: u32,
    pub chapter: u8,
    pub finished: bool,
    pub level: u8,
    pub members: u8,
    pub player: String,
    pub team: String,
    /// Current area / location name (populated for IE3 3DS saves at `0x4D8C`; empty for DS saves).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub location: String,
}

fn u16le(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn u32le(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

fn i32le(d: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// European IE1/IE2/IE3 1-byte letters (`0xA1`–`0xDF`, matching `config/ie2fr/charset.tsv` and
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

/// Decodes a European IE save string: ASCII (`0x7B` maps to `'ß'`), 1-byte `0xA1`–`0xDF` European
/// letters (`EU_CHARSET_HIGH`), and 2-byte Shift-JIS sequences (e.g. full-width letters/punctuation).
pub(crate) fn from_eu_text(raw: &[u8]) -> String {
    let bytes = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0x7B {
            out.push('ß');
            i += 1;
        } else if b < 0x80 {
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

/// Encodes a European IE3 save string into at most `max_bytes` bytes (excluding the NUL terminator):
/// `'ß'` -> `0x7B`, printable ASCII (except `'{'`) -> direct byte, `'{'` -> Shift-JIS `0x81 0x6F`,
/// `EU_CHARSET_HIGH` -> `0xA1`–`0xDF`, and remaining supported characters -> 2-byte Shift-JIS.
/// Returns `None` if any character is a control character, not encodable, or exceeds `max_bytes`.
pub(crate) fn encode_eu_text(s: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len().min(max_bytes));
    for ch in s.chars() {
        if ch.is_control() {
            return None;
        }
        if ch == 'ß' {
            out.push(0x7B);
        } else if ch == '{' {
            out.extend_from_slice(&[0x81, 0x6F]);
        } else if (ch as u32) >= 0x20 && (ch as u32) <= 0x7E {
            out.push(ch as u8);
        } else if let Some(idx) = EU_CHARSET_HIGH.iter().position(|&c| c == Some(ch)) {
            out.push(0xA1 + idx as u8);
        } else {
            let mut buf = [0u8; 4];
            let (enc, _, bad) = encoding_rs::SHIFT_JIS.encode(ch.encode_utf8(&mut buf));
            if bad || enc.len() != 2 || !matches!(enc[0], 0x81..=0x9F | 0xE0..=0xFC) || enc[1] == 0 {
                return None;
            }
            out.extend_from_slice(&enc);
        }
        if out.len() > max_bytes {
            return None;
        }
    }
    Some(out)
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

/// Nintendo 3DS European IE3 (`ina3{O,B,S}_save.dat`, 65,536 B, unencrypted, single slot).
const IE3_MAGIC: &[u8; 16] = b"INAZUMA_ELEVEN3\0";
const IE3_SCHEMA_VERSION: u32 = 0x24;
const IE3_RECORD_OFFSET: u32 = 0x40;
const IE3_SUMMARY_OFFSET: usize = 0x40;
const IE3_SUMMARY_SIZE: usize = 0x88;
const IE3_RECORD_SIZE: u32 = 0x5A28;
const IE3_BODY_OFFSET: usize = 0xC8;
const IE3_BODY_END: usize = 0x5A68;
const IE3_EXTRA_OFFSET: usize = 0x5A68;
const IE3_EXTRA_END: usize = 0xFC70;
const IE3_TEAM_LEN: usize = 23;
const IE3_EXTRA_CRC_OFFSET: usize = 0x94;
const IE3_BATTLES_4V4_OFFSET: usize = 0x0568;
const IE3_MATCHES_11V11_OFFSET: usize = 0x0608;
const IE3_LOCATION_OFFSET: usize = 0x4D8C;
const IE3_LOCATION_LEN: usize = 64;
const IE3_STORY_STEP_OFFSET: usize = 0x54B4;

/// Additional verified fields extracted from an active IE3 3DS `ina3{O,B,S}_save.dat` body.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ie3Stats {
    pub save_count: u32,
    pub active_party_count: u8,
    pub prestige: u32,
    pub battles_4v4_won: u32,
    pub matches_11v11_won: u16,
    pub story_step: i32,
}

/// Expected save file name inside `<data>/saves/<stem>/save/` for a European IE3 3DS edition.
pub fn ie3_save_filename(code: &str) -> Option<&'static str> {
    match code {
        "AXGP" | "AXGZ" => Some("ina3O_save.dat"),
        "AXBP" | "AXBZ" => Some("ina3B_save.dat"),
        "AXSP" | "AXSZ" => Some("ina3S_save.dat"),
        _ => None,
    }
}

/// The edition letter of a European IE3 3DS game code (`O` Team Ogre Attacks!, `B` Bomb Blast,
/// `S` Lightning Bolt), the one in its save file's name (`ina3O_save.dat`).
pub fn ie3_edition_letter(code: &str) -> Option<char> {
    ie3_save_filename(code).and_then(|f| f.chars().nth(4))
}

/// The edition letter in an IE3 save file's name: `ina3B_save.dat` (or `ina3b_save (1).sav`) → `B`.
/// The save itself holds no edition code: its name is the only trace of the cartridge that made it.
pub fn ie3_edition_of_file_name(path: &Path) -> Option<char> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let at = name.find("ina3")?;
    let rest = &name.as_bytes()[at + 4..];
    match (rest.first(), rest.get(1..6)) {
        (Some(&c @ (b'o' | b'b' | b's')), Some(b"_save")) => Some(c.to_ascii_uppercase() as char),
        _ => None,
    }
}

/// Which cartridge made an Inazuma Eleven 3 save: its exact game code when the launcher saw it
/// (played with that cartridge), or only its edition letter when it came from a file name
/// (`ina3B_save.dat`, which the European language packs P and Z share). Kept beside the save in
/// `saves/<stem>.origin.json` (`origin.json` in a set-aside folder). No marker: an older save,
/// taken as the edition's own.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Ie3Origin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
}

/// The origin marker of an edition's save folder (`saves/<stem>` → `saves/<stem>.origin.json`).
pub fn ie3_origin_of(folder: &Path) -> std::path::PathBuf {
    folder.with_extension("origin.json")
}

fn read_ie3_origin_file(file: &Path) -> Option<Ie3Origin> {
    std::fs::metadata(file).ok().filter(|m| m.is_file() && m.len() <= 4096)?;
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

fn write_ie3_origin(folder: &Path, origin: &Ie3Origin) -> Result<(), String> {
    std::fs::write(ie3_origin_of(folder), serde_json::to_string_pretty(origin).unwrap()).map_err(|e| fail("saves.copyFailed").detail(e).into())
}

/// The game code of the cartridge that made a save, as `v` (the cartridge played) sees it: the
/// marker's code when it is a European IE3 one; for an edition letter alone, the edition with
/// that letter in `v`'s language pack (P or Z); without a marker, `v` itself.
pub fn ie3_origin_code(origin: Option<&Ie3Origin>, v: &crate::cartridge::Version) -> String {
    let Some(o) = origin else { return v.code.to_string() };
    if let Some(code) = o.code.as_deref().filter(|c| ie3_save_filename(c).is_some()) {
        return code.to_string();
    }
    let letter = o.edition.as_deref().and_then(|e| e.chars().next()).map(|c| c.to_ascii_uppercase());
    match letter {
        Some(l) if ie3_edition_letter(v.code) != Some(l) => {
            let pack = v.code.as_bytes().get(3).copied();
            ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"]
                .into_iter()
                .find(|c| ie3_edition_letter(c) == Some(l) && c.as_bytes().get(3).copied() == pack)
                .map_or_else(|| v.code.to_string(), str::to_string)
        }
        _ => v.code.to_string(),
    }
}

/// The game code of the cartridge that made the edition's current save when it is another one
/// than `v` (Bomb Blast's save imported into Team Ogre Attacks!): the game only starts it when the
/// player asks to play it anyway, as on DS. None without a save or for the edition's own.
pub fn other_version_3ds(dir: &Path, v: &crate::cartridge::Version) -> Option<String> {
    let folder = dir.join(v.stem);
    find_ie3_save_file(&folder, v.code)?;
    let code = ie3_origin_code(read_ie3_origin_file(&ie3_origin_of(&folder)).as_ref(), v);
    (code != v.code).then_some(code)
}

/// Records that the cartridge `v` plays the edition's save (or creates it, for a new game) when
/// nothing says another one made it: a save without a marker is the edition's own.
pub fn claim_ie3_origin(dir: &Path, v: &crate::cartridge::Version) -> Result<(), String> {
    let folder = dir.join(v.stem);
    if ie3_origin_of(&folder).exists() {
        return Ok(());
    }
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent).map_err(|e| fail("saves.copyFailed").detail(e))?;
    }
    write_ie3_origin(&folder, &Ie3Origin { code: Some(v.code.to_string()), edition: None })
}

/// Returns true when `data` matches the 3DS IE3 container header (`INAZUMA_ELEVEN3\0`,
/// `schema_version == 0x24`, `record_offset == 0x40`), distinguishing it from DS IE3 (`BOEJ`).
fn is_ie3_3ds_container(data: &[u8]) -> bool {
    data.len() >= SAVE_SIZE
        && &data[0x04..0x14] == IE3_MAGIC
        && u32le(data, 0x18) == IE3_SCHEMA_VERSION
        && u32le(data, 0x1C) == IE3_RECORD_OFFSET
}

/// Reads and verifies a Nintendo 3DS IE3 `ina3{O,B,S}_save.dat` container (all 4 IEEE CRC32s).
pub fn read_ie3(data: &[u8]) -> Summary {
    read_ie3_detailed(data).0
}

pub(crate) fn read_ie3_detailed(data: &[u8]) -> (Summary, Ie3Stats) {
    let mut s = Summary { empty: true, ..Default::default() };
    let mut stats = Ie3Stats::default();
    if !is_ie3_3ds_container(data) {
        return (s, stats);
    }
    s.valid = true;
    s.code = "IE3".to_string();

    if u32le(data, 0x00) != crc32fast::hash(&data[0x04..0x40]) {
        s.unknown = true;
        return (s, stats);
    }

    let slot_active = data[0x24];
    if slot_active == 0 {
        return (s, stats);
    }
    if slot_active != 1 {
        s.unknown = true;
        return (s, stats);
    }

    let has_extra = data[0x25] != 0;
    let summary_ok = u32le(data, 0x48) == SAVE_VERSION
        && u32le(data, 0x4C) == IE3_RECORD_SIZE
        && u32le(data, IE3_SUMMARY_OFFSET) == crc32fast::hash(&data[IE3_SUMMARY_OFFSET + 4..IE3_SUMMARY_OFFSET + IE3_SUMMARY_SIZE]);
    let body_ok = u32le(data, 0x44) == crc32fast::hash(&data[IE3_BODY_OFFSET..IE3_BODY_END]);
    let extra_ok = !has_extra || u32le(data, IE3_EXTRA_CRC_OFFSET) == crc32fast::hash(&data[IE3_EXTRA_OFFSET..IE3_EXTRA_END]);
    if !(summary_ok && body_ok && extra_ok) {
        s.unknown = true;
        return (s, stats);
    }

    s.empty = false;
    s.unknown = false;
    s.play_frames = u32le(data, 0x50);
    let raw_chapter = data[0x54];
    s.chapter = raw_chapter.min(10);
    s.finished = raw_chapter > 10;
    s.level = data[0x55];
    s.members = data[0x57];
    s.player = from_eu_text(&data[0x5C..0x5C + 24]);
    s.team = from_eu_text(&data[0x74..0x74 + IE3_TEAM_LEN]);
    s.location = from_eu_text(&data[IE3_LOCATION_OFFSET..IE3_LOCATION_OFFSET + IE3_LOCATION_LEN]);

    stats = Ie3Stats {
        save_count: u32le(data, 0x14),
        active_party_count: data[0x56],
        prestige: u32le(data, 0x58),
        battles_4v4_won: u32le(data, IE3_BATTLES_4V4_OFFSET),
        matches_11v11_won: u16le(data, IE3_MATCHES_11V11_OFFSET),
        story_step: i32le(data, IE3_STORY_STEP_OFFSET),
    };
    (s, stats)
}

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
    if is_ie3_3ds_container(data) {
        return read_ie3(data);
    }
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
    /// The seed of the randomizer mod it was last played with (randomizer.rs), kept in its marks file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub randomizer: Option<String>,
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

/// The marks file's other key: the seed of the randomizer mod the save was last played with.
const RANDOMIZER_KEY: &str = "randomizer";

/// The marks file as JSON (its other keys, like the randomizer's seed, are kept when it is written).
fn marks_json(path: &Path) -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(marks_of(path)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Persists save marks monotonically: existing true flags are never cleared (decision 0011).
pub fn write_marks(path: &Path, marks: Marks) -> Result<Marks, String> {
    let merged = read_marks(path).merge(marks);
    if merged.is_empty() {
        return Ok(merged);
    }
    let mut json = marks_json(path);
    json.insert("modified".into(), merged.modified.into());
    json.insert("imported".into(), merged.imported.into());
    std::fs::write(marks_of(path), serde_json::to_string_pretty(&json).unwrap())
        .map_err(|e| fail("saves.marksFailed").detail(e))?;
    Ok(merged)
}

/// The seed of the randomizer mod a save was last played with (shown as a badge), if any.
pub fn read_randomizer(path: &Path) -> Option<String> {
    marks_json(path).get(RANDOMIZER_KEY)?.as_str().map(String::from)
}

/// Notes that a save is played with a randomizer mod of this seed (beside its marks; follows its copies).
pub fn write_randomizer(path: &Path, seed: &str) -> Result<(), String> {
    // A first game: the saves folder is not there before the game writes in it.
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut json = marks_json(path);
    json.entry("modified").or_insert(false.into());
    json.entry("imported").or_insert(false.into());
    json.insert(RANDOMIZER_KEY.into(), seed.into());
    std::fs::write(marks_of(path), serde_json::to_string_pretty(&json).unwrap()).map_err(|e| fail("saves.marksFailed").detail(e).into())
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

/// Finds an IE3 3DS save file (`ina3{O,B,S}_save.dat`) in `<folder>/save/` (preferred) or `<folder>/`.
/// Never follows symlinks.
pub(crate) fn find_ie3_save_file(folder: &Path, code: &str) -> Option<std::path::PathBuf> {
    let mut names: Vec<&str> = Vec::with_capacity(3);
    if let Some(preferred) = ie3_save_filename(code) {
        names.push(preferred);
    }
    for fallback in ["ina3O_save.dat", "ina3B_save.dat", "ina3S_save.dat"] {
        if !names.contains(&fallback) {
            names.push(fallback);
        }
    }
    for dir in [folder.join("save"), folder.to_path_buf()] {
        for name in &names {
            let p = dir.join(name);
            if p.symlink_metadata().is_ok_and(|m| m.file_type().is_file()) {
                return Some(p);
            }
        }
    }
    None
}

/// Removes stale 3DS console `save_secure_value_*.bin` files in `<saves>/<stem>/` (and `save/`)
/// so the 3DS engine immediately accepts an imported or edited save without secure-value rejection.
pub(crate) fn strip_ie3_secure_values(folder: &Path) {
    for dir in [folder.to_path_buf(), folder.join("save")] {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with("save_secure_value_")
                    && entry.file_type().is_ok_and(|ft| ft.is_file())
                {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Merges story and battle achievements provably earned by a verified IE3 3DS save into `unlocked`,
/// deduplicating while preserving entries already loaded from `saves/<stem>/achievements.json`.
fn merge_ie3_save_achievements(unlocked: &mut Vec<String>, summary: &Summary, stats: &Ie3Stats) {
    if !summary.valid || summary.empty || summary.unknown {
        return;
    }
    let mut push_unique = |id: &str| {
        if !unlocked.iter().any(|existing| existing == id) {
            unlocked.push(id.to_string());
        }
    };
    push_unique("first_save");
    push_unique("kickoff_story");
    if stats.battles_4v4_won >= 1 {
        push_unique("first_4v4_win");
    }
    if stats.matches_11v11_won >= 1 {
        push_unique("first_11v11_win");
    }
    let reached = if summary.finished { 10 } else { summary.chapter };
    for n in 2..=10u8 {
        if reached >= n {
            push_unique(&format!("chapter_{n:02}"));
        }
    }
    if summary.finished {
        push_unique("story_finished");
    }
}

/// The saves of a version (its game code): those of every version with the same save layout
/// (`Version::saves`), or a single summary entry when a 3DS version's save folder has files.
pub fn list_for(dir: &Path, code: &str) -> Vec<SaveFile> {
    if let Some(v) = crate::cartridge::version_of(code).filter(|v| v.is_3ds()) {
        let folder = dir.join(v.stem);
        let Some(modified) = folder_modified(&folder) else { return Vec::new() };
        let (mut summary, unlocked_achievements) = summary_3ds(&folder, v);
        summary.code = ie3_origin_code(read_ie3_origin_file(&ie3_origin_of(&folder)).as_ref(), v);
        return vec![SaveFile {
            id: v.stem.to_string(),
            modified,
            label: read_label(&folder),
            marks: read_marks(&folder),
            unlocked_achievements,
            summary,
            randomizer: read_randomizer(&folder),
        }];
    }
    // A Firestorm save plays in Blizzard and the reverse (checked: a BEEF save continues its
    // story in the Blizzard game), and the European cartridges share their layout, so a save
    // only has to be of the same game (IE2 or IE1) and not Japanese for a European cartridge.
    let Some(group) = crate::cartridge::version_of_save(code).map(|v| v.saves) else { return Vec::new() };
    list(dir).into_iter().filter(|s| crate::cartridge::version_of_save(&s.summary.code).is_some_and(|v| v.saves == group)).collect()
}

/// The summary and unlocked achievements of a 3DS save folder (`<folder>/save/ina3?_save.dat`
/// and `<folder>/achievements.json`): an edition's own folder, or one set aside in `save-backups/`.
fn summary_3ds(folder: &Path, v: &crate::cartridge::Version) -> (Summary, Vec<String>) {
    {
        let mut unlocked_achievements = read_3ds_achievements(folder);
        let summary = if let Some(dat_path) = find_ie3_save_file(folder, v.code) {
            let data = std::fs::metadata(&dat_path)
                .ok()
                .filter(|m| m.len() <= MAX_IMPORT_BYTES)
                .and_then(|_| std::fs::read(&dat_path).ok());
            match data {
                Some(bytes) if bytes.iter().all(|&b| b == 0) => Summary {
                    valid: true,
                    empty: true,
                    unknown: false,
                    code: v.code.to_string(),
                    ..Default::default()
                },
                Some(bytes) => {
                    let (mut s, stats) = read_ie3_detailed(&bytes);
                    s.code = v.code.to_string();
                    if s.valid && !s.empty && !s.unknown {
                        merge_ie3_save_achievements(&mut unlocked_achievements, &s, &stats);
                        s
                    } else if s.valid {
                        // Formatted empty (slot_active == 0) or corrupt (unknown == true): never fake metadata.
                        s
                    } else {
                        Summary {
                            valid: true,
                            empty: true,
                            unknown: true,
                            code: v.code.to_string(),
                            ..Default::default()
                        }
                    }
                }
                None => Summary {
                    valid: true,
                    empty: true,
                    unknown: true,
                    code: v.code.to_string(),
                    ..Default::default()
                },
            }
        } else if folder_modified(&folder.join("save")).is_some() {
            // Generic non-ina3 files inside saves/<stem>/save/: preserve folder summary fallback.
            Summary {
                valid: true,
                empty: false,
                unknown: false,
                code: v.code.to_string(),
                player: v.title.to_string(),
                ..Default::default()
            }
        } else {
            // Only achievements.json or metadata exists in saves/<stem>/ (no in-game save yet).
            Summary {
                valid: true,
                empty: true,
                unknown: false,
                code: v.code.to_string(),
                ..Default::default()
            }
        };
        (summary, unlocked_achievements)
    }
}

/// The game code of the save `id` of `dir` when another cartridge made it than the version
/// played (`code`): a Spanish save under the French cartridge, a Firestorm save under Blizzard.
/// The game only starts it when the player asks to play it anyway (owner's tests of 0.1.33).
/// None for the version's own saves and for a file that cannot be read.
pub fn other_version(dir: &Path, id: &str, code: &str) -> Option<String> {
    if !valid_name(id) {
        return None;
    }
    let path = dir.join(id);
    std::fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() <= MAX_IMPORT_BYTES)?;
    let s = read(&std::fs::read(&path).ok()?);
    (s.valid && !s.empty && !s.code.is_empty() && s.code != code).then_some(s.code)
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
                randomizer: read_randomizer(&e.path()),
            })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.modified));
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

/// The engine's own save (`<name>.iesave`, DS engine `docs/modding/SAVE-FILES.md`) and the note of a
/// save being written (`<name>.iesave.part`), both beside the `.sav`. The `.sav` stays the file the
/// launcher reads and writes: when the two differ, the game takes the `.sav`, by its contents.
fn engine_files_of(path: &Path) -> [std::path::PathBuf; 2] {
    [path.with_extension("iesave"), path.with_extension("iesave.part")]
}

/// To call after replacing a `.sav` in place (editor, copy put back, download): the note of an
/// earlier, unfinished save no longer applies.
pub fn sav_replaced(path: &Path) {
    let _ = std::fs::remove_file(path.with_extension("iesave.part"));
}

/// To call before a save takes a free name: what an earlier save of that name left beside it (its
/// `.sav` was removed by hand, or by a launcher that did not know these files) must not be taken for
/// the new save's. It is kept in the engine's history folder.
fn clear_engine_files(path: &Path) {
    sav_replaced(path);
    let ours = path.with_extension("iesave");
    let (true, Some(dir), Some(name)) = (ours.is_file(), path.parent(), path.file_name()) else { return };
    let history = dir.join("history").join(name);
    let _ = std::fs::create_dir_all(&history);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    if let Some(to) = (0..1000).map(|n| history.join(format!("kept-{}.iesave", now + n))).find(|f| !f.exists()) {
        let _ = std::fs::rename(&ours, to);
    }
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
    clear_engine_files(&to);
    std::fs::copy(from, &to).map_err(|e| fail("saves.copyFailed").detail(e))?;
    copy_sidecars(from, &to);
    Ok(name)
}

/// Writes normalized save bytes (and copies adjacent achievements/marks) under a new free name.
fn write_in(dir: &Path, from: &Path, bytes: &[u8], base: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = free_name(dir, base);
    let to = dir.join(&name);
    clear_engine_files(&to);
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
    if let Some(seed) = read_randomizer(from) {
        let _ = write_randomizer(to, &seed);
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
/// given) saves belonging to a different game or save layout (e.g. EU IE1 vs JP IE1, IE1 vs IE2,
/// or DS vs IE3 3DS). For 3DS editions, places the validated `.dat` inside `<saves>/<stem>/save/`.
pub fn import_for(dir: &Path, from: &Path, expected_code: Option<&str>) -> Result<String, String> {
    import_checked(dir, from, expected_code, false)
}

/// `import_for`, and with `warn`, a save of another version of the same game (Tempête de Glace or
/// Ventisca Eterna while Tempête de Feu is played) is refused with `saves.otherVersion`, which the
/// window shows as a question (« Import anyway » calls again without `warn`).
pub fn import_checked(dir: &Path, from: &Path, expected_code: Option<&str>, warn: bool) -> Result<String, String> {
    let meta = std::fs::metadata(from).map_err(|e| fail("fs.readFailed").with("path", from.display()).detail(e))?;
    if !meta.is_file() || meta.len() > MAX_IMPORT_BYTES {
        return Err(fail("saves.notIe2").into());
    }
    let data = std::fs::read(from).map_err(|e| fail("fs.readFailed").with("path", from.display()).detail(e))?;

    if let Some(cur_v) = expected_code.and_then(crate::cartridge::version_of).filter(|v| v.is_3ds()) {
        if data.len() == SAVE_SIZE && data.iter().all(|&b| b == 0) {
            return Err(fail("saves.empty").into());
        }
        let ie3 = read_ie3(&data);
        if !ie3.valid {
            let ds = read(&data);
            if ds.valid {
                if let Some(imported_v) = crate::cartridge::version_of_save(&ds.code) {
                    return Err(fail("saves.otherGame")
                        .with("game", imported_v.title)
                        .with("region", imported_v.region)
                        .with("code", &ds.code)
                        .with("version", imported_v.code)
                        .into());
                }
            }
            return Err(fail("saves.notIe2").into());
        }
        if ie3.unknown {
            return Err(fail("saves.corrupt").into());
        }
        if ie3.empty {
            return Err(fail("saves.empty").into());
        }
        if data.len() > SAVE_SIZE && !has_strippable_trailer(&data) {
            return Err(fail("saves.notIe2").into());
        }
        let Some(filename) = ie3_save_filename(cur_v.code) else {
            return Err(fail("saves.notIe2").into());
        };
        let folder = dir.join(cur_v.stem);
        let save_dir = folder.join("save");
        std::fs::create_dir_all(&save_dir).map_err(|e| fail("saves.copyFailed").detail(e))?;
        // Remove console secure values so the 3DS engine loads the imported save without rejection.
        strip_ie3_secure_values(&folder);
        std::fs::write(save_dir.join(filename), &data[..SAVE_SIZE])
            .map_err(|e| fail("saves.copyFailed").detail(e))?;
        mark_imported(&folder)?;
        // The edition that made it, from the file's name (`ina3B_save.dat`); without it, the
        // save counts as the edition's own (an older marker would be wrong for this save).
        match ie3_edition_of_file_name(from) {
            Some(letter) => write_ie3_origin(&folder, &Ie3Origin { code: None, edition: Some(letter.to_string()) })?,
            None => {
                let _ = std::fs::remove_file(ie3_origin_of(&folder));
            }
        }
        return Ok(cur_v.stem.to_string());
    }

    let s = read(&data);
    if !s.valid {
        return Err(fail("saves.notIe2").into());
    }
    if is_ie3_3ds_container(&data) {
        if s.unknown {
            return Err(fail("saves.corrupt").into());
        }
        if s.empty {
            return Err(fail("saves.empty").into());
        }
        if expected_code.is_some() {
            return Err(fail("saves.otherGame")
                .with("game", "Inazuma Eleven 3")
                .with("region", "EU")
                .with("code", "IE3")
                .into());
        }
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
                    .with("version", imported_v.code)
                    .into());
            }
            if warn && s.code != expected {
                return Err(fail("saves.otherVersion")
                    .with("game", imported_v.title)
                    .with("region", imported_v.region)
                    .with("code", &s.code)
                    .with("version", imported_v.code)
                    .with("current", cur_v.code)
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

/// Copies a 3DS version's game save (`saves/<stem>/save/ina3{O,B,S}_save.dat`) where the player
/// chose (`.dat` or `.sav`; the import takes both back). Only the version's own folder is read.
pub fn export_3ds(dir: &Path, v: &crate::cartridge::Version, to: &Path) -> Result<(), String> {
    let bad_path = || -> String { fail("saves.exportFailed").with("path", to.display()).detail("invalid export path").into() };
    if to.as_os_str().is_empty()
        || to.components().any(|c| matches!(c, std::path::Component::ParentDir))
        || !to.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dat") || e.eq_ignore_ascii_case("sav"))
        || to.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink() || m.is_dir())
    {
        return Err(bad_path());
    }
    let from = find_ie3_save_file(&dir.join(v.stem), v.code).ok_or_else(|| String::from(fail("saves.notASave").with("id", v.stem)))?;
    std::fs::copy(&from, to).map(|_| ()).map_err(|e| fail("saves.exportFailed").with("path", to.display()).detail(e).into())
}

/// Where an Inazuma Eleven 3 edition keeps the saves set aside: `saves/<stem>/save-backups/<when>/`,
/// the 3DS engine's own place for the save an in-game import replaces (`frontend/saves.cpp`), each
/// with its `save/` folder, its secure values and, when the launcher set it aside, its
/// `achievements.json` and `marks.json`.
const IE3_SET_ASIDE: &str = "save-backups";

/// A set-aside folder's name: the engine's `YYYYMMDD-HHMMSS[-n]`, letters, digits and dashes only.
fn set_aside_name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A free `save-backups/<YYYYMMDD-HHMMSS>[-n]` folder for an edition (UTC, as the logs).
fn free_set_aside(folder: &Path) -> std::path::PathBuf {
    let base = folder.join(IE3_SET_ASIDE);
    let stamp = crate::report::stamp(std::time::SystemTime::now()).replace(['_', '-'], "");
    let stamp = format!("{}-{}", &stamp[..8.min(stamp.len())], &stamp[8.min(stamp.len())..]);
    (1..).map(|n| if n == 1 { base.join(&stamp) } else { base.join(format!("{stamp}-{n}")) }).find(|p| !p.exists()).unwrap()
}

/// Moves an edition's current save (its `save/` folder, a save file left at the top, the secure
/// values, `achievements.json` and the permanent marks) into `into`. False when there is no save.
fn set_aside_3ds(folder: &Path, into: &Path) -> Result<bool, String> {
    let save = folder.join("save");
    let has_dir = save.symlink_metadata().is_ok_and(|m| m.is_dir()) && std::fs::read_dir(&save).is_ok_and(|mut d| d.next().is_some());
    let loose: Vec<std::path::PathBuf> = ["ina3O_save.dat", "ina3B_save.dat", "ina3S_save.dat"]
        .iter()
        .map(|n| folder.join(n))
        .filter(|p| p.symlink_metadata().is_ok_and(|m| m.file_type().is_file()))
        .collect();
    if !has_dir && loose.is_empty() {
        return Ok(false);
    }
    let failed = |e: std::io::Error| -> String { fail("saves.deleteFailed").with("id", folder.display()).detail(e).into() };
    std::fs::create_dir_all(into.join("save")).map_err(failed)?;
    if has_dir {
        std::fs::remove_dir(into.join("save")).map_err(failed)?;
        std::fs::rename(&save, into.join("save")).map_err(failed)?;
    }
    for f in loose {
        std::fs::rename(&f, into.join("save").join(f.file_name().unwrap())).map_err(failed)?;
    }
    let sides = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| {
        let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        p.is_file() && (n.starts_with("save_secure_value_") || n == "achievements.json")
    });
    for side in sides.collect::<Vec<_>>() {
        let _ = std::fs::rename(&side, into.join(side.file_name().unwrap()));
    }
    if marks_of(folder).is_file() {
        let _ = std::fs::rename(marks_of(folder), into.join("marks.json"));
    }
    if ie3_origin_of(folder).is_file() {
        let _ = std::fs::rename(ie3_origin_of(folder), into.join("origin.json"));
    }
    Ok(true)
}

/// Sets an Inazuma Eleven 3 edition's save aside (the Saves page's Delete): it goes to
/// `saves/<stem>/save-backups/<when>/`, and the game starts a new game until it is put back.
pub fn remove_3ds(dir: &Path, v: &crate::cartridge::Version) -> Result<(), String> {
    let folder = dir.join(v.stem);
    let into = free_set_aside(&folder);
    if !set_aside_3ds(&folder, &into)? {
        let _ = std::fs::remove_dir_all(&into);
        return Err(fail("saves.notASave").with("id", v.stem).into());
    }
    Ok(())
}

/// The saves set aside for an Inazuma Eleven 3 edition (by the launcher or by an in-game import),
/// most recent first. Their id is the set-aside folder's name.
pub fn list_deleted_3ds(dir: &Path, v: &crate::cartridge::Version) -> Vec<SaveFile> {
    let base = dir.join(v.stem).join(IE3_SET_ASIDE);
    let mut out: Vec<SaveFile> = std::fs::read_dir(&base)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !set_aside_name_ok(&name) {
                return None;
            }
            let folder = e.path();
            let modified = folder_modified(&folder.join("save"))?;
            let (mut summary, unlocked_achievements) = summary_3ds(&folder, v);
            summary.code = ie3_origin_code(read_ie3_origin_file(&folder.join("origin.json")).as_ref(), v);
            let text = std::fs::read_to_string(folder.join("marks.json")).unwrap_or_default();
            let marks = serde_json::from_str(&text).unwrap_or_default();
            let randomizer = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| v.get(RANDOMIZER_KEY)?.as_str().map(String::from));
            Some(SaveFile { id: name, modified, label: Label::default(), marks, unlocked_achievements, summary, randomizer })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.modified));
    out
}

/// Puts a set-aside Inazuma Eleven 3 save back in its edition's place. The edition holds one save:
/// the current one, if any, is set aside first (nothing is lost). Returns the edition's stem.
pub fn restore_3ds(dir: &Path, v: &crate::cartridge::Version, name: &str) -> Result<String, String> {
    let folder = dir.join(v.stem);
    let from = folder.join(IE3_SET_ASIDE).join(name);
    if !set_aside_name_ok(name) || from.symlink_metadata().map_or(true, |m| !m.is_dir()) || !from.join("save").is_dir() {
        return Err(fail("saves.notASave").with("id", name).into());
    }
    let current = free_set_aside(&folder);
    if !set_aside_3ds(&folder, &current)? {
        let _ = std::fs::remove_dir_all(&current);
    }
    let failed = |e: std::io::Error| -> String { fail("saves.restoreFailed").with("id", name).detail(e).into() };
    std::fs::rename(from.join("save"), folder.join("save")).map_err(failed)?;
    if from.join("achievements.json").is_file() {
        let _ = std::fs::rename(from.join("achievements.json"), folder.join("achievements.json"));
    }
    if from.join("marks.json").is_file() {
        let _ = std::fs::rename(from.join("marks.json"), marks_of(&folder));
    }
    if from.join("origin.json").is_file() {
        let _ = std::fs::rename(from.join("origin.json"), ie3_origin_of(&folder));
    }
    // Its old secure values stay behind: without one the game takes the save it finds.
    strip_ie3_secure_values(&folder);
    let _ = std::fs::remove_dir_all(&from);
    Ok(v.stem.to_string())
}

/// Sets the save (with its achievements and the engine's own file) aside in saves/deleted/.
pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    let from = checked(dir, id)?;
    let bin = dir.join("deleted");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let stem = from.file_stem().unwrap().to_string_lossy().into_owned();
    let name = (0..).map(|n| if n == 0 { format!("{stem}.sav") } else { format!("{stem}.{n}.sav") }).find(|f| !bin.join(f).exists()).unwrap();
    let to = bin.join(&name);
    std::fs::rename(&from, &to).map_err(|e| fail("saves.deleteFailed").with("id", id).detail(e))?;
    let [ours, note] = engine_files_of(&from);
    let [ours_to, note_to] = engine_files_of(&to);
    for (side, dest) in [
        (achievements_of(&from), achievements_of(&to)),
        (label_of(&from), label_of(&to)),
        (marks_of(&from), marks_of(&to)),
        (ours, ours_to),
        (note, note_to),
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
    clear_engine_files(&to);
    std::fs::rename(&from, &to).map_err(|e| fail("saves.restoreFailed").with("id", id).detail(e))?;
    let [ours, note] = engine_files_of(&from);
    let [ours_back, note_back] = engine_files_of(&to);
    for (side, back) in [
        (achievements_of(&from), achievements_of(&to)),
        (label_of(&from), label_of(&to)),
        (marks_of(&from), marks_of(&to)),
        (ours, ours_back),
        (note, note_back),
    ] {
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
        assert!(!read(&save(Some(10), true)).finished);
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

    /// The engine's own file follows its `.sav` to `deleted/` and back; a leftover of an earlier save
    /// of the same name is never beside a new one, and is kept.
    #[test]
    fn the_engines_file_follows_its_save() {
        let root = std::env::temp_dir().join(format!("ie-engine-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mark-1.sav"), save(Some(4), true)).unwrap();
        std::fs::write(dir.join("mark-1.iesave"), b"ours").unwrap();
        std::fs::write(dir.join("mark-1.iesave.part"), b"note").unwrap();

        // A copy is a .sav alone: the engine makes its own file from it.
        assert_eq!(duplicate(&dir, "mark-1.sav").unwrap(), "mark-2.sav");
        assert!(!dir.join("mark-2.iesave").exists() && !dir.join("mark-2.iesave.part").exists());
        assert_eq!(std::fs::read(dir.join("mark-1.iesave")).unwrap(), b"ours");

        remove(&dir, "mark-1.sav").unwrap();
        assert!(!dir.join("mark-1.iesave").exists() && !dir.join("mark-1.iesave.part").exists());
        assert_eq!(std::fs::read(dir.join("deleted/mark-1.iesave")).unwrap(), b"ours");
        assert_eq!(restore(&dir, "mark-1.sav").unwrap(), "mark-1.sav");
        assert_eq!(std::fs::read(dir.join("mark-1.iesave")).unwrap(), b"ours");
        assert_eq!(std::fs::read(dir.join("mark-1.iesave.part")).unwrap(), b"note");
        assert!(!dir.join("deleted/mark-1.iesave").exists());

        // The .sav removed by hand, then a save imported under the same name.
        std::fs::remove_file(dir.join("mark-1.sav")).unwrap();
        let from = root.join("mark.sav");
        std::fs::write(&from, save(Some(5), true)).unwrap();
        let name = copy_in(&dir, &from, "mark").unwrap();
        assert_eq!(name, "mark-1.sav");
        assert!(!dir.join("mark-1.iesave").exists() && !dir.join("mark-1.iesave.part").exists());
        let kept: Vec<_> = std::fs::read_dir(dir.join("history/mark-1.sav")).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"ours");
        let _ = std::fs::remove_dir_all(&root);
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
    fn randomizer_seed_follows_the_save_and_its_marks() {
        let root = std::env::temp_dir().join(format!("ie-rando-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        let src = root.join("external.sav");
        std::fs::write(&src, save(Some(4), true)).unwrap();
        let id = import(&dir, &src).unwrap();
        assert_eq!(read_randomizer(&dir.join(&id)), None);
        write_randomizer(&dir.join(&id), "hello").unwrap();
        // the marks keep their meaning, and writing them keeps the seed
        assert_eq!(read_marks(&dir.join(&id)), Marks { modified: false, imported: true });
        mark_modified(&dir.join(&id)).unwrap();
        assert_eq!(read_randomizer(&dir.join(&id)).as_deref(), Some("hello"));
        // a copy has it too; the list shows it
        let copy = duplicate(&dir, &id).unwrap();
        assert_eq!(read_randomizer(&dir.join(&copy)).as_deref(), Some("hello"));
        write_randomizer(&dir.join(&copy), "other").unwrap();
        let listed = list(&dir);
        assert_eq!(listed.iter().find(|s| s.id == copy).and_then(|s| s.randomizer.as_deref()), Some("other"));
        assert_eq!(listed.iter().find(|s| s.id == id).and_then(|s| s.randomizer.as_deref()), Some("hello"));
        assert!(serde_json::to_string(&listed[0]).unwrap().contains("\"randomizer\""));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn export_3ds_copies_the_edition_save() {
        let dir = std::env::temp_dir().join(format!("ie-saves-3ds-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ie3ogre/save")).unwrap();
        std::fs::write(dir.join("ie3ogre/save/ina3O_save.dat"), b"ogre save").unwrap();
        let v = crate::cartridge::version_of("AXGP").unwrap();
        let out = dir.join("copy.dat");
        export_3ds(&dir, v, &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"ogre save");
        assert!(export_3ds(&dir, v, &dir.join("copy.png")).is_err());
        assert!(export_3ds(&dir, v, &dir.join("ie3ogre")).is_err(), "never over a folder");
        let bomb = crate::cartridge::version_of("AXBP").unwrap();
        assert!(export_3ds(&dir, bomb, &dir.join("b.dat")).is_err(), "no Bomb Blast save yet");
        std::fs::remove_dir_all(&dir).unwrap();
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

    /// One slot of `make_yeej_save`: active flag, then (save count, frames, chapter, player, team, good CRC).
    type YeejSlot<'a> = (bool, Option<(u32, u32, u8, &'a [u8], &'a [u8], bool)>);

    /// Builds a realistic Japanese IE1 (`YEEJ`, `INAZUMA_ELEVEN\0\0`) 3-slot EEPROM image with
    /// active flags at `0x24..0x27` and slot summaries at `0x0040`, `0x5580`, and `0xAAC0`.
    fn make_yeej_save(slots: [YeejSlot<'_>; 3]) -> Vec<u8> {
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

    /// Bug 1.7.c-24, end to end on Japanese IE1 (`YEEJ`): the launcher picks the file
    /// (`ie1jp.sav`, then `ie1jp-<n>.sav`, written to `ie1jp.ini`), the game writes its 64 KiB
    /// three-slot image there (engine `arm7_card.cpp`: `saves/<[game] save>`), and the launcher's
    /// list for `YEEJ` (`list_for`, the Saves page) shows it whatever slot the game used, never
    /// under a European cartridge, and drops it only when the game deleted every slot.
    #[test]
    fn yeej_game_written_saves_are_listed() {
        let root = std::env::temp_dir().join(format!("ie1jp-listing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        let yeej = crate::cartridge::version_of("YEEJ").unwrap();
        assert_eq!((yeej.stem, yeej.saves, yeej.editor), ("ie1jp", "ie1jp", false));
        let endo = [0x89, 0x7E, 0x93, 0xB0]; // 円堂
        let area = [0x89, 0xCD, 0x90, 0xEC, 0x95, 0x7E]; // 河川敷

        // A new game: the file the game will write, before it exists.
        assert_eq!(crate::game::new_save_of(&root, yeej).unwrap(), "ie1jp.sav");
        assert_eq!(crate::game::current_save_of(&root, yeej).as_deref(), Some("ie1jp.sav"));
        assert!(list_for(&dir, "YEEJ").is_empty());

        // The game formats the chip on its first start (header, no slot yet): not listed, reused.
        std::fs::write(dir.join("ie1jp.sav"), make_yeej_save([(false, None), (false, None), (false, None)])).unwrap();
        assert!(list_for(&dir, "YEEJ").is_empty());
        assert_eq!(crate::game::new_save_of(&root, yeej).unwrap(), "ie1jp.sav");

        // First save in slot 1: listed with its Japanese names.
        std::fs::write(dir.join("ie1jp.sav"), make_yeej_save([(true, Some((1, 3600, 1, &endo, &area, true))), (false, None), (false, None)])).unwrap();
        let listed = list_for(&dir, "YEEJ");
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].id.as_str(), listed[0].summary.code.as_str()), ("ie1jp.sav", "YEEJ"));
        assert_eq!((listed[0].summary.player.as_str(), listed[0].summary.team.as_str(), listed[0].summary.chapter), ("円堂", "河川敷", 1));
        for other in ["YEEF", "YEEP", "YEEI", "YEES", "BEEF"] {
            assert!(list_for(&dir, other).is_empty(), "a YEEJ save is never listed for {other}");
        }

        // Another new game: a new file; the game saves it in slot 3 only (slots 1 and 2 blank).
        assert_eq!(crate::game::new_save_of(&root, yeej).unwrap(), "ie1jp-1.sav");
        std::fs::write(dir.join("ie1jp-1.sav"), make_yeej_save([(false, None), (false, None), (true, Some((2, 7200, 3, &endo, &area, true)))])).unwrap();
        let ids: Vec<String> = list_for(&dir, "YEEJ").into_iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&"ie1jp.sav".to_string()) && ids.contains(&"ie1jp-1.sav".to_string()), "{ids:?}");
        assert_eq!(list_for(&dir, "YEEJ").iter().find(|s| s.id == "ie1jp-1.sav").unwrap().summary.chapter, 3);

        // Every slot deleted in the game: the file stays on disk but is no longer a save.
        std::fs::write(dir.join("ie1jp-1.sav"), make_yeej_save([(false, Some((2, 7200, 3, &endo, &area, true))), (false, None), (false, None)])).unwrap();
        assert_eq!(list_for(&dir, "YEEJ").iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["ie1jp.sav"]);
        assert!(dir.join("ie1jp-1.sav").is_file());
        let _ = std::fs::remove_dir_all(&root);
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
        // With the warning on (the window's default), another version of the same game asks first
        // (`saves.otherVersion` names it and the version played); « Import anyway » imports it.
        let yeep = root.join("YEEP.sav");
        let e: serde_json::Value = serde_json::from_str(&import_checked(&dir, &yeep, Some("YEEF"), true).unwrap_err()).unwrap();
        assert_eq!((e["code"].as_str(), e["params"]["code"].as_str(), e["params"]["current"].as_str()), (Some("saves.otherVersion"), Some("YEEP"), Some("YEEF")));
        assert!(import_checked(&dir, &root.join("YEEF.sav"), Some("YEEF"), true).is_ok());
        assert!(import_checked(&dir, &yeep, Some("YEEF"), false).is_ok());
        // Listed together, but only the YEEF save is the French cartridge's own: the others need
        // the player's "play anyway" (other_version gives their code).
        for s in list_for(&dir, "YEEF") {
            let other = other_version(&dir, &s.id, "YEEF");
            assert_eq!(other.is_none(), s.summary.code == "YEEF", "{}", s.id);
            assert_eq!(other_version(&dir, &s.id, &s.summary.code), None);
        }
        assert_eq!(other_version(&dir, "../outside.sav", "YEEF"), None);
        assert_eq!(other_version(&dir, "missing.sav", "YEEF"), None);

        // Cross-game / cross-layout imports are rejected cleanly instead of imported-and-hidden.
        let yeef_src = root.join("YEEF.sav");
        assert_eq!(code_of(&import_for(&dir, &yeef_src, Some("YEEJ")).unwrap_err()).as_deref(), Some("saves.otherGame"));
        assert_eq!(code_of(&import_for(&dir, &yeef_src, Some("BEEF")).unwrap_err()).as_deref(), Some("saves.otherGame"));
        // The message names the exact version of the save (the interface adds its title, region and language).
        let e: serde_json::Value = serde_json::from_str(&import_for(&dir, &yeef_src, Some("BEEF")).unwrap_err()).unwrap();
        assert_eq!((e["params"]["version"].as_str(), e["params"]["code"].as_str()), (Some("YEEF"), Some("YEEF")));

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

    /// Builds a synthetic 64 KiB IE3 3DS (`ina3{O,B,S}_save.dat`) container with all 4 IEEE CRC32s.
    #[allow(clippy::too_many_arguments)]
    fn make_ie3_save(
        slot_active: u8,
        has_extra: bool,
        play_frames: u32,
        chapter: u8,
        level: u8,
        members: u8,
        player: &[u8],
        team: &[u8],
        location: &[u8],
        battles_4v4_won: u32,
        matches_11v11_won: u16,
        story_step: i32,
    ) -> Vec<u8> {
        let mut d = vec![0u8; SAVE_SIZE];
        d[0x04..0x14].copy_from_slice(IE3_MAGIC);
        d[0x14..0x18].copy_from_slice(&4u32.to_le_bytes()); // save_count
        d[0x18..0x1C].copy_from_slice(&IE3_SCHEMA_VERSION.to_le_bytes());
        d[0x1C..0x20].copy_from_slice(&IE3_RECORD_OFFSET.to_le_bytes());
        d[0x24] = slot_active;
        d[0x25] = u8::from(has_extra);
        let hcrc = crc32fast::hash(&d[0x04..0x40]);
        d[0x00..0x04].copy_from_slice(&hcrc.to_le_bytes());

        if slot_active == 0 {
            return d;
        }

        // Body fields
        d[IE3_BATTLES_4V4_OFFSET..IE3_BATTLES_4V4_OFFSET + 4].copy_from_slice(&battles_4v4_won.to_le_bytes());
        d[IE3_MATCHES_11V11_OFFSET..IE3_MATCHES_11V11_OFFSET + 2].copy_from_slice(&matches_11v11_won.to_le_bytes());
        let loc_len = location.len().min(IE3_LOCATION_LEN);
        d[IE3_LOCATION_OFFSET..IE3_LOCATION_OFFSET + loc_len].copy_from_slice(&location[..loc_len]);
        d[IE3_STORY_STEP_OFFSET..IE3_STORY_STEP_OFFSET + 4].copy_from_slice(&story_step.to_le_bytes());

        // Extra region sample byte + CRC
        if has_extra {
            d[IE3_EXTRA_OFFSET] = 0x5A;
            let ecrc = crc32fast::hash(&d[IE3_EXTRA_OFFSET..IE3_EXTRA_END]);
            d[IE3_EXTRA_CRC_OFFSET..IE3_EXTRA_CRC_OFFSET + 4].copy_from_slice(&ecrc.to_le_bytes());
        }

        // Summary fields
        let bcrc = crc32fast::hash(&d[IE3_BODY_OFFSET..IE3_BODY_END]);
        d[0x44..0x48].copy_from_slice(&bcrc.to_le_bytes());
        d[0x48..0x4C].copy_from_slice(&SAVE_VERSION.to_le_bytes());
        d[0x4C..0x50].copy_from_slice(&IE3_RECORD_SIZE.to_le_bytes());
        d[0x50..0x54].copy_from_slice(&play_frames.to_le_bytes());
        d[0x54] = chapter;
        d[0x55] = level;
        d[0x56] = 11; // active_party_count
        d[0x57] = members;
        d[0x58..0x5C].copy_from_slice(&500u32.to_le_bytes()); // prestige
        let plen = player.len().min(24);
        d[0x5C..0x5C + plen].copy_from_slice(&player[..plen]);
        let tlen = team.len().min(IE3_TEAM_LEN);
        d[0x74..0x74 + tlen].copy_from_slice(&team[..tlen]);
        // Byte 0x8B is team_rank_id and must NEVER bleed into team_name even if team fills 23 bytes.
        d[0x8B] = b'!';

        let scrc = crc32fast::hash(&d[IE3_SUMMARY_OFFSET + 4..IE3_SUMMARY_OFFSET + IE3_SUMMARY_SIZE]);
        d[IE3_SUMMARY_OFFSET..IE3_SUMMARY_OFFSET + 4].copy_from_slice(&scrc.to_le_bytes());
        d
    }

    /// Delete sets an IE3 save aside in `save-backups/`, the list shows it, and putting it back
    /// sets the current one aside in turn (one save per edition: nothing is lost).
    #[test]
    fn ie3_3ds_delete_list_and_restore_swap() {
        let dir = std::env::temp_dir().join(format!("ie-saves-3ds-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let v = crate::cartridge::version_of("AXGP").unwrap();
        let folder = dir.join("ie3ogre");
        std::fs::create_dir_all(folder.join("save")).unwrap();
        let first = make_ie3_save(1, true, 180_000, 2, 14, 15, b"Mark", b"Raimon", b"Raimon Gate", 1, 1, 12_000);
        std::fs::write(folder.join("save/ina3O_save.dat"), &first).unwrap();
        std::fs::write(folder.join("save_secure_value_0.bin"), b"sv").unwrap();
        std::fs::write(folder.join("achievements.json"), r#"{"achievements":[{"id":"first_save","unlocked":true}]}"#).unwrap();
        write_marks(&folder, Marks { modified: true, imported: false }).unwrap();

        remove_3ds(&dir, v).unwrap();
        assert!(!folder.join("save").exists() && !folder.join("achievements.json").exists());
        assert!(!marks_of(&folder).exists(), "the marks go with the save");
        let now = list_for(&dir, "AXGP");
        assert!(now[0].summary.empty, "the edition starts a new game");
        let aside = list_deleted_3ds(&dir, v);
        assert_eq!(aside.len(), 1);
        assert_eq!(aside[0].summary.chapter, 2);
        assert!(aside[0].marks.modified);
        assert!(aside[0].unlocked_achievements.contains(&"first_save".to_string()));
        assert!(code_of(&remove_3ds(&dir, v).unwrap_err()).as_deref() == Some("saves.notASave"), "nothing left to delete");

        // A new game was saved since: putting the old one back sets the new one aside.
        std::fs::create_dir_all(folder.join("save")).unwrap();
        let second = make_ie3_save(1, true, 3_600, 1, 3, 11, b"Mark", b"Raimon", b"Inazuma Town", 0, 0, 10);
        std::fs::write(folder.join("save/ina3O_save.dat"), &second).unwrap();
        let id = aside[0].id.clone();
        assert!(restore_3ds(&dir, v, "../x").is_err() && restore_3ds(&dir, v, "nope").is_err());
        assert_eq!(restore_3ds(&dir, v, &id).unwrap(), "ie3ogre");
        let back = list_for(&dir, "AXGP");
        assert_eq!(back[0].summary.chapter, 2);
        assert!(back[0].marks.modified);
        assert!(!folder.join("save_secure_value_0.bin").exists());
        let aside = list_deleted_3ds(&dir, v);
        assert_eq!(aside.len(), 1, "the newer save is the one set aside now");
        assert_eq!(aside[0].summary.chapter, 1);
        assert_ne!(aside[0].id, id);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ie3_3ds_read_metadata_four_crcs_and_german_eszett() {
        // 0x7B => 'ß' in EU text decoding alongside Shift-JIS right single quote (0x81 0x66).
        assert_eq!(from_eu_text(b"Gro\x7B Stra\x7Be"), "Groß Straße");
        assert_eq!(from_eu_text(b"Mark\x81fs Street"), "Mark’s Street");

        // Full 23-byte team name verifies byte 0x8B (team_rank_id = '!') is excluded.
        let team_23 = b"Inazuma Japan All Stars";
        assert_eq!(team_23.len(), 23);
        let valid = make_ie3_save(
            1,
            true,
            2_682_000, // 745 min at 60 FPS
            4,
            28,
            22,
            b"Gro\x7B",
            team_23,
            b"Mark\x81fs Street",
            3,
            2,
            10_400,
        );
        let (s, stats) = read_ie3_detailed(&valid);
        assert!(s.valid && !s.empty && !s.unknown);
        assert_eq!(s.code, "IE3");
        assert_eq!((s.play_frames, s.chapter, s.finished, s.level, s.members), (2_682_000, 4, false, 28, 22));
        assert_eq!(s.player, "Groß");
        assert_eq!(s.team, "Inazuma Japan All Stars");
        assert_eq!(s.location, "Mark’s Street");
        assert_eq!((stats.battles_4v4_won, stats.matches_11v11_won, stats.story_step, stats.prestige), (3, 2, 10_400, 500));
        // saves::read() also dispatches valid 3DS IE3 saves cleanly.
        assert_eq!(read(&valid), s);

        // Chapter > 10 clamps chapter to 10 and sets finished = true.
        let cleared = make_ie3_save(1, true, 500_000, 11, 55, 40, b"Mark", b"Inazuma Japan", b"Titanic Stadium", 10, 8, 99_999);
        let sc = read_ie3(&cleared);
        assert!(sc.valid && !sc.empty && !sc.unknown);
        assert_eq!((sc.chapter, sc.finished), (10, true));

        // slot_active == 0: valid but empty.
        let empty = make_ie3_save(0, true, 0, 0, 0, 0, b"", b"", b"", 0, 0, 0);
        let se = read_ie3(&empty);
        assert!(se.valid && se.empty && !se.unknown);

        // slot_active == 2: flagged corrupt.
        let corrupt_slot = make_ie3_save(2, true, 1000, 1, 1, 1, b"Mark", b"Raimon", b"Raimon Gate", 0, 0, 10_040);
        let scs = read_ie3(&corrupt_slot);
        assert!(scs.valid && scs.empty && scs.unknown);

        // has_extra == 0 ignores extra region bytes.
        let mut no_extra = make_ie3_save(1, false, 7200, 2, 10, 11, b"Mark", b"Raimon", b"Shopping Area", 1, 0, 10_200);
        no_extra[IE3_EXTRA_OFFSET + 10] ^= 0xFF;
        let sne = read_ie3(&no_extra);
        assert!(sne.valid && !sne.empty && !sne.unknown);

        // Corrupting any of the 4 CRC-protected regions marks the save unknown/corrupt.
        for flip_offset in [0x14usize, 0x55, 0x0568, IE3_EXTRA_OFFSET + 4] {
            let mut bad = valid.clone();
            bad[flip_offset] ^= 0x01;
            let sb = read_ie3(&bad);
            assert!(sb.valid && sb.empty && sb.unknown, "flip at 0x{flip_offset:x} should fail CRC");
        }
    }

    #[test]
    fn ie3_3ds_folder_metadata_empty_and_merged_achievements() {
        let dir = std::env::temp_dir().join(format!("ie-saves-ie3-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ogre_save = dir.join("ie3ogre/save");
        std::fs::create_dir_all(&ogre_save).unwrap();

        // 1. Pre-allocated zero-filled ina3O_save.dat must be marked empty (not a fake save).
        std::fs::write(ogre_save.join("ina3O_save.dat"), vec![0u8; SAVE_SIZE]).unwrap();
        let zeroed = list_for(&dir, "AXGP");
        assert_eq!(zeroed.len(), 1);
        assert!(zeroed[0].summary.valid && zeroed[0].summary.empty && !zeroed[0].summary.unknown);
        assert!(zeroed[0].unlocked_achievements.is_empty());

        // 2. Formatted empty save (slot_active == 0) is also marked empty while preserving achievements.json.
        let ach_json = r#"{
  "version": 1,
  "achievements": [
    {"id": "first_launch", "unlocked": true},
    {"id": "first_save", "unlocked": true},
    {"id": "photographer", "unlocked": true}
  ]
}"#;
        std::fs::write(dir.join("ie3ogre/achievements.json"), ach_json).unwrap();
        std::fs::write(ogre_save.join("ina3O_save.dat"), make_ie3_save(0, true, 0, 0, 0, 0, b"", b"", b"", 0, 0, 0)).unwrap();
        let formatted_empty = list_for(&dir, "AXGP");
        assert_eq!(formatted_empty.len(), 1);
        assert!(formatted_empty[0].summary.empty && !formatted_empty[0].summary.unknown);
        assert_eq!(formatted_empty[0].unlocked_achievements, vec!["first_launch", "first_save", "photographer"]);

        // 3. Active Chapter 11 (finished) save with 4v4 + 11v11 wins merges & deduplicates achievements.
        let active = make_ie3_save(
            1,
            true,
            1_080_000,
            11,
            48,
            32,
            b"Mark",
            b"Inazuma Japan",
            b"Raimon Gate",
            5,
            3,
            40_000,
        );
        std::fs::write(ogre_save.join("ina3O_save.dat"), &active).unwrap();
        let got = list_for(&dir, "AXGP");
        assert_eq!(got.len(), 1);
        let s = &got[0];
        assert_eq!(s.id, "ie3ogre");
        assert_eq!(s.summary.code, "AXGP");
        assert!(!s.summary.empty && !s.summary.unknown && s.summary.finished);
        assert_eq!((s.summary.chapter, s.summary.level, s.summary.members, s.summary.play_frames), (10, 48, 32, 1_080_000));
        assert_eq!((s.summary.player.as_str(), s.summary.team.as_str(), s.summary.location.as_str()), ("Mark", "Inazuma Japan", "Raimon Gate"));
        // first_save appears once (deduplicated between achievements.json and derived list).
        assert_eq!(s.unlocked_achievements.iter().filter(|a| a.as_str() == "first_save").count(), 1);
        for want in [
            "first_launch", "photographer", "first_save", "kickoff_story",
            "first_4v4_win", "first_11v11_win",
            "chapter_02", "chapter_03", "chapter_04", "chapter_05", "chapter_06",
            "chapter_07", "chapter_08", "chapter_09", "chapter_10", "story_finished",
        ] {
            assert!(s.unlocked_achievements.iter().any(|a| a == want), "missing derived achievement {want}");
        }

        // 4. Fallback directly inside saves/<stem>/ina3B_save.dat (without save/ subfolder) works too.
        let bomb_dir = dir.join("ie3bomb");
        std::fs::create_dir_all(&bomb_dir).unwrap();
        let ch3 = make_ie3_save(1, true, 360_000, 3, 19, 16, b"Axel", b"Inazuma Japan", b"Shopping Area", 1, 0, 12_000);
        std::fs::write(bomb_dir.join("ina3B_save.dat"), &ch3).unwrap();
        let bomb = list_for(&dir, "AXBP");
        assert_eq!(bomb.len(), 1);
        assert_eq!((bomb[0].summary.player.as_str(), bomb[0].summary.chapter, bomb[0].summary.location.as_str()), ("Axel", 3, "Shopping Area"));
        assert!(bomb[0].unlocked_achievements.contains(&"first_4v4_win".to_string()));
        assert!(!bomb[0].unlocked_achievements.contains(&"first_11v11_win".to_string()));
        assert!(bomb[0].unlocked_achievements.contains(&"chapter_03".to_string()));
        assert!(!bomb[0].unlocked_achievements.contains(&"chapter_04".to_string()));

        // 5. Corrupt .dat is marked unknown + empty and derives zero achievements.
        let mut corrupt = ch3;
        corrupt[0x0568] ^= 0xFF;
        std::fs::write(bomb_dir.join("ina3B_save.dat"), &corrupt).unwrap();
        let bad = list_for(&dir, "AXBP");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].summary.empty && bad[0].summary.unknown);
        assert!(bad[0].unlocked_achievements.is_empty());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ie3_3ds_import_validation_and_placement() {
        let root = std::env::temp_dir().join(format!("ie-import-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();

        let valid = make_ie3_save(1, true, 180_000, 2, 14, 15, b"Mark", b"Inazuma Japan", b"Raimon Gate", 1, 1, 12_000);
        let src_ok = root.join("external_ie3.dat");
        std::fs::write(&src_ok, &valid).unwrap();

        // Pre-existing secure value in saves/ie3ogre/ must be cleared on import so the 3DS engine accepts the save.
        std::fs::create_dir_all(dir.join("ie3ogre")).unwrap();
        std::fs::write(dir.join("ie3ogre/save_secure_value_0.bin"), b"stale").unwrap();

        assert_eq!(import_for(&dir, &src_ok, Some("AXGP")).unwrap(), "ie3ogre");
        assert!(dir.join("ie3ogre/save/ina3O_save.dat").is_file());
        assert!(!dir.join("ie3ogre/save_secure_value_0.bin").exists());
        assert_eq!(read_marks(&dir.join("ie3ogre")), Marks { modified: false, imported: true });

        // Edition-specific filenames for Bomb Blast (AXBP) and Lightning Bolt (AXSZ).
        assert_eq!(import_for(&dir, &src_ok, Some("AXBP")).unwrap(), "ie3bomb");
        assert!(dir.join("ie3bomb/save/ina3B_save.dat").is_file());
        assert_eq!(import_for(&dir, &src_ok, Some("AXSZ")).unwrap(), "ie3spark-esit");
        assert!(dir.join("ie3spark-esit/save/ina3S_save.dat").is_file());

        // Reject zero-filled, formatted-empty, corrupt, garbage, and DS saves on 3DS import.
        let src_zero = root.join("zero.dat");
        std::fs::write(&src_zero, vec![0u8; SAVE_SIZE]).unwrap();
        assert_eq!(code_of(&import_for(&dir, &src_zero, Some("AXGP")).unwrap_err()).as_deref(), Some("saves.empty"));

        let src_empty = root.join("empty.dat");
        std::fs::write(&src_empty, make_ie3_save(0, true, 0, 0, 0, 0, b"", b"", b"", 0, 0, 0)).unwrap();
        assert_eq!(code_of(&import_for(&dir, &src_empty, Some("AXGP")).unwrap_err()).as_deref(), Some("saves.empty"));

        let mut bad = valid.clone();
        bad[0x50] ^= 1;
        let src_corrupt = root.join("corrupt.dat");
        std::fs::write(&src_corrupt, &bad).unwrap();
        assert_eq!(code_of(&import_for(&dir, &src_corrupt, Some("AXGP")).unwrap_err()).as_deref(), Some("saves.corrupt"));

        let src_junk = root.join("junk.dat");
        std::fs::write(&src_junk, b"not a save").unwrap();
        assert_eq!(code_of(&import_for(&dir, &src_junk, Some("AXGP")).unwrap_err()).as_deref(), Some("saves.notIe2"));

        let src_ds = root.join("ie2.sav");
        std::fs::write(&src_ds, save(Some(3), true)).unwrap();
        assert_eq!(code_of(&import_for(&dir, &src_ds, Some("AXGP")).unwrap_err()).as_deref(), Some("saves.otherGame"));

        // Reject IE3 3DS saves when importing into a DS edition.
        assert_eq!(code_of(&import_for(&dir, &src_ok, Some("BEEF")).unwrap_err()).as_deref(), Some("saves.otherGame"));
        assert_eq!(code_of(&import_for(&dir, &src_ok, Some("YEEF")).unwrap_err()).as_deref(), Some("saves.otherGame"));

        let _ = std::fs::remove_dir_all(&root);
    }

    /// The edition that made an IE3 save is recorded beside it (file name at import, cartridge
    /// at play), shown as its code in the list, follows it when set aside, and another edition's
    /// save is reported so the launcher asks « Play anyway » (owner, 2026-12-20: even Fire/Ice).
    #[test]
    fn ie3_3ds_origin_marker_and_other_version() {
        let root = std::env::temp_dir().join(format!("ie-origin-3ds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&dir).unwrap();
        let ogre = crate::cartridge::version_of("AXGP").unwrap();
        let ogre_z = crate::cartridge::version_of("AXGZ").unwrap();
        let valid = make_ie3_save(1, true, 180_000, 2, 14, 15, b"Mark", b"Raimon", b"Raimon Gate", 1, 1, 12_000);

        assert_eq!(ie3_edition_of_file_name(Path::new("/x/ina3B_save.dat")), Some('B'));
        assert_eq!(ie3_edition_of_file_name(Path::new("ina3s_save (1).sav")), Some('S'));
        assert_eq!(ie3_edition_of_file_name(Path::new("backup-ina3O_save.dat")), Some('O'));
        assert_eq!(ie3_edition_of_file_name(Path::new("ina3X_save.dat")), None);
        assert_eq!(ie3_edition_of_file_name(Path::new("mysave.dat")), None);
        assert_eq!(ie3_edition_letter("AXBZ"), Some('B'));

        // No save, no marker: nothing to ask; an old save without a marker is the edition's own.
        assert_eq!(other_version_3ds(&dir, ogre), None);
        std::fs::create_dir_all(dir.join("ie3ogre/save")).unwrap();
        std::fs::write(dir.join("ie3ogre/save/ina3O_save.dat"), &valid).unwrap();
        assert_eq!(other_version_3ds(&dir, ogre), None);
        assert_eq!(list_for(&dir, "AXGP")[0].summary.code, "AXGP");

        // Bomb Blast's file imported into Team Ogre Attacks!: another version (same pack: AXBP).
        let bomb_file = root.join("ina3B_save.dat");
        std::fs::write(&bomb_file, &valid).unwrap();
        import_for(&dir, &bomb_file, Some("AXGP")).unwrap();
        assert_eq!(read_ie3_origin_file(&ie3_origin_of(&dir.join("ie3ogre"))).unwrap().edition.as_deref(), Some("B"));
        assert_eq!(other_version_3ds(&dir, ogre).as_deref(), Some("AXBP"));
        assert_eq!(list_for(&dir, "AXGP")[0].summary.code, "AXBP");
        // The same file under the Spanish/Italian pack is AXBZ.
        import_for(&dir, &bomb_file, Some("AXGZ")).unwrap();
        assert_eq!(other_version_3ds(&dir, ogre_z).as_deref(), Some("AXBZ"));
        // Playing it anyway keeps the marker: the launcher asks again next time.
        claim_ie3_origin(&dir, ogre).unwrap();
        assert_eq!(other_version_3ds(&dir, ogre).as_deref(), Some("AXBP"));

        // Its own edition's file: no question; a file without an edition name clears the marker.
        let own = root.join("ina3O_save.dat");
        std::fs::write(&own, &valid).unwrap();
        import_for(&dir, &own, Some("AXGP")).unwrap();
        assert_eq!(other_version_3ds(&dir, ogre), None);
        import_for(&dir, &bomb_file, Some("AXGP")).unwrap();
        let plain = root.join("mysave.dat");
        std::fs::write(&plain, &valid).unwrap();
        import_for(&dir, &plain, Some("AXGP")).unwrap();
        assert!(!ie3_origin_of(&dir.join("ie3ogre")).exists());
        assert_eq!(other_version_3ds(&dir, ogre), None);

        // A save played by its cartridge gets that exact code: AXGP's save under AXGZ is another
        // language pack, so the launcher asks.
        claim_ie3_origin(&dir, ogre).unwrap();
        assert_eq!(read_ie3_origin_file(&ie3_origin_of(&dir.join("ie3ogre"))).unwrap().code.as_deref(), Some("AXGP"));
        std::fs::create_dir_all(dir.join("ie3ogre-esit/save")).unwrap();
        std::fs::copy(dir.join("ie3ogre/save/ina3O_save.dat"), dir.join("ie3ogre-esit/save/ina3O_save.dat")).unwrap();
        std::fs::copy(ie3_origin_of(&dir.join("ie3ogre")), ie3_origin_of(&dir.join("ie3ogre-esit"))).unwrap();
        assert_eq!(other_version_3ds(&dir, ogre_z).as_deref(), Some("AXGP"));

        // The marker follows the save when it is set aside and put back.
        import_for(&dir, &bomb_file, Some("AXGP")).unwrap();
        remove_3ds(&dir, ogre).unwrap();
        assert!(!ie3_origin_of(&dir.join("ie3ogre")).exists());
        let aside = list_deleted_3ds(&dir, ogre);
        assert_eq!(aside[0].summary.code, "AXBP");
        restore_3ds(&dir, ogre, &aside[0].id).unwrap();
        assert_eq!(other_version_3ds(&dir, ogre).as_deref(), Some("AXBP"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Live read-only smoke test against local IE3 3DS milestones (outside the repository).
    #[test]
    #[ignore]
    fn real_ie3_3ds_nine_milestones_smoke() {
        let milestones_dir = std::env::var_os("IE3_MILESTONES_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(std::env::var_os("HOME").expect("HOME set"))
                    .join(".cache/ie3-play/milestones")
            });
        let mut files: Vec<_> = std::fs::read_dir(&milestones_dir)
            .expect("milestones dir present")
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "dat"))
            .collect();
        files.sort();
        assert_eq!(files.len(), 9, "expected 9 milestone .dat files");

        let tmp = std::env::temp_dir().join(format!("ie3-milestones-smoke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let save_dir = tmp.join("ie3ogre/save");
        std::fs::create_dir_all(&save_dir).unwrap();

        for path in &files {
            let bytes = std::fs::read(path).unwrap();
            let (s, stats) = read_ie3_detailed(&bytes);
            assert!(s.valid && !s.empty && !s.unknown, "{path:?} failed 4-CRC32 check");
            assert!(s.chapter >= 1 && s.play_frames > 0 && !s.location.is_empty(), "{path:?} missing metadata: {s:?}");
            // Verify Mark's Street Shift-JIS apostrophe decodes cleanly.
            if path.file_name().is_some_and(|n| n == "ch1_marks_street.dat") {
                assert_eq!(s.location, "Mark’s Street");
            }
            // Also smoke-test list_for & derived achievements without leaving files in /tmp.
            std::fs::write(save_dir.join("ina3O_save.dat"), &bytes).unwrap();
            let listed = list_for(&tmp, "AXGP");
            assert_eq!(listed.len(), 1);
            assert!(!listed[0].summary.empty && !listed[0].summary.unknown);
            assert!(listed[0].unlocked_achievements.contains(&"first_save".to_string()));
            assert!(listed[0].unlocked_achievements.contains(&"kickoff_story".to_string()));
            assert_eq!(listed[0].unlocked_achievements.contains(&"first_4v4_win".to_string()), stats.battles_4v4_won >= 1);
            assert_eq!(listed[0].unlocked_achievements.contains(&"first_11v11_win".to_string()), stats.matches_11v11_won >= 1);
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// The four European IE1 cartridges, which share one save layout (`Version::saves` "ie1").
    const IE1_EU: [&str; 4] = ["YEEF", "YEEP", "YEEI", "YEES"];

    /// A European IE1 save as the game writes it (`runtime/src/savedata.cpp`): `INAZUMA_11_EU`, the
    /// cartridge's own code at 0x14 (the real `ie1en` and `ie1it` games write YEEP and YEEI), the
    /// slot flag at 0x24. `None`: the chip the game formats at its first start (header only,
    /// summary left at 0xFF: never saved); `Some((chapter, player, team))` in the game's letters.
    fn ie1_eu_game_save(code: &str, slot: Option<(u8, &[u8], &[u8])>) -> Vec<u8> {
        let mut d = vec![0xFFu8; SAVE_SIZE];
        d[4..0x40].fill(0);
        d[4..0x14].copy_from_slice(b"INAZUMA_11_EU\0\0\0");
        d[0x14..0x18].copy_from_slice(code.as_bytes());
        d[0x18..0x1C].copy_from_slice(&SAVE_VERSION.to_le_bytes());
        d[0x1C..0x20].copy_from_slice(&(SUMMARY_OFFSET as u32).to_le_bytes());
        if let Some((chapter, player, team)) = slot {
            d[0x24] = 1;
            d[0x40..0xC0].fill(0);
            d[0x48..0x4C].copy_from_slice(&SAVE_VERSION.to_le_bytes());
            d[0x50..0x54].copy_from_slice(&7_200u32.to_le_bytes());
            d[0x54..0x58].copy_from_slice(&[chapter, 5, 1, 11]);
            d[0x5C..0x5C + player.len()].copy_from_slice(player);
            d[0x74..0x74 + team.len()].copy_from_slice(team);
            let c = crc32fast::hash(&d[0x44..0xC0]);
            d[0x40..0x44].copy_from_slice(&c.to_le_bytes());
        }
        let c = crc32fast::hash(&d[4..0x40]);
        d[0..4].copy_from_slice(&c.to_le_bytes());
        d
    }

    /// Bug 1.7.c (owner, Windows, 2026-12-17: "the IE1 save, saved in the game or imported, does
    /// not show in the launcher"), the whole path for each European IE1 cartridge: Play with no
    /// save picks a file and writes it to `<stem>.ini` (`[game] save`); the game reads that ini and
    /// writes `<data>/saves/<that file>` (`arm7_card.cpp`, `default_backup_file`: checked with the
    /// real `ie1en` game, which loaded `saves/mark-1.sav` from `ie1en.ini`); the Saves page lists
    /// that file for this cartridge and the other European ones, never for YEEJ or IE2.
    #[test]
    fn ie1_eu_in_game_save_is_listed_for_every_edition() {
        for code in IE1_EU {
            let root = std::env::temp_dir().join(format!("ie1-in-game-{code}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let dir = root.join("saves");
            let v = crate::cartridge::version_of(code).unwrap();
            assert_eq!((v.game, v.saves), ("ie1", "ie1"), "{code}");

            // Play, new game: the game is told which file to write.
            let first = crate::game::new_save_of(&root, v).unwrap();
            assert_eq!(first, format!("{}.sav", v.stem), "{code}");
            let ini = std::fs::read_to_string(crate::game::ini_of(&root, v)).unwrap();
            assert_eq!(crate::game::ini_get(&ini, "game", "save").as_deref(), Some(first.as_str()), "{code}");

            // First start: the game formats the chip. Not a save yet; the next new game reuses it.
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(&first), ie1_eu_game_save(code, None)).unwrap();
            assert!(list_for(&dir, code).is_empty(), "{code}");
            assert_eq!(crate::game::new_save_of(&root, v).unwrap(), first, "{code}");

            // The player saves in the game (name with an accent: É = 0xD9).
            std::fs::write(dir.join(&first), ie1_eu_game_save(code, Some((2, b"\xD9ric", b"Raimon")))).unwrap();
            for cart in IE1_EU {
                let listed = list_for(&dir, cart);
                assert_eq!(listed.len(), 1, "{code} save under {cart}");
                let s = &listed[0];
                assert_eq!((s.id.as_str(), s.summary.code.as_str(), s.summary.player.as_str(), s.summary.chapter), (first.as_str(), code, "Éric", 2));
            }
            for other in ["YEEJ", "BEEF", "BEBP"] {
                assert!(list_for(&dir, other).is_empty(), "{code} save under {other}");
            }

            // Another new game takes a new file; the first stays the one to continue.
            assert_eq!(crate::game::new_save_of(&root, v).unwrap(), format!("{}-1.sav", v.stem), "{code}");
            crate::game::choose_save_of(&root, &first, v).unwrap();
            assert_eq!(crate::game::current_save_of(&root, v), Some(first), "{code}");
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// The same bug through Import, with the files players have: the game's `.sav`, a DeSmuME `.dsv`
    /// (64 KiB + its footer; the owner's save is one) and a flashcard dump padded to 512 KiB, of
    /// every European IE1 cartridge, imported under every European IE1 cartridge: listed (cut to
    /// 64 KiB, marked imported); refused with a clear error under YEEJ and IE2.
    #[test]
    fn ie1_eu_import_sav_dsv_and_padded_is_listed() {
        let root = std::env::temp_dir().join(format!("ie1-import-dsv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&root).unwrap();
        for made_by in IE1_EU {
            let raw = ie1_eu_game_save(made_by, Some((3, b"Mark", b"Raimon")));
            let mut dsv = raw.clone();
            dsv.extend_from_slice(b"|<--Snip above here to create a raw sav by excluding this DeSmuME savedata footer:");
            dsv.resize(SAVE_SIZE + 122, 0);
            let mut padded = raw.clone();
            padded.resize(512 * 1024, 0xFF);
            for (ext, bytes) in [("sav", &raw), ("dsv", &dsv), ("sav", &padded)] {
                let src = root.join(format!("{made_by}.{ext}"));
                std::fs::write(&src, bytes).unwrap();
                for cart in IE1_EU {
                    let id = import_for(&dir, &src, Some(cart)).unwrap();
                    assert!(id.ends_with(".sav"), "{id}");
                    assert_eq!(std::fs::read(dir.join(&id)).unwrap(), raw, "{made_by}.{ext} under {cart}: the 64 KiB chip");
                    for shown in IE1_EU {
                        let s = list_for(&dir, shown).into_iter().find(|s| s.id == id);
                        let s = s.unwrap_or_else(|| panic!("{made_by}.{ext} imported under {cart}, not listed under {shown}"));
                        assert_eq!((s.summary.code.as_str(), s.summary.chapter, s.marks.imported), (made_by, 3, true));
                    }
                }
                for other in ["YEEJ", "BEEF", "BEBP"] {
                    assert_eq!(code_of(&import_for(&dir, &src, Some(other)).unwrap_err()).as_deref(), Some("saves.otherGame"), "{made_by}.{ext} under {other}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The decoders against the game's own font (FONT12 of the French IE1 and European IE2
    /// cartridges, read on 2026-12-19): 0x7B is drawn as ß, 0xA5 as ¿, 0xDF as ¡, and the one-byte
    /// letters are the engine's `config/*/charset.tsv` (identical for IE1 and IE2, every region).
    /// Japanese IE1 keeps Shift-JIS: full-width katakana, kanji, half-width katakana.
    #[test]
    fn save_names_follow_the_game_font() {
        let table: Vec<(u8, char)> = EU_CHARSET_HIGH.iter().enumerate().filter_map(|(i, c)| c.map(|c| (0xA1 + i as u8, c))).collect();
        assert_eq!(table.len(), 62);
        for code in ["YEEF", "YEEP", "YEEI", "YEES", "BEEF", "BEBF", "BEEP", "BEBP", "BEEI", "BEBI", "BEES", "BEBS"] {
            for &(b, c) in &table {
                assert_eq!(from_save_text(&[b], code), c.to_string(), "{code} {b:#04x}");
                assert_eq!(encode_eu_text(&c.to_string(), 1), Some(vec![b]), "{code} {c}");
            }
            assert_eq!(from_save_text(b"Gro\x7B", code), "Groß", "{code}");
            assert_eq!(from_save_text(b"\xD9\xB6\xC2\xA5\xDF\xCC", code), "Éœñ¿¡ü", "{code}");
        }
        // The launcher's mod editor reads the same one-byte letters from the cartridge.
        for &(b, c) in &table {
            assert_eq!(crate::editor::decode(&[b]), c.to_string(), "editor {b:#04x}");
        }
        // YEEJ: イナズマ (full-width katakana), 円堂守 (kanji), ｲﾅｽﾞﾏ (half-width katakana).
        let s = read(&make_named_yeej(&[0x83, 0x43, 0x83, 0x69, 0x83, 0x59, 0x83, 0x7D], &[0x89, 0x7E, 0x93, 0xB0, 0x8E, 0xE7]));
        assert_eq!((s.code.as_str(), s.player.as_str(), s.team.as_str()), ("YEEJ", "イナズマ", "円堂守"));
        assert_eq!(from_save_text(&[0xB2, 0xC5, 0xBD, 0xDE, 0xCF], "YEEJ"), "ｲﾅｽﾞﾏ");
    }

    fn make_named_yeej(player: &[u8], team: &[u8]) -> Vec<u8> {
        make_yeej_save([(true, Some((1, 600, 1, player, team, true))), (false, None), (false, None)])
    }

    /// The owner's real European IE1 save (`.sav` or `.dsv`), local only, prints no name:
    ///   IE_SAVE=…/save.dsv cargo test --lib saves::tests::real_ie1_eu_save -- --ignored --nocapture
    /// Imported under every European IE1 cartridge, as is and renamed `.sav`: listed, 64 KiB,
    /// marked imported; refused under YEEJ and IE2.
    #[test]
    #[ignore]
    fn real_ie1_eu_save_import_and_listing() {
        let Ok(path) = std::env::var("IE_SAVE") else { return };
        let data = std::fs::read(&path).unwrap();
        let s = read(&data);
        assert!(s.valid && !s.empty && !s.unknown, "a European IE1 save with a valid slot");
        assert_eq!(crate::cartridge::version_of_save(&s.code).map(|v| v.saves), Some("ie1"), "{}", s.code);
        let root = std::env::temp_dir().join(format!("ie1-real-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("saves");
        std::fs::create_dir_all(&root).unwrap();
        let ext = Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("sav").to_string();
        for name in [format!("real.{ext}"), "real-renamed.sav".to_string()] {
            let src = root.join(&name);
            std::fs::write(&src, &data).unwrap();
            for cart in IE1_EU {
                let id = import_for(&dir, &src, Some(cart)).unwrap();
                assert_eq!(std::fs::read(dir.join(&id)).unwrap(), data[..SAVE_SIZE], "{name} under {cart}");
                for shown in IE1_EU {
                    let l = list_for(&dir, shown);
                    let got = l.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("{name} imported under {cart}, not listed under {shown}"));
                    assert!(got.marks.imported && got.summary.player == s.player && got.summary.chapter == s.chapter);
                }
            }
            for other in ["YEEJ", "BEEF"] {
                assert_eq!(code_of(&import_for(&dir, &src, Some(other)).unwrap_err()).as_deref(), Some("saves.otherGame"));
            }
        }
        println!("{} ({} bytes): chapter {}, level {}, {} members: listed under {IE1_EU:?}", s.code, data.len(), s.chapter, s.level, s.members);
        let _ = std::fs::remove_dir_all(&root);
    }
}
