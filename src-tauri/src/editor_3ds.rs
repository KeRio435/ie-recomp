//! The editor's Inazuma Eleven 3 page (roadmap 4.3.b and 7.6, owner's rule of 2026-12-20: what IE1
//! and IE2 have, IE3 gets): the tables the launcher reads from a European 3DS cartridge
//! (`archive_op.fa`, a Level-5 `B123` archive in the RomFS) — players (`unitbase.dat`,
//! `unitno.dat`, `unitstat.dat`), special techniques (`command.dat`, `command.STR`), teams
//! (`team.pkb`), items (`item.dat`) and experience curves (`lvup_exp.dat`). The layouts are those
//! of the 3DS engine's `docs/IE3-DATA.md` (its `tools/ie3_data.py`), reimplemented here.
//!
//! What can be changed:
//! - players: names (full and short) in one language; in every language the experience curve,
//!   position, element, the girl flag, FP, TP and the seven stats at level 1 and 99, and the four
//!   special techniques with the level each is learnt at;
//! - special techniques: name in one language; in every language the type, element, power and TP;
//! - teams: name in one language; in every language the formation, kits, captain and the 36
//!   places (player and shirt number).
//!
//! Checked in the game (2026-12-22, chapter 2 save, match against Big Waves): stats, the techniques
//! a player learns (a level-1 technique is learnt at once), a technique's TP and a team's players
//! show as changed. The game draws the special techniques' names in its menus and the teams'
//! names on the match screens (« VS », scoreboard, penalties) from pictures
//! (`a_data_replace/command_technique`, `vs_school_name`, `score_school`, `pk_school_name`): a new
//! name is drawn into them too (`write_name_pictures`, `name_pictures.rs`).
//!
//! The 3DS engine's mods replace a file of the archive with `include/<its archive path>` (its
//! `docs/MODS.md`, "Level-5 archives"), so the editor writes whole tables:
//! `mods/editor-<stem>/include/<lang>/<tree>/data_iz/logic/<table>`, plus `editor.json` (the
//! changes, read back here) and `mod.ini` (`game = <code>`). Unlike the DS editor's BPS patches,
//! these tables are the cartridge's own data: the mod is made on the player's computer from their
//! own cartridge and is not for sharing. Every byte the editor does not change stays as the
//! cartridge has it.
//!
//! `unitbase.dat` records (104 bytes, identical in every language but for the names):
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | 0x00 | 28 | full name (European letters, NUL-ended) — per language, checked in game |
//! | 0x1C | 16 | short name — per language |
//! | 0x2C | 32 | Japanese name (Shift-JIS), the same in every language |
//! | 0x4C | 1 | experience curve (`lvup_exp.dat` record, 0: none) |
//! | 0x5A | 1 | 1 boy, 2 girl (Celia, Silvia, Nelly, Sue, Victoria…: 2) |
//! | 0x5D | 1 | position in the high nibble: 2 GK, 4 DF, 6 MF, 8 FW (as IE2's 0x55); low nibble kept |
//! | 0x62 | 1 | element: 1 wind, 2 wood, 3 fire, 4 earth (as IE2) |
//!
//! `unitstat.dat` (72 bytes a player, same order): every byte hidden as `rotl2(value) ^ 0xAD`, the
//! fields at scattered offsets (`STAT_PAIRS`, `STAT_CURVES`, `STAT_TECHS`). `command.dat` (36
//! bytes): type 0x00, TP 0x04, power 0x06 (one byte: 0x07 is another field, not zero on 40 techniques,
//! 34 to 38 on the five « … Plus » skills, one each), element 0x08, partners 0x0A, name index 0x18 (×32 in
//! `command.STR`). `team.pkb` (352 bytes): name 0x00 (32), number 0x20, formation 0x22, kits
//! 0x26, captain 0x2E, 36 places of 8 bytes from 0x40 (uid, shirt, place number, 2 unknown, 0).

use crate::cartridge_3ds::{B123Index, RomFs3ds};
use crate::editor::{ELEMENTS, POSITIONS};
use crate::error::fail;
use crate::name_pictures;
use crate::save_edit::{
    ie3_item_name, ie3_lang_order, ie3_tree_order, read_b123_table, IE3_COMMAND_NAME_IDX_OFFSET, IE3_COMMAND_RECORD,
    IE3_COMMAND_STR_RECORD, IE3_ITEM_RECORD, IE3_TECH_KINDS, IE3_UNIT_CURVE_OFFSET, IE3_UNIT_NAME_LEN, IE3_UNIT_RECORD,
    ITEM_COUNT, LEVELS,
};
use crate::saves::{encode_eu_text, from_eu_text};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use std::path::Path;

const SHORT_OFFSET: usize = 0x1C;
const SHORT_LEN: usize = 16;
const GENDER_OFFSET: usize = 0x5A;
const POSITION_OFFSET: usize = 0x5D;
pub(crate) const ELEMENT_OFFSET: usize = 0x62;
/// The longest names (bytes of the game's letters; one byte is left for the NUL).
pub const NAME_MAX: usize = IE3_UNIT_NAME_LEN - 1;
pub const SHORT_MAX: usize = SHORT_LEN - 1;
pub const TECH_NAME_MAX: usize = IE3_COMMAND_STR_RECORD - 1;
pub const TEAM_NAME_MAX: usize = TEAM_NAME_LEN - 1;

/// `unitstat.dat`: 72 bytes a player, in `unitbase.dat`'s order.
pub(crate) const STAT_RECORD: usize = 72;
/// The (level 1, level 99) bytes of FP, TP, Kick, Body, Control, Guard, Speed, Stamina, Guts.
pub(crate) const STAT_PAIRS: [(usize, usize); 9] = [(1, 5), (3, 9), (15, 16), (29, 10), (25, 32), (27, 18), (35, 30), (41, 42), (37, 38)];
/// The nine growth curves (1 to 5); which is which is not known yet: kept in this order.
pub(crate) const STAT_CURVES: [usize; 9] = [7, 11, 17, 21, 23, 31, 33, 39, 43];
/// The 4 special techniques: (id low byte, id high byte, level it is learnt at).
pub(crate) const STAT_TECHS: [(usize, usize, usize); 4] = [(49, 40, 45), (51, 52, 47), (57, 44, 53), (59, 60, 55)];
/// A technique learnt by an event or a manual, not by level.
pub const LEARN_EVENT: u8 = 100;
/// `command.dat` field offsets.
pub(crate) const CMD_TP: usize = 0x04;
pub(crate) const CMD_POWER: usize = 0x06;
pub(crate) const CMD_ELEMENT: usize = 0x08;
pub(crate) const CMD_PARTNERS: usize = 0x0A;
/// The technique ids a `unitstat.dat` record can hold.
const TECH_IDS: usize = 0x200;
/// `team.pkb`: 352 bytes a team.
pub(crate) const TEAM_RECORD: usize = 352;
const TEAM_NAME_LEN: usize = 32;
const TEAM_NUMBER: usize = 0x20;
const TEAM_FORMATION: usize = 0x22;
const TEAM_KIT: usize = 0x26;
const TEAM_CAPTAIN: usize = 0x2E;
const TEAM_PLACES: usize = 0x40;
pub const PLACES: usize = 36;
const SHIRT_MAX: u16 = 99;

/// A hidden `unitstat.dat` byte read: `rotr2(stored ^ 0xAD)`.
pub fn stat_byte(raw: u8) -> u8 {
    (raw ^ 0xAD).rotate_right(2)
}

/// A `unitstat.dat` byte as stored: `rotl2(value) ^ 0xAD` (a zero is stored 0xAD).
pub fn stat_raw(value: u8) -> u8 {
    value.rotate_left(2) ^ 0xAD
}

/// One edited table: which file, which language, the game's table and the edited one.
#[derive(Debug, Clone)]
pub struct Edited<'a> {
    /// `unitbase.dat`, `unitstat.dat`, `command.dat`, `command.STR` or `team.pkb`.
    pub file: &'static str,
    pub lang: String,
    pub game: &'a [u8],
    pub now: Vec<u8>,
}

/// A special technique a player learns, and the level it is learnt at (1: from the start;
/// `LEARN_EVENT`: not by level). `id` 0: none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Learn {
    pub id: u16,
    pub level: u8,
}

/// A player's `unitstat.dat` record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    /// FP, TP, Kick, Body, Control, Guard, Speed, Stamina, Guts: [level 1, level 99].
    pub values: [[u8; 2]; 9],
    /// The nine growth curves (1 to 5), shown but not changed (which is which is not known).
    pub curves: [u8; 9],
    pub techniques: [Learn; 4],
}

/// A player of `unitbase.dat`: its record number, its id (`unitno.dat`), names, experience curve,
/// position, element, the girl flag and, when `unitstat.dat` is there, its stats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub id: u16,
    #[serde(default)]
    pub uid: u16,
    pub name: String,
    #[serde(default)]
    pub short: String,
    /// The `lvup_exp.dat` curve it levels up with (0: none).
    pub curve: u8,
    /// `GK`, `DF`, `MF`, `FW` (empty: none).
    #[serde(default)]
    pub position: String,
    /// `wind`, `wood`, `fire`, `earth` (empty: none).
    #[serde(default)]
    pub element: String,
    #[serde(default)]
    pub female: bool,
    /// None: no `unitstat.dat` (or not sent: left as it is).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
}

/// A special technique of `command.dat`, named from `command.STR`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Technique {
    pub id: u16,
    pub name: String,
    /// `dribble`, `block`, `shoot`, `catch` or `skill` (`editor.kinds.*`).
    pub kind: String,
    /// `wind`, `wood`, `fire`, `earth` (empty: none).
    #[serde(default)]
    pub element: String,
    #[serde(default)]
    pub tp: u16,
    /// One byte (0 to 255): `command.dat` 0x06.
    #[serde(default)]
    pub power: u16,
    /// 0: alone; 1 or 2: the partners it needs (Dragon Tornado: 1). Read only.
    #[serde(default)]
    pub partners: u8,
}

/// A team of `team.pkb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Team {
    pub id: u16,
    /// The team's number (read only).
    #[serde(default)]
    pub number: u16,
    pub name: String,
    pub formation: u16,
    pub kit: u16,
    /// A player uid (0: none).
    pub captain: u16,
    /// The 36 places: [player uid (0: empty), shirt number].
    pub places: Vec<[u16; 2]>,
}

/// An item of `item.dat` (its number is the save's inventory index).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: u16,
    pub name: String,
}

/// An experience curve of `lvup_exp.dat`: the experience needed for levels 2 to 99.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Curve {
    pub id: u8,
    pub xp: Vec<u32>,
    /// How many players use it (with the editor's changes).
    pub players: u32,
}

