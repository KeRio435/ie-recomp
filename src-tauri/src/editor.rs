//! The editor (roadmap 4.3.b): the players and the special techniques of IE2, read from the
//! player's copied cartridge (`cartridge/ie2firestorm.nds`), changed in the launcher and kept as a mod,
//! `mods/editor/`. The mod holds BPS patches over the game's tables (`files/data_iz/logic/fr/
//! *.dat.bps`), so it carries no game data and can be shared, plus `editor.json`, the edited
//! records, which the editor reads back. The formats are those of the engine's
//! `docs/modding/IE2-DATA.md` (tools/ie2_data.py does the same from the command line).
//!
//! Inazuma Eleven 1 (YEEF) has the same tables and records (`docs/modding/IE1-DATA.md`,
//! tools/ie1_data.py), with a few differences (`Layout`): `games.dat` is in `data_iz/logic/fr/`,
//! the music of a match is two bytes (P<n>, then SR_<nnn>), the shop names are `ShopName.dat` and
//! there is no music player (`bgm_collection.bin`). Its mod is `mods/editor-ie1/`, `game = YEEF`.

use crate::art::rom_file;
use crate::error::fail;
use crate::nds::NdsFile;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek};
use std::path::Path;

pub const MOD_ID: &str = "editor";
const LOGIC: &str = "data_iz/logic/fr";
const UNIT: usize = 96;
const STAT: usize = 80;
const COMMAND: usize = 28;
const TEAM: usize = 320;
const FORMATION: usize = 1568; // fmt.pkb
/// fmt.pkb: the 11 places from 0x40, 136 bytes each: the role (byte 0), then 16 (x, y) points of two s32 from byte 8;
/// the last two points are the same in every block, so only the first 14 are edited (tools/ie2_data.py).
const FORMATION_PLACES: usize = 0x40;
const FORMATION_PLACE: usize = 136;
pub const FORMATION_POINTS: usize = 14;
/// A point that changes stays in -1 024 to 5 119: the field is 0 to 4 095 and the game has a few points off it.
const POINT_RANGE: std::ops::RangeInclusive<i32> = -1024..=5119;
const MATCH: usize = 48; // games.dat
const RULE: usize = 72; // gamerule.dat
/// gamerule.dat 0x00-0x03: the kinds of objectives a side can be given (tools/ie2_data.py OBJECTIVES): 1 the most
/// goals, 6 lead by <count> goals, 7 still standing when time runs out, 8 take the ball <count> times.
pub const OBJECTIVE_KINDS: [u8; 4] = [1, 6, 7, 8];
/// gamerule.dat 0x08: the first half, 60 to 65 535 (1 800 in the 11-a-side rules; the clock of the 4 against 4 ones).
const MIN_FIRST_HALF: u16 = 60;
/// games.dat 0x0A: the rule is `gamerule.dat` record 4 times the byte.
const RULE_STEP: u16 = 4;
/// games.dat 0x10: no "Raimon VS ..." screen before the kick-off.
const NO_VS_SCREEN: u8 = 0x01;
const TRACK: usize = 144; // bgm_collection.bin: the track's name (16 bytes), then its title
const ITEM: usize = 48; // item.dat: the name in the first 32 bytes
const SHOP: usize = 64; // shop.dat: 32 item numbers
const SHOP_ITEMS: usize = 32;
const COMMON: &str = "data_iz/logic"; // fmt.pkb, games.dat: the tables of every language
const PLACES: usize = 32; // team.pkb 0x40: 8 bytes each (uid, shirt number, place, ?)
const NAME_SIZE: usize = 32;
/// `usearch.dat`: 56 bytes a record, a 16-byte nickname and a 24-byte name.
const SEARCH: usize = 56;
const NICK_SIZE: usize = 16;
const SEARCH_NAME: usize = 24;
pub const POSITIONS: [&str; 5] = ["", "GK", "DF", "MF", "FW"]; // unitbase 0x55 high nibble: 0, 2, 4, 6, 8
pub const ELEMENTS: [&str; 5] = ["", "wind", "wood", "fire", "earth"];
const KINDS: [(u8, &str); 5] = [(5, "dribble"), (6, "block"), (7, "shoot"), (8, "catch"), (9, "skill")];

/// The game's one-byte letters (codes A1-DF; the engine's `config/ie2fr/charset.tsv`).
const LETTERS: [(u8, char); 62] = [
    (0xA1, 'Ù'), (0xA2, 'Ú'), (0xA3, 'Û'), (0xA4, 'Ü'), (0xA5, '¿'), (0xA6, 'Í'), (0xA7, 'Ï'), (0xA8, 'Ð'), (0xA9, 'Ñ'),
    (0xAA, 'Ò'), (0xAB, 'Ó'), (0xAC, 'Ô'), (0xAD, 'Õ'), (0xAE, 'Ö'), (0xAF, 'Ø'), (0xB1, 'à'), (0xB2, 'á'), (0xB3, 'â'),
    (0xB4, 'ã'), (0xB5, 'ä'), (0xB6, 'œ'), (0xB7, 'æ'), (0xB8, 'ç'), (0xB9, 'è'), (0xBA, 'é'), (0xBB, 'ê'), (0xBC, 'ë'),
    (0xBD, 'ì'), (0xBE, 'í'), (0xBF, 'î'), (0xC0, 'ï'), (0xC1, 'ð'), (0xC2, 'ñ'), (0xC3, 'ò'), (0xC4, 'ó'), (0xC5, 'ô'),
    (0xC6, 'õ'), (0xC7, 'ö'), (0xC8, '„'), (0xC9, 'ù'), (0xCA, 'ú'), (0xCB, 'û'), (0xCC, 'ü'), (0xCD, 'ý'), (0xCE, '€'),
    (0xCF, 'ÿ'), (0xD0, 'À'), (0xD1, 'Á'), (0xD2, 'Â'), (0xD3, 'Ã'), (0xD4, 'Ä'), (0xD5, 'Œ'), (0xD6, 'Æ'), (0xD7, 'Ç'),
    (0xD8, 'È'), (0xD9, 'É'), (0xDA, 'Ê'), (0xDB, 'Ë'), (0xDC, 'Ì'), (0xDD, 'Î'), (0xDE, 'Ý'), (0xDF, '¡'),
];

/// Where the tables of a game differ (IE2 or IE1), from the cartridge's game code.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Layout {
    #[default]
    Ie2,
    Ie1,
}

impl Layout {
    /// The layout of a cartridge's game code (0x0C): YEE* is IE1, anything else IE2.
    pub fn of_code(code: &[u8]) -> Layout {
        if code.starts_with(b"YEE") {
            Layout::Ie1
        } else {
            Layout::Ie2
        }
    }

    /// The game (`Version::game` of cartridge.rs).
    pub fn game(self) -> &'static str {
        match self {
            Layout::Ie2 => "ie2",
            Layout::Ie1 => "ie1",
        }
    }

    /// The editor's mod in `mods/`: each game its own (the mods of one game are hidden for the other).
    pub fn mod_id(self) -> &'static str {
        match self {
            Layout::Ie2 => MOD_ID,
            Layout::Ie1 => "editor-ie1",
        }
    }

    fn shop_names(self) -> &'static str {
        match self {
            Layout::Ie2 => "shopname.dat",
            Layout::Ie1 => "ShopName.dat",
        }
    }
}

/// The `data_iz/logic/<lang>` folder for a cartridge's game code (FR: BEEF/BEBF/YEEF -> fr,
/// EN: BEEP/BEBP/YEEP -> en, IT: BEEI/BEBI/YEEI -> it, ES: BEES/BEBS/YEES -> sp, DE -> de).
fn logic_dir_of(code: &[u8]) -> &'static str {
    match code.get(3) {
        Some(b'P' | b'E' | b'X' | b'Y') => "data_iz/logic/en",
        Some(b'I') => "data_iz/logic/it",
        Some(b'D') => "data_iz/logic/de",
        Some(b'S') => "data_iz/logic/sp",
        _ => LOGIC,
    }
}

/// A player: what is understood of `unitbase.dat` and `unitstat.dat`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Player {
    pub id: u16,
    /// Its number in the teams (`unitno.dat`), read-only.
    #[serde(default)]
    pub uid: u16,
    pub name: String,
    pub short: String,
    pub team: u8,
    pub position: String,
    pub element: String,
    pub female: bool,
    /// FP and TP: at level 1, at level 99, growth curve.
    pub fp: [u16; 3],
    pub tp: [u16; 3],
    /// Kick, body, control, guard, speed, stamina, guts: at level 1, at level 99, growth curve.
    pub stats: [[u8; 3]; 7],
    /// The 4 special techniques: technique id, level it is learnt at (100: not by level).
    pub techniques: [[u16; 2]; 4],
    /// The nickname the game's player search shows ("Eager"; `usearch.dat` 0x00), when it has one.
    #[serde(default)]
    pub nickname: Option<String>,
    /// Its price (`usearch.dat` 0x2C): a line, from 1, of `HeadhuntData.dat` and `ScoutData.dat`, which other
    /// players may share (read-only here; 0: none).
    #[serde(default)]
    pub price: u8,
    /// The level it joins at and its cost in friendship points: by transfer (`HeadhuntData.dat`, checked in
    /// the game) and by the search by place (`ScoutData.dat`), from its price's line when the table has one.
    #[serde(default)]
    pub transfer: Option<[u16; 2]>,
    #[serde(default)]
    pub search: Option<[u16; 2]>,
}

/// A special technique of `command.dat` (its name is text, changed by the translations).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Technique {
    pub id: u16,
    pub name: String,
    pub kind: String,
    pub tp: u16,
    pub power: u16,
    pub element: String,
    /// How many players it takes (1 to 3): shown, not changed.
    #[serde(default = "one")]
    pub players: u8,
    /// What a partner must have (`command.dat` 0x0B, 0x0C): a technique (its id) or an element. Shown, not changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner_technique: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner_element: Option<String>,
}

fn one() -> u8 {
    1
}

/// A team of `team.pkb`: name, captain (a player uid) and its 32 places, [player uid (0: empty), shirt number].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Team {
    pub id: u16,
    pub name: String,
    pub captain: u16,
    pub places: Vec<[u16; 2]>,
    /// The formation, a number of `fmt.pkb` (Data::formations; 1: "4-4-2"). None in an editor.json of
    /// before 0.1.19: the game's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formation: Option<u16>,
    /// The kits: the first of the team's records in `wearset.dat` (0x26). None before 0.1.23.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<u16>,
    /// Boots, boots and gloves the players wear: items of `item.dat` (0x30). None before 0.1.22.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment: Option<[u16; 3]>,
}

/// A match of `games.dat`: its number, the opponent, a team number (`team.pkb` 0x20), and the opponent's
/// level (0x03; checked in the game: a friendly match at 60 instead of 6 brings the opponents to level 60).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Match {
    pub id: u16,
    pub number: u16,
    pub opponent: u16,
    #[serde(default = "keep_u8")]
    pub level: u8,
    /// The field it is played on (0x04; checked in the game: a friendly match given another match's field is
    /// played on snow instead of grass). Only fields that matches of the game use are accepted.
    #[serde(default = "keep_u16")]
    pub field: u16,
    /// The rule: the number of its `gamerule.dat` record, 4 times 0x0A (checked in the game: 2 instead of 1
    /// at 0x0A makes the game copy rule 8 instead of rule 4). Only a multiple of 4 whose record is not empty.
    #[serde(default = "keep_u16")]
    pub rule: u16,
    /// The half the match starts in (0x0C): 1, or 2 (checked in the game: "2e mi-temps 00:00" at the kick-off).
    #[serde(default = "keep_u8")]
    pub start_half: u8,
    /// Whether the "Raimon VS ..." screen comes before the kick-off: bit 0 of 0x10 clear (the other bits kept).
    #[serde(default)]
    pub vs_screen: Option<bool>,
    /// Whether the opponent keeps the players you recruited (0x0D = 1, friendly matches and encounters). With 0
    /// (story matches) the opposing players you already have, and their other versions, leave the opposing team.
    #[serde(default)]
    pub keep_recruited: Option<bool>,
    /// The music: sequence P<n> of the sound archive (0x12; checked in the game: 18 instead of 11 plays P18).
    /// Only the music of a match of the game. IE2 reads a u16, IE1 a byte.
    #[serde(default = "keep_u16")]
    pub music: u16,
    /// IE1 only: the second sequence SR_<nnn> played with the music (0x13; 0: none). Only a value of a
    /// match of the game, or 0. Always 0 in IE2 (its music is a u16 there), and not written.
    #[serde(default = "keep_u8")]
    pub music_sr: u8,
    /// The script, what is said before the kick-off: an id of `data_iz/script/fr/mch.pkb` (0x14; checked in
    /// the game: another match's script has Mark say that match's line). Only the script of a match of the game.
    #[serde(default = "keep_u32")]
    pub script: u32,
}

// A field missing from an editor.json saved by an older launcher keeps the cartridge's value (set_match).
fn keep_u8() -> u8 {
    u8::MAX
}
fn keep_u16() -> u16 {
    u16::MAX
}
fn keep_u32() -> u32 {
    u32::MAX
}

/// A match rule of `gamerule.dat` a match can have: its number and the objective's text of the 4 against 4 rules
/// (0x20, read-only: the game's text, changed by the translations), empty for the others.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rule {
    pub id: u16,
    #[serde(default)]
    pub objective: String,
    /// What each side must do to win (0x00-0x03), the player's side first. None in an editor.json: the game's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objectives: Option<[Objective; 2]>,
    /// The length of the first half (0x08): 1 800 in the 11-a-side rules; the time on the clock, in seconds,
    /// in the 4 against 4 ones (900: "15:00"). None in an editor.json: the game's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_half: Option<u16>,
    /// The flags the match code tests bit by bit (0x06), read-only: not understood one by one yet.
    #[serde(default)]
    pub flags: u16,
}

/// What a side must do to win: a kind of `OBJECTIVE_KINDS` and a count (signed byte; checked in the game).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Objective {
    pub kind: u8,
    pub count: i8,
}

/// A formation of `fmt.pkb` (numbered from 1, as `team.pkb` 0x22): the role of each place (1 GK, 2 DF, 3 MF, 4 FW,
/// read-only) and each place's 14 (x, y) points, x across the field and y toward the team's own goal, 0 to 4 095.
/// Checked in the game: the game places the players with them during play (which point serves when is not known).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Formation {
    pub id: u16,
    #[serde(default)]
    pub roles: Vec<u8>,
    pub places: Vec<Vec<[i32; 2]>>,
}

/// An item of `item.dat`: its kind (0x21), what it does (0x22: how much a drink or food gives back,
/// 999 for all; the technique a manual teaches) and its price (0x24). The name is text (translations).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u16,
    pub name: String,
    pub kind: String,
    pub value: u16,
    pub price: u16,
}

/// A shop of `shop.dat`: the items it sells (32 at most); its name is the same line of `shopname.dat`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Shop {
    pub id: u16,
    pub name: String,
    pub items: Vec<u16>,
}

fn item_kind(k: u8) -> &'static str {
    match k {
        1 => "drink",
        2 => "food",
        3 => "meal",
        11 => "story",
        12 => "key",
        14 => "formation",
        15 => "manual",
        17 => "tactic",
        21 => "shirt",
        22 => "boots",
        23 => "gloves",
        24 => "bracelet",
        25 => "pendant",
        _ => "other",
    }
}