/// What the editor shows, and where each table was read (`<lang>/<tree>/data_iz/logic/…`).
#[derive(Debug, Clone, Serialize)]
pub struct Data {
    pub game: &'static str,
    /// The cartridge language the players' names were read in (`en`, `fr`, `de`, `es`, `it`).
    pub lang: String,
    /// The language the techniques' and teams' names were read in.
    pub text_lang: String,
    /// The languages that have their own players' names (`unitbase.dat`), in the cartridge's order.
    pub langs: Vec<String>,
    /// The players as the editor mod makes them, names in `lang`.
    pub players: Vec<Player>,
    /// The game's own records of the players the mod changes (names in `lang`).
    pub game_players: Vec<Player>,
    /// Every player the mod changes (names in other languages too).
    pub changed_ids: Vec<u16>,
    pub techniques: Vec<Technique>,
    pub game_techniques: Vec<Technique>,
    pub changed_techniques: Vec<u16>,
    pub teams: Vec<Team>,
    pub game_teams: Vec<Team>,
    pub changed_teams: Vec<u16>,
    pub items: Vec<Item>,
    pub curves: Vec<Curve>,
    pub sources: Vec<String>,
    /// The players can be changed (their `unitbase.dat` was found).
    pub editable: bool,
    /// The stats and special techniques of the players can be changed (`unitstat.dat` was found).
    pub stats: bool,
    pub techniques_editable: bool,
    pub teams_editable: bool,
}

/// What the mod changes in every language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Common {
    pub id: u16,
    pub curve: u8,
    pub position: String,
    pub element: String,
    pub female: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<Stats>,
}

/// What the mod changes in one language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Names {
    pub id: u16,
    pub name: String,
    pub short: String,
}

/// What the mod changes of a technique in every language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechCommon {
    pub id: u16,
    pub kind: String,
    pub element: String,
    pub tp: u16,
    pub power: u16,
}

/// What the mod changes of a team in every language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamCommon {
    pub id: u16,
    pub formation: u16,
    pub kit: u16,
    pub captain: u16,
    pub places: Vec<[u16; 2]>,
}

/// A technique's or a team's name in one language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub id: u16,
    pub name: String,
}

/// `editor.json`: what the mod changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Edits {
    #[serde(default)]
    pub players: Vec<Common>,
    /// Language (`en`…) -> names changed in it.
    #[serde(default)]
    pub names: BTreeMap<String, Vec<Names>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techniques: Vec<TechCommon>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub technique_names: BTreeMap<String, Vec<Named>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<TeamCommon>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub team_names: BTreeMap<String, Vec<Named>>,
}

impl Edits {
    /// The players changed, in any language.
    pub fn ids(&self) -> BTreeSet<u16> {
        self.players.iter().map(|c| c.id).chain(self.names.values().flatten().map(|n| n.id)).collect()
    }

    /// The techniques changed, in any language.
    pub fn technique_ids(&self) -> BTreeSet<u16> {
        self.techniques.iter().map(|c| c.id).chain(self.technique_names.values().flatten().map(|n| n.id)).collect()
    }

    /// The teams changed, in any language.
    pub fn team_ids(&self) -> BTreeSet<u16> {
        self.teams.iter().map(|c| c.id).chain(self.team_names.values().flatten().map(|n| n.id)).collect()
    }
}

/// One table in each language that has it: (language, table), in `ie3_lang_order` order.
pub type Copies = Vec<(String, Vec<u8>)>;

/// The editor's tables of a cartridge, in every language of its tree.
#[derive(Debug, Clone, Default)]
pub struct Units {
    /// `inazuma3_ogre` or `inazuma3`.
    pub tree: &'static str,
    /// `unitbase.dat`.
    pub copies: Copies,
    /// `unitno.dat` (each record's player id).
    pub uids: Vec<u8>,
    /// The curves of `lvup_exp.dat` that have values.
    pub curve_ids: Vec<u8>,
    /// `unitstat.dat`.
    pub stats: Copies,
    /// `command.dat`.
    pub commands: Copies,
    /// `command.STR`.
    pub strs: Copies,
    /// `team.pkb`.
    pub teams: Copies,
}

/// The archive path of a language's table.
pub fn table_path(lang: &str, tree: &str, name: &str) -> String {
    format!("{lang}/{tree}/data_iz/logic/{name}")
}

/// The editor's mod for a version: `editor-<stem>` (`editor-ie3ogre`…), one per cartridge.
pub fn mod_id(v: &crate::cartridge::Version) -> String {
    format!("editor-{}", v.stem)
}

pub(crate) fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn put16(d: &mut [u8], at: usize, v: u16) {
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn record(table: &[u8], id: u16) -> Option<&[u8]> {
    table.get(id as usize * IE3_UNIT_RECORD..(id as usize + 1) * IE3_UNIT_RECORD)
}

fn rec_of(table: &[u8], size: usize, id: u16) -> Option<&[u8]> {
    table.get(id as usize * size..(id as usize + 1) * size)
}

fn rec_mut(table: &mut [u8], size: usize, id: u16) -> Option<&mut [u8]> {
    table.get_mut(id as usize * size..(id as usize + 1) * size)
}

/// The copy of a language, or of the first language in `ie3_lang_order(lang)` that has one.
pub(crate) fn copy_lang<'a>(copies: &'a Copies, lang: Option<&str>) -> Option<&'a (String, Vec<u8>)> {
    ie3_lang_order(lang).into_iter().find_map(|l| copies.iter().find(|(c, _)| c == l))
}

/// A player as a `unitbase.dat` record has it (without stats).
pub fn player_of(rec: &[u8], id: u16, uid: u16) -> Player {
    let pos = rec[POSITION_OFFSET] >> 4;
    Player {
        id,
        uid,
        name: from_eu_text(&rec[..IE3_UNIT_NAME_LEN]),
        short: from_eu_text(&rec[SHORT_OFFSET..SHORT_OFFSET + SHORT_LEN]),
        curve: rec[IE3_UNIT_CURVE_OFFSET],
        position: pos.is_multiple_of(2).then(|| POSITIONS.get(pos as usize / 2)).flatten().copied().unwrap_or_default().to_string(),
        element: ELEMENTS.get(rec[ELEMENT_OFFSET] as usize).copied().unwrap_or_default().to_string(),
        female: rec[GENDER_OFFSET] == 2,
        stats: None,
    }
}

/// A player's stats as a `unitstat.dat` record has them.
pub fn stats_of(rec: &[u8]) -> Stats {
    let v = |o: usize| stat_byte(rec[o]);
    Stats {
        values: STAT_PAIRS.map(|(a, b)| [v(a), v(b)]),
        curves: STAT_CURVES.map(v),
        techniques: STAT_TECHS.map(|(lo, hi, lv)| Learn { id: v(lo) as u16 | (v(hi) as u16) << 8, level: v(lv) }),
    }
}

/// A technique as a `command.dat` record has it, named from `command.STR` (None: not a special
/// technique, or no name).
pub fn technique_of(rec: &[u8], id: u16, strs: &[u8]) -> Option<Technique> {
    let &(_, kind) = IE3_TECH_KINDS.iter().find(|(k, _)| *k == rec[0])?;
    let at = u16_at(rec, IE3_COMMAND_NAME_IDX_OFFSET) as usize * IE3_COMMAND_STR_RECORD;
    let name = from_eu_text(strs.get(at..at + IE3_COMMAND_STR_RECORD)?);
    (!name.trim().is_empty()).then(|| Technique {
        id,
        name,
        kind: kind.to_string(),
        element: ELEMENTS.get(rec[CMD_ELEMENT] as usize).copied().unwrap_or_default().to_string(),
        tp: u16_at(rec, CMD_TP),
        power: rec[CMD_POWER] as u16,
        partners: rec[CMD_PARTNERS],
    })
}

/// A team as a `team.pkb` record has it.
pub fn team_of(rec: &[u8], id: u16) -> Team {
    Team {
        id,
        number: u16_at(rec, TEAM_NUMBER),
        name: from_eu_text(&rec[..TEAM_NAME_LEN]),
        formation: u16_at(rec, TEAM_FORMATION),
        kit: u16_at(rec, TEAM_KIT),
        captain: u16_at(rec, TEAM_CAPTAIN),
        places: (0..PLACES).map(|k| [u16_at(rec, TEAM_PLACES + 8 * k), rec[TEAM_PLACES + 8 * k + 2] as u16]).collect(),
    }
}

fn bad(what: &str, value: impl std::fmt::Display) -> String {
    fail("editor.badValue").with("what", what).with("value", value).into()
}

/// A name in the game's letters, 1 to `max` bytes.
fn enc_name(name: &str, max: usize) -> Result<Vec<u8>, String> {
    encode_eu_text(name.trim(), max).filter(|b| !b.is_empty()).ok_or_else(|| fail("editor.badNameMax").with("name", name).with("max", max).into())
}

/// Writes `b` at `at`, the rest of the `len` bytes cleared.
fn put_text(rec: &mut [u8], at: usize, len: usize, b: &[u8]) {
    rec[at..at + len].fill(0);
    rec[at..at + b.len()].copy_from_slice(b);
}

/// Writes in `rec` the fields of `want` that differ from what `rec` holds (a field left as the
/// game has it keeps its bytes); names only with `names`. Checks every value first.
fn apply(rec: &mut [u8], want: &Player, names: bool, curve_ids: &[u8]) -> Result<(), String> {
    let now = player_of(rec, want.id, 0);
    let mut name = None;
    let mut short = None;
    if names {
        let enc = |s: &str, max: usize| encode_eu_text(s.trim(), max).filter(|b| !b.is_empty() || max == SHORT_MAX);
        if want.name != now.name {
            name = Some(enc(&want.name, NAME_MAX).ok_or_else(|| String::from(fail("editor.badNameMax").with("name", &want.name).with("max", NAME_MAX)))?);
        }
        if want.short != now.short {
            short = Some(enc(&want.short, SHORT_MAX).ok_or_else(|| String::from(fail("editor.badNameMax").with("name", &want.short).with("max", SHORT_MAX)))?);
        }
    }
    let curve = (want.curve != now.curve).then_some(want.curve);
    if curve.is_some_and(|c| !curve_ids.contains(&c)) {
        return Err(bad("curve", want.curve));
    }
    let position = match (want.position != now.position).then(|| POSITIONS.iter().position(|p| !p.is_empty() && *p == want.position)) {
        None => None,
        Some(Some(i)) => Some(i as u8 * 2),
        Some(None) => return Err(bad("position", &want.position)),
    };
    let element = match (want.element != now.element).then(|| ELEMENTS.iter().position(|e| !e.is_empty() && *e == want.element)) {
        None => None,
        Some(Some(i)) => Some(i as u8),
        Some(None) => return Err(bad("element", &want.element)),
    };
    if let Some(b) = name {
        put_text(rec, 0, IE3_UNIT_NAME_LEN, &b);
    }
    if let Some(b) = short {
        put_text(rec, SHORT_OFFSET, SHORT_LEN, &b);
    }
    if let Some(c) = curve {
        rec[IE3_UNIT_CURVE_OFFSET] = c;
    }
    if let Some(p) = position {
        rec[POSITION_OFFSET] = (p << 4) | (rec[POSITION_OFFSET] & 0x0F);
    }
    if let Some(e) = element {
        rec[ELEMENT_OFFSET] = e;
    }
    if want.female != now.female {
        rec[GENDER_OFFSET] = if want.female { 2 } else { 1 };
    }
    Ok(())
}

/// Writes in a `unitstat.dat` record the values of `want` that differ from it (the other bytes
/// stay). A technique is 0 or one of the `techs` records; a level 1 to `LEARN_EVENT`.
fn apply_stats(rec: &mut [u8], want: &Stats, techs: usize) -> Result<(), String> {
    let now = stats_of(rec);
    for (w, n) in want.techniques.iter().zip(&now.techniques) {
        if w.id != n.id && (w.id as usize >= techs.clamp(1, TECH_IDS)) {
            return Err(bad("technique", w.id));
        }
        if w.level != n.level && !(1..=LEARN_EVENT).contains(&w.level) {
            return Err(bad("level", w.level));
        }
    }
    for (w, n) in want.curves.iter().zip(&now.curves) {
        if w != n && !(1..=5).contains(w) {
            return Err(bad("curve", w));
        }
    }
    let mut put = |o: usize, v: u8| {
        if stat_byte(rec[o]) != v {
            rec[o] = stat_raw(v);
        }
    };
    for ((a, b), [l1, l99]) in STAT_PAIRS.iter().zip(want.values) {
        put(*a, l1);
        put(*b, l99);
    }
    for (o, v) in STAT_CURVES.iter().zip(want.curves) {
        put(*o, v);
    }
    for ((lo, hi, lv), t) in STAT_TECHS.iter().zip(want.techniques) {
        put(*lo, (t.id & 0xFF) as u8);
        put(*hi, (t.id >> 8) as u8);
        put(*lv, t.level);
    }
    Ok(())
}

/// Writes in a `command.dat` record the fields of `want` that differ from it.
fn apply_technique(rec: &mut [u8], want: &TechCommon) -> Result<(), String> {
    let kind = IE3_TECH_KINDS.iter().find(|(_, n)| *n == want.kind).map(|(k, _)| *k).ok_or_else(|| bad("kind", &want.kind))?;
    let now_element = ELEMENTS.get(rec[CMD_ELEMENT] as usize).copied().unwrap_or_default();
    let element = match (want.element != now_element).then(|| ELEMENTS.iter().position(|e| !e.is_empty() && *e == want.element)) {
        None => None,
        Some(Some(i)) => Some(i as u8),
        Some(None) => return Err(bad("element", &want.element)),
    };
    if rec[0] != kind {
        rec[0] = kind;
    }
    if let Some(e) = element {
        rec[CMD_ELEMENT] = e;
    }
    let power = u8::try_from(want.power).map_err(|_| bad("power", want.power))?;
    if u16_at(rec, CMD_TP) != want.tp {
        put16(rec, CMD_TP, want.tp);
    }
    // Power is the byte at 0x06; 0x07 is another field, kept.
    rec[CMD_POWER] = power;
    Ok(())
}

/// What a team's fields may be: the formations and kits teams of the game have, the player uids.
struct TeamRules {
    formations: BTreeSet<u16>,
    kits: BTreeSet<u16>,
    uids: BTreeSet<u16>,
}

/// Writes in a `team.pkb` record the fields of `want` that differ from it. A new place is
/// numbered as the game does (its place number), an emptied place is cleared.
fn apply_team(rec: &mut [u8], want: &TeamCommon, rules: &TeamRules) -> Result<(), String> {
    let now = team_of(rec, want.id);
    if want.places.len() > PLACES {
        return Err(bad("places", want.places.len()));
    }
    let places: Vec<[u16; 2]> = (0..PLACES).map(|k| want.places.get(k).copied().unwrap_or([0, 0])).collect();
    if want.formation != now.formation && !rules.formations.contains(&want.formation) {
        return Err(bad("formation", want.formation));
    }
    if want.kit != now.kit && !rules.kits.contains(&want.kit) {
        return Err(bad("kit", want.kit));
    }
    for (k, (w, n)) in places.iter().zip(&now.places).enumerate() {
        if w != n && w[0] != 0 && ((!rules.uids.is_empty() && !rules.uids.contains(&w[0])) || w[1] > SHIRT_MAX) {
            return Err(bad("place", format!("{} ({} #{})", k + 1, w[0], w[1])));
        }
    }
    if want.captain != now.captain && want.captain != 0 && !places.iter().any(|p| p[0] == want.captain) {
        return Err(bad("captain", want.captain));
    }
    for (at, v) in [(TEAM_FORMATION, want.formation), (TEAM_KIT, want.kit), (TEAM_CAPTAIN, want.captain)] {
        if u16_at(rec, at) != v {
            put16(rec, at, v);
        }
    }
    for (k, (w, n)) in places.iter().zip(&now.places).enumerate() {
        if w == n {
            continue;
        }
        let e = TEAM_PLACES + 8 * k;
        if w[0] == 0 {
            rec[e..e + 8].fill(0);
            continue;
        }
        if n[0] == 0 {
            rec[e..e + 8].fill(0);
            rec[e + 3] = k as u8 + 1;
        }
        put16(rec, e, w[0]);
        rec[e + 2] = w[1] as u8;
    }
    Ok(())
}

impl Units {
    /// Reads the editor's tables of an opened IE3 RomFS (the cartridge's own tree first: the
    /// first that has players or techniques).
    pub fn read<R: Read + Seek>(b123: &B123Index, romfs: &mut RomFs3ds<R>) -> Option<Units> {
        let trees = ie3_tree_order(romfs.product_code());
        let mut curve_ids = Vec::new();
        for tree in trees {
            if let Some(lvup) = read_b123_table(b123, romfs, &format!("{tree}/data_iz/logic/lvup_exp.dat")) {
                curve_ids = curves_of(&lvup).iter().map(|c| c.id).collect();
                break;
            }
        }
        for tree in trees {
            let mut all = |name: &str| -> Copies {
                ie3_lang_order(None)
                    .into_iter()
                    .filter_map(|lang| read_b123_table(b123, romfs, &table_path(lang, tree, name)).map(|t| (lang.to_string(), t)))
                    .collect()
            };
            let copies = all("unitbase.dat");
            let commands = all("command.dat");
            if copies.is_empty() && commands.is_empty() {
                continue;
            }
            let (stats, strs, teams) = (all("unitstat.dat"), all("command.STR"), all("team.pkb"));
            let uids = copies.first().and_then(|(first, _)| read_b123_table(b123, romfs, &table_path(first, tree, "unitno.dat"))).unwrap_or_default();
            return Some(Units { tree, copies, uids, curve_ids, stats, commands, strs, teams });
        }
        None
    }

    /// The `unitbase.dat` copy of a language, or of the first language in `ie3_lang_order(lang)`.
    fn copy(&self, lang: Option<&str>) -> Option<&(String, Vec<u8>)> {
        copy_lang(&self.copies, lang)
    }

    fn uid(&self, id: u16) -> u16 {
        self.uids.get(id as usize * 2..id as usize * 2 + 2).map(|b| u16_at(b, 0)).unwrap_or(0)
    }