/// What the editor shows: every player and technique as the mod makes them, and the game's
/// own records of those the mod changes.
#[derive(Serialize, Debug)]
pub struct Data {
    pub players: Vec<Player>,
    pub techniques: Vec<Technique>,
    pub game_players: Vec<Player>,
    pub game_techniques: Vec<Technique>,
    pub teams: Vec<Team>,
    pub game_teams: Vec<Team>,
    /// The names of the formations ("4-4-2"), the first one numbered 1.
    pub formations: Vec<String>,
    /// Data::formations' players: [role, x, y] (Tables::formation_spots).
    pub formation_spots: Vec<Vec<[u16; 3]>>,
    /// Every formation's places and points as the mod makes them, and the game's own of those the mod changes.
    pub formation_places: Vec<Formation>,
    pub game_formations: Vec<Formation>,
    pub matches: Vec<Match>,
    pub game_matches: Vec<Match>,
    /// The rules a match can have (Tables::rules) as the mod makes them, and the game's of those it changes.
    pub rules: Vec<Rule>,
    pub game_rules: Vec<Rule>,
    /// [n, title] of the music sequences P<n> the game's music player names (`bgm_collection.bin`;
    /// empty for IE1, which has no music player).
    pub music_titles: Vec<(u16, String)>,
    /// The game the tables are of: "ie2" or "ie1" (`Layout::game`).
    pub game: &'static str,
    /// [team number, team name] of every team, for the opponents.
    pub team_numbers: Vec<(u16, String)>,
    pub items: Vec<Item>,
    pub game_items: Vec<Item>,
    pub shops: Vec<Shop>,
    pub game_shops: Vec<Shop>,
}

/// `editor.json`: the records the mod changes.
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Edits {
    #[serde(default)]
    pub players: Vec<Player>,
    #[serde(default)]
    pub techniques: Vec<Technique>,
    #[serde(default)]
    pub teams: Vec<Team>,
    #[serde(default)]
    pub matches: Vec<Match>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub shops: Vec<Shop>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub formations: Vec<Formation>,
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn u32_at(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

fn put16(d: &mut [u8], at: usize, v: u16) {
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

/// Text in the game's letters: ASCII, the one-byte letters, Shift-JIS.
pub fn decode(b: &[u8]) -> String {
    let b = &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())];
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c < 0x80 {
            out.push(c as char);
        } else if (0xA1..=0xDF).contains(&c) {
            if let Some(&(_, ch)) = LETTERS.iter().find(|(k, _)| *k == c) {
                out.push(ch);
            }
        } else if i + 1 < b.len() {
            out.push_str(&encoding_rs::SHIFT_JIS.decode_without_bom_handling(&b[i..i + 2]).0);
            i += 1;
        }
        i += 1;
    }
    out
}

/// The game's letters of a text, or None if one of them is not in the game's font.
pub fn encode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for ch in s.chars() {
        if (ch as u32) < 0x80 {
            out.push(ch as u8);
        } else if let Some(&(c, _)) = LETTERS.iter().find(|(_, k)| *k == ch) {
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            let (b, _, bad) = encoding_rs::SHIFT_JIS.encode(ch.encode_utf8(&mut buf));
            if bad || b.len() != 2 {
                return None;
            }
            out.extend_from_slice(&b);
        }
    }
    Some(out)
}

fn name_of<'a>(list: &'a [&'a str], v: usize) -> String {
    list.get(v).copied().unwrap_or("").to_string()
}

/// The game's tables.
#[derive(Clone)]
pub struct Tables {
    pub unit: Vec<u8>,
    pub stat: Vec<u8>,
    pub command: Vec<u8>,
    pub strs: Vec<u8>,
    pub uids: Vec<u8>,
    pub team: Vec<u8>,
    /// `data_iz/logic/fmt.pkb`, the formations (the points of their places are edited).
    pub fmt: Vec<u8>,
    /// `data_iz/logic/games.dat`, the matches.
    pub games: Vec<u8>,
    /// `gamerule.dat` and `bgm_collection.bin` of `data_iz/logic/fr`: the match rules (objectives and first half
    /// edited) and the music player's titles (read only).
    pub gamerule: Vec<u8>,
    pub bgm: Vec<u8>,
    /// `item.dat`, `shop.dat` and `shopname.dat` (read only) of `data_iz/logic/fr`.
    pub item: Vec<u8>,
    pub shop: Vec<u8>,
    pub shopname: Vec<u8>,
    /// `data_iz/logic/wearset.dat`, the kits (read only: its length).
    pub wearset: Vec<u8>,
    /// `usearch.dat` of `data_iz/logic/fr`, the game's player search: nickname, name, element and
    /// position of each player (by uid; some players have several records), kept in step with `unitbase.dat`.
    pub usearch: Vec<u8>,
    /// `data_iz/logic/HeadhuntData.dat` and `ScoutData.dat`: a u16 count, then a level and a cost a line.
    pub headhunt: Vec<u8>,
    pub scout: Vec<u8>,
    /// The game they are of.
    pub layout: Layout,
    /// The 4-byte game code from the cartridge header (0x0C: BEEF, YEEF, YEEP, YEEI...).
    pub code: [u8; 4],
}

/// Where line `line` (from 1) of a price table starts, when it has it.
fn price_line(table: &[u8], line: u8) -> Option<usize> {
    let count = if table.len() >= 2 { u16_at(table, 0) as usize } else { 0 };
    (line >= 1 && (line as usize) <= count && table.len() >= 2 + 4 * line as usize).then(|| 2 + 4 * (line as usize - 1))
}

impl Tables {
    /// Language folder holding the cartridge's tables (`data_iz/logic/fr`, `en`, or `it`).
    pub fn logic_dir(&self) -> &'static str {
        logic_dir_of(&self.code)
    }

    /// Folder of `games.dat`: `data_iz/logic` in IE2, the language folder in IE1.
    pub fn games_dir(&self) -> &'static str {
        match self.layout {
            Layout::Ie2 => COMMON,
            Layout::Ie1 => self.logic_dir(),
        }
    }

    /// Editor mod id in `mods/`: each game and language family keeps its own mod so localized
    /// BPS patches (`data_iz/logic/<lang>`) never collide across regions.
    pub fn mod_id(&self) -> &'static str {
        match (self.layout, self.logic_dir()) {
            (Layout::Ie2, "data_iz/logic/en") => "editor-ie2en",
            (Layout::Ie2, "data_iz/logic/it") => "editor-ie2it",
            (Layout::Ie2, "data_iz/logic/de") => "editor-ie2de",
            (Layout::Ie2, "data_iz/logic/sp") => "editor-ie2es",
            (Layout::Ie2, _) => MOD_ID,
            (Layout::Ie1, "data_iz/logic/en") => "editor-ie1en",
            (Layout::Ie1, "data_iz/logic/it") => "editor-ie1it",
            (Layout::Ie1, "data_iz/logic/de") => "editor-ie1de",
            (Layout::Ie1, "data_iz/logic/sp") => "editor-ie1es",
            (Layout::Ie1, _) => "editor-ie1",
        }
    }

    /// `game` of mod.ini: IE2 versions of the same language share their tables (`BEEF, BEBF` for
    /// FR, `BEEP, BEBP` for EN); IE1 tables carry each cartridge's language.
    pub fn mod_games(&self) -> String {
        match self.layout {
            Layout::Ie1 => String::from_utf8_lossy(&self.code).into_owned(),
            Layout::Ie2 => {
                let logic = self.logic_dir();
                let codes: Vec<_> = crate::cartridge::versions()
                    .iter()
                    .filter(|v| v.game == self.layout.game() && logic_dir_of(v.code.as_bytes()) == logic)
                    .map(|v| v.code)
                    .collect();
                if codes.is_empty() {
                    String::from_utf8_lossy(&self.code).into_owned()
                } else {
                    codes.join(", ")
                }
            }
        }
    }

    fn from_loader(code: [u8; 4], mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> Option<Tables> {
        let layout = Layout::of_code(&code);
        let logic = logic_dir_of(&code);
        let games_dir = match layout {
            Layout::Ie2 => COMMON,
            Layout::Ie1 => logic,
        };
        let mut get = |n: &str| read(&format!("{logic}/{n}"));
        let t = Tables {
            layout,
            code,
            unit: get("unitbase.dat")?,
            stat: get("unitstat.dat")?,
            command: get("command.dat")?,
            strs: get("command.STR")?,
            uids: get("unitno.dat")?,
            team: get("team.pkb")?,
            gamerule: get("gamerule.dat").unwrap_or_default(),
            bgm: if layout == Layout::Ie1 { Vec::new() } else { get("bgm_collection.bin").unwrap_or_default() },
            item: get("item.dat").unwrap_or_default(),
            shop: get("shop.dat").unwrap_or_default(),
            shopname: get(layout.shop_names()).unwrap_or_default(),
            usearch: get("usearch.dat").filter(|d| d.len() % SEARCH == 0).unwrap_or_default(),
            fmt: read(&format!("{COMMON}/fmt.pkb")).unwrap_or_default(),
            games: read(&format!("{games_dir}/games.dat")).unwrap_or_default(),
            wearset: read(&format!("{COMMON}/wearset.dat")).unwrap_or_default(),
            headhunt: read(&format!("{COMMON}/HeadhuntData.dat")).unwrap_or_default(),
            scout: read(&format!("{COMMON}/ScoutData.dat")).unwrap_or_default(),
        };
        let n = t.unit.len() / UNIT;
        (t.unit.len().is_multiple_of(UNIT) && t.stat.len() >= n * STAT && t.command.len().is_multiple_of(COMMAND) && t.uids.len() >= n * 2 && t.team.len().is_multiple_of(TEAM)).then_some(t)
    }

    pub fn from_rom(rom: &[u8]) -> Option<Tables> {
        let code: [u8; 4] = rom.get(0x0C..0x10)?.try_into().ok()?;
        Self::from_loader(code, |path| rom_file(rom, path).map(|d| d.to_vec()))
    }

    /// Streaming variant of [`Tables::from_rom`] reading only the editor's tables from `nds`.
    pub fn from_nds<R: Read + Seek>(nds: &mut NdsFile<R>) -> Option<Tables> {
        let code = nds.code();
        Self::from_loader(code, |path| nds.read_file(path).ok().flatten())
    }

    pub fn player(&self, id: u16) -> Player {
        let u = &self.unit[id as usize * UNIT..][..UNIT];
        let s = &self.stat[id as usize * STAT..][..STAT];
        let three = |at: usize| [u16_at(s, at), u16_at(s, at + 2), u16_at(s, at + 4)];
        Player {
            id,
            uid: u16_at(&self.uids, id as usize * 2),
            name: decode(&u[0..NAME_SIZE]),
            short: decode(&u[0x20..0x20 + NAME_SIZE]),
            team: u[0x41],
            position: match u[0x55] >> 4 {
                h @ (2 | 4 | 6 | 8) => POSITIONS[h as usize / 2].to_string(),
                _ => String::new(),
            },
            element: name_of(&ELEMENTS, u[0x5A] as usize),
            female: u[0x52] == 2,
            fp: three(0),
            tp: three(8),
            stats: std::array::from_fn(|i| [s[0x10 + i * 4], s[0x11 + i * 4], s[0x12 + i * 4]]),
            techniques: std::array::from_fn(|i| [u16_at(s, 0x2C + i * 4), u16_at(s, 0x2E + i * 4)]),
            nickname: self.search_records(u16_at(&self.uids, id as usize * 2)).next().map(|at| decode(&self.usearch[at..at + NICK_SIZE])),
            price: self.price_of(id),
            transfer: price_line(&self.headhunt, self.price_of(id)).map(|at| [u16_at(&self.headhunt, at), u16_at(&self.headhunt, at + 2)]),
            search: price_line(&self.scout, self.price_of(id)).map(|at| [u16_at(&self.scout, at), u16_at(&self.scout, at + 2)]),
        }
    }

    /// A player's price, from its first `usearch.dat` record (0: none).
    fn price_of(&self, id: u16) -> u8 {
        self.search_records(u16_at(&self.uids, id as usize * 2)).next().map(|at| self.usearch[at + 0x2C]).unwrap_or(0)
    }

    /// Where the `usearch.dat` records of a player (by uid) start.
    fn search_records(&self, uid: u16) -> impl Iterator<Item = usize> + '_ {
        (0..self.usearch.len() / SEARCH).map(|k| k * SEARCH).filter(move |&at| uid != 0 && u16_at(&self.usearch, at + 0x2A) == uid)
    }

    pub fn technique(&self, id: u16) -> Technique {
        let c = &self.command[id as usize * COMMAND..][..COMMAND];
        let text = |i: u16| self.strs.get(i as usize * 32..i as usize * 32 + 32).map(decode).unwrap_or_default();
        Technique {
            id,
            name: text(u16_at(c, 0x14)),
            kind: KINDS.iter().find(|(k, _)| *k == c[0]).map(|(_, n)| n.to_string()).unwrap_or_default(),
            tp: u16_at(c, 4),
            power: u16_at(c, 6),
            element: name_of(&ELEMENTS, c[8] as usize),
            players: 1 + c[0x0A].min(2),
            partner_technique: (c[0x0A] > 0 && c[0x0B] == 0x0E).then(|| u16_at(c, 0x0C)),
            partner_element: (c[0x0A] > 0 && c[0x0B] == 0x0F).then(|| name_of(&ELEMENTS, u16_at(c, 0x0C) as usize)),
        }
    }

    /// The names of the formations of `fmt.pkb` (1 568 bytes each), full-width digits made plain:
    /// "４－４－２" is "4-4-2".
    /// The players of each formation: [role (1 GK, 2 DF, 3 MF, 4 FW), x, y] (0 to 4 095, the first of the
    /// 16 points of the player's block: y grows toward the team's own goal).
    pub fn formation_spots(&self) -> Vec<Vec<[u16; 3]>> {
        let on_field = |v: i32| v.clamp(0, 4095) as u16;
        self.formation_list()
            .iter()
            .map(|f| f.roles.iter().zip(&f.places).map(|(&role, p)| [role as u16, on_field(p[0][0]), on_field(p[0][1])]).collect())
            .collect()
    }

    pub fn formations(&self) -> Vec<String> {
        self.fmt
            .chunks_exact(FORMATION)
            .map(|r| {
                decode(&r[5..0x30])
                    .chars()
                    .map(|c| match c {
                        '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
                        '－' => '-',
                        _ => c,
                    })
                    .collect()
            })
            .collect()
    }

    pub fn team(&self, id: u16) -> Team {
        let r = &self.team[id as usize * TEAM..][..TEAM];
        Team {
            id,
            name: decode(&r[..NAME_SIZE]),
            captain: u16_at(r, 0x2E),
            places: (0..PLACES).map(|i| [u16_at(r, 0x40 + i * 8), r[0x42 + i * 8] as u16]).collect(),
            formation: Some(u16_at(r, 0x22)),
            kit: Some(u16_at(r, 0x26)),
            equipment: Some([u16_at(r, 0x30), u16_at(r, 0x32), u16_at(r, 0x34)]),
        }
    }

    pub fn item(&self, id: u16) -> Item {
        let r = &self.item[id as usize * ITEM..][..ITEM];
        Item { id, name: decode(&r[..NAME_SIZE]), kind: item_kind(r[0x21]).into(), value: u16_at(r, 0x22), price: u16_at(r, 0x24) }
    }

    /// The items that have a name.
    pub fn items(&self) -> Vec<Item> {
        (0..(self.item.len() / ITEM) as u16).filter(|&i| self.item[i as usize * ITEM] != 0).map(|i| self.item(i)).collect()
    }

    /// The value and the price; the kind and the name are kept.
    pub fn set_item(&mut self, it: &Item) -> Result<(), String> {
        if it.id as usize >= self.item.len() / ITEM {
            return Err(fail("editor.badValue").with("what", "id").with("value", it.id).into());
        }
        let r = &mut self.item[it.id as usize * ITEM..][..ITEM];
        put16(r, 0x22, it.value);
        put16(r, 0x24, it.price);
        Ok(())
    }

    pub fn shop(&self, id: u16) -> Shop {
        let r = &self.shop[id as usize * SHOP..][..SHOP];
        let lines: Vec<&[u8]> = self.shopname.split(|&b| b == b'\n').collect();
        let name = lines.get(id as usize).map(|l| decode(l.strip_suffix(b"\r").unwrap_or(l))).unwrap_or_default();
        Shop { id, name, items: (0..SHOP_ITEMS).map(|i| u16_at(r, i * 2)).filter(|&i| i != 0).collect() }
    }

    /// The shops that sell something.
    pub fn shops(&self) -> Vec<Shop> {
        (0..(self.shop.len() / SHOP) as u16).map(|i| self.shop(i)).filter(|s| !s.items.is_empty()).collect()
    }

    pub fn set_shop(&mut self, s: &Shop) -> Result<(), String> {
        if s.id as usize >= self.shop.len() / SHOP {
            return Err(fail("editor.badValue").with("what", "id").with("value", s.id).into());
        }
        if s.items.len() > SHOP_ITEMS || s.items.is_empty() {
            return Err(fail("editor.badValue").with("what", "items").with("value", s.items.len()).into());
        }
        if let Some(bad) = s.items.iter().find(|&&i| i == 0 || i as usize >= self.item.len() / ITEM || self.item[i as usize * ITEM] == 0) {
            return Err(fail("editor.badValue").with("what", "item").with("value", bad).into());
        }
        let r = &mut self.shop[s.id as usize * SHOP..][..SHOP];
        for i in 0..SHOP_ITEMS {
            put16(r, i * 2, s.items.get(i).copied().unwrap_or(0));
        }
        Ok(())
    }

    pub fn game_match(&self, id: u16) -> Match {
        let r = &self.games[id as usize * MATCH..][..MATCH];
        Match {
            id,
            number: u16_at(r, 0x2E),
            opponent: u16_at(r, 0),
            level: r[3],
            field: u16_at(r, 4),
            rule: r[0x0A] as u16 * RULE_STEP,
            start_half: r[0x0C],
            vs_screen: Some(r[0x10] & NO_VS_SCREEN == 0),
            keep_recruited: Some(r[0x0D] != 0),
            music: self.music_of(r),
            music_sr: if self.layout == Layout::Ie1 { r[0x13] } else { 0 },
            script: u32_at(r, 0x14),
        }
    }

    /// A match's music: the u16 at 0x12 in IE2, the byte in IE1 (0x13 is the second sequence there).
    fn music_of(&self, r: &[u8]) -> u16 {
        match self.layout {
            Layout::Ie2 => u16_at(r, 0x12),
            Layout::Ie1 => r[0x12] as u16,
        }
    }

    /// The rules a match can have: every 4th record of `gamerule.dat` that is not empty.
    pub fn rules(&self) -> Vec<Rule> {
        (0..self.gamerule.len() / RULE)
            .step_by(RULE_STEP as usize)
            .filter(|&k| self.gamerule[k * RULE..][..RULE].iter().any(|&b| b != 0))
            .map(|k| self.rule(k as u16))
            .collect()
    }

    /// Record `id` of `gamerule.dat` (in range: Tables::rules).
    pub fn rule(&self, id: u16) -> Rule {
        let r = &self.gamerule[id as usize * RULE..][..RULE];
        let side = |t: usize| Objective { kind: r[2 * t], count: r[2 * t + 1] as i8 };
        Rule { id, objective: decode(&r[0x20..]), objectives: Some([side(0), side(1)]), first_half: Some(u16_at(r, 8)), flags: u16_at(r, 6) }
    }

    /// Changes a rule's objectives and first half (as tools/ie2_data.py apply_rules): only a rule a match can have; a
    /// kind of OBJECTIVE_KINDS and a count from 0 to 99, a first half from 60 to 65 535, or the game's own value.
    /// The text and the flags are not changed.
    pub fn set_rule(&mut self, rule: &Rule) -> Result<(), String> {
        let id = rule.id as usize;
        let bad = |what: &str, value: String| -> Result<(), String> { Err(fail("editor.badValue").with("what", what).with("value", value).into()) };
        if !id.is_multiple_of(RULE_STEP as usize) || id >= self.gamerule.len() / RULE || self.gamerule[id * RULE..][..RULE].iter().all(|&b| b == 0) {
            return bad("rule", rule.id.to_string());
        }
        let now = self.rule(rule.id);
        if let Some(half) = rule.first_half {
            if Some(half) != now.first_half && half < MIN_FIRST_HALF {
                return bad("first_half", half.to_string());
            }
        }
        if let (Some(new), Some(old)) = (rule.objectives, now.objectives) {
            for (n, o) in new.iter().zip(old.iter()) {
                if n.kind != o.kind && !OBJECTIVE_KINDS.contains(&n.kind) {
                    return bad("objective", n.kind.to_string());
                }
                if n.count != o.count && !(0..=99).contains(&n.count) {
                    return bad("count", n.count.to_string());
                }
            }
        }
        let r = &mut self.gamerule[id * RULE..][..RULE];
        if let Some(half) = rule.first_half {
            put16(r, 8, half);
        }
        if let Some(sides) = rule.objectives {
            for (t, o) in sides.iter().enumerate() {
                r[2 * t] = o.kind;
                r[2 * t + 1] = o.count as u8;
            }
        }
        Ok(())
    }

    /// Formation `id` of `fmt.pkb`, from 1: the places that have a role, each with its 14 points.
    pub fn formation(&self, id: u16) -> Formation {
        let r = &self.fmt[(id as usize - 1) * FORMATION..][..FORMATION];
        let blocks = (0..11).map(|i| &r[FORMATION_PLACES + i * FORMATION_PLACE..][..FORMATION_PLACE]).filter(|b| b[0] != 0);
        let point = |b: &[u8], j: usize| [u32_at(b, 8 + 8 * j) as i32, u32_at(b, 12 + 8 * j) as i32];
        Formation {
            id,
            roles: blocks.clone().map(|b| b[0]).collect(),
            places: blocks.map(|b| (0..FORMATION_POINTS).map(|j| point(b, j)).collect()).collect(),
        }
    }

    /// Every formation of `fmt.pkb`.
    pub fn formation_list(&self) -> Vec<Formation> {
        (1..=(self.fmt.len() / FORMATION) as u16).map(|id| self.formation(id)).collect()
    }

    /// Changes the points of a formation's places (as tools/ie2_data.py apply_formations): the places in the order
    /// of Formation::places (at most those the formation has), 14 points each; a point that changes stays in
    /// POINT_RANGE. The roles and the name are not changed.
    pub fn set_formation(&mut self, f: &Formation) -> Result<(), String> {
        let count = self.fmt.len() / FORMATION;
        let bad = |what: &str, value: String| -> Result<(), String> { Err(fail("editor.badValue").with("what", what).with("value", value).into()) };
        if f.id == 0 || f.id as usize > count {
            return bad("formation", f.id.to_string());
        }
        let now = self.formation(f.id);
        if f.places.len() > now.places.len() {
            return bad("places", f.places.len().to_string());
        }
        for (new, old) in f.places.iter().zip(&now.places) {
            if new.len() != FORMATION_POINTS {
                return bad("points", new.len().to_string());
            }
            if let Some(p) = new.iter().zip(old).find(|(n, o)| n != o && !(POINT_RANGE.contains(&n[0]) && POINT_RANGE.contains(&n[1]))) {
                return bad("point", format!("{}, {}", p.0[0], p.0[1]));
            }
        }
        let base = (f.id as usize - 1) * FORMATION + FORMATION_PLACES;
        let used: Vec<usize> = (0..11).filter(|i| self.fmt[base + i * FORMATION_PLACE] != 0).collect();
        for (points, i) in f.places.iter().zip(used) {
            for (j, [x, y]) in points.iter().enumerate() {
                let at = base + i * FORMATION_PLACE + 8 + 8 * j;
                self.fmt[at..at + 4].copy_from_slice(&x.to_le_bytes());
                self.fmt[at + 4..at + 8].copy_from_slice(&y.to_le_bytes());
            }
        }
        Ok(())
    }

    /// [n, title] of the tracks "P<n>" of the music player (`bgm_collection.bin`) that have a title.
    pub fn music_titles(&self) -> Vec<(u16, String)> {
        let mut out: Vec<(u16, String)> = self
            .bgm
            .chunks_exact(TRACK)
            .filter_map(|r| {
                let name = decode(&r[..16]);
                let n = name.strip_prefix(['P', 'p'])?.parse().ok()?;
                let title = decode(&r[16..]);
                (!title.is_empty()).then_some((n, title))
            })
            .collect();
        out.sort();
        out.dedup_by_key(|x| x.0);
        out
    }

    /// The matches against a team that has a name (the others are not matches of the story).
    pub fn matches(&self) -> Vec<Match> {
        let teams: std::collections::HashSet<u16> = self.team_numbers().into_iter().map(|(n, _)| n).collect();
        (0..(self.games.len() / MATCH) as u16).map(|i| self.game_match(i)).filter(|m| teams.contains(&m.opponent)).collect()
    }

    pub fn set_match(&mut self, m: &Match) -> Result<(), String> {
        if m.id as usize >= self.games.len() / MATCH {
            return Err(fail("editor.badValue").with("what", "id").with("value", m.id).into());
        }
        let now = self.game_match(m.id);
        let m = &Match {
            level: if m.level == keep_u8() { now.level } else { m.level },
            field: if m.field == keep_u16() { now.field } else { m.field },
            rule: if m.rule == keep_u16() { now.rule } else { m.rule },
            start_half: if m.start_half == keep_u8() { now.start_half } else { m.start_half },
            vs_screen: m.vs_screen.or(now.vs_screen),
            keep_recruited: m.keep_recruited.or(now.keep_recruited),
            music: if m.music == keep_u16() { now.music } else { m.music },
            music_sr: if m.music_sr == keep_u8() || self.layout == Layout::Ie2 { now.music_sr } else { m.music_sr },
            script: if m.script == keep_u32() { now.script } else { m.script },
            ..m.clone()
        };
        if m.opponent == 0 || !self.team_numbers().iter().any(|(n, _)| *n == m.opponent) {
            return Err(fail("editor.badValue").with("what", "opponent").with("value", m.opponent).into());
        }
        let fields: std::collections::HashSet<u16> = (0..self.games.len() / MATCH).map(|k| u16_at(&self.games, k * MATCH + 4)).filter(|&f| f != 0).collect();
        // The music and scripts of the matches of the game (those with an opponent), as tools/ie2_data.py.
        let played = (0..self.games.len() / MATCH).map(|k| &self.games[k * MATCH..][..MATCH]).filter(|r| u16_at(r, 0) != 0);
        let music: std::collections::HashSet<u16> = played.clone().map(|r| self.music_of(r)).collect();
        // IE1's second sequence: one some match has, or none.
        let second: std::collections::HashSet<u8> = played.clone().map(|r| r[0x13]).chain([0]).collect();
        let (music_now, layout) = (self.music_of(&self.games[m.id as usize * MATCH..][..MATCH]), self.layout);
        let scripts: std::collections::HashSet<u32> = played.map(|r| u32_at(r, 0x14)).collect();
        let rule_ok = m.rule.is_multiple_of(RULE_STEP) && (m.rule as usize) < self.gamerule.len() / RULE && self.gamerule[m.rule as usize * RULE..][..RULE].iter().any(|&b| b != 0);
        let r = &mut self.games[m.id as usize * MATCH..][..MATCH];
        if m.field != u16_at(r, 4) && !fields.contains(&m.field) {
            return Err(fail("editor.badValue").with("what", "field").with("value", m.field).into());
        }
        if m.level != r[3] && !(1..=99).contains(&m.level) {
            return Err(fail("editor.badValue").with("what", "level").with("value", m.level).into());
        }
        if m.rule != r[0x0A] as u16 * RULE_STEP && !rule_ok {
            return Err(fail("editor.badValue").with("what", "rule").with("value", m.rule).into());
        }
        if m.start_half != r[0x0C] && !(1..=2).contains(&m.start_half) {
            return Err(fail("editor.badValue").with("what", "start_half").with("value", m.start_half).into());
        }
        if m.music != music_now && !music.contains(&m.music) {
            return Err(fail("editor.badValue").with("what", "music").with("value", m.music).into());
        }
        if layout == Layout::Ie1 && m.music_sr != r[0x13] && !second.contains(&m.music_sr) {
            return Err(fail("editor.badValue").with("what", "music_sr").with("value", m.music_sr).into());
        }
        if m.script != u32_at(r, 0x14) && !scripts.contains(&m.script) {
            return Err(fail("editor.badValue").with("what", "script").with("value", format!("{:#x}", m.script)).into());
        }
        put16(r, 0, m.opponent);
        r[3] = m.level;
        put16(r, 4, m.field);
        if m.rule != r[0x0A] as u16 * RULE_STEP {
            r[0x0A] = (m.rule / RULE_STEP) as u8;
        }
        r[0x0C] = m.start_half;
        r[0x10] = (r[0x10] & !NO_VS_SCREEN) | if m.vs_screen.unwrap_or(true) { 0 } else { NO_VS_SCREEN };
        if m.keep_recruited != Some(r[0x0D] != 0) {
            r[0x0D] = m.keep_recruited.unwrap_or(false) as u8;
        }
        match layout {
            Layout::Ie2 => put16(r, 0x12, m.music),
            Layout::Ie1 => {
                r[0x12] = m.music as u8; // checked above: the music of a match, so a byte
                r[0x13] = m.music_sr;
            }
        }
        r[0x14..0x18].copy_from_slice(&m.script.to_le_bytes());
        Ok(())
    }

    /// [number (`team.pkb` 0x20), name] of the teams that have a name.
    pub fn team_numbers(&self) -> Vec<(u16, String)> {
        self.team.chunks_exact(TEAM).map(|r| (u16_at(r, 0x20), decode(&r[..NAME_SIZE]))).filter(|(_, n)| !n.is_empty()).collect()
    }

    /// The teams that have a name.
    pub fn teams(&self) -> Vec<Team> {
        (0..(self.team.len() / TEAM) as u16).map(|i| self.team(i)).filter(|t| !t.name.is_empty()).collect()
    }

    pub fn set_team(&mut self, t: &Team) -> Result<(), String> {
        if t.id as usize >= self.team.len() / TEAM || t.places.len() != PLACES {
            return Err(fail("editor.badValue").with("what", "id").with("value", t.id).into());
        }
        let name = match encode(&t.name) {
            Some(b) if b.len() < NAME_SIZE && !b.is_empty() => b,
            _ => return Err(fail("editor.badName").with("name", &t.name).into()),
        };
        if let Some(n) = t.places.iter().find(|p| p[1] > 255) {
            return Err(fail("editor.badValue").with("what", "number").with("value", n[1]).into());
        }
        let formations = self.fmt.len() / FORMATION;
        if let Some(f) = t.formation.filter(|&f| f == 0 || (formations > 0 && f as usize > formations)) {
            return Err(fail("editor.badValue").with("what", "formation").with("value", f).into());
        }
        let items = self.item.len() / ITEM;
        if let Some(bad) = t.equipment.iter().flatten().find(|&&i| items > 0 && i as usize >= items) {
            return Err(fail("editor.badValue").with("what", "equipment").with("value", bad).into());
        }
        // A kit is a record of wearset.dat (12 bytes each); the editor offers the teams' own.
        let kits = self.wearset.len() / 12;
        let was = u16_at(&self.team[t.id as usize * TEAM..], 0x26);
        if let Some(k) = t.kit.filter(|&k| k != was && (k == 0 || (kits > 0 && k as usize + 4 > kits))) {
            return Err(fail("editor.badValue").with("what", "kit").with("value", k).into());
        }
        let r = &mut self.team[t.id as usize * TEAM..][..TEAM];
        if decode(&r[..NAME_SIZE]) != t.name {
            r[..NAME_SIZE].fill(0);
            r[..name.len()].copy_from_slice(&name);
        }
        put16(r, 0x2E, t.captain);
        if let Some(f) = t.formation {
            put16(r, 0x22, f);
        }
        if let Some(k) = t.kit {
            put16(r, 0x26, k);
        }
        if let Some(e) = t.equipment {
            for (i, item) in e.iter().enumerate() {
                put16(r, 0x30 + i * 2, *item);
            }
        }
        for (i, [uid, number]) in t.places.iter().enumerate() {
            put16(r, 0x40 + i * 8, *uid);
            r[0x42 + i * 8] = *number as u8;
        }
        Ok(())
    }

    /// The players worth showing: those with a name and a position.
    pub fn players(&self) -> Vec<Player> {
        (0..(self.unit.len() / UNIT) as u16).map(|i| self.player(i)).filter(|p| !p.name.is_empty() && !p.position.is_empty()).collect()
    }

    /// The special techniques (types 5 to 9) that have a name.
    pub fn techniques(&self) -> Vec<Technique> {
        (0..(self.command.len() / COMMAND) as u16).map(|i| self.technique(i)).filter(|t| !t.kind.is_empty() && !t.name.is_empty()).collect()
    }

    pub fn set_player(&mut self, p: &Player) -> Result<(), String> {
        let n = self.unit.len() / UNIT;
        if p.id as usize >= n {
            return Err(fail("editor.badValue").with("what", "id").with("value", p.id).into());
        }
        let name = |s: &str| -> Result<Vec<u8>, String> {
            match encode(s) {
                Some(b) if b.len() < NAME_SIZE => Ok(b),
                _ => Err(fail("editor.badName").with("name", s).into()),
            }
        };
        let (full, short) = (name(&p.name)?, name(&p.short)?);
        let uid = u16_at(&self.uids, p.id as usize * 2);
        let has_search = self.search_records(uid).next().is_some();
        if has_search && full.len() >= SEARCH_NAME {
            return Err(fail("editor.badName").with("name", &p.name).into());
        }
        let nick = match &p.nickname {
            Some(s) if has_search => match encode(s) {
                Some(b) if b.len() < NICK_SIZE => Some(b),
                _ => return Err(fail("editor.badName").with("name", s).into()),
            },
            _ => None,
        };
        let pos = POSITIONS.iter().position(|x| *x == p.position).ok_or_else(|| String::from(fail("editor.badValue").with("what", "position").with("value", &p.position)))?;
        let el = ELEMENTS.iter().position(|x| *x == p.element).ok_or_else(|| String::from(fail("editor.badValue").with("what", "element").with("value", &p.element)))?;
        let u = &mut self.unit[p.id as usize * UNIT..][..UNIT];
        for (at, b) in [(0usize, &full), (0x20, &short)] {
            if decode(&u[at..at + NAME_SIZE]) != decode(b) {
                u[at..at + NAME_SIZE].fill(0);
                u[at..at + b.len()].copy_from_slice(b);
            }
        }
        if pos != 0 {
            u[0x55] = (pos as u8 * 2) << 4 | (u[0x55] & 0x0F);
        }
        if el != 0 {
            u[0x5A] = el as u8;
        }
        u[0x52] = if p.female { 2 } else { 1 };
        let s = &mut self.stat[p.id as usize * STAT..][..STAT];
        for (at, v) in [(0usize, p.fp), (8, p.tp)] {
            for (i, x) in v.iter().enumerate() {
                put16(s, at + i * 2, *x);
            }
        }
        for (i, st) in p.stats.iter().enumerate() {
            s[0x10 + i * 4..0x13 + i * 4].copy_from_slice(st);
        }
        for (i, [t, l]) in p.techniques.iter().enumerate() {
            put16(s, 0x2C + i * 4, *t);
            put16(s, 0x2E + i * 4, *l);
        }
        let (el_now, pos_now) = (self.unit[p.id as usize * UNIT + 0x5A], self.unit[p.id as usize * UNIT + 0x55] >> 5);
        for at in self.search_records(uid).collect::<Vec<_>>() {
            let r = &mut self.usearch[at..at + SEARCH];
            for (off, size, b) in [(0x10, SEARCH_NAME, Some(&full)), (0, NICK_SIZE, nick.as_ref())] {
                if let Some(b) = b {
                    if decode(&r[off..off + size]) != decode(b) {
                        r[off..off + size].fill(0);
                        r[off..off + b.len()].copy_from_slice(b);
                    }
                }
            }
            r[0x28] = el_now;
            if r[0x2D] != 0 {
                r[0x2D] = pos_now;
            }
        }
        let price = self.price_of(p.id);
        for (table, v) in [(&mut self.headhunt, p.transfer), (&mut self.scout, p.search)] {
            if let (Some([level, cost]), Some(at)) = (v, price_line(table, price)) {
                if !(1..=99).contains(&level) && level != u16_at(table, at) {
                    return Err(fail("editor.badValue").with("what", "level").with("value", level).into());
                }
                put16(table, at, level);
                put16(table, at + 2, cost);
            }
        }
        Ok(())
    }

    pub fn set_technique(&mut self, t: &Technique) -> Result<(), String> {
        if t.id as usize >= self.command.len() / COMMAND {
            return Err(fail("editor.badValue").with("what", "id").with("value", t.id).into());
        }
        let el = ELEMENTS.iter().position(|x| *x == t.element).ok_or_else(|| String::from(fail("editor.badValue").with("what", "element").with("value", &t.element)))?;
        let c = &mut self.command[t.id as usize * COMMAND..][..COMMAND];
        put16(c, 4, t.tp);
        put16(c, 6, t.power);
        if el != 0 {
            c[8] = el as u8;
        }
        Ok(())
    }
}