    /// The `unitstat.dat` record of a player in the language `lang` (or the first that has one).
    fn stat_record<'a>(stats: &'a Copies, lang: &str, id: u16) -> Option<&'a [u8]> {
        copy_lang(stats, Some(lang)).and_then(|(_, t)| rec_of(t, STAT_RECORD, id))
    }

    /// The player `id` as `table` has it.
    fn player(&self, table: &[u8], id: u16) -> Option<Player> {
        record(table, id).map(|r| player_of(r, id, self.uid(id)))
    }

    /// The player `id` with its stats, as the tables `unit` and `stats` (of language `lang`) have it.
    fn player_with(&self, unit: &[u8], stats: &Copies, lang: &str, id: u16) -> Option<Player> {
        let mut p = self.player(unit, id)?;
        p.stats = Self::stat_record(stats, lang, id).map(stats_of);
        Some(p)
    }

    /// The number of records of `command.dat` (the technique ids a player can learn).
    fn technique_count(&self) -> usize {
        self.commands.first().map(|(_, t)| t.len() / IE3_COMMAND_RECORD).unwrap_or(TECH_IDS)
    }

    fn team_rules(&self, team: &[u8]) -> TeamRules {
        let teams: Vec<Team> = team.chunks_exact(TEAM_RECORD).enumerate().map(|(i, r)| team_of(r, i as u16)).collect();
        TeamRules {
            formations: teams.iter().map(|t| t.formation).collect(),
            kits: teams.iter().map(|t| t.kit).collect(),
            uids: self.uids.chunks_exact(2).map(|b| u16_at(b, 0)).filter(|&u| u != 0).collect(),
        }
    }

    /// The tables with the edits, every language of every table.
    pub fn apply(&self, edits: &Edits) -> Result<Vec<Edited<'_>>, String> {
        let mut out = Vec::new();
        for (lang, table) in &self.copies {
            let mut now = table.clone();
            for c in &edits.players {
                let Some(mut p) = self.player(&now, c.id) else { return Err(bad("player", c.id)) };
                (p.curve, p.position, p.element, p.female) = (c.curve, c.position.clone(), c.element.clone(), c.female);
                apply(&mut now[c.id as usize * IE3_UNIT_RECORD..][..IE3_UNIT_RECORD], &p, false, &self.curve_ids)?;
            }
            for n in edits.names.get(lang).into_iter().flatten() {
                let Some(mut p) = self.player(&now, n.id) else { return Err(bad("player", n.id)) };
                (p.name, p.short) = (n.name.clone(), n.short.clone());
                apply(&mut now[n.id as usize * IE3_UNIT_RECORD..][..IE3_UNIT_RECORD], &p, true, &self.curve_ids)?;
            }
            out.push(Edited { file: "unitbase.dat", lang: lang.clone(), game: table.as_slice(), now });
        }
        let techs = self.technique_count();
        for (lang, table) in &self.stats {
            let mut now = table.clone();
            for c in &edits.players {
                let Some(s) = &c.stats else { continue };
                let rec = rec_mut(&mut now, STAT_RECORD, c.id).ok_or_else(|| bad("player", c.id))?;
                apply_stats(rec, s, techs)?;
            }
            out.push(Edited { file: "unitstat.dat", lang: lang.clone(), game: table.as_slice(), now });
        }
        for (lang, table) in &self.commands {
            let mut now = table.clone();
            for c in &edits.techniques {
                let rec = rec_mut(&mut now, IE3_COMMAND_RECORD, c.id).ok_or_else(|| bad("technique", c.id))?;
                apply_technique(rec, c)?;
            }
            out.push(Edited { file: "command.dat", lang: lang.clone(), game: table.as_slice(), now });
        }
        for (lang, table) in &self.strs {
            let mut now = table.clone();
            let cmd = self.commands.iter().find(|(l, _)| l == lang).map(|(_, t)| t.as_slice());
            for n in edits.technique_names.get(lang).into_iter().flatten() {
                let at = cmd.and_then(|c| rec_of(c, IE3_COMMAND_RECORD, n.id)).map(|r| u16_at(r, IE3_COMMAND_NAME_IDX_OFFSET) as usize * IE3_COMMAND_STR_RECORD);
                let Some(at) = at.filter(|&a| a + IE3_COMMAND_STR_RECORD <= now.len()) else { return Err(bad("technique", n.id)) };
                if from_eu_text(&now[at..at + IE3_COMMAND_STR_RECORD]) != n.name {
                    let b = enc_name(&n.name, TECH_NAME_MAX)?;
                    put_text(&mut now, at, IE3_COMMAND_STR_RECORD, &b);
                }
            }
            out.push(Edited { file: "command.STR", lang: lang.clone(), game: table.as_slice(), now });
        }
        for (lang, table) in &self.teams {
            let mut now = table.clone();
            let rules = self.team_rules(table);
            for c in &edits.teams {
                let rec = rec_mut(&mut now, TEAM_RECORD, c.id).ok_or_else(|| bad("team", c.id))?;
                apply_team(rec, c, &rules)?;
            }
            for n in edits.team_names.get(lang).into_iter().flatten() {
                let rec = rec_mut(&mut now, TEAM_RECORD, n.id).ok_or_else(|| bad("team", n.id))?;
                if from_eu_text(&rec[..TEAM_NAME_LEN]) != n.name {
                    let b = enc_name(&n.name, TEAM_NAME_MAX)?;
                    put_text(rec, 0, TEAM_NAME_LEN, &b);
                }
            }
            out.push(Edited { file: "team.pkb", lang: lang.clone(), game: table.as_slice(), now });
        }
        Ok(out)
    }

    /// The edits that make the players `sent` (names in `lang`), over `before`: the changes in
    /// every language and those of `lang` are replaced by what differs from the game in `sent`
    /// (the editor sends every player the mod changes), the names of the other languages are kept.
    /// The techniques and teams of `before` are kept.
    pub fn edits_from(&self, before: &Edits, lang: &str, sent: &[Player]) -> Result<Edits, String> {
        self.edits_from_all(before, lang, lang, sent, None, None)
    }

    /// As `edits_from`, with the techniques and teams too when they are sent (their names in
    /// `text_lang`): each sent list replaces what `before` changes of its kind.
    pub fn edits_from_all(&self, before: &Edits, lang: &str, text_lang: &str, sent: &[Player], techniques: Option<&[Technique]>, teams: Option<&[Team]>) -> Result<Edits, String> {
        let mut edits = before.clone();
        if let Some((lang, table)) = self.copy(Some(lang)) {
            edits.players.clear();
            edits.names.remove(lang);
            let mut names = Vec::new();
            let mut seen = BTreeSet::new();
            for p in sent {
                if !seen.insert(p.id) {
                    continue;
                }
                let Some(game) = self.player_with(table, &self.stats, lang, p.id) else { return Err(bad("player", p.id)) };
                let stats = p.stats.clone().filter(|s| game.stats.as_ref().is_some_and(|g| g != s));
                if (p.curve, &p.position, &p.element, p.female) != (game.curve, &game.position, &game.element, game.female) || stats.is_some() {
                    edits.players.push(Common { id: p.id, curve: p.curve, position: p.position.clone(), element: p.element.clone(), female: p.female, stats });
                }
                if (&p.name, &p.short) != (&game.name, &game.short) {
                    names.push(Names { id: p.id, name: p.name.trim().to_string(), short: p.short.trim().to_string() });
                }
            }
            if !names.is_empty() {
                edits.names.insert(lang.clone(), names);
            }
        } else if !sent.is_empty() {
            return Err(fail("editor.ie3Tables").into());
        }
        if let Some(sent) = techniques {
            let Some((tl, cmd)) = copy_lang(&self.commands, Some(text_lang)) else { return Err(fail("editor.ie3Tables").into()) };
            let Some((_, strs)) = self.strs.iter().find(|(l, _)| l == tl) else { return Err(fail("editor.ie3Tables").into()) };
            edits.techniques.clear();
            edits.technique_names.remove(tl);
            let mut names = Vec::new();
            for t in sent {
                let Some(game) = rec_of(cmd, IE3_COMMAND_RECORD, t.id).and_then(|r| technique_of(r, t.id, strs)) else { return Err(bad("technique", t.id)) };
                if (&t.kind, &t.element, t.tp, t.power) != (&game.kind, &game.element, game.tp, game.power) {
                    edits.techniques.push(TechCommon { id: t.id, kind: t.kind.clone(), element: t.element.clone(), tp: t.tp, power: t.power });
                }
                if t.name != game.name {
                    names.push(Named { id: t.id, name: t.name.trim().to_string() });
                }
            }
            if !names.is_empty() {
                edits.technique_names.insert(tl.clone(), names);
            }
        }
        if let Some(sent) = teams {
            let Some((tl, table)) = copy_lang(&self.teams, Some(text_lang)) else { return Err(fail("editor.ie3Tables").into()) };
            edits.teams.clear();
            edits.team_names.remove(tl);
            let mut names = Vec::new();
            for t in sent {
                let Some(game) = rec_of(table, TEAM_RECORD, t.id).map(|r| team_of(r, t.id)) else { return Err(bad("team", t.id)) };
                let places: Vec<[u16; 2]> = (0..PLACES).map(|k| t.places.get(k).copied().unwrap_or([0, 0])).collect();
                if t.places.len() > PLACES {
                    return Err(bad("places", t.places.len()));
                }
                if (t.formation, t.kit, t.captain, &places) != (game.formation, game.kit, game.captain, &game.places) {
                    edits.teams.push(TeamCommon { id: t.id, formation: t.formation, kit: t.kit, captain: t.captain, places });
                }
                if t.name != game.name {
                    names.push(Named { id: t.id, name: t.name.trim().to_string() });
                }
            }
            if !names.is_empty() {
                edits.team_names.insert(tl.clone(), names);
            }
        }
        // Each change is checked here, before anything is written.
        self.apply(&edits)?;
        Ok(edits)
    }
}

fn curves_of(lvup: &[u8]) -> Vec<Curve> {
    lvup.chunks_exact(4 * LEVELS)
        .enumerate()
        .filter_map(|(i, c)| {
            let xp: Vec<u32> = c.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            (i > 0 && i <= u8::MAX as usize && xp.iter().any(|&x| x > 0)).then_some(Curve { id: i as u8, xp, players: 0 })
        })
        .collect()
}

/// The edited table `file` of language `lang`.
fn edited<'a>(tables: &'a [Edited<'_>], file: &str, lang: &str) -> Option<&'a Edited<'a>> {
    tables.iter().find(|e| e.file == file && e.lang == lang)
}

/// The techniques of a `command.dat` named from `command.STR` (special techniques with a name).
fn techniques_of(cmd: &[u8], strs: &[u8]) -> Vec<Technique> {
    (1..(cmd.len() / IE3_COMMAND_RECORD).min(u16::MAX as usize))
        .filter_map(|id| technique_of(&cmd[id * IE3_COMMAND_RECORD..(id + 1) * IE3_COMMAND_RECORD], id as u16, strs))
        .collect()
}

/// Reads the editor's tables from an opened IE3 RomFS, with `edits`, names in `lang` when the
/// cartridge has it (else English, then the others). None when neither players nor techniques
/// are found.
pub fn read<R: Read + Seek>(romfs: &mut RomFs3ds<R>, lang: Option<&str>, edits: &Edits) -> Result<Option<Data>, String> {
    let Some(b123) = B123Index::open(romfs).ok().flatten() else { return Ok(None) };
    let trees = ie3_tree_order(romfs.product_code());
    let langs = ie3_lang_order(lang);
    let mut sources = Vec::new();

    let mut curves: Vec<Curve> = Vec::new();
    for tree in trees {
        let path = format!("{tree}/data_iz/logic/lvup_exp.dat");
        if let Some(lvup) = read_b123_table(&b123, romfs, &path) {
            curves = curves_of(&lvup);
            sources.push(path);
            break;
        }
    }

    let mut players = Vec::new();
    let mut game_players = Vec::new();
    let mut used_lang = None;
    let mut text_lang = None;
    let mut langs_found = Vec::new();
    let mut techniques = Vec::new();
    let mut game_techniques = Vec::new();
    let mut teams = Vec::new();
    let mut game_teams = Vec::new();
    let (mut stats, mut techniques_editable, mut teams_editable) = (false, false, false);
    if let Some(u) = Units::read(&b123, romfs) {
        let tables = u.apply(edits)?;
        if let Some((ulang, game)) = u.copy(lang) {
            let now = &edited(&tables, "unitbase.dat", ulang).expect("every copy").now;
            let stat_lang = copy_lang(&u.stats, Some(ulang)).map(|(l, _)| l.clone());
            let stats_now = stat_lang.as_ref().map(|l| (l.clone(), edited(&tables, "unitstat.dat", l).expect("every copy").now.clone()));
            let stats_now: Copies = stats_now.into_iter().collect();
            stats = !stats_now.is_empty();
            used_lang = Some(ulang.clone());
            langs_found = u.copies.iter().map(|(l, _)| l.clone()).collect();
            let changed: BTreeSet<u16> = edits.players.iter().map(|c| c.id).chain(edits.names.get(ulang).into_iter().flatten().map(|n| n.id)).collect();
            let mut seen = BTreeSet::new();
            for id in 0..(now.len() / IE3_UNIT_RECORD).min(u.uids.len() / 2) {
                let id = id as u16;
                let p = u.player_with(now, &stats_now, ulang, id).expect("in range");
                if p.uid == 0 || p.name.trim().is_empty() || !seen.insert(p.uid) {
                    continue;
                }
                if let Some(c) = curves.iter_mut().find(|c| c.id == p.curve) {
                    c.players += 1;
                }
                if changed.contains(&id) {
                    game_players.push(u.player_with(game, &u.stats, ulang, id).expect("in range"));
                }
                players.push(p);
            }
            sources.push(table_path(ulang, u.tree, "unitbase.dat"));
            sources.push(table_path(ulang, u.tree, "unitno.dat"));
            if let Some(l) = stat_lang {
                sources.push(table_path(&l, u.tree, "unitstat.dat"));
            }
        }
        // Techniques and teams named in the first language (in `lang`'s order) that has them.
        if let Some((tl, cmd)) = copy_lang(&u.commands, lang) {
            if let Some((sl, strs)) = u.strs.iter().find(|(l, _)| l == tl) {
                let cmd_now = &edited(&tables, "command.dat", tl).expect("every copy").now;
                let strs_now = &edited(&tables, "command.STR", sl).expect("every copy").now;
                techniques = techniques_of(cmd_now, strs_now);
                let changed = edits.technique_ids();
                game_techniques = techniques_of(cmd, strs).into_iter().filter(|t| changed.contains(&t.id)).collect();
                techniques_editable = true;
                text_lang = Some(tl.clone());
                sources.push(table_path(tl, u.tree, "command.dat"));
                sources.push(table_path(sl, u.tree, "command.STR"));
            }
        }
        let team_lang = text_lang.clone().or_else(|| used_lang.clone());
        if let Some((ml, game)) = copy_lang(&u.teams, team_lang.as_deref().or(lang)) {
            let team_now = &edited(&tables, "team.pkb", ml).expect("every copy").now;
            let changed = edits.team_ids();
            let named = |t: &Team| !t.name.trim().is_empty();
            teams = team_now.chunks_exact(TEAM_RECORD).enumerate().map(|(i, r)| team_of(r, i as u16)).filter(named).collect();
            game_teams = game.chunks_exact(TEAM_RECORD).enumerate().filter(|(i, _)| changed.contains(&(*i as u16))).map(|(i, r)| team_of(r, i as u16)).collect();
            teams_editable = text_lang.as_deref().is_none_or(|l| l == ml);
            text_lang.get_or_insert_with(|| ml.clone());
            sources.push(table_path(ml, u.tree, "team.pkb"));
        }
    }

    // Each other table in the first language (then tree) that has it: the language that names things.
    let mut first = |name: &str| -> Option<(String, Vec<u8>)> {
        langs.iter().find_map(|lang| {
            trees.iter().find_map(|tree| {
                let path = table_path(lang, tree, name);
                read_b123_table(&b123, romfs, &path).map(|d| (path, d))
            })
        })
    };

    let mut items = Vec::new();
    if let Some((path, raw)) = first("item.dat") {
        for (id, rec) in raw.chunks_exact(IE3_ITEM_RECORD).enumerate().take(ITEM_COUNT).skip(1) {
            let name = ie3_item_name(rec);
            if !name.trim().is_empty() {
                items.push(Item { id: id as u16, name });
            }
        }
        sources.push(path);
    }

    if players.is_empty() && techniques.is_empty() {
        return Ok(None);
    }
    let editable = !players.is_empty();
    techniques_editable &= !techniques.is_empty();
    teams_editable &= !teams.is_empty();
    let lang = used_lang.or_else(|| text_lang.clone()).unwrap_or_default();
    Ok(Some(Data {
        game: "ie3",
        text_lang: text_lang.unwrap_or_else(|| lang.clone()),
        lang,
        langs: langs_found,
        players,
        game_players,
        changed_ids: edits.ids().into_iter().collect(),
        techniques,
        game_techniques,
        changed_techniques: edits.technique_ids().into_iter().collect(),
        teams,
        game_teams,
        changed_teams: edits.team_ids().into_iter().collect(),
        items,
        curves,
        sources,
        editable,
        stats: stats && editable,
        techniques_editable,
        teams_editable,
    }))
}