// ---------- BPS patches (the format the engine reads: ntr/package.h) ----------

fn varint(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let x = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(0x80 | x);
            return;
        }
        out.push(x);
        n -= 1;
    }
}

/// A BPS patch that turns `source` into `target` (same size or not): the bytes that match
/// are read from the source, the others written in the patch.
pub fn bps(source: &[u8], target: &[u8]) -> Vec<u8> {
    let mut out = b"BPS1".to_vec();
    varint(&mut out, source.len() as u64);
    varint(&mut out, target.len() as u64);
    varint(&mut out, 0);
    let same = |i: usize| i < source.len() && source[i] == target[i];
    let mut i = 0;
    while i < target.len() {
        let start = i;
        let kind = same(i);
        while i < target.len() && same(i) == kind {
            i += 1;
        }
        varint(&mut out, ((i - start - 1) as u64) << 2 | u64::from(!kind));
        if !kind {
            out.extend_from_slice(&target[start..i]);
        }
    }
    out.extend_from_slice(&crc32fast::hash(source).to_le_bytes());
    out.extend_from_slice(&crc32fast::hash(target).to_le_bytes());
    let c = crc32fast::hash(&out);
    out.extend_from_slice(&c.to_le_bytes());
    out
}

#[cfg(test)]
fn varint_read(p: &[u8], at: &mut usize) -> Option<u64> {
    let (mut n, mut shift) = (0u64, 0u32);
    loop {
        let x = *p.get(*at)?;
        *at += 1;
        if shift >= 64 {
            return None;
        }
        let low = (x & 0x7F) as u64;
        let part = low.checked_shl(shift)?;
        if part >> shift != low {
            return None;
        }
        n = n.checked_add(part)?;
        if x & 0x80 != 0 {
            return Some(n);
        }
        shift += 7;
        if shift >= 64 {
            return None;
        }
        n = n.checked_add(1u64 << shift)?;
    }
}

/// What a BPS patch makes of `source` (to read the mod back; None if it is not for it).
#[cfg(test)]
pub(crate) fn bps_apply(patch: &[u8], source: &[u8]) -> Option<Vec<u8>> {
    if patch.len() < 16 || &patch[..4] != b"BPS1" || crc32fast::hash(&patch[..patch.len() - 4]).to_le_bytes() != patch[patch.len() - 4..] {
        return None;
    }
    let end = patch.len() - 12;
    let mut at = 4;
    let (ssize, tsize, meta) = (varint_read(patch, &mut at)?, varint_read(patch, &mut at)?, varint_read(patch, &mut at)?);
    if ssize as usize != source.len() || crc32fast::hash(source).to_le_bytes() != patch[end..end + 4] {
        return None;
    }
    at += meta as usize;
    let mut out: Vec<u8> = Vec::with_capacity(tsize as usize);
    let (mut src_rel, mut tgt_rel) = (0i64, 0i64);
    let offset = |v: u64| if v & 1 != 0 { -((v >> 1) as i64) } else { (v >> 1) as i64 };
    while at < end {
        let d = varint_read(patch, &mut at)?;
        let (len, kind) = ((d >> 2) as usize + 1, d & 3);
        match kind {
            0 => {
                let o = out.len();
                out.extend_from_slice(source.get(o..o + len)?);
            }
            1 => {
                out.extend_from_slice(patch.get(at..at + len)?);
                at += len;
            }
            2 => {
                src_rel += offset(varint_read(patch, &mut at)?);
                for _ in 0..len {
                    out.push(*source.get(usize::try_from(src_rel).ok()?)?);
                    src_rel += 1;
                }
            }
            _ => {
                tgt_rel += offset(varint_read(patch, &mut at)?);
                for _ in 0..len {
                    let b = *out.get(usize::try_from(tgt_rel).ok()?)?;
                    out.push(b);
                    tgt_rel += 1;
                }
            }
        }
    }
    (out.len() == tsize as usize && crc32fast::hash(&out).to_le_bytes() == patch[end + 4..end + 8]).then_some(out)
}

// ---------- the mod ----------

/// `cartridge` is the copy of a cartridge (`cartridge/ie2firestorm.nds`): the versions share these tables.
pub(crate) fn load_tables(cartridge: &Path) -> Result<Tables, String> {
    let file = std::fs::File::open(cartridge).map_err(|_| fail("editor.noCartridge"))?;
    let mut nds = NdsFile::from_reader(file).map_err(|_| fail("editor.notIe2"))?;
    Tables::from_nds(&mut nds).ok_or_else(|| String::from(fail("editor.notIe2")))
}