/// `editor.json` of the editor's mod folder (none: no change).
pub fn read_edits(dir: &Path) -> Edits {
    std::fs::read(dir.join("editor.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes `bytes` at `path`, its folder made first.
pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| String::from(fail("fs.createFailed").with("path", parent.display()).detail(e)))?;
    }
    std::fs::write(path, bytes).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))
}

/// The records that differ between two tables of `size`-byte records.
fn changed_records<'a>(game: &'a [u8], now: &'a [u8], size: usize) -> impl Iterator<Item = u16> + 'a {
    game.chunks_exact(size).zip(now.chunks_exact(size)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i as u16)
}

/// Writes the editor's mod in `dir` for the cartridge `code`: every edited table of every
/// language that it changes (the others are removed), `editor.json` and `mod.ini`. Returns how
/// many records (players, techniques, teams) it changes (0: nothing left to load; the caller turns
/// the mod off).
pub fn write_mod(units: &Units, code: &str, dir: &Path, edits: &Edits) -> Result<usize, String> {
    let tables = units.apply(edits)?;
    let (mut players, mut techniques, mut teams) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // Which technique ids changed names: the `command.STR` records each language's techniques use.
    let mut str_names: BTreeMap<(String, u16), u16> = BTreeMap::new();
    for (lang, cmd) in &units.commands {
        for (id, rec) in cmd.chunks_exact(IE3_COMMAND_RECORD).enumerate() {
            str_names.entry((lang.clone(), u16_at(rec, IE3_COMMAND_NAME_IDX_OFFSET))).or_insert(id as u16);
        }
    }
    for e in &tables {
        let path = dir.join("include").join(table_path(&e.lang, units.tree, e.file));
        if e.game == e.now.as_slice() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        match e.file {
            "unitbase.dat" => players.extend(changed_records(e.game, &e.now, IE3_UNIT_RECORD)),
            "unitstat.dat" => players.extend(changed_records(e.game, &e.now, STAT_RECORD)),
            "command.dat" => techniques.extend(changed_records(e.game, &e.now, IE3_COMMAND_RECORD)),
            "command.STR" => techniques.extend(changed_records(e.game, &e.now, IE3_COMMAND_STR_RECORD).filter_map(|i| str_names.get(&(e.lang.clone(), i)).copied())),
            _ => teams.extend(changed_records(e.game, &e.now, TEAM_RECORD)),
        }
        write_file(&path, &e.now)?;
    }
    // Only the changes that still change a table are kept (a name typed back as the game's is not).
    let mut kept = edits.clone();
    kept.players.retain(|c| players.contains(&c.id));
    kept.names.values_mut().for_each(|v| v.retain(|n| players.contains(&n.id)));
    kept.names.retain(|_, v| !v.is_empty());
    kept.techniques.retain(|c| techniques.contains(&c.id));
    kept.technique_names.values_mut().for_each(|v| v.retain(|n| techniques.contains(&n.id)));
    kept.technique_names.retain(|_, v| !v.is_empty());
    kept.teams.retain(|c| teams.contains(&c.id));
    kept.team_names.values_mut().for_each(|v| v.retain(|n| teams.contains(&n.id)));
    kept.team_names.retain(|_, v| !v.is_empty());
    let count = players.len() + techniques.len() + teams.len();
    write_file(
        &dir.join("mod.ini"),
        format!(
            "[mod]\nname = Editor\nversion = 1\nauthor = \ngame = {code}\ndescription = Changed in the launcher's editor: {} players, {} techniques, {} teams. Made from your own cartridge: not for sharing.\n",
            players.len(),
            techniques.len(),
            teams.len()
        )
        .as_bytes(),
    )?;
    let json = serde_json::to_vec_pretty(&kept).map_err(|e| String::from(fail("fs.writeFailed").with("path", dir.display()).detail(e)))?;
    write_file(&dir.join("editor.json"), &json)?;
    Ok(count)
}

/// The language's own copy of a table (no other language in its place: a name is per language).
fn own_copy<'a>(copies: &'a Copies, lang: &str) -> Option<&'a [u8]> {
    copies.iter().find(|(l, _)| l == lang).map(|(_, t)| t.as_slice())
}

/// The name pictures to draw for `edits`: (language, kind, technique id or team number, new name,
/// the game's name).
pub fn name_picture_jobs(units: &Units, edits: &Edits) -> Vec<(String, name_pictures::Kind, u16, String, String)> {
    let mut jobs = Vec::new();
    for (lang, names) in &edits.technique_names {
        let (Some(cmd), Some(strs)) = (own_copy(&units.commands, lang), own_copy(&units.strs, lang)) else { continue };
        for n in names {
            let Some(rec) = rec_of(cmd, IE3_COMMAND_RECORD, n.id) else { continue };
            let at = u16_at(rec, IE3_COMMAND_NAME_IDX_OFFSET) as usize * IE3_COMMAND_STR_RECORD;
            let old = strs.get(at..at + IE3_COMMAND_STR_RECORD).map(from_eu_text).unwrap_or_default();
            if old != n.name {
                jobs.extend(name_pictures::TECHNIQUE_KINDS.iter().map(|&k| (lang.clone(), k, n.id, n.name.clone(), old.clone())));
            }
        }
    }
    for (lang, names) in &edits.team_names {
        let Some(team) = own_copy(&units.teams, lang) else { continue };
        for n in names {
            let Some(rec) = rec_of(team, TEAM_RECORD, n.id) else { continue };
            let t = team_of(rec, n.id);
            if t.name != n.name {
                jobs.extend(name_pictures::TEAM_KINDS.iter().map(|&k| (lang.clone(), k, t.number, n.name.clone(), t.name.clone())));
            }
        }
    }
    jobs
}