fn read_edits(dir: &Path) -> Edits {
    std::fs::read(dir.join("editor.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The game's tables and the editor mod's changes.
pub fn data(cartridge: &Path, root: &Path) -> Result<Data, String> {
    let game = load_tables(cartridge)?;
    data_of(&game, &read_edits(&root.join("mods").join(game.mod_id())))
}

pub fn data_of(game: &Tables, edits: &Edits) -> Result<Data, String> {
    let mut now = game.clone();
    for p in &edits.players {
        now.set_player(p)?;
    }
    for t in &edits.techniques {
        now.set_technique(t)?;
    }
    for t in &edits.teams {
        now.set_team(t)?;
    }
    for m in &edits.matches {
        now.set_match(m)?;
    }
    for it in &edits.items {
        now.set_item(it)?;
    }
    for sh in &edits.shops {
        now.set_shop(sh)?;
    }
    for r in &edits.rules {
        now.set_rule(r)?;
    }
    for f in &edits.formations {
        now.set_formation(f)?;
    }
    Ok(Data {
        players: now.players(),
        techniques: now.techniques(),
        game_players: edits.players.iter().map(|p| game.player(p.id)).collect(),
        game_techniques: edits.techniques.iter().map(|t| game.technique(t.id)).collect(),
        teams: now.teams(),
        game_teams: edits.teams.iter().map(|t| game.team(t.id)).collect(),
        formations: game.formations(),
        formation_spots: now.formation_spots(),
        formation_places: now.formation_list(),
        game_formations: edits.formations.iter().map(|f| game.formation(f.id)).collect(),
        matches: now.matches(),
        game_matches: edits.matches.iter().map(|m| game.game_match(m.id)).collect(),
        rules: now.rules(),
        game_rules: edits.rules.iter().map(|r| game.rule(r.id)).collect(),
        music_titles: game.music_titles(),
        game: game.layout.game(),
        team_numbers: now.team_numbers(),
        items: now.items(),
        game_items: edits.items.iter().map(|i| game.item(i.id)).collect(),
        shops: now.shops(),
        game_shops: edits.shops.iter().map(|x| game.shop(x.id)).collect(),
    })
}

/// Saves the edited records (the others are as the game has them) in `mods/editor/` and
/// enables the mod; returns how many records it changes. Records like the game's are dropped;
/// with none left, the mod is emptied and turned off.
pub fn save(cartridge: &Path, root: &Path, edits: Edits) -> Result<usize, String> {
    let game = load_tables(cartridge)?;
    let id = game.mod_id();
    let dir = root.join("mods").join(id);
    let count = write_mod(&game, &dir, edits)?;
    crate::mods::set_enabled(root, id, count > 0)?;
    Ok(count)
}

pub fn write_mod(game: &Tables, dir: &Path, mut edits: Edits) -> Result<usize, String> {
    let mut now = game.clone();
    for p in &edits.players {
        now.set_player(p)?;
    }
    for t in &edits.techniques {
        now.set_technique(t)?;
    }
    for t in &edits.teams {
        now.set_team(t)?;
    }
    for m in &edits.matches {
        now.set_match(m)?;
    }
    for it in &edits.items {
        now.set_item(it)?;
    }
    for sh in &edits.shops {
        now.set_shop(sh)?;
    }
    for r in &edits.rules {
        now.set_rule(r)?;
    }
    for f in &edits.formations {
        now.set_formation(f)?;
    }
    // Keep a record only if the tables changed it (a name typed again the same way does not).
    edits.players.retain(|p| {
        let uid = u16_at(&game.uids, p.id as usize * 2);
        let line = |table: &[u8]| price_line(table, game.price_of(p.id)).map(|at| table[at..at + 4].to_vec());
        let r = |t: &Tables| (t.unit[p.id as usize * UNIT..][..UNIT].to_vec(), t.stat[p.id as usize * STAT..][..STAT].to_vec(), t.search_records(uid).map(|at| t.usearch[at..at + SEARCH].to_vec()).collect::<Vec<_>>(), line(&t.headhunt), line(&t.scout));
        r(&now) != r(game)
    });
    edits.teams.retain(|t| now.team[t.id as usize * TEAM..][..TEAM] != game.team[t.id as usize * TEAM..][..TEAM]);
    edits.matches.retain(|m| now.games[m.id as usize * MATCH..][..MATCH] != game.games[m.id as usize * MATCH..][..MATCH]);
    edits.items.retain(|i| now.item[i.id as usize * ITEM..][..ITEM] != game.item[i.id as usize * ITEM..][..ITEM]);
    edits.shops.retain(|x| now.shop[x.id as usize * SHOP..][..SHOP] != game.shop[x.id as usize * SHOP..][..SHOP]);
    edits.rules.retain(|r| now.gamerule[r.id as usize * RULE..][..RULE] != game.gamerule[r.id as usize * RULE..][..RULE]);
    edits.formations.retain(|f| {
        let at = (f.id as usize - 1) * FORMATION;
        now.fmt[at..at + FORMATION] != game.fmt[at..at + FORMATION]
    });
    edits.techniques.retain(|t| now.command[t.id as usize * COMMAND..][..COMMAND] != game.command[t.id as usize * COMMAND..][..COMMAND]);
    let files = dir.join("files").join(game.logic_dir());
    std::fs::create_dir_all(&files).map_err(|e| String::from(fail("fs.createFailed").with("path", files.display()).detail(e)))?;
    let write = |path: &Path, bytes: &[u8]| std::fs::write(path, bytes).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)));
    for (name, before, after) in [("unitbase.dat", &game.unit, &now.unit), ("unitstat.dat", &game.stat, &now.stat), ("command.dat", &game.command, &now.command), ("team.pkb", &game.team, &now.team), ("item.dat", &game.item, &now.item), ("shop.dat", &game.shop, &now.shop), ("usearch.dat", &game.usearch, &now.usearch), ("gamerule.dat", &game.gamerule, &now.gamerule)] {
        let path = files.join(format!("{name}.bps"));
        if before == after {
            let _ = std::fs::remove_file(&path);
        } else {
            write(&path, &bps(before, after))?;
        }
    }
    for (folder, name, before, after) in [(game.games_dir(), "games.dat", &game.games, &now.games), (COMMON, "HeadhuntData.dat", &game.headhunt, &now.headhunt), (COMMON, "ScoutData.dat", &game.scout, &now.scout), (COMMON, "fmt.pkb", &game.fmt, &now.fmt)] {
        let at = dir.join("files").join(folder);
        let path = at.join(format!("{name}.bps"));
        if before == after {
            let _ = std::fs::remove_file(&path);
        } else {
            std::fs::create_dir_all(&at).map_err(|e| String::from(fail("fs.createFailed").with("path", at.display()).detail(e)))?;
            write(&path, &bps(before, after))?;
        }
    }
    let count = edits.players.len() + edits.techniques.len() + edits.teams.len() + edits.matches.len() + edits.items.len() + edits.shops.len() + edits.rules.len() + edits.formations.len();
    // IE2 French versions share their tables; each IE1 language cartridge has its own mod.
    let games = game.mod_games();
    write(&dir.join("mod.ini"), format!("[mod]\nname = Editor\nversion = 1\nauthor = \ngame = {games}\ndescription = {count} players, special techniques, teams, formations, matches, match rules, items and shops changed in the launcher's editor.\n").as_bytes())?;
    let json_path = dir.join("editor.json");
    let json = serde_json::to_vec_pretty(&edits).map_err(|e| String::from(fail("fs.writeFailed").with("path", json_path.display()).detail(e)))?;
    write(&json_path, &json)?;
    Ok(count)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn tables() -> Tables {
        let mut unit = vec![0u8; UNIT * 3];
        let mut stat = vec![0u8; STAT * 3];
        unit[UNIT..UNIT + 6].copy_from_slice(b"Jean \xba");
        unit[UNIT + 0x20..UNIT + 0x24].copy_from_slice(b"Jean");
        unit[UNIT + 0x41] = 3;
        unit[UNIT + 0x52] = 1;
        unit[UNIT + 0x55] = 0x43;
        unit[UNIT + 0x5A] = 3;
        put16(&mut stat, STAT, 30);
        put16(&mut stat, STAT + 2, 150);
        put16(&mut stat, STAT + 4, 2);
        stat[STAT + 0x10..STAT + 0x13].copy_from_slice(&[10, 70, 3]);
        put16(&mut stat, STAT + 0x2C, 1);
        put16(&mut stat, STAT + 0x2E, 7);
        let mut command = vec![0u8; COMMAND * 2];
        command[COMMAND] = 7;
        command[COMMAND + 8] = 3;
        put16(&mut command, COMMAND + 4, 30);
        put16(&mut command, COMMAND + 6, 55);
        put16(&mut command, COMMAND + 0x14, 1);
        let mut strs = vec![0u8; 64];
        strs[32..42].copy_from_slice(b"Tir \xbapique");
        let mut uids = vec![0u8; 6];
        put16(&mut uids, 2, 7); // record 1 is uid 7
        let mut team = vec![0u8; TEAM];
        team[..6].copy_from_slice(b"Raimon");
        put16(&mut team, 0x2E, 7);
        put16(&mut team, 0x40, 7);
        team[0x42] = 10;
        team[0x43] = 1;
        team[0x44] = 3;
        put16(&mut team, 0x22, 1);
        let mut fmt = vec![0u8; FORMATION * 2];
        fmt[5..15].copy_from_slice(&encoding_rs::SHIFT_JIS.encode("４－４－２").0);
        fmt[FORMATION + 5..FORMATION + 15].copy_from_slice(&encoding_rs::SHIFT_JIS.encode("３－５－２").0);
        // Formation 1: a goalkeeper, a defender, an empty block, then a forward; points (100 * place + j, 2000 + j).
        for (i, role) in [(0usize, 1u8), (1, 2), (3, 4)] {
            let b = FORMATION_PLACES + i * FORMATION_PLACE;
            fmt[b] = role;
            for j in 0..16 {
                let (x, y) = if j < FORMATION_POINTS { (100 * i as i32 + j as i32, 2000 + j as i32) } else { (-489, -40) };
                fmt[b + 8 + 8 * j..b + 12 + 8 * j].copy_from_slice(&x.to_le_bytes());
                fmt[b + 12 + 8 * j..b + 16 + 8 * j].copy_from_slice(&y.to_le_bytes());
            }
        }
        command[COMMAND + 0x0A] = 1; // with a partner
        let mut games = vec![0u8; MATCH * 2];
        put16(&mut games, MATCH, 70); // match 1 against team number 70
        put16(&mut games, MATCH + 0x2E, 37);
        games[MATCH + 0x0A] = 1; // rule 4
        games[MATCH + 0x0C] = 1;
        games[MATCH + 0x10] = 0x80;
        put16(&mut games, MATCH + 0x12, 11);
        games[MATCH + 0x14..MATCH + 0x18].copy_from_slice(&0x0100_0001u32.to_le_bytes());
        let mut gamerule = vec![0u8; RULE * 9]; // rules 4 and 8; 0 is empty
        put16(&mut gamerule, 4 * RULE + 8, 1800);
        put16(&mut gamerule, 8 * RULE + 8, 600);
        gamerule[4 * RULE..4 * RULE + 4].copy_from_slice(&[1, 1, 1, 1]); // the most goals, both sides
        put16(&mut gamerule, 4 * RULE + 6, 0x23);
        gamerule[8 * RULE..8 * RULE + 4].copy_from_slice(&[6, 1, 6, 1]); // lead by 1
        gamerule[8 * RULE + 0x20..8 * RULE + 0x24].copy_from_slice(b"Goal");
        let mut bgm = vec![0u8; TRACK * 3];
        bgm[..3].copy_from_slice(b"P11");
        bgm[16..20].copy_from_slice(b"Fast");
        bgm[TRACK..TRACK + 3].copy_from_slice(b"P01"); // no title
        bgm[2 * TRACK..2 * TRACK + 5].copy_from_slice(b"BGM01");
        bgm[2 * TRACK + 16..2 * TRACK + 19].copy_from_slice(b"Map");
        put16(&mut team, 0x20, 70);
        let mut item = vec![0u8; ITEM * 3];
        item[ITEM..ITEM + 4].copy_from_slice(b"Lait");
        item[ITEM + 0x21] = 1;
        put16(&mut item, ITEM + 0x22, 15);
        put16(&mut item, ITEM + 0x24, 10);
        item[2 * ITEM..2 * ITEM + 3].copy_from_slice(b"Eau");
        let mut shop = vec![0u8; SHOP * 2];
        put16(&mut shop, SHOP, 1);
        let shopname = b"x\r\nGoal-March\xba\r\n".to_vec();
        let mut usearch = vec![0u8; SEARCH * 3]; // two records for uid 7, one for another player
        for k in [0, 2] {
            usearch[k * SEARCH..k * SEARCH + 5].copy_from_slice(b"Eager");
            usearch[k * SEARCH + 0x10..k * SEARCH + 0x16].copy_from_slice(b"Jean \xba");
            usearch[k * SEARCH + 0x28] = 3;
            put16(&mut usearch, k * SEARCH + 0x2A, 7);
            usearch[k * SEARCH + 0x2D] = 2;
            usearch[k * SEARCH + 0x2C] = 2; // price: line 2
        }
        put16(&mut usearch, SEARCH + 0x2A, 9);
        let mut headhunt = vec![0u8; 2 + 4 * 2]; // two lines: (5, 50) and (8, 90)
        put16(&mut headhunt, 0, 2);
        for (k, (level, cost)) in [(5u16, 50u16), (8, 90)].into_iter().enumerate() {
            put16(&mut headhunt, 2 + 4 * k, level);
            put16(&mut headhunt, 4 + 4 * k, cost);
        }
        Tables { unit, stat, command, strs, uids, team, fmt, games, gamerule, bgm, item, shop, shopname, wearset: vec![0; 12 * 10], usearch, headhunt, scout: vec![], layout: Layout::Ie2, code: *b"BEEF" }
    }

    #[test]
    fn recruitment_price() {
        let game = tables();
        let mut p = game.player(1);
        assert_eq!((p.price, p.transfer, p.search), (2, Some([8, 90]), None));
        assert_eq!((game.player(0).price, game.player(0).transfer), (0, None));
        let mut t = game.clone();
        p.transfer = Some([100, 11]);
        assert!(t.set_player(&p).is_err());
        p.transfer = Some([33, 11]);
        t.set_player(&p).unwrap();
        assert_eq!(t.player(1).transfer, Some([33, 11]));
        let dir = std::env::temp_dir().join(format!("ie-editor-price-{}", std::process::id()));
        assert_eq!(write_mod(&game, &dir, Edits { players: vec![p], ..Default::default() }).unwrap(), 1);
        assert!(dir.join("files").join(COMMON).join("HeadhuntData.dat.bps").exists());
        assert!(!dir.join("files").join(COMMON).join("ScoutData.dat.bps").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn player_search() {
        let mut t = tables();
        let mut p = t.player(1);
        assert_eq!(p.nickname.as_deref(), Some("Eager"));
        assert_eq!(t.player(0).nickname, None);
        p.name = "Paul Martin".into();
        p.nickname = Some("Rapide".into());
        p.element = "wood".into();
        p.position = "FW".into();
        t.set_player(&p).unwrap();
        for k in [0, 2] {
            let r = &t.usearch[k * SEARCH..][..SEARCH];
            assert_eq!((decode(&r[..NICK_SIZE]), decode(&r[0x10..0x28]), r[0x28], r[0x2D]), ("Rapide".into(), "Paul Martin".into(), 2, 4));
        }
        assert_eq!(u16_at(&t.usearch, SEARCH + 0x2A), 9);
        assert!(t.usearch[SEARCH..SEARCH + 0x10].iter().all(|&b| b == 0));
        // The search keeps 23 bytes of a name; a nickname 15.
        p.name = "A".repeat(24);
        assert!(t.set_player(&p).is_err());
        p.name = "Paul".into();
        p.nickname = Some("B".repeat(16));
        assert!(t.set_player(&p).is_err());
        // A nickname alone is a change worth saving.
        let game = tables();
        let mut p = game.player(1);
        p.nickname = Some("Rapide".into());
        let dir = std::env::temp_dir().join(format!("ie-editor-search-{}", std::process::id()));
        assert_eq!(write_mod(&game, &dir, Edits { players: vec![p], ..Default::default() }).unwrap(), 1);
        assert!(dir.join("files").join(LOGIC).join("usearch.dat.bps").exists());
        assert!(!dir.join("files").join(LOGIC).join("unitbase.dat.bps").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn items_and_shops() {
        let mut t = tables();
        let mut raimon = t.team(0);
        raimon.kit = Some(7);
        assert!(t.set_team(&raimon).is_err()); // 7 + 4 records past the 10 of wearset.dat
        raimon.kit = Some(5);
        t.set_team(&raimon).unwrap();
        assert_eq!(t.team(0).kit, Some(5));
        assert_eq!(t.items(), vec![Item { id: 1, name: "Lait".into(), kind: "drink".into(), value: 15, price: 10 }, Item { id: 2, name: "Eau".into(), kind: "other".into(), value: 0, price: 0 }]);
        assert_eq!(t.shops(), vec![Shop { id: 1, name: "Goal-Marché".into(), items: vec![1] }]);
        t.set_item(&Item { price: 99, name: "ignored".into(), ..t.item(1) }).unwrap();
        assert_eq!((t.item(1).price, t.item(1).name.as_str()), (99, "Lait"));
        assert!(t.set_shop(&Shop { id: 1, name: String::new(), items: vec![0] }).is_err());
        assert!(t.set_shop(&Shop { id: 1, name: String::new(), items: vec![] }).is_err());
        t.set_shop(&Shop { id: 1, name: String::new(), items: vec![2, 1] }).unwrap();
        assert_eq!(t.shop(1).items, vec![2, 1]);
    }

    #[test]
    fn matches() {
        let mut t = tables();
        let one = Match { id: 1, number: 37, opponent: 70, level: 0, field: 0, rule: 4, start_half: 1, vs_screen: Some(true), keep_recruited: Some(false), music: 11, music_sr: 0, script: 0x0100_0001 };
        assert_eq!(t.matches(), vec![one.clone()]);
        assert_eq!(t.team_numbers(), vec![(70, "Raimon".to_string())]);
        let goals = Objective { kind: 1, count: 1 };
        let lead = Objective { kind: 6, count: 1 };
        assert_eq!(t.rules(), vec![
            Rule { id: 4, objective: String::new(), objectives: Some([goals, goals]), first_half: Some(1800), flags: 0x23 },
            Rule { id: 8, objective: "Goal".into(), objectives: Some([lead, lead]), first_half: Some(600), flags: 0 },
        ]);
        assert_eq!(t.music_titles(), vec![(11, "Fast".to_string())]);
        // An editor.json of an older launcher has no level, field, rule...: the cartridge's values stay.
        let before = t.game_match(1);
        let old: Match = serde_json::from_str(r#"{"id":1,"number":37,"opponent":70}"#).unwrap();
        t.set_match(&old).unwrap();
        assert_eq!(t.game_match(1), before);
        assert!(t.set_match(&Match { opponent: 5, ..one.clone() }).is_err()); // no such team
        assert!(t.set_match(&Match { id: 9, ..one.clone() }).is_err());
        put16(&mut t.games, 0, 3);
        let zero = t.game_match(0);
        assert!(t.set_match(&Match { opponent: 70, ..zero.clone() }).is_ok());
        assert_eq!(t.game_match(0).opponent, 70);
        assert!(t.set_match(&Match { level: 100, ..t.game_match(0) }).is_err());
        assert!(t.set_match(&Match { level: 60, ..t.game_match(0) }).is_ok());
        assert_eq!(t.game_match(0).level, 60);
        assert!(t.set_match(&Match { field: 0x99, ..t.game_match(0) }).is_err()); // no match is played there
        // The rule: a multiple of 4 whose gamerule.dat record is not empty.
        for bad in [0, 6, 12, 400] {
            assert!(t.set_match(&Match { rule: bad, ..one.clone() }).is_err(), "rule {bad}");
        }
        t.set_match(&Match { rule: 8, ..one.clone() }).unwrap();
        assert_eq!((t.games[MATCH + 0x0A], t.game_match(1).rule), (2, 8));
        // The half it starts in, 1 or 2; the VS screen, bit 0 of 0x10 (the other bits kept).
        assert!(t.set_match(&Match { start_half: 3, ..one.clone() }).is_err());
        t.set_match(&Match { start_half: 2, vs_screen: Some(false), ..one.clone() }).unwrap();
        assert_eq!((t.games[MATCH + 0x0C], t.games[MATCH + 0x10]), (2, 0x81));
        t.set_match(&one).unwrap();
        assert_eq!((t.games[MATCH + 0x0C], t.games[MATCH + 0x10], t.games[MATCH + 0x0A]), (1, 0x80, 1));
        // The opponent filter (0x0D): 1 keeps the players you recruited in the opposing team, 0 takes them out.
        t.set_match(&Match { keep_recruited: Some(true), ..one.clone() }).unwrap();
        assert_eq!((t.games[MATCH + 0x0D], t.game_match(1).keep_recruited), (1, Some(true)));
        t.set_match(&old).unwrap(); // an editor.json without it leaves the byte alone
        assert_eq!(t.games[MATCH + 0x0D], 1);
        t.set_match(&Match { keep_recruited: None, ..one.clone() }).unwrap();
        assert_eq!(t.games[MATCH + 0x0D], 1);
        t.set_match(&Match { keep_recruited: Some(false), ..one.clone() }).unwrap();
        assert_eq!((t.games[MATCH + 0x0D], t.game_match(1).keep_recruited), (0, Some(false)));
        // The music and the script: only those of a match of the game (match 0 has neither yet).
        assert!(t.set_match(&Match { music: 18, ..one.clone() }).is_err());
        assert!(t.set_match(&Match { script: 0x0100_0002, ..one.clone() }).is_err());
        t.set_match(&Match { music: 11, script: 0x0100_0001, ..t.game_match(0) }).unwrap();
        assert_eq!((t.game_match(0).music, t.game_match(0).script), (11, 0x0100_0001));
        assert_eq!(&t.games[0x14..0x18], &0x0100_0001u32.to_le_bytes());
    }

    /// IE1's tables: the same records, with its own music bytes, `games.dat` folder and mod.
    fn ie1_tables() -> Tables {
        let mut t = tables();
        t.layout = Layout::Ie1;
        t.code = *b"YEEF";
        t.bgm.clear(); // no music player
        t.games.extend(vec![0u8; 2 * MATCH]); // matches 2 and 3, against team 70 too
        put16(&mut t.games, 2 * MATCH, 70);
        put16(&mut t.games, 3 * MATCH, 70);
        for k in [1, 3] {
            t.games[k * MATCH + 0x12] = 1; // P01 with SR_001 (the first two matches of the story)
            t.games[k * MATCH + 0x13] = 1;
        }
        t.games[2 * MATCH + 0x12] = 10; // P10, no second sequence
        t
    }

    #[test]
    fn ie1_matches() {
        assert_eq!((Layout::of_code(b"YEEF"), Layout::of_code(b"BEEF"), Layout::of_code(b"BEBF")), (Layout::Ie1, Layout::Ie2, Layout::Ie2));
        let mut t = ie1_tables();
        let one = t.game_match(1);
        assert_eq!((one.music, one.music_sr), (1, 1));
        assert_eq!((t.game_match(2).music, t.game_match(2).music_sr), (10, 0));
        assert!(t.music_titles().is_empty());
        // An editor.json without music_sr (or music) keeps the cartridge's bytes.
        let old: Match = serde_json::from_str(r#"{"id":1,"number":37,"opponent":70,"music":10}"#).unwrap();
        assert_eq!(old.music_sr, u8::MAX);
        let mut older = t.clone();
        older.set_match(&old).unwrap();
        assert_eq!((older.games[MATCH + 0x12], older.games[MATCH + 0x13]), (10, 1));
        // Only values some match has: P01 or P10; SR_001 or none.
        assert!(t.set_match(&Match { music: 11, ..one.clone() }).is_err());
        assert!(t.set_match(&Match { music: 0x0101, ..one.clone() }).is_err()); // not a byte
        assert!(t.set_match(&Match { music_sr: 5, ..one.clone() }).is_err());
        t.set_match(&Match { music: 10, music_sr: 0, ..one.clone() }).unwrap();
        assert_eq!((t.games[MATCH + 0x12], t.games[MATCH + 0x13]), (10, 0));
        t.set_match(&Match { music: 1, music_sr: 1, ..t.game_match(2) }).unwrap();
        assert_eq!((t.games[2 * MATCH + 0x12], t.games[2 * MATCH + 0x13]), (1, 1));
        // Every match reads back as it was written.
        let mut copy = ie1_tables();
        for m in copy.matches() {
            let before = copy.games.clone();
            copy.set_match(&m).unwrap();
            assert_eq!(copy.games, before);
        }
    }

    /// IE2: the music is a u16 and there is no second sequence; a music_sr given is not written.
    #[test]
    fn ie2_music_sr_ignored() {
        let mut t = tables();
        assert_eq!(t.game_match(1).music_sr, 0);
        let before = t.games.clone();
        t.set_match(&Match { music_sr: 7, ..t.game_match(1) }).unwrap();
        assert_eq!(t.games, before);
    }

    #[test]
    fn ie1_mod() {
        let game = ie1_tables();
        let dir = std::env::temp_dir().join(format!("ie-editor-ie1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = Match { music: 10, music_sr: 0, ..game.game_match(1) };
        assert_eq!(write_mod(&game, &dir, Edits { matches: vec![m], ..Default::default() }).unwrap(), 1);
        // games.dat is in data_iz/logic/fr/ in IE1, and the mod is IE1's only.
        let patch = dir.join("files").join(LOGIC).join("games.dat.bps");
        assert!(patch.is_file() && !dir.join("files").join(COMMON).join("games.dat.bps").exists());
        let games = bps_apply(&std::fs::read(&patch).unwrap(), &game.games).unwrap();
        assert_eq!((games[MATCH + 0x12], games[MATCH + 0x13]), (10, 0));
        let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
        assert!(ini.contains("game = YEEF\n"), "{ini}");
        let d = data_of(&game, &read_edits(&dir)).unwrap();
        assert_eq!((d.game, d.music_titles.len(), d.matches.iter().find(|x| x.id == 1).map(|x| (x.music, x.music_sr))), ("ie1", 0, Some((10, 0))));
        assert_eq!((Layout::Ie1.mod_id(), Layout::Ie2.mod_id()), ("editor-ie1", "editor"));
        std::fs::remove_dir_all(&dir).unwrap();
        // IE2's editor mod names both versions, and keeps games.dat out of the language folder.
        let game = tables();
        let m = Match { level: 30, ..game.game_match(1) };
        write_mod(&game, &dir, Edits { matches: vec![m], ..Default::default() }).unwrap();
        assert!(dir.join("files").join(COMMON).join("games.dat.bps").is_file());
        assert!(std::fs::read_to_string(dir.join("mod.ini")).unwrap().contains("game = BEEF, BEBF\n"));
        std::fs::remove_dir_all(&dir).unwrap();
        // European/Italian/Spanish IE1 cartridges keep their own language folder and mod id (IE1-DATA.md).
        for (code, folder, mod_id, game_line) in [
            (*b"YEEP", "data_iz/logic/en", "editor-ie1en", "game = YEEP\n"),
            (*b"YEEI", "data_iz/logic/it", "editor-ie1it", "game = YEEI\n"),
            (*b"YEES", "data_iz/logic/sp", "editor-ie1es", "game = YEES\n"),
        ] {
            let mut regional = ie1_tables();
            regional.code = code;
            assert_eq!((regional.logic_dir(), regional.mod_id()), (folder, mod_id));
            let m = Match { music: 10, music_sr: 0, ..regional.game_match(1) };
            assert_eq!(write_mod(&regional, &dir, Edits { matches: vec![m], ..Default::default() }).unwrap(), 1);
            assert!(dir.join("files").join(folder).join("games.dat.bps").is_file());
            assert!(std::fs::read_to_string(dir.join("mod.ini")).unwrap().contains(game_line));
            std::fs::remove_dir_all(&dir).unwrap();
        }
        // European English/Spanish/Italian IE2 cartridges use their own logic folder, mod id, and sibling pair.
        for (code, folder, mod_id, game_list) in [
            (*b"BEEP", "data_iz/logic/en", "editor-ie2en", "BEEP, BEBP"),
            (*b"BEBP", "data_iz/logic/en", "editor-ie2en", "BEEP, BEBP"),
            (*b"BEES", "data_iz/logic/sp", "editor-ie2es", "BEES, BEBS"),
            (*b"BEBS", "data_iz/logic/sp", "editor-ie2es", "BEES, BEBS"),
            (*b"BEEI", "data_iz/logic/it", "editor-ie2it", "BEEI, BEBI"),
            (*b"BEBI", "data_iz/logic/it", "editor-ie2it", "BEEI, BEBI"),
        ] {
            let mut ie2_reg = tables();
            ie2_reg.code = code;
            assert_eq!((ie2_reg.logic_dir(), ie2_reg.mod_id(), ie2_reg.mod_games()), (folder, mod_id, game_list.into()));
            let mut p = ie2_reg.player(1);
            p.short = "Mark".into();
            assert_eq!(write_mod(&ie2_reg, &dir, Edits { players: vec![p], ..Default::default() }).unwrap(), 1);
            assert!(dir.join("files").join(folder).join("unitbase.dat.bps").is_file());
            assert!(std::fs::read_to_string(dir.join("mod.ini")).unwrap().contains(&format!("game = {game_list}\n")));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn letters() {
        assert_eq!(decode(b"Zo\xba\0junk"), "Zoé");
        assert_eq!(encode("Zoé").unwrap(), b"Zo\xba");
        assert_eq!(decode(&encode("円").unwrap()), "円");
        assert!(encode("😀").is_none());
    }

    #[test]
    fn read_tables() {
        let t = tables();
        let ps = t.players();
        assert_eq!(ps.len(), 1);
        let p = &ps[0];
        assert_eq!((p.id, p.uid, p.name.as_str(), p.short.as_str(), p.team), (1, 7, "Jean é", "Jean", 3));
        let team = t.team(0);
        assert_eq!((team.name.as_str(), team.captain, team.places[0], team.places[1]), ("Raimon", 7, [7, 10], [0, 0]));
        assert_eq!((p.position.as_str(), p.element.as_str(), p.female), ("DF", "fire", false));
        assert_eq!((p.fp, p.stats[0], p.techniques[0]), ([30, 150, 2], [10, 70, 3], [1, 7]));
        assert_eq!(t.techniques(), vec![Technique { id: 1, name: "Tir épique".into(), kind: "shoot".into(), tp: 30, power: 55, element: "fire".into(), players: 2, partner_technique: None, partner_element: None }]);
        assert_eq!((t.formations(), t.team(0).formation), (vec!["4-4-2".to_string(), "3-5-2".to_string()], Some(1)));
    }

    #[test]
    fn edit_and_keep_the_rest() {
        let game = tables();
        let mut t = game.clone();
        let mut p = t.player(1);
        p.name = "Zoé".into();
        p.position = "FW".into();
        p.stats[0] = [20, 90, 1];
        t.set_player(&p).unwrap();
        assert_eq!(t.player(1), p);
        assert_eq!(t.unit[UNIT + 0x55], 0x83, "the low bits are kept");
        p.name = "x".repeat(32);
        assert!(t.set_player(&p).is_err());
        p.name = "Zoé".into();
        p.position = "striker".into();
        assert!(t.set_player(&p).is_err());
        let mut team = t.team(0);
        team.places[1] = [9, 4];
        team.captain = 9;
        t.set_team(&team).unwrap();
        assert_eq!(t.team(0), team);
        assert_eq!((t.team[0x43], t.team[0x44]), (1, 3), "the place and the unknown byte are kept");
        team.formation = Some(2);
        t.set_team(&team).unwrap();
        assert_eq!(u16_at(&t.team, 0x22), 2);
        team.formation = None; // an editor.json of 0.1.18: the formation stays
        t.set_team(&team).unwrap();
        assert_eq!(u16_at(&t.team, 0x22), 2);
        team.formation = Some(3);
        assert!(t.set_team(&team).is_err(), "no formation 3");
        team.formation = None;
        team.places[2] = [1, 300];
        assert!(t.set_team(&team).is_err());
    }

    #[test]
    fn match_rules() {
        let mut t = tables();
        let before = t.gamerule.clone();
        // Read back as it is: nothing changes.
        for r in t.rules() {
            t.set_rule(&r).unwrap();
        }
        assert_eq!(t.gamerule, before);
        // An editor.json without objectives or first half keeps the game's.
        let old: Rule = serde_json::from_str(r#"{"id":8}"#).unwrap();
        t.set_rule(&old).unwrap();
        assert_eq!(t.gamerule, before);
        // Hold against take the ball 3 times, a first half of 90 s; the text and the flags stay.
        let hold = Objective { kind: 7, count: 0 };
        let steal = Objective { kind: 8, count: 3 };
        t.set_rule(&Rule { objectives: Some([hold, steal]), first_half: Some(90), ..t.rule(8) }).unwrap();
        assert_eq!(&t.gamerule[8 * RULE..8 * RULE + 10], &[7, 0, 8, 3, 0, 0, 0, 0, 90, 0]);
        assert_eq!((t.rule(8).objective.as_str(), t.rule(8).flags), ("Goal", 0));
        assert_eq!(t.rule(8).objectives, Some([hold, steal]));
        // Only a rule a match can have, a known kind, a count of 0 to 99, a first half of at least 60 s.
        for bad in [0u16, 6, 12, 400] {
            assert!(t.set_rule(&Rule { id: bad, ..t.rule(8) }).is_err(), "rule {bad}");
        }
        assert!(t.set_rule(&Rule { objectives: Some([Objective { kind: 5, count: 1 }, hold]), ..t.rule(8) }).is_err());
        assert!(t.set_rule(&Rule { objectives: Some([Objective { kind: 8, count: 100 }, hold]), ..t.rule(8) }).is_err());
        assert!(t.set_rule(&Rule { objectives: Some([Objective { kind: 8, count: -1 }, hold]), ..t.rule(8) }).is_err());
        assert!(t.set_rule(&Rule { first_half: Some(59), ..t.rule(8) }).is_err());
        // A value the game already has stays allowed (a kind or count out of the usual ones).
        t.gamerule[4 * RULE + 1] = 0x80; // -128
        t.set_rule(&t.rule(4)).unwrap();
        assert_eq!(t.rule(4).objectives.unwrap()[0].count, -128);
        // JSON round-trip of the record.
        let json = serde_json::to_string(&t.rule(8)).unwrap();
        assert_eq!(serde_json::from_str::<Rule>(&json).unwrap(), t.rule(8));
    }

    #[test]
    fn formations_points() {
        let mut t = tables();
        let f = t.formation(1);
        assert_eq!(f.roles, vec![1, 2, 4]);
        assert_eq!(f.places.len(), 3);
        assert_eq!((f.places[2][0], f.places[2][13]), ([300, 2000], [313, 2013]));
        assert!(t.formation(2).places.is_empty());
        assert_eq!(t.formation_spots()[0], vec![[1, 0, 2000], [2, 100, 2000], [4, 300, 2000]]);
        let before = t.fmt.clone();
        t.set_formation(&f).unwrap();
        assert_eq!(t.fmt, before);
        // The forward's points 1 300 nearer the other goal, one point off the field (allowed down to -1 024).
        let mut moved = f.clone();
        for p in moved.places[2].iter_mut() {
            p[1] -= 1300;
        }
        moved.places[2][5] = [-1000, 5100];
        t.set_formation(&moved).unwrap();
        assert_eq!(t.formation(1), moved);
        let b = FORMATION_PLACES + 3 * FORMATION_PLACE;
        assert_eq!(i32::from_le_bytes(t.fmt[b + 8 + 8 * 5..b + 12 + 8 * 5].try_into().unwrap()), -1000);
        // The last two points of the block and the role are left alone; the empty block too.
        assert_eq!(&t.fmt[b + 8 + 8 * 14..b + 8 + 8 * 16], &before[b + 8 + 8 * 14..b + 8 + 8 * 16]);
        assert_eq!(&t.fmt[FORMATION_PLACES + 2 * FORMATION_PLACE..][..FORMATION_PLACE], &before[FORMATION_PLACES + 2 * FORMATION_PLACE..][..FORMATION_PLACE]);
        assert_eq!(t.formation_spots()[0][2], [4, 300, 700]);
        // Fewer places: the others keep their points.
        t.set_formation(&Formation { places: vec![f.places[0].clone()], ..f.clone() }).unwrap();
        assert_eq!(t.formation(1).places[2], moved.places[2]);
        // Out of range, a wrong number of points or places, no such formation.
        let mut far = f.clone();
        far.places[0][0] = [5120, 0];
        assert!(t.set_formation(&far).is_err());
        let mut short = f.clone();
        short.places[0].pop();
        assert!(t.set_formation(&short).is_err());
        let mut more = f.clone();
        more.places.push(f.places[0].clone());
        assert!(t.set_formation(&more).is_err());
        assert!(t.set_formation(&Formation { id: 0, ..f.clone() }).is_err());
        assert!(t.set_formation(&Formation { id: 3, ..f.clone() }).is_err());
    }

    #[test]
    fn rules_and_formations_mod() {
        let game = tables();
        let dir = std::env::temp_dir().join(format!("ie-editor-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rule = Rule { first_half: Some(900), objectives: Some([Objective { kind: 8, count: 2 }, Objective { kind: 7, count: 0 }]), ..game.rule(4) };
        let mut f = game.formation(1);
        f.places[1][0] = [2048, 3000];
        let untouched = game.formation(2); // the same as the game's: dropped
        let n = write_mod(&game, &dir, Edits { rules: vec![rule.clone(), game.rule(8)], formations: vec![f.clone(), untouched], ..Default::default() }).unwrap();
        assert_eq!(n, 2);
        // gamerule.dat in the language folder, fmt.pkb in the common one; the patches rebuild the tables.
        let gamerule = bps_apply(&std::fs::read(dir.join("files").join(LOGIC).join("gamerule.dat.bps")).unwrap(), &game.gamerule).unwrap();
        assert_eq!((u16_at(&gamerule, 4 * RULE + 8), &gamerule[4 * RULE..4 * RULE + 4]), (900, &[8u8, 2, 7, 0][..]));
        let fmt = bps_apply(&std::fs::read(dir.join("files").join(COMMON).join("fmt.pkb.bps")).unwrap(), &game.fmt).unwrap();
        let b = FORMATION_PLACES + FORMATION_PLACE;
        assert_eq!((u32_at(&fmt, b + 8), u32_at(&fmt, b + 12)), (2048, 3000));
        // Read back: the editor shows the mod's values, and the game's for those it changes.
        let edits = read_edits(&dir);
        assert_eq!((edits.rules.len(), edits.formations.len()), (1, 1));
        let d = data_of(&game, &edits).unwrap();
        assert_eq!(d.rules.iter().find(|r| r.id == 4), Some(&rule));
        assert_eq!(d.game_rules, vec![game.rule(4)]);
        assert_eq!((d.formation_places[0].clone(), d.game_formations.clone()), (f.clone(), vec![game.formation(1)]));
        assert_eq!(d.formation_spots[0][1], [2, 2048, 3000]);
        // An editor.json of an older launcher has neither: nothing breaks.
        let old: Edits = serde_json::from_str(r#"{"players":[]}"#).unwrap();
        assert!(old.rules.is_empty() && old.formations.is_empty());
        // Back to the game's values: the patches go.
        assert_eq!(write_mod(&game, &dir, Edits { rules: vec![game.rule(4)], formations: vec![game.formation(1)], ..Default::default() }).unwrap(), 0);
        assert!(!dir.join("files").join(LOGIC).join("gamerule.dat.bps").exists() && !dir.join("files").join(COMMON).join("fmt.pkb.bps").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn patches() {
        let a: Vec<u8> = (0..300u32).map(|i| (i * 7) as u8).collect();
        let mut b = a.clone();
        b[0] = 1;
        b[150..153].copy_from_slice(b"abc");
        b[299] = 9;
        let p = bps(&a, &b);
        assert_eq!(bps_apply(&p, &a).unwrap(), b);
        assert!(bps_apply(&p, &b).is_none(), "made for another file");
        assert_eq!(bps_apply(&bps(&a, &a), &a).unwrap(), a);
    }

    #[test]
    fn the_mod() {
        let game = tables();
        let dir = std::env::temp_dir().join(format!("ie-editor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = game.player(1);
        p.short = "Jeannot".into();
        let mut same = game.player(1);
        same.id = 1;
        let mut t = game.technique(1);
        t.power = 99;
        let mut team = game.team(0);
        team.name = "Raimon B".into();
        let n = write_mod(&game, &dir, Edits { players: vec![p.clone()], techniques: vec![t.clone()], teams: vec![team], ..Default::default() }).unwrap();
        assert_eq!(n, 3);
        assert!(dir.join("files").join(LOGIC).join("team.pkb.bps").exists());
        let files = dir.join("files").join(LOGIC);
        assert!(!files.join("unitstat.dat.bps").exists());
        let unit = bps_apply(&std::fs::read(files.join("unitbase.dat.bps")).unwrap(), &game.unit).unwrap();
        assert_eq!(decode(&unit[UNIT + 0x20..UNIT + 0x40]), "Jeannot");
        let d = data_of(&game, &read_edits(&dir)).unwrap();
        assert_eq!((d.players[0].short.as_str(), d.techniques[0].power), ("Jeannot", 99));
        assert_eq!(d.game_players[0].short, "Jean");
        // Back to the game's values: nothing left.
        assert_eq!(d.teams[0].name, "Raimon B");
        assert_eq!(write_mod(&game, &dir, Edits { players: vec![same], techniques: vec![game.technique(1)], teams: vec![game.team(0)], ..Default::default() }).unwrap(), 0);
        assert!(!files.join("unitbase.dat.bps").exists() && !files.join("command.dat.bps").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// With a real cartridge: IE_TEST_ROM=…/ie2.nds cargo test --lib editor -- --ignored (an IE1
    /// cartridge, YEEF, too: `real_ie1`).
    #[test]
    #[ignore]
    fn real_cartridge() {
        let Some(mut nds) = std::env::var("IE_TEST_ROM").ok().and_then(|p| NdsFile::open(Path::new(&p)).ok()) else {
            eprintln!("IE_TEST_ROM not given or not there: skipped");
            return;
        };
        let t = Tables::from_nds(&mut nds).unwrap();
        if t.layout == Layout::Ie1 {
            return real_ie1(&t);
        }
        let mark = t.player(1);
        assert_eq!((mark.name.as_str(), mark.position.as_str(), mark.element.as_str()), ("Mark Evans", "GK", "earth"));
        let axel = t.player(10);
        assert_eq!((axel.name.as_str(), axel.position.as_str(), axel.element.as_str()), ("Axel Blaze", "FW", "fire"));
        let god = t.techniques().into_iter().find(|x| x.name == "Main céleste").unwrap();
        assert_eq!((god.kind.as_str(), god.element.as_str()), ("catch", "earth"));
        assert!(mark.techniques.contains(&[god.id, 1]));
        let n = t.players().len();
        assert!(n > 1000, "{n} players");
        // Every record reads back as it was written.
        let mut copy = t.clone();
        for p in t.players() {
            copy.set_player(&p).unwrap();
        }
        for team in t.teams() {
            copy.set_team(&team).unwrap();
        }
        assert!(copy.unit == t.unit && copy.stat == t.stat && copy.team == t.team && copy.usearch == t.usearch);
        assert!(copy.headhunt == t.headhunt && copy.scout == t.scout);
        assert_eq!(t.usearch.len(), 2400 * SEARCH);
        // Checked in the game: Ursus by transfer at level 8 for 90 points, Pourer by place at 14 for 50.
        let by_name = |n: &str| t.players().into_iter().find(|p| p.name == n).unwrap();
        assert_eq!(by_name("Martin Ursus").transfer, Some([8, 90]));
        assert_eq!(by_name("Gerald Pourer").search, Some([14, 50]));
        eprintln!("Mark: {:?}, Axel: {:?}", mark.nickname, axel.nickname);
        let royal = t.team(1);
        assert_eq!((royal.name.as_str(), royal.captain, royal.places[0]), ("Royal Academy", t.player(20).uid, [t.player(20).uid, 1]));
        let formations = t.formations();
        assert_eq!((formations.len(), formations[0].as_str(), t.team(0).formation), (42, "4-4-2", Some(1)));
        let spots = t.formation_spots();
        assert_eq!(spots[0].iter().map(|s| s[0]).collect::<Vec<_>>(), [1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4]);
        assert_eq!(spots[0][0][1..], [2048, 3985]); // the goalkeeper, in front of the goal
        let techs = t.techniques();
        let dragon = techs.iter().find(|x| x.name == "Tornade du dragon").unwrap();
        assert_eq!(dragon.partner_technique.map(|i| t.technique(i).name), Some("Tornade de feu".to_string()));
        assert!(techs.iter().find(|x| x.name == "Feu glacé").unwrap().partner_element.is_some());
        let first = t.game_match(35); // the first match of the story: number 37, team 70 ("???")
        assert_eq!((first.number, first.opponent), (37, 70));
        assert!(t.matches().len() > 100);
        assert_eq!((first.rule, first.start_half, first.vs_screen, first.music), (104, 1, Some(false), 10)); // 4 against 4
        // The friendly match against the Services secrets, checked in the game (tools/ie2_data.py export).
        let friendly = t.game_match(63);
        assert_eq!((friendly.number, friendly.rule, friendly.start_half, friendly.vs_screen), (65, 4, 1, Some(true)));
        assert_eq!((friendly.music, friendly.script, t.game_match(65).script), (11, 0x016E_5D4F, 0x016E_5D51));
        assert_eq!(t.game_match(16).start_half, 2);
        let rules = t.rules();
        assert_eq!(rules.iter().map(|r| r.id).collect::<Vec<_>>(), [0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 124]);
        assert!(rules[1].objective.is_empty() && !rules.iter().find(|r| r.id == 104).unwrap().objective.is_empty()); // 11-a-side, 4 against 4
        assert!(t.music_titles().iter().any(|(n, _)| *n == 11));
        let mut mod63 = t.clone();
        mod63.set_match(&Match { rule: 8, start_half: 2, vs_screen: Some(false), music: 18, script: 0x016E_5D51, ..friendly.clone() }).unwrap();
        assert_eq!(&mod63.games[63 * MATCH + 0x0A..63 * MATCH + 0x18], &t.games[63 * MATCH + 0x0A..63 * MATCH + 0x18].iter().enumerate().map(|(i, &b)| match i + 0x0A {
            0x0A => 2,
            0x0C => 2,
            0x10 => b | 1,
            0x12 => 18,
            0x14 => 0x51,
            _ => b,
        }).collect::<Vec<_>>()[..]);
        assert!(mod63.set_match(&Match { music: 7, ..friendly.clone() }).is_err()); // P07 is no match's music
        for m in t.matches() {
            copy.set_match(&m).unwrap();
        }
        assert!(copy.games == t.games);
        // The rules and the formations' points read back as they are (tools/ie2_data.py: rule 92 steal 1 against hold).
        for r in t.rules() {
            copy.set_rule(&r).unwrap();
        }
        for f in t.formation_list() {
            copy.set_formation(&f).unwrap();
        }
        assert!(copy.gamerule == t.gamerule && copy.fmt == t.fmt);
        assert_eq!(t.rule(92).objectives, Some([Objective { kind: 8, count: 1 }, Objective { kind: 7, count: 0 }]));
        assert_eq!(t.formation(1).places.len(), 11);
        let water = t.item(1);
        assert_eq!((water.name.as_str(), water.kind.as_str(), water.value, water.price), ("Eau minérale", "drink", 25, 25));
        let mart = t.shop(3);
        assert_eq!((mart.name.as_str(), mart.items[1]), ("Goal-Marché - Inazuma", 1));
        for it in t.items() {
            copy.set_item(&it).unwrap();
        }
        for sh in t.shops() {
            copy.set_shop(&sh).unwrap();
        }
        assert!(copy.item == t.item && copy.shop == t.shop);
        assert_eq!((t.team(0).kit, t.team(9).kit), (Some(1), Some(37))); // Raimon, Zeus
        let raimon = t.team(0).equipment.unwrap().map(|i| t.item(i).name);
        assert_eq!(raimon, ["Crampons Raimon", "Crampons Raimon", "Gants Raimon"]);
        // A mod to check with the engine's tools (tools/ie2_data.py export … --mod DIR).
        if let Ok(dir) = std::env::var("IE_TEST_EDITOR_OUT") {
            let mut m = mark.clone();
            m.short = "Marco".into();
            m.stats[0] = [50, 99, 2];
            let mut g = god.clone();
            g.power = 99;
            let mut royal = t.team(1);
            royal.places[1] = [mark.uid, 99];
            let zeus = t.team_numbers().into_iter().find(|(_, n)| n == "Zeus").unwrap().0;
            assert_eq!(write_mod(&t, Path::new(&dir), Edits { players: vec![m], techniques: vec![g], teams: vec![royal], matches: vec![Match { opponent: zeus, ..first }], items: vec![Item { price: 5, ..t.item(1) }], ..Default::default() }).unwrap(), 5);
        }
    }

    /// IE1's French cartridge (YEEF): the same tables as IE2's, read and written back as they are.
    fn real_ie1(t: &Tables) {
        let (mark, axel) = (t.player(1), t.player(10));
        assert_eq!((mark.name.as_str(), mark.position.as_str(), axel.name.as_str(), axel.position.as_str()), ("Mark Evans", "GK", "Axel Blaze", "FW"));
        assert!(t.players().len() > 1000 && t.techniques().len() > 300);
        assert_eq!((t.teams().len(), t.items().len(), t.shops().len(), t.rules().len()), (175, 612, 7, 26));
        assert_eq!(t.team(1).name, "Royal Academy");
        assert_eq!(t.shop(t.shops()[0].id).name, "Boutique du collège"); // ShopName.dat
        // games.dat of data_iz/logic/fr: the first matches of the story play P01 with SR_001.
        let matches = t.matches();
        assert!(matches.len() > 150, "{} matches", matches.len());
        let first = t.game_match(1);
        assert_eq!((first.number, first.music, first.music_sr), (1, 1, 1));
        assert!(t.music_titles().is_empty());
        let mut copy = t.clone();
        for p in t.players() {
            copy.set_player(&p).unwrap();
        }
        for team in t.teams() {
            copy.set_team(&team).unwrap();
        }
        for m in &matches {
            copy.set_match(m).unwrap();
        }
        for it in t.items() {
            copy.set_item(&it).unwrap();
        }
        for sh in t.shops() {
            copy.set_shop(&sh).unwrap();
        }
        assert!(copy.unit == t.unit && copy.stat == t.stat && copy.team == t.team && copy.games == t.games && copy.item == t.item && copy.shop == t.shop && copy.usearch == t.usearch);
        // The second sequence: none is accepted, a value no match has is not.
        let mut m = t.clone();
        m.set_match(&Match { music_sr: 0, ..first.clone() }).unwrap();
        assert_eq!((m.games[MATCH + 0x12], m.games[MATCH + 0x13]), (1, 0));
        assert!(m.set_match(&Match { music_sr: 250, ..first.clone() }).is_err());
        // A mod to check with the engine's tools (tools/ie1_data.py export … --mod DIR).
        if let Ok(dir) = std::env::var("IE_TEST_EDITOR_OUT") {
            let other = matches.iter().map(|x| x.music).find(|&x| x != 1).unwrap();
            let edits = Edits { players: vec![Player { short: "Marco".into(), ..mark }], matches: vec![Match { music: other, music_sr: 0, level: 30, ..first }], ..Default::default() };
            assert_eq!(write_mod(t, Path::new(&dir), edits).unwrap(), 2);
        }
    }

    #[test]
    fn varint_read_bounds() {
        for v in [0u64, 1, 127, 128, 300, 16_384, u32::MAX as u64, (1u64 << 50) + 7] {
            let mut buf = Vec::new();
            varint(&mut buf, v);
            let mut at = 0;
            assert_eq!(varint_read(&buf, &mut at), Some(v));
            assert_eq!(at, buf.len());
        }
        // Unterminated / overflowing varint returns None without panicking.
        let mut at = 0;
        assert_eq!(varint_read(&[0u8; 16], &mut at), None);
    }

    /// Editing both a player's name (unitbase.dat) and special techniques (unitstat.dat) on
    /// European English IE2 (BEEP/BEBP) produces valid BPS patches in `mods/editor-ie2en/` for
    /// `data_iz/logic/en/` targeting both `BEEP, BEBP`.
    #[test]
    fn ie2_english_player_name_and_techniques_mod() {
        for code in [*b"BEEP", *b"BEBP"] {
            let mut game = tables();
            game.code = code;
            let dir = std::env::temp_dir().join(format!("ie-editor-en-tech-{}-{}", std::str::from_utf8(&code).unwrap(), std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);

            let mut p = game.player(1);
            p.name = "Mark Test".into();
            p.short = "MarkT".into();
            p.techniques = [[1, 1], [1, 12], [0, 0], [0, 0]];
            let n = write_mod(&game, &dir, Edits { players: vec![p.clone()], ..Default::default() }).unwrap();
            assert_eq!(n, 1);

            let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
            assert!(ini.contains("game = BEEP, BEBP\n"), "{ini}");

            let files = dir.join("files/data_iz/logic/en");
            let unit_bps = std::fs::read(files.join("unitbase.dat.bps")).unwrap();
            let stat_bps = std::fs::read(files.join("unitstat.dat.bps")).unwrap();
            let patched_unit = bps_apply(&unit_bps, &game.unit).unwrap();
            let patched_stat = bps_apply(&stat_bps, &game.stat).unwrap();
            let patched = Tables { unit: patched_unit, stat: patched_stat, ..game.clone() };
            let got = patched.player(1);
            assert_eq!(got.name, "Mark Test");
            assert_eq!(got.short, "MarkT");
            assert_eq!(got.techniques, [[1, 1], [1, 12], [0, 0], [0, 0]]);

            // Reloading edits through data_of preserves both name and techniques.
            let reloaded = data_of(&game, &read_edits(&dir)).unwrap();
            let rp = reloaded.players.iter().find(|x| x.id == 1).unwrap();
            assert_eq!(rp.name, "Mark Test");
            assert_eq!(rp.techniques, [[1, 1], [1, 12], [0, 0], [0, 0]]);

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// IE2 Italian/Spanish tables (`BEEI`/`BEBI`, `BEES`/`BEBS`) for the editors' tests: player
    /// record 1 (uid 7) renamed `name` (the region's accents), and six techniques (`command.dat`
    /// 1 to 6, each with a name), so a player can hold six different learned techniques.
    pub(crate) fn regional_tables(code: [u8; 4], name: &str) -> Tables {
        let mut t = tables();
        t.code = code;
        t.command.resize(COMMAND * 7, 0);
        t.strs.resize(32 * 7, 0);
        for id in 2..=6usize {
            let c = id * COMMAND;
            t.command[c] = KINDS[(id - 2) % KINDS.len()].0;
            t.command[c + 8] = 1 + (id % 4) as u8;
            put16(&mut t.command, c + 4, 10 * id as u16);
            put16(&mut t.command, c + 6, 40 + id as u16);
            put16(&mut t.command, c + 0x14, id as u16);
            let label = encode(&format!("Tècnica {id}")).unwrap();
            t.strs[id * 32..id * 32 + label.len()].copy_from_slice(&label);
        }
        let mut p = t.player(1);
        p.name = name.into();
        p.short = name.into();
        t.set_player(&p).unwrap();
        t
    }

    /// Bug 1.7.c-27 on the Italian and Spanish cartridges: a player's name (unitbase.dat and the
    /// player search, usearch.dat) and techniques (unitstat.dat) both reach the mod, in the
    /// region's own folder (`data_iz/logic/it`, `data_iz/logic/sp`), for both halves of the pair.
    #[test]
    fn ie2_italian_spanish_player_name_and_techniques_mod() {
        for (code, folder, list, name) in [
            (*b"BEEI", "data_iz/logic/it", "BEEI, BEBI", "Nicolò Bàrbaro"),
            (*b"BEBI", "data_iz/logic/it", "BEEI, BEBI", "Lùcio Cortés"),
            (*b"BEES", "data_iz/logic/sp", "BEES, BEBS", "Íñigo Muñoz"),
            (*b"BEBS", "data_iz/logic/sp", "BEES, BEBS", "¿Begoña?"),
        ] {
            let game = regional_tables(code, "Jean é");
            assert_eq!(game.techniques().len(), 6, "{list}: six named techniques");
            let tag = std::str::from_utf8(&code).unwrap();
            let dir = std::env::temp_dir().join(format!("ie-editor-esit-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);

            let mut p = game.player(1);
            p.name = name.into();
            p.short = name.chars().take(8).collect();
            p.techniques = [[2, 1], [3, 5], [4, 12], [6, 20]];
            assert_eq!(write_mod(&game, &dir, Edits { players: vec![p.clone()], ..Default::default() }).unwrap(), 1);
            let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
            assert!(ini.contains(&format!("game = {list}\n")), "{ini}");
            assert!(!dir.join("files").join(LOGIC).exists(), "{tag}: nothing in the French folder");

            let files = dir.join("files").join(folder);
            let patch = |f: &str, src: &[u8]| bps_apply(&std::fs::read(files.join(f)).unwrap(), src).unwrap();
            let patched = Tables {
                unit: patch("unitbase.dat.bps", &game.unit),
                stat: patch("unitstat.dat.bps", &game.stat),
                usearch: patch("usearch.dat.bps", &game.usearch),
                ..game.clone()
            };
            let got = patched.player(1);
            assert_eq!((got.name.as_str(), got.short.as_str()), (name, p.short.as_str()), "{tag}");
            assert_eq!(got.techniques, [[2, 1], [3, 5], [4, 12], [6, 20]], "{tag}");
            assert_eq!(decode(&patched.usearch[0x10..0x10 + SEARCH_NAME]), name, "{tag}: player search follows");

            let reloaded = data_of(&game, &read_edits(&dir)).unwrap();
            let rp = reloaded.players.iter().find(|x| x.id == 1).unwrap();
            assert_eq!((rp.name.as_str(), rp.techniques), (name, [[2, 1], [3, 5], [4, 12], [6, 20]]), "{tag}");
            assert_eq!(reloaded.game_players.iter().find(|x| x.id == 1).unwrap().name, "Jean é", "{tag}: game values kept");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Real Italian or Spanish IE2 cartridge (`BEEI`, `BEBI`, `BEES` or `BEBS`), local only:
    ///   IE_TEST_ROM=…/rom.nds cargo test --lib editor::tests::real_cartridge_ie2_esit -- --ignored
    #[test]
    #[ignore]
    fn real_cartridge_ie2_esit() {
        let Some(mut nds) = std::env::var("IE_TEST_ROM").ok().and_then(|p| NdsFile::open(Path::new(&p)).ok()) else {
            eprintln!("IE_TEST_ROM not given or not there: skipped");
            return;
        };
        let t = Tables::from_nds(&mut nds).unwrap();
        let (folder, mod_id, list) = match &t.code {
            b"BEEI" | b"BEBI" => ("data_iz/logic/it", "editor-ie2it", "BEEI, BEBI"),
            b"BEES" | b"BEBS" => ("data_iz/logic/sp", "editor-ie2es", "BEES, BEBS"),
            other => panic!("expected an Italian or Spanish IE2 cartridge, got {:?}", std::str::from_utf8(other)),
        };
        assert_eq!((t.logic_dir(), t.mod_id(), t.mod_games()), (folder, mod_id, list.into()));
        let mark = t.player(1);
        assert_eq!((mark.position.as_str(), mark.element.as_str()), ("GK", "earth"));
        assert!(t.players().len() > 1000 && t.techniques().len() > 300);
        let mut copy = t.clone();
        for p in t.players() {
            copy.set_player(&p).unwrap();
        }
        assert!(copy.unit == t.unit && copy.stat == t.stat && copy.usearch == t.usearch, "every record reads back as it was");
        let ids: Vec<u16> = t.techniques().iter().map(|x| x.id).take(4).collect();
        let dir = std::env::temp_dir().join(format!("ie-editor-real-esit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut edited = mark.clone();
        edited.name = "Íñigo Nicolò".into();
        edited.short = "Íñigo".into();
        edited.techniques = [[ids[0], 1], [ids[1], 1], [ids[2], 1], [ids[3], 1]];
        assert_eq!(write_mod(&t, &dir, Edits { players: vec![edited.clone()], ..Default::default() }).unwrap(), 1);
        let files = dir.join("files").join(folder);
        let unit = bps_apply(&std::fs::read(files.join("unitbase.dat.bps")).unwrap(), &t.unit).unwrap();
        let stat = bps_apply(&std::fs::read(files.join("unitstat.dat.bps")).unwrap(), &t.stat).unwrap();
        let got = Tables { unit, stat, ..t.clone() }.player(1);
        assert_eq!((got.name.as_str(), got.short.as_str(), got.techniques), ("Íñigo Nicolò", "Íñigo", edited.techniques));
        eprintln!("{}: Mark = {:?}, techniques {:?} -> {:?}", list, mark.name, mark.techniques, got.techniques);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Real English IE2 cartridge (`BEEP` or `BEBP`) check:
    ///   IE_TEST_ROM=…/Firestorm.nds cargo test --lib editor::tests::real_cartridge_ie2_en -- --ignored
    #[test]
    #[ignore]
    fn real_cartridge_ie2_en() {
        let Some(mut nds) = std::env::var("IE_TEST_ROM").ok().and_then(|p| NdsFile::open(Path::new(&p)).ok()) else {
            eprintln!("IE_TEST_ROM not given or not there: skipped");
            return;
        };
        let t = Tables::from_nds(&mut nds).unwrap();
        assert!(matches!(&t.code, b"BEEP" | b"BEBP"), "expected BEEP or BEBP, got {:?}", std::str::from_utf8(&t.code));
        assert_eq!((t.logic_dir(), t.mod_id(), t.mod_games()), ("data_iz/logic/en", "editor-ie2en", "BEEP, BEBP".into()));
        let mark = t.player(1);
        assert_eq!((mark.name.as_str(), mark.position.as_str(), mark.element.as_str()), ("Mark Evans", "GK", "earth"));
        let god = t.techniques().into_iter().find(|x| x.name == "God Hand").unwrap();
        assert_eq!(god.id, 162);
        assert_eq!(mark.techniques[0], [162, 1]);
        // Round-trip every record unchanged.
        let mut copy = t.clone();
        for p in t.players() {
            copy.set_player(&p).unwrap();
        }
        assert!(copy.unit == t.unit && copy.stat == t.stat && copy.usearch == t.usearch);
        // Edit both Mark's name and techniques, write BPS patches, and verify round-trip.
        let dir = std::env::temp_dir().join(format!("ie-editor-real-en-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut edited = mark.clone();
        edited.name = "TestMark".into();
        edited.short = "TestM".into();
        edited.techniques = [[143, 1], [265, 1], [422, 1], [162, 1]];
        assert_eq!(write_mod(&t, &dir, Edits { players: vec![edited], ..Default::default() }).unwrap(), 1);
        let files = dir.join("files/data_iz/logic/en");
        let patched_unit = bps_apply(&std::fs::read(files.join("unitbase.dat.bps")).unwrap(), &t.unit).unwrap();
        let patched_stat = bps_apply(&std::fs::read(files.join("unitstat.dat.bps")).unwrap(), &t.stat).unwrap();
        let patched = Tables { unit: patched_unit, stat: patched_stat, ..t.clone() };
        assert_eq!(patched.player(1).name, "TestMark");
        assert_eq!(patched.player(1).techniques, [[143, 1], [265, 1], [422, 1], [162, 1]]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