/// Draws the renamed techniques' and teams' names into the pictures the game shows in place of
/// text (the menus' special techniques, the « VS » screen, the scoreboard, the penalty screen:
/// `name_pictures.rs`), in the editor's mod beside its tables. The pictures of an earlier save
/// are removed first. Returns how many pictures it wrote.
pub fn write_name_pictures<R: Read + Seek>(units: &Units, b123: &B123Index, romfs: &mut RomFs3ds<R>, dir: &Path, edits: &Edits) -> Result<usize, String> {
    for lang in ie3_lang_order(None) {
        for folder in name_pictures::FOLDERS {
            let _ = std::fs::remove_dir_all(dir.join("include").join(format!("{lang}/{}/data_iz/a_data_replace/{folder}", units.tree)));
        }
    }
    let mut fonts: BTreeMap<&'static str, Option<name_pictures::Font>> = BTreeMap::new();
    let mut count = 0;
    for (lang, kind, n, new, old) in name_picture_jobs(units, edits) {
        let font = fonts.entry(kind.font()).or_insert_with(|| read_b123_table(b123, romfs, &format!("font/{}.bcfnt", kind.font())).and_then(|b| name_pictures::Font::parse(&b)));
        let Some(font) = font.as_ref() else { continue };
        let path = kind.path(&lang, units.tree, n);
        let Some(picture) = read_b123_table(b123, romfs, &path) else { continue };
        if let Some(drawn) = name_pictures::render(&picture, kind, font, &new, &old) {
            write_file(&dir.join("include").join(&path), &drawn)?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cartridge_3ds::tests::{synthetic_3ds_with_romfs, synthetic_b123};

    fn put16(d: &mut [u8], at: usize, v: u16) {
        d[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    /// A synthetic `unitbase.dat` (no game data): record 1 "Mark Evans" GK earth, record 2 "Gro{"
    /// (Groß) MF wind girl, with bytes the editor does not know set around them.
    fn unitbase(full1: &[u8], short1: &[u8]) -> Vec<u8> {
        let mut ub = vec![0u8; 3 * IE3_UNIT_RECORD];
        for (i, b) in ub.iter_mut().enumerate().skip(IE3_UNIT_RECORD) {
            *b = if (0x4D..0x68).contains(&(i % IE3_UNIT_RECORD)) { (i * 7 % 251) as u8 } else { 0 };
        }
        let r1 = IE3_UNIT_RECORD;
        ub[r1..r1 + full1.len()].copy_from_slice(full1);
        ub[r1 + SHORT_OFFSET..r1 + SHORT_OFFSET + short1.len()].copy_from_slice(short1);
        ub[r1 + 0x2C..r1 + 0x30].copy_from_slice(&[0x82, 0xA6, 0x82, 0xF1]);
        ub[r1 + IE3_UNIT_CURVE_OFFSET] = 2;
        ub[r1 + GENDER_OFFSET] = 1;
        ub[r1 + POSITION_OFFSET] = 0x23; // GK, low nibble 3 (kept)
        ub[r1 + ELEMENT_OFFSET] = 4;
        let r2 = 2 * IE3_UNIT_RECORD;
        ub[r2..r2 + 4].copy_from_slice(b"Gro{");
        ub[r2 + IE3_UNIT_CURVE_OFFSET] = 2;
        ub[r2 + GENDER_OFFSET] = 2;
        ub[r2 + POSITION_OFFSET] = 0x60;
        ub[r2 + ELEMENT_OFFSET] = 1;
        ub
    }

    fn lvup() -> Vec<u8> {
        let mut lvup = vec![0u8; 4 * LEVELS * 4];
        for curve in [2, 3] {
            for lv in 0..LEVELS {
                lvup[(curve * LEVELS + lv) * 4..(curve * LEVELS + lv) * 4 + 4].copy_from_slice(&(((lv + 1) * 10 * curve) as u32).to_le_bytes());
            }
        }
        lvup
    }

    fn uids() -> Vec<u8> {
        let mut no = vec![0u8; 6];
        put16(&mut no, 2, 7);
        put16(&mut no, 4, 9);
        no
    }

    fn units() -> Units {
        Units {
            tree: "inazuma3_ogre",
            copies: vec![("en".into(), unitbase(b"Mark Evans", b"Mark")), ("fr".into(), unitbase(b"Mark Evans", b"Mark"))],
            uids: uids(),
            curve_ids: vec![2, 3],
            ..Default::default()
        }
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ie3-editor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// The fields read from a record, the ones the table does not know read as empty.
    #[test]
    fn reads_a_record() {
        let ub = unitbase(b"Mark Evans", b"Mark");
        let p = player_of(record(&ub, 1).unwrap(), 1, 7);
        assert_eq!(p, Player { id: 1, uid: 7, name: "Mark Evans".into(), short: "Mark".into(), curve: 2, position: "GK".into(), element: "earth".into(), female: false, stats: None });
        let q = player_of(record(&ub, 2).unwrap(), 2, 9);
        assert_eq!((q.name.as_str(), q.position.as_str(), q.element.as_str(), q.female), ("Groß", "MF", "wind", true));
        let mut odd = record(&ub, 1).unwrap().to_vec();
        odd[POSITION_OFFSET] = 0x30;
        odd[ELEMENT_OFFSET] = 9;
        assert_eq!((player_of(&odd, 1, 7).position.as_str(), player_of(&odd, 1, 7).element.as_str()), ("", ""));
    }

    /// Read -> write -> read gives the same table; each edit changes only its own bytes.
    #[test]
    fn round_trip_and_edits_change_only_their_bytes() {
        let u = units();
        let game = u.copies[0].1.clone();
        // Every player written back as read: the table is unchanged, byte for byte.
        let mut same = game.clone();
        for id in 0..3u16 {
            let p = u.player(&game, id).unwrap();
            apply(&mut same[id as usize * IE3_UNIT_RECORD..][..IE3_UNIT_RECORD], &p, true, &u.curve_ids).unwrap();
        }
        assert_eq!(same, game);
        let sent: Vec<Player> = (1..3).map(|id| u.player(&game, id).unwrap()).collect();
        assert_eq!(u.edits_from(&Edits::default(), "en", &sent).unwrap(), Edits::default());

        let changed = |edit: &dyn Fn(&mut Player)| -> Vec<usize> {
            let mut p = u.player(&game, 1).unwrap();
            edit(&mut p);
            let mut t = game.clone();
            apply(&mut t[IE3_UNIT_RECORD..2 * IE3_UNIT_RECORD], &p, true, &u.curve_ids).unwrap();
            assert_eq!(player_of(record(&t, 1).unwrap(), 1, 7), p, "read back as written");
            (0..t.len()).filter(|&i| t[i] != game[i]).map(|i| i - IE3_UNIT_RECORD).collect()
        };
        assert_eq!(changed(&|p| p.curve = 3), [IE3_UNIT_CURVE_OFFSET]);
        assert_eq!(changed(&|p| p.position = "FW".into()), [POSITION_OFFSET]);
        assert_eq!(changed(&|p| p.element = "fire".into()), [ELEMENT_OFFSET]);
        assert_eq!(changed(&|p| p.female = true), [GENDER_OFFSET]);
        assert_eq!(changed(&|p| p.short = "Marc".into()), [SHORT_OFFSET + 3]);
        // A shorter name clears the old letters; a longer one stays inside its 28 bytes.
        assert_eq!(changed(&|p| p.name = "Max".into()), [2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(changed(&|p| p.name = "Mark Evans the Goalkeeper!".into()).iter().all(|&i| i < IE3_UNIT_NAME_LEN));
        let mut t = game.clone();
        let mut p = u.player(&game, 1).unwrap();
        p.position = "FW".into();
        apply(&mut t[IE3_UNIT_RECORD..2 * IE3_UNIT_RECORD], &p, true, &u.curve_ids).unwrap();
        assert_eq!(t[IE3_UNIT_RECORD + POSITION_OFFSET], 0x83, "the low nibble is kept");

        // Values the game cannot have are refused, before anything is written.
        for bad in [
            Player { curve: 9, ..u.player(&game, 1).unwrap() },
            Player { position: "XX".into(), ..u.player(&game, 1).unwrap() },
            Player { element: "ice".into(), ..u.player(&game, 1).unwrap() },
            Player { name: "x".repeat(NAME_MAX + 1), ..u.player(&game, 1).unwrap() },
            Player { name: " ".into(), ..u.player(&game, 1).unwrap() },
            Player { short: "y".repeat(SHORT_MAX + 1), ..u.player(&game, 1).unwrap() },
        ] {
            let mut t = game.clone();
            assert!(apply(&mut t[IE3_UNIT_RECORD..2 * IE3_UNIT_RECORD], &bad, true, &u.curve_ids).is_err(), "{bad:?}");
            assert_eq!(t, game);
        }
    }

    /// Names change in the chosen language only; the curve, position, element and girl flag in
    /// every language. The mod holds the edited tables at the engine's `include/` paths, and is
    /// emptied when everything is back as the game has it.
    #[test]
    fn mod_layout_and_languages() {
        let u = units();
        let dir = tmp("mod");
        let mut mark = u.player(&u.copies[1].1, 1).unwrap();
        mark.name = "Marc Évans".into();
        mark.curve = 3;
        let edits = u.edits_from(&Edits::default(), "fr", std::slice::from_ref(&mark)).unwrap();
        assert_eq!(edits.players, [Common { id: 1, curve: 3, position: "GK".into(), element: "earth".into(), female: false, stats: None }]);
        assert_eq!(edits.names.keys().collect::<Vec<_>>(), ["fr"]);
        assert_eq!(write_mod(&u, "AXGP", &dir, &edits).unwrap(), 1);
        let en = std::fs::read(dir.join("include/en/inazuma3_ogre/data_iz/logic/unitbase.dat")).unwrap();
        let fr = std::fs::read(dir.join("include/fr/inazuma3_ogre/data_iz/logic/unitbase.dat")).unwrap();
        assert_eq!(player_of(record(&en, 1).unwrap(), 1, 7).name, "Mark Evans");
        assert_eq!(player_of(record(&en, 1).unwrap(), 1, 7).curve, 3);
        assert_eq!(player_of(record(&fr, 1).unwrap(), 1, 7).name, "Marc Évans");
        assert_eq!(player_of(record(&fr, 1).unwrap(), 1, 7).curve, 3);
        assert_eq!(en.len(), u.copies[0].1.len());
        let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
        assert!(ini.contains("game = AXGP\n") && ini.contains("name = Editor"));
        assert_eq!(read_edits(&dir), edits);

        // An English name, then the French one back as the game's: the French name edit goes, the
        // English one and the curve stay.
        let mut mark_en = u.player(&u.copies[0].1, 1).unwrap();
        mark_en.name = "Mark the Wall".into();
        mark_en.curve = 3;
        let edits = u.edits_from(&read_edits(&dir), "en", &[mark_en]).unwrap();
        let mut back = mark.clone();
        back.name = "Mark Evans".into();
        let edits = u.edits_from(&edits, "fr", &[back]).unwrap();
        assert_eq!(write_mod(&u, "AXGP", &dir, &edits).unwrap(), 1);
        assert_eq!(read_edits(&dir).names.keys().collect::<Vec<_>>(), ["en"]);
        assert_eq!(read_edits(&dir).players.len(), 1);

        // Everything back as the game: no table left, nothing counted.
        let game_mark = u.player(&u.copies[0].1, 1).unwrap();
        let edits = u.edits_from(&read_edits(&dir), "en", std::slice::from_ref(&game_mark)).unwrap();
        let edits = u.edits_from(&edits, "fr", &[game_mark]).unwrap();
        assert_eq!(write_mod(&u, "AXGP", &dir, &edits).unwrap(), 0);
        assert!(!dir.join("include/en/inazuma3_ogre/data_iz/logic/unitbase.dat").exists());
        assert!(!dir.join("include/fr/inazuma3_ogre/data_iz/logic/unitbase.dat").exists());
        assert_eq!(read_edits(&dir), Edits::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The editor reads every table of a synthetic IE3 cartridge (no game data), in the asked
    /// language when it is there, counts each curve's players and lists where it read.
    #[test]
    fn reads_players_techniques_items_and_curves() {
        let ub = unitbase(b"Mark Evans", b"Mark");
        let ub_de = unitbase(b"Mark Evans", b"Mark");
        let mut cmd = vec![0u8; 3 * IE3_COMMAND_RECORD];
        cmd[IE3_COMMAND_RECORD] = 8;
        put16(&mut cmd[IE3_COMMAND_RECORD..], IE3_COMMAND_NAME_IDX_OFFSET, 1);
        cmd[2 * IE3_COMMAND_RECORD] = 42; // not a technique kind: skipped
        let make_strs = |n: &[u8]| {
            let mut s = vec![0u8; 2 * IE3_COMMAND_STR_RECORD];
            s[IE3_COMMAND_STR_RECORD..IE3_COMMAND_STR_RECORD + n.len()].copy_from_slice(n);
            s
        };
        let (strs_en, strs_fr) = (make_strs(b"God Hand"), make_strs(b"Main Celeste"));
        // item.dat hides each name byte as rotr6(b) ^ 0xAD at a shuffled place: record 1 empty
        // (every byte reads 0), record 2 "Rice Ball".
        let mut item = vec![0xADu8; 3 * IE3_ITEM_RECORD];
        let slots = [0usize, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 29];
        let order = [3usize, 0, 5, 8, 7, 2, 9, 12, 1, 10, 21, 4, 11, 6, 13, 16, 17, 18, 25, 14, 19, 22, 23, 26, 27, 28, 15, 24, 20];
        for (slot, pos) in slots.iter().zip(order) {
            let c = b"Rice Ball".get(pos).copied().unwrap_or(0);
            item[2 * IE3_ITEM_RECORD + slot] = c.rotate_right(6) ^ 0xAD;
        }
        let (lv, no) = (lvup(), uids());
        let b123 = synthetic_b123(&[
            ("inazuma3_ogre/data_iz/logic/lvup_exp.dat", &lv),
            ("en/inazuma3_ogre/data_iz/logic/unitbase.dat", &ub),
            ("en/inazuma3_ogre/data_iz/logic/unitno.dat", &no),
            ("en/inazuma3_ogre/data_iz/logic/command.dat", &cmd),
            ("en/inazuma3_ogre/data_iz/logic/command.STR", &strs_en),
            ("en/inazuma3_ogre/data_iz/logic/item.dat", &item),
            ("de/inazuma3_ogre/data_iz/logic/unitbase.dat", &ub_de),
            ("fr/inazuma3_ogre/data_iz/logic/command.dat", &cmd),
            ("fr/inazuma3_ogre/data_iz/logic/command.STR", &strs_fr),
        ]);
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &b123)]);

        let d = read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("fr"), &Edits::default()).unwrap().unwrap();
        assert_eq!(d.players.iter().map(|p| (p.id, p.uid, p.name.as_str())).collect::<Vec<_>>(), [(1, 7, "Mark Evans"), (2, 9, "Groß")]);
        assert_eq!(d.techniques, vec![Technique { id: 1, name: "Main Celeste".into(), kind: "catch".into(), element: String::new(), tp: 0, power: 0, partners: 0 }]);
        assert_eq!(d.text_lang, "fr");
        assert_eq!(d.items, vec![Item { id: 2, name: "Rice Ball".into() }], "an item record without a name is not listed");
        assert_eq!(d.curves.iter().map(|c| (c.id, c.players, c.xp[0], c.xp.len())).collect::<Vec<_>>(), [(2, 2, 20, LEVELS), (3, 0, 30, LEVELS)]);
        assert_eq!(d.lang, "en", "the players' names come from the English tables (no French copy)");
        assert_eq!(d.langs, ["en", "de"]);
        assert!(d.sources.contains(&"fr/inazuma3_ogre/data_iz/logic/command.STR".to_string()));
        assert!(d.editable && d.game_players.is_empty() && d.changed_ids.is_empty());

        // With the mod's changes: the players as changed, the game's records beside them.
        let edits = Edits {
            players: vec![Common { id: 2, curve: 3, position: "MF".into(), element: "wind".into(), female: true, stats: None }],
            names: BTreeMap::from([("de".to_string(), vec![Names { id: 1, name: "Mark Evans".into(), short: "Marki".into() }])]),
            ..Default::default()
        };
        let d = read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("de"), &edits).unwrap().unwrap();
        assert_eq!((d.lang.as_str(), d.players[0].short.as_str(), d.players[1].curve), ("de", "Marki", 3));
        assert_eq!(d.game_players.iter().map(|p| (p.id, p.short.as_str(), p.curve)).collect::<Vec<_>>(), [(1, "Mark", 2), (2, "", 2)]);
        assert_eq!((d.curves[0].players, d.curves[1].players, d.changed_ids.as_slice()), (1, 1, [1u16, 2].as_slice()));
        let d = read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("en"), &edits).unwrap().unwrap();
        assert_eq!((d.players[0].short.as_str(), d.game_players.len()), ("Mark", 1), "German names do not show in English");

        let d = read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("ja"), &Edits::default()).unwrap().unwrap();
        assert_eq!(d.techniques[0].name, "God Hand", "a language the cartridge lacks falls back to English");

        let empty = synthetic_b123(&[("en/inazuma3_ogre/other.bin", b"noop")]);
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &empty)]);
        assert!(read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("en"), &Edits::default()).unwrap().is_none());
    }

    /// Synthetic tables beside `units()` (no game data): `unitstat.dat` with Mark's stats and
    /// techniques, `command.dat` + `command.STR` with three techniques (the French names shifted
    /// to other records), `team.pkb` with two teams.
    fn full_units() -> Units {
        let mut u = units();
        let mut stat = vec![stat_raw(0); 3 * STAT_RECORD];
        let r = &mut stat[STAT_RECORD..2 * STAT_RECORD];
        for (k, (a, b)) in STAT_PAIRS.iter().enumerate() {
            r[*a] = stat_raw(10 + k as u8);
            r[*b] = stat_raw(100 + k as u8);
        }
        for (k, o) in STAT_CURVES.iter().enumerate() {
            r[*o] = stat_raw(1 + (k % 5) as u8);
        }
        for ((lo, hi, lv), (id, level)) in STAT_TECHS.iter().zip([(1u16, 1u8), (258, 12), (0, 0), (2, 100)]) {
            r[*lo] = stat_raw((id & 0xFF) as u8);
            r[*hi] = stat_raw((id >> 8) as u8);
            r[*lv] = stat_raw(level);
        }
        r[61] = 0x42; // a byte the editor does not know
        let mut cmd = vec![0u8; 300 * IE3_COMMAND_RECORD];
        for (id, kind, el, tp, power) in [(1usize, 8u8, 4u8, 22u16, 11u16), (2, 7, 3, 30, 40), (258, 5, 1, 12, 25)] {
            let r = &mut cmd[id * IE3_COMMAND_RECORD..(id + 1) * IE3_COMMAND_RECORD];
            (r[0], r[CMD_ELEMENT]) = (kind, el);
            put16(r, CMD_TP, tp);
            put16(r, CMD_POWER, power);
            put16(r, IE3_COMMAND_NAME_IDX_OFFSET, id as u16 % 7 + 1);
            r[0x1C] = 0x99;
        }
        cmd[IE3_COMMAND_RECORD + CMD_POWER + 1] = 0x22; // another field, as « Keeper Plus » has: not power
        let mut cmd_fr = cmd.clone();
        for id in [1usize, 2, 258] {
            put16(&mut cmd_fr[id * IE3_COMMAND_RECORD..], IE3_COMMAND_NAME_IDX_OFFSET, id as u16 % 7 + 3);
        }
        let strs = |names: &[(usize, &[u8])]| {
            let mut s = vec![0u8; 12 * IE3_COMMAND_STR_RECORD];
            for (idx, n) in names {
                s[idx * 32..idx * 32 + n.len()].copy_from_slice(n);
            }
            s
        };
        let strs_en = strs(&[(2, b"God Hand"), (3, b"Fire Tornado"), (7, b"Speed Star")]);
        let strs_fr = strs(&[(4, b"Main Celeste"), (5, b"Tornade de Feu"), (9, b"Speed Star")]);
        let mut team = vec![0u8; 2 * TEAM_RECORD];
        for (i, name) in [(0usize, &b"Raimon"[..]), (1, b"Kirkwood")] {
            let r = &mut team[i * TEAM_RECORD..(i + 1) * TEAM_RECORD];
            r[..name.len()].copy_from_slice(name);
            put16(r, TEAM_NUMBER, 1 + i as u16);
            put16(r, TEAM_FORMATION, 1 + i as u16);
            put16(r, TEAM_KIT, 10 + i as u16);
            put16(r, TEAM_CAPTAIN, 7);
            r[0x24] = 0x68;
            for (k, uid) in [7u16, 9].iter().enumerate() {
                let e = TEAM_PLACES + 8 * k;
                put16(r, e, *uid);
                r[e + 2] = 1 + k as u8;
                r[e + 3] = 1 + k as u8;
                r[e + 4] = 5;
            }
        }
        let two = |t: &Vec<u8>| vec![("en".to_string(), t.clone()), ("fr".to_string(), t.clone())];
        u.stats = two(&stat);
        u.commands = vec![("en".into(), cmd), ("fr".into(), cmd_fr)];
        u.strs = vec![("en".into(), strs_en), ("fr".into(), strs_fr)];
        u.teams = two(&team);
        u
    }

    /// The hidden bytes of `unitstat.dat` read and written back as the tool does.
    #[test]
    fn stat_bytes() {
        assert_eq!((stat_raw(0), stat_byte(0xAD)), (0xAD, 0));
        for v in 0..=255u8 {
            assert_eq!(stat_byte(stat_raw(v)), v);
        }
        let u = full_units();
        let s = stats_of(&u.stats[0].1[STAT_RECORD..]);
        assert_eq!(s.values[0], [10, 100]);
        assert_eq!(s.values[8], [18, 108]);
        assert_eq!(s.techniques, [Learn { id: 1, level: 1 }, Learn { id: 258, level: 12 }, Learn::default(), Learn { id: 2, level: 100 }]);
    }

    /// Stats, techniques and teams: read -> write -> read is the same table; each change writes only
    /// its own bytes, in every language (names in one); bad values are refused before writing.
    #[test]
    fn stats_techniques_and_teams_round_trip() {
        let u = full_units();
        let tables = |e: &Edits| u.apply(e).unwrap().into_iter().map(|t| (t.file, t.lang, t.game.to_vec(), t.now)).collect::<Vec<_>>();
        let diff = |e: &Edits, file: &str, lang: &str| -> Vec<usize> {
            let t = tables(e).into_iter().find(|t| t.0 == file && t.1 == lang).unwrap();
            (0..t.2.len()).filter(|&i| t.2[i] != t.3[i]).collect()
        };
        // Everything sent back as read: no change at all.
        let mark = u.player_with(&u.copies[0].1, &u.stats, "en", 1).unwrap();
        let techs = techniques_of(&u.commands[0].1, &u.strs[0].1);
        assert_eq!(techs.iter().map(|t| (t.id, t.name.as_str(), t.kind.as_str(), t.element.as_str(), t.tp, t.power)).collect::<Vec<_>>(),
            [(1, "God Hand", "catch", "earth", 22, 11), (2, "Fire Tornado", "shoot", "fire", 30, 40), (258, "Speed Star", "dribble", "wind", 12, 25)]);
        let teams: Vec<Team> = (0..2).map(|i| team_of(&u.teams[0].1[i * TEAM_RECORD..], i as u16)).collect();
        assert_eq!((teams[0].name.as_str(), teams[0].captain, teams[0].places[1], teams[0].places.len()), ("Raimon", 7, [9, 2], PLACES));
        let same = u.edits_from_all(&Edits::default(), "en", "en", std::slice::from_ref(&mark), Some(&techs), Some(&teams)).unwrap();
        assert_eq!(same, Edits::default());
        assert!(tables(&same).iter().all(|t| t.2 == t.3));

        // A stat at level 99 and a technique learnt later: two bytes of unitstat.dat, both languages.
        let mut m = mark.clone();
        let st = m.stats.as_mut().unwrap();
        st.values[2][1] = 200;
        st.techniques[2] = Learn { id: 2, level: 30 };
        let e = u.edits_from(&Edits::default(), "en", &[m]).unwrap();
        assert!(e.players[0].stats.is_some() && e.names.is_empty());
        let (o99, (lo, hi, lv)) = (STAT_PAIRS[2].1, STAT_TECHS[2]);
        let _ = hi; // id 2: the high byte stays 0
        for lang in ["en", "fr"] {
            assert_eq!(diff(&e, "unitstat.dat", lang), {
                let mut v = vec![STAT_RECORD + o99, STAT_RECORD + lo, STAT_RECORD + lv];
                v.sort();
                v
            });
            assert!(diff(&e, "unitbase.dat", lang).is_empty());
        }
        let now = tables(&e).into_iter().find(|t| t.0 == "unitstat.dat").unwrap().3;
        assert_eq!(stats_of(&now[STAT_RECORD..]).techniques[2], Learn { id: 2, level: 30 });
        assert_eq!(now[STAT_RECORD + 61], 0x42, "unknown bytes stay");

        // A technique: power and element in every language; the name in French only (its own record).
        let mut t = techniques_of(&u.commands[1].1, &u.strs[1].1);
        assert_eq!(t[0].name, "Main Celeste");
        assert_eq!(t[0].power, 11, "power is one byte: 0x07 is another field");
        t[0].power = 256;
        assert!(u.edits_from_all(&Edits::default(), "fr", "fr", &[], Some(&t), None).is_err(), "power is one byte");
        t[0].power = 200;
        t[0].element = "wood".into();
        t[0].name = "Main Céleste".into();
        let e = u.edits_from_all(&Edits::default(), "fr", "fr", &[], Some(&t), None).unwrap();
        assert_eq!(e.technique_names.keys().collect::<Vec<_>>(), ["fr"]);
        for lang in ["en", "fr"] {
            assert_eq!(diff(&e, "command.dat", lang), [IE3_COMMAND_RECORD + CMD_POWER, IE3_COMMAND_RECORD + CMD_ELEMENT]);
        }
        assert!(diff(&e, "command.STR", "en").is_empty());
        assert!(diff(&e, "command.STR", "fr").iter().all(|&i| (4 * 32..5 * 32).contains(&i)));

        // A team: a third player (new place numbered), a new captain, the name in English only.
        let mut tm = teams[1].clone();
        tm.places[2] = [9, 12];
        tm.captain = 9;
        tm.name = "Kirkwood FC".into();
        tm.formation = 1;
        let e = u.edits_from_all(&Edits::default(), "en", "en", &[], None, Some(&[tm])).unwrap();
        let now = tables(&e).into_iter().find(|t| t.0 == "team.pkb" && t.1 == "fr").unwrap().3;
        let back = team_of(&now[TEAM_RECORD..], 1);
        assert_eq!((back.name.as_str(), back.captain, back.formation, back.places[2]), ("Kirkwood", 9, 1, [9, 12]));
        assert_eq!(now[TEAM_RECORD + TEAM_PLACES + 16 + 3], 3, "a new place gets its number");
        assert_eq!(now[TEAM_RECORD + 0x24], 0x68, "unknown bytes stay");
        // A place emptied is cleared, its unknown bytes too.
        let mut tm = teams[0].clone();
        tm.places[1] = [0, 0];
        let e = u.edits_from_all(&Edits::default(), "en", "en", &[], None, Some(&[tm])).unwrap();
        assert_eq!(diff(&e, "team.pkb", "en"), [TEAM_PLACES + 8, TEAM_PLACES + 10, TEAM_PLACES + 11, TEAM_PLACES + 12]);

        // Values the game cannot have are refused.
        let mut m = mark.clone();
        m.stats.as_mut().unwrap().techniques[0].id = 400; // command.dat has 300 records
        assert!(u.edits_from(&Edits::default(), "en", &[m]).is_err());
        let mut m = mark.clone();
        m.stats.as_mut().unwrap().techniques[0].level = 0;
        assert!(u.edits_from(&Edits::default(), "en", &[m]).is_err());
        for bad in [
            Technique { kind: "pass".into(), ..techs[0].clone() },
            Technique { element: "ice".into(), ..techs[0].clone() },
            Technique { name: "x".repeat(TECH_NAME_MAX + 1), ..techs[0].clone() },
        ] {
            assert!(u.edits_from_all(&Edits::default(), "en", "en", &[], Some(std::slice::from_ref(&bad)), None).is_err(), "{bad:?}");
        }
        let place = |k: usize, p: [u16; 2]| {
            let mut t = teams[0].clone();
            t.places[k] = p;
            t
        };
        for bad in [Team { formation: 9, ..teams[0].clone() }, Team { kit: 3, ..teams[0].clone() }, Team { captain: 5, ..teams[0].clone() }, place(3, [8, 1]), place(3, [9, 100]), Team { name: String::new(), ..teams[0].clone() }] {
            assert!(u.edits_from_all(&Edits::default(), "en", "en", &[], None, Some(std::slice::from_ref(&bad))).is_err(), "{bad:?}");
        }
    }

    /// The mod holds every changed table of every language, and counts players, techniques and
    /// teams; `editor.json` keeps only what still changes a table.
    #[test]
    fn mod_with_stats_techniques_and_teams() {
        let u = full_units();
        let dir = tmp("full");
        let mut m = u.player_with(&u.copies[0].1, &u.stats, "en", 1).unwrap();
        m.stats.as_mut().unwrap().values[0][0] = 50;
        let mut t = techniques_of(&u.commands[0].1, &u.strs[0].1);
        t[1].tp = 99;
        let mut tm: Vec<Team> = (0..2).map(|i| team_of(&u.teams[0].1[i * TEAM_RECORD..], i as u16)).collect();
        tm[0].name = "Raimon Jr".into();
        let e = u.edits_from_all(&Edits::default(), "en", "en", &[m], Some(&t), Some(&tm)).unwrap();
        assert_eq!(write_mod(&u, "AXGP", &dir, &e).unwrap(), 3);
        for (lang, f, there) in [("en", "unitstat.dat", true), ("fr", "unitstat.dat", true), ("en", "unitbase.dat", false), ("fr", "command.dat", true), ("en", "command.STR", false), ("en", "team.pkb", true), ("fr", "team.pkb", false)] {
            assert_eq!(dir.join("include").join(table_path(lang, "inazuma3_ogre", f)).exists(), there, "{lang} {f}");
        }
        assert_eq!(read_edits(&dir), e);
        let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
        assert!(ini.contains("1 players, 1 techniques, 1 teams"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Renamed techniques and teams get their name pictures drawn in the mod (in the language of
    /// the name only); a later save without the names removes them.
    #[test]
    fn name_pictures_follow_the_names() {
        use crate::name_pictures::tests::{font_bytes, picture_bytes, technique_picture};
        use crate::name_pictures::{Font, Kind};
        let u = full_units();
        let font = font_bytes();
        let f = Font::parse(&font).unwrap();
        let tech = technique_picture(&f, "HA", false);
        let mut team = vec![[0u8; 4]; 128 * 32];
        for x in 10..40 {
            team[16 * 128 + x] = [255, 255, 255, 255];
            team[15 * 128 + x] = [0, 0, 0, 255];
        }
        let team = picture_bytes(128, 32, &team);
        let paths: Vec<(Kind, u16)> = vec![(Kind::Technique, 1), (Kind::TechniqueGrey, 1), (Kind::Vs, 2), (Kind::Score, 2), (Kind::Penalty, 2)];
        let mut entries: Vec<(String, Vec<u8>)> = vec![("font/FONT8.bcfnt".into(), font.clone()), ("font/FONT12.bcfnt".into(), font.clone())];
        for (k, n) in &paths {
            entries.push((k.path("en", "inazuma3_ogre", *n), if *n == 1 { tech.clone() } else { team.clone() }));
        }
        let refs: Vec<(&str, &[u8])> = entries.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
        let b123 = synthetic_b123(&refs);
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &b123)]);
        let mut romfs = RomFs3ds::from_bytes(&img).unwrap();
        let index = B123Index::open(&mut romfs).unwrap().unwrap();
        let dir = tmp("pictures");
        let edits = Edits {
            technique_names: BTreeMap::from([("en".to_string(), vec![Named { id: 1, name: "HAH A".into() }]), ("fr".to_string(), vec![Named { id: 1, name: "AH".into() }])]),
            team_names: BTreeMap::from([("en".to_string(), vec![Named { id: 1, name: "HAHA".into() }, Named { id: 0, name: "Raimon".into() }])]),
            ..Default::default()
        };
        let jobs = name_picture_jobs(&u, &edits);
        assert_eq!(jobs.iter().filter(|j| j.0 == "en").count(), 5, "a name typed back as the game's draws nothing");
        assert_eq!(jobs.iter().find(|j| j.1 == Kind::Vs).map(|j| (j.2, j.4.as_str())), Some((2, "Kirkwood")), "team pictures go by the team's number");
        // the French pictures are not in this cartridge: skipped
        assert_eq!(write_name_pictures(&u, &index, &mut romfs, &dir, &edits).unwrap(), 5);
        for (k, n) in &paths {
            let drawn = std::fs::read(dir.join("include").join(k.path("en", "inazuma3_ogre", *n))).unwrap();
            assert_eq!(drawn.len(), if *n == 1 { tech.len() } else { team.len() });
        }
        assert_ne!(std::fs::read(dir.join("include").join(Kind::Technique.path("en", "inazuma3_ogre", 1))).unwrap(), tech);
        assert_eq!(write_name_pictures(&u, &index, &mut romfs, &dir, &Edits::default()).unwrap(), 0);
        assert!(!dir.join("include/en/inazuma3_ogre/data_iz/a_data_replace/command_technique").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Live read against a local IE3 dump (never in the repository): every table, then each
    /// language's `unitbase.dat` written back unchanged and with one change. With `IE3_MOD_OUT`,
    /// also writes there an editor mod that renames Nathan Swift (record 2) in English and makes
    /// him a fire forward in every language.
    ///   IE3_ROM=... cargo test --lib editor_3ds::tests::real_ie3 -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie3() {
        let Ok(rom) = std::env::var("IE3_ROM") else { return };
        let open = || RomFs3ds::open(std::path::Path::new(&rom)).unwrap();
        for lang in ["en", "fr", "de"] {
            let d = read(&mut open(), Some(lang), &Edits::default()).unwrap().unwrap();
            println!("{lang}: {} players, {} techniques, {} items, {} curves; read in {} of {:?}", d.players.len(), d.techniques.len(), d.items.len(), d.curves.len(), d.lang, d.langs);
            assert!(d.players.len() > 100 && d.techniques.len() > 50 && d.items.len() > 50 && !d.curves.is_empty());
            assert_eq!(d.lang, lang);
            assert!(d.stats && d.techniques_editable && d.teams_editable && d.teams.len() > 100, "{lang}: {} teams", d.teams.len());
            // Every player, technique and team sent back as read: nothing changes.
            let mut romfs = open();
            let b123 = B123Index::open(&mut romfs).unwrap().unwrap();
            let u = Units::read(&b123, &mut romfs).unwrap();
            assert_eq!(u.edits_from_all(&Edits::default(), lang, &d.text_lang, &d.players, Some(&d.techniques), Some(&d.teams)).unwrap(), Edits::default(), "{lang}");
            let mark = d.players.iter().find(|p| p.stats.as_ref().is_some_and(|s| s.techniques[0].id != 0)).unwrap();
            println!("{lang}: {} — {:?}", mark.name, mark.stats);
        }
        let mut romfs = open();
        let b123 = B123Index::open(&mut romfs).unwrap().unwrap();
        let u = Units::read(&b123, &mut romfs).unwrap();
        assert_eq!(u.tree, "inazuma3_ogre");
        for (lang, table) in &u.copies {
            let all: Vec<Player> = (0..(table.len() / IE3_UNIT_RECORD) as u16).filter_map(|id| u.player(table, id)).collect();
            assert_eq!(u.edits_from(&Edits::default(), lang, &all).unwrap(), Edits::default(), "{lang}: every record reads back the same");
            let mut nathan = u.player(table, 2).unwrap();
            assert_eq!((nathan.position.as_str(), nathan.element.as_str(), nathan.female), ("DF", "wind", false));
            nathan.name = "Nathan Edited".into();
            let edits = u.edits_from(&Edits::default(), lang, &[nathan]).unwrap();
            for Edited { file, lang: l, game, now } in &u.apply(&edits).unwrap() {
                if *file != "unitbase.dat" {
                    assert_eq!(*game, now.as_slice(), "{file}");
                    continue;
                }
                let diff: Vec<usize> = (0..game.len()).filter(|&i| game[i] != now[i]).collect();
                if l == lang {
                    assert!(!diff.is_empty() && diff.iter().all(|&i| (2 * IE3_UNIT_RECORD..2 * IE3_UNIT_RECORD + IE3_UNIT_NAME_LEN).contains(&i)), "{l}");
                } else {
                    assert!(diff.is_empty(), "{l}");
                }
            }
        }
        if let Ok(out) = std::env::var("IE3_MOD_OUT") {
            let dir = std::path::Path::new(&out);
            let mut nathan = u.player(&u.copies[0].1, 2).unwrap();
            nathan.name = "Nathan Recomp".into();
            (nathan.position, nathan.element) = ("FW".into(), "fire".into());
            let edits = u.edits_from(&read_edits(dir), "en", &[nathan]).unwrap();
            assert_eq!(write_mod(&u, "AXGP", dir, &edits).unwrap(), 1);
            println!("mod written in {out}");
        }
    }
}
