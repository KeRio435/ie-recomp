//! The save editor (roadmap 2.3.d, 3.1, 4.1): confirmed fields of an IE2 save and a European IE1
//! save (`YEEF`, `YEEP`, `YEEI`, `YEES`), never guessing unverified offsets:
//!
//! Shared container and summary (IE2 and European IE1; `runtime/src/savedata.cpp`, `ie-save`):
//!   0x00  CRC32 of 0x04..0x3F             0x40  CRC32 of 0x44..0xBF (the summary)
//!   0x44  CRC32 of 0xC0..0x40 + u32 at 0x4C: the game's data; it is in the summary, so it is
//!         computed first, then the summary's, then the header's
//!   0x50  play time in frames (u32)       0x54  chapter (u8; >10 finished), 0x55 team level
//!   0x57  members (u8)                    0x58  money (copy of 0x4D4)
//!   0x5C  player name (24 B, Shift-JIS)   0x74  team name (16 B, Shift-JIS)
//!
//! Shared confirmed body fields (`docs/modding/IE2-SAVE.md`, `docs/modding/IE1-SAVE.md`):
//!   0xC0  one byte an item (item.dat number, 0..1023), 0 to 99; story (11), key (12) and
//!         reserved (0: ids 0, 512, 513) items are kept read-only
//!   0x4D4 money (0..999_999, mirrored at 0x58), 0x4D8 friendship points (0..999_999)
//!
//! Per-game confirmed layout differences:
//!   IE2 (`INAZUMA2_`):
//!     0x12A8 103 player records of 0x70 (+0x00 XP u32, +0x04 uid u16, +0x4A level u8)
//!     0x3FF8 active lineup: 16 uids (team record 0x3FB8 + 0x40)
//!   European IE1 (`INAZUMA_11_EU`, `YEEF`/`YEEP`/`YEEI`/`YEES`; `YEEJ` is refused):
//!     0x18/0x48 0x19150A04, 0x1C 0x40, 0x24 1, 0x4C 0x7DC4 (body end 0x7E04)
//!     0x8C  optional 4th CRC32 over 0x7E04..0xD014 (0x90 = 0x5210), verified when non-zero and
//!           left untouched on edit
//!     0x9CA System › Sound (0 = speakers, 1 = headphones)
//!     0x9CB System › B button (0 = run, 1 = walk)
//!     0x124C 100 player records of 0x70 (0x124C..0x3E0B; same internal fields as IE2)
//!     0x3E4C active lineup: 16 uids (team record 0x3E0C + 0x40)
//!
//! Before each write a safety copy is made in `backups/`, and the save is permanently marked as
//! modified (`<stem>.marks.json`, decision 0011).

use crate::art::rom_file;
use crate::editor::Tables;
use crate::error::fail;
use crate::nds::NdsFile;
use crate::saves::{from_save_text, mark_modified, read_marks, Marks};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

const SIZE: usize = 0x10000;
const DATA_SIZE: usize = 0x4C;
const S_FRAMES: usize = 0x50;
const S_CHAPTER: usize = 0x54;
const S_LEVEL: usize = 0x55;
const S_MEMBERS: usize = 0x57;
const S_MONEY: usize = 0x58;
const S_USER: usize = 0x5C;
const S_TEAM_NAME: usize = 0x74;
const S_EXTRA_CRC: usize = 0x8C;
const S_EXTRA_SIZE: usize = 0x90;
const ITEMS: usize = 0xC0;
const ITEM_COUNT: usize = 1024;
const ITEM_RECORD: usize = 48;
pub const ITEM_MAX: u8 = 99;
const MONEY: usize = 0x4D4;
const FRIENDSHIP: usize = 0x4D8;
/// Exact game clamp (0x000F423F) for both money and friendship.
pub const MONEY_MAX: u32 = 999_999;
const PLAYER: usize = 0x70;
const P_UID: usize = 0x04;
/// Six learned special technique slots (`command.dat` IDs, 0 = empty; confirmed in IE1-SAVE.md & IE2-SAVE.md).
const P_TECHS: usize = 0x38;
const P_TECH_SLOTS: usize = 6;
const P_LEVEL: usize = 0x4A;
const IE2_PLAYERS: usize = 0x12A8;
const IE2_PLAYER_SLOTS: usize = 103;
const IE2_LINEUP: usize = 0x3FF8;
const IE1_PLAYERS: usize = 0x124C;
const IE1_PLAYER_SLOTS: usize = 100;
const IE1_TEAM: usize = 0x3E0C;
const IE1_LINEUP: usize = IE1_TEAM + 0x40; // 0x3E4C
const LINEUP_COUNT: usize = 16;
const LEVELS: usize = 98;
pub const LEVEL_MAX: u8 = 99;
const UNIT: usize = 96;
/// Verified European IE1 container constants (`docs/modding/IE1-SAVE.md`, `tools/ie1_save.py`).
const IE1_MAGIC: &[u8; 16] = b"INAZUMA_11_EU\0\0\0";
const IE1_VERSION: u32 = 0x1915_0A04;
const IE1_SUMMARY_OFFSET: u32 = 0x40;
const IE1_DATA_SIZE: u32 = 0x7DC4;
const IE1_EXTRA_SIZE: u32 = 0x5210;
/// Verified European IE1 cartridges (`INAZUMA_11_EU` layout; `YEEJ` has a different layout).
const IE1_CODES: [&[u8; 4]; 4] = [b"YEEF", b"YEEP", b"YEEI", b"YEES"];
/// Verified IE1 System › Settings bytes in the save body (0 = Speakers / Run, 1 = Headphones / Walk).
const IE1_SOUND: usize = 0x9CA;
const IE1_B_BUTTON: usize = 0x9CB;
/// Item kinds (editor.rs `item_kind`) the editor leaves alone: story (11), key (12) and reserved/other (0).
const LOCKED_KINDS: [&str; 3] = ["story", "key", "other"];
/// Reserved `item.dat` entries (`item.dat + 0x21 == 0`: empty slot 0 and point placeholders 512, 513).
const LOCKED_ITEM_IDS: [u16; 3] = [0, 512, 513];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameKind {
    Ie2,
    Ie1,
}

impl GameKind {
    fn as_str(self) -> &'static str {
        match self {
            GameKind::Ie2 => "ie2",
            GameKind::Ie1 => "ie1",
        }
    }

    fn players_offset(self) -> usize {
        match self {
            GameKind::Ie2 => IE2_PLAYERS,
            GameKind::Ie1 => IE1_PLAYERS,
        }
    }

    fn player_slots(self) -> usize {
        match self {
            GameKind::Ie2 => IE2_PLAYER_SLOTS,
            GameKind::Ie1 => IE1_PLAYER_SLOTS,
        }
    }

    fn lineup_offset(self) -> usize {
        match self {
            GameKind::Ie2 => IE2_LINEUP,
            GameKind::Ie1 => IE1_LINEUP,
        }
    }
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn u32_at(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

fn put32(d: &mut [u8], at: usize, v: u32) {
    d[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn data_end(d: &[u8]) -> usize {
    0x40usize.saturating_add(u32_at(d, DATA_SIZE) as usize)
}

fn ie1_code_checked(d: &[u8]) -> bool {
    IE1_CODES.iter().any(|c| &d[0x14..0x18] == *c)
}

fn is_locked_item(id: u16, kind: &str) -> bool {
    LOCKED_ITEM_IDS.contains(&id) || LOCKED_KINDS.contains(&kind)
}

/// The game the save is of, and whether its container and checksums are valid.
fn kind(d: &[u8]) -> Result<GameKind, String> {
    if d.len() != SIZE {
        return Err(fail("saves.notIe2").into());
    }
    let game = if &d[4..13] == b"INAZUMA2_" {
        GameKind::Ie2
    } else if &d[4..19] == b"INAZUMA_ELEVEN\0" {
        // Real Japanese IE1 (YEEJ) uses a 3-slot container with a different layout.
        return Err(fail("saveEdit.regionNotChecked").into());
    } else if &d[4..14] == b"INAZUMA_11" {
        // Synthetic or legacy YEEJ tag under the EU magic is also strictly refused.
        if &d[0x14..0x18] == b"YEEJ" {
            return Err(fail("saveEdit.regionNotChecked").into());
        }
        if &d[4..0x14] != IE1_MAGIC || &d[0x14..0x17] != b"YEE" {
            return Err(fail("saves.notIe2").into());
        }
        GameKind::Ie1
    } else {
        return Err(fail("saves.notIe2").into());
    };
    if d[0x40..0xC0].iter().all(|&b| b == 0xFF) {
        return Err(fail("saves.notIe2").into());
    }
    let end = data_end(d);
    if game == GameKind::Ie1 && ie1_code_checked(d) {
        if d[0x24] == 0 {
            return Err(fail("saves.notIe2").into());
        }
        if u32_at(d, 0x18) != IE1_VERSION
            || u32_at(d, 0x48) != IE1_VERSION
            || u32_at(d, 0x1C) != IE1_SUMMARY_OFFSET
            || d[0x24] != 1
            || u32_at(d, DATA_SIZE) != IE1_DATA_SIZE
        {
            return Err(fail("saveEdit.badChecksum").into());
        }
    }
    let ok = (0xC1..=SIZE).contains(&end)
        && u32_at(d, 0) == crc32fast::hash(&d[4..0x40])
        && u32_at(d, 0x40) == crc32fast::hash(&d[0x44..0xC0])
        && u32_at(d, 0x44) == crc32fast::hash(&d[0xC0..end]);
    if !ok {
        return Err(fail("saveEdit.badChecksum").into());
    }
    // Optional 4th CRC32 for IE1's extra block at 0x7E04..0xD014 (checked when 0x8C != 0).
    if game == GameKind::Ie1 {
        let extra_crc = u32_at(d, S_EXTRA_CRC);
        if extra_crc != 0 {
            let extra_size = u32_at(d, S_EXTRA_SIZE) as usize;
            let size_ok = if ie1_code_checked(d) {
                extra_size == IE1_EXTRA_SIZE as usize
            } else {
                extra_size > 0
            };
            if !size_ok || end.saturating_add(extra_size) > SIZE || extra_crc != crc32fast::hash(&d[end..end + extra_size]) {
                return Err(fail("saveEdit.badChecksum").into());
            }
        }
    }
    Ok(game)
}

/// The three checksums again: the data's, then the summary's (which holds it), then the header's.
/// Leaves any optional extra block (0x7E04..0xD014) and its CRC at 0x8C untouched.
pub fn fix_crcs(d: &mut [u8]) {
    let end = data_end(d);
    let c = crc32fast::hash(&d[0xC0..end]);
    put32(d, 0x44, c);
    let c = crc32fast::hash(&d[0x44..0xC0]);
    put32(d, 0x40, c);
    let c = crc32fast::hash(&d[4..0x40]);
    put32(d, 0, c);
}

/// What the editor needs of the cartridge: names, item kinds, techniques, players' experience curves.
pub struct Game {
    pub items: Vec<(u16, String, String)>,
    /// uid -> (name, curve: experience of levels 2 to 99)
    players: HashMap<u16, (String, Vec<u32>)>,
    /// Item IDs whose raw `item.dat + 0x21` kind is locked (0 reserved, 11 story, 12 key).
    locked_items: HashSet<u16>,
    /// Available special techniques from `command.dat`: (id, name, kind).
    pub techniques: Vec<(u16, String, String)>,
    /// Valid non-zero technique IDs from `command.dat`.
    valid_techniques: HashSet<u16>,
}

impl Game {
    pub fn from_tables(t: &Tables, lvup: &[u8]) -> Game {
        let curves: Vec<Vec<u32>> = lvup
            .chunks_exact(4 * LEVELS)
            .map(|c| c.chunks_exact(4).map(|b| u32_at(b, 0)).collect())
            .collect();
        let mut players = HashMap::new();
        for id in 0..(t.unit.len() / UNIT) {
            let uid = u16_at(&t.uids, id * 2);
            let c = t.unit[id * UNIT + 0x40] as usize;
            if uid == 0 || players.contains_key(&uid) {
                continue;
            }
            if let Some(curve) = curves.get(c).filter(|v| c > 0 && v.iter().any(|&x| x > 0)) {
                players.insert(uid, (t.player(id as u16).name, curve.clone()));
            }
        }
        let mut locked_items: HashSet<u16> = LOCKED_ITEM_IDS.into_iter().collect();
        let items = t
            .items()
            .into_iter()
            .filter(|i| !i.name.trim().is_empty())
            .map(|i| {
                let raw_kind = t.item.get(i.id as usize * ITEM_RECORD + 0x21).copied();
                if matches!(raw_kind, Some(0 | 11 | 12)) || is_locked_item(i.id, &i.kind) {
                    locked_items.insert(i.id);
                }
                (i.id, i.name, i.kind)
            })
            .collect();
        let techniques: Vec<(u16, String, String)> = t
            .techniques()
            .into_iter()
            .map(|tech| (tech.id, tech.name, tech.kind))
            .collect();
        let valid_techniques: HashSet<u16> = techniques.iter().map(|tech| tech.0).collect();
        Game { items, players, locked_items, techniques, valid_techniques }
    }

    pub fn from_rom(rom: &[u8]) -> Option<Game> {
        let t = Tables::from_rom(rom)?;
        let lvup = rom_file(rom, "data_iz/logic/lvup_exp.dat")?;
        Some(Game::from_tables(&t, lvup))
    }

    /// Streaming variant of [`Game::from_rom`] reading only the editor tables and `lvup_exp.dat`.
    pub fn from_nds<R: Read + Seek>(nds: &mut NdsFile<R>) -> Option<Game> {
        let t = Tables::from_nds(nds)?;
        let lvup = nds.read_file("data_iz/logic/lvup_exp.dat").ok()??;
        Some(Game::from_tables(&t, &lvup))
    }

    fn curve(&self, uid: u16) -> Option<&[u32]> {
        self.players.get(&uid).map(|p| p.1.as_slice())
    }

    fn level(&self, uid: u16, xp: u32) -> Option<u8> {
        self.curve(uid).map(|c| 1 + c.iter().filter(|&&need| xp >= need).count() as u8)
    }

    fn first_xp(&self, uid: u16, level: u8) -> Option<u32> {
        self.curve(uid).map(|c| if level <= 1 { 0 } else { c[level as usize - 2] })
    }

    fn item_kind(&self, id: u16) -> Option<&str> {
        self.items.iter().find(|i| i.0 == id).map(|i| i.2.as_str())
    }

    fn item_locked(&self, id: u16, kind: &str) -> bool {
        self.locked_items.contains(&id) || is_locked_item(id, kind)
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemCount {
    pub id: u16,
    pub count: u8,
    pub name: String,
    pub kind: String,
    /// Story, key and reserved items: shown, not changed.
    pub locked: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerLevel {
    pub uid: u16,
    pub name: String,
    pub level: u8,
    pub xp: u32,
    /// Place in the team list (from 1), 0 when not in it.
    pub place: u8,
    /// The cartridge gives his curve: his level can be changed.
    pub editable: bool,
    /// Learned special techniques (`command.dat` IDs, 0 = empty; 6 slots at record +0x38).
    pub techniques: [u16; P_TECH_SLOTS],
}

/// Verified read-only summary fields from the 0x40..0xC0 block (both IE1 and IE2).
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SaveSummaryView {
    pub code: String,
    pub player: String,
    pub team: String,
    pub chapter: u8,
    pub finished: bool,
    pub members: u8,
    pub play_frames: u32,
}

/// Verified IE1 in-game system settings (0x9CA sound output, 0x9CB B button; values 0 or 1).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ie1Settings {
    /// 0 = speakers, 1 = headphones (offset 0x9CA).
    pub sound: u8,
    /// 0 = hold B to run, 1 = hold B to walk (offset 0x9CB).
    pub b_button: u8,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// "ie2" or "ie1".
    pub game: String,
    pub editable: bool,
    pub money: u32,
    pub friendship: u32,
    pub team_level: u8,
    pub items: Vec<ItemCount>,
    pub players: Vec<PlayerLevel>,
    /// The items that can be added: (id, name, kind).
    pub catalog: Vec<(u16, String, String)>,
    /// Available special techniques from `command.dat`: (id, name, kind).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techniques: Vec<(u16, String, String)>,
    /// The names come from the cartridge (without it: numbers only, levels read only).
    pub named: bool,
    /// The save's region was checked against this editor (false: shown, never changed).
    pub checked: bool,
    /// Verified read-only summary block (0x40..0xC0).
    pub summary: SaveSummaryView,
    /// Verified IE1 in-game system settings (0x9CA, 0x9CB); None for IE2 or if out of range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ie1_settings: Option<Ie1Settings>,
    /// Permanent origin marks (decision 0011: modified / imported).
    pub marks: Marks,
}

#[derive(Debug, Default, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Edit {
    pub money: Option<u32>,
    pub friendship: Option<u32>,
    /// (item id, count)
    pub items: Vec<(u16, u8)>,
    /// (player uid, level)
    pub levels: Vec<(u16, u8)>,
    /// Optional direct experience edits: (player uid, xp); level follows the player's curve.
    pub xps: Vec<(u16, u32)>,
    /// Optional learned-technique edits: (player uid, 6 `command.dat` technique IDs, 0 = empty).
    pub techniques: Vec<(u16, [u16; P_TECH_SLOTS])>,
    /// Verified IE1 sound output setting (0 = speakers, 1 = headphones, offset 0x9CA).
    pub sound: Option<u8>,
    /// Verified IE1 B button setting (0 = run, 1 = walk, offset 0x9CB).
    pub b_button: Option<u8>,
}

fn lineup_for(d: &[u8], g: GameKind) -> Vec<u16> {
    let base = g.lineup_offset();
    (0..LINEUP_COUNT).map(|k| u16_at(d, base + 2 * k)).collect()
}

fn record_for(d: &[u8], g: GameKind, uid: u16) -> Option<usize> {
    let base = g.players_offset();
    (0..g.player_slots()).map(|k| base + k * PLAYER).find(|&o| u16_at(d, o + P_UID) == uid)
}

fn summary_of(d: &[u8]) -> SaveSummaryView {
    let code = String::from_utf8_lossy(&d[0x14..0x18]).into_owned();
    SaveSummaryView {
        player: from_save_text(&d[S_USER..S_USER + 24], &code),
        team: from_save_text(&d[S_TEAM_NAME..S_TEAM_NAME + 16], &code),
        code,
        chapter: d[S_CHAPTER].min(10),
        finished: d[S_CHAPTER] > 10,
        members: d[S_MEMBERS],
        play_frames: u32_at(d, S_FRAMES),
    }
}

fn ie1_settings_of(d: &[u8]) -> Option<Ie1Settings> {
    let end = data_end(d);
    (end > IE1_B_BUTTON && d[IE1_SOUND] <= 1 && d[IE1_B_BUTTON] <= 1)
        .then(|| Ie1Settings { sound: d[IE1_SOUND], b_button: d[IE1_B_BUTTON] })
}

fn team_level_for(d: &[u8], g: GameKind) -> u8 {
    let levels: Vec<u32> = lineup_for(d, g)
        .into_iter()
        .filter(|&u| u != 0)
        .filter_map(|u| record_for(d, g, u))
        .map(|o| d[o + P_LEVEL] as u32)
        .collect();
    if levels.is_empty() {
        return d[S_LEVEL];
    }
    let n = levels.len() as u32;
    ((levels.iter().sum::<u32>() + n / 2) / n) as u8
}

/// The summary's level, as the game computes it (rounded half-up from the active lineup).
pub fn team_level(d: &[u8]) -> u8 {
    let g = kind(d).unwrap_or_else(|_| {
        if d.len() >= 14 && &d[4..14] == b"INAZUMA_11" {
            GameKind::Ie1
        } else {
            GameKind::Ie2
        }
    });
    team_level_for(d, g)
}

pub fn view(d: &[u8], game: Option<&Game>) -> Result<View, String> {
    let g = kind(d)?;
    let summary = summary_of(d);
    let checked = g != GameKind::Ie1 || ie1_code_checked(d);
    if g == GameKind::Ie1 && !checked {
        // Unverified European IE1 region (e.g. German YEED): show read-only summary, never guess body offsets.
        return Ok(View {
            game: g.as_str().into(),
            editable: false,
            money: 0,
            friendship: 0,
            team_level: d[S_LEVEL],
            items: vec![],
            players: vec![],
            catalog: vec![],
            techniques: vec![],
            named: game.is_some(),
            checked: false,
            summary,
            ie1_settings: None,
            marks: Marks::default(),
        });
    }
    let name_of = |id: u16| game.and_then(|g| g.items.iter().find(|i| i.0 == id)).map(|i| (i.1.clone(), i.2.clone()));
    let items = (0..ITEM_COUNT as u16)
        .filter(|&k| d[ITEMS + k as usize] != 0)
        .map(|k| {
            let (name, item_kind) = name_of(k).unwrap_or_default();
            let locked = game.map_or_else(|| is_locked_item(k, &item_kind), |gm| gm.item_locked(k, &item_kind));
            ItemCount { id: k, count: d[ITEMS + k as usize], locked, name, kind: item_kind }
        })
        .collect();
    let list = lineup_for(d, g);
    let base = g.players_offset();
    let players = (0..g.player_slots())
        .map(|k| base + k * PLAYER)
        .filter(|&o| u16_at(d, o + P_UID) != 0)
        .map(|o| {
            let uid = u16_at(d, o + P_UID);
            let place = list.iter().position(|&u| u == uid).map(|p| p as u8 + 1).unwrap_or(0);
            let known = game.and_then(|gm| gm.players.get(&uid));
            let techniques = std::array::from_fn(|i| u16_at(d, o + P_TECHS + i * 2));
            PlayerLevel {
                uid,
                name: known.map(|p| p.0.clone()).unwrap_or_default(),
                level: d[o + P_LEVEL],
                xp: u32_at(d, o),
                place,
                editable: known.is_some(),
                techniques,
            }
        })
        .collect();
    let catalog = game
        .map(|gm| gm.items.iter().filter(|i| !gm.item_locked(i.0, &i.2)).cloned().collect())
        .unwrap_or_default();
    let techniques = game.map(|gm| gm.techniques.clone()).unwrap_or_default();
    let ie1_settings = if g == GameKind::Ie1 { ie1_settings_of(d) } else { None };
    Ok(View {
        game: g.as_str().into(),
        editable: true,
        money: u32_at(d, MONEY),
        friendship: u32_at(d, FRIENDSHIP),
        team_level: d[S_LEVEL],
        items,
        players,
        catalog,
        techniques,
        named: game.is_some(),
        checked: true,
        summary,
        ie1_settings,
        marks: Marks::default(),
    })
}

fn bad(what: &str, value: impl std::fmt::Display) -> String {
    fail("saveEdit.badValue").with("what", what).with("value", value).into()
}

/// Changes the save in memory; nothing is changed when a value is refused.
pub fn apply(d: &mut [u8], e: &Edit, game: Option<&Game>) -> Result<(), String> {
    let g = kind(d)?;
    if g == GameKind::Ie1 && !ie1_code_checked(d) {
        return Err(fail("saveEdit.regionNotChecked").into());
    }
    let mut out = d.to_vec();
    if g == GameKind::Ie1 {
        if e.sound.is_some() || e.b_button.is_some() {
            if ie1_settings_of(d).is_none() {
                return Err(fail("saveEdit.badChecksum").into());
            }
            if let Some(v) = e.sound {
                if v > 1 {
                    return Err(bad("sound", v));
                }
                out[IE1_SOUND] = v;
            }
            if let Some(v) = e.b_button {
                if v > 1 {
                    return Err(bad("bButton", v));
                }
                out[IE1_B_BUTTON] = v;
            }
        }
    } else {
        if let Some(v) = e.sound {
            return Err(bad("sound", v));
        }
        if let Some(v) = e.b_button {
            return Err(bad("bButton", v));
        }
    }
    for (what, at, v) in [("money", MONEY, e.money), ("friendship", FRIENDSHIP, e.friendship)] {
        if let Some(v) = v {
            if v > MONEY_MAX {
                return Err(bad(what, v));
            }
            put32(&mut out, at, v);
            if at == MONEY {
                put32(&mut out, S_MONEY, v);
            }
        }
    }
    for &(id, count) in &e.items {
        if id as usize >= ITEM_COUNT || count > ITEM_MAX {
            return Err(bad("item", format!("{id}={count}")));
        }
        // Without the cartridge, story and key items cannot be told apart: counts are read only.
        let gm = game.ok_or_else(|| String::from(fail("editor.noCartridge")))?;
        match gm.item_kind(id) {
            None => return Err(bad("item", id)),
            Some(k) if gm.item_locked(id, k) => return Err(bad("item", id)),
            _ => {}
        }
        out[ITEMS + id as usize] = count;
    }
    let mut player_changed = false;
    for &(uid, level) in &e.levels {
        let gm = game.ok_or_else(|| String::from(fail("editor.noCartridge")))?;
        if !(1..=LEVEL_MAX).contains(&level) {
            return Err(bad("level", level));
        }
        let o = record_for(&out, g, uid).ok_or_else(|| bad("player", uid))?;
        if out[o + P_LEVEL] == level {
            continue; // the same level: the experience gained in it stays
        }
        let xp = gm.first_xp(uid, level).ok_or_else(|| bad("player", uid))?;
        put32(&mut out, o, xp);
        out[o + P_LEVEL] = gm.level(uid, xp).unwrap_or(level);
        player_changed = true;
    }
    for &(uid, xp) in &e.xps {
        let gm = game.ok_or_else(|| String::from(fail("editor.noCartridge")))?;
        let o = record_for(&out, g, uid).ok_or_else(|| bad("player", uid))?;
        let max_xp = gm.curve(uid).and_then(|c| c.last().copied()).ok_or_else(|| bad("player", uid))?;
        if xp > max_xp {
            return Err(bad("xp", xp));
        }
        let level = gm.level(uid, xp).ok_or_else(|| bad("player", uid))?;
        put32(&mut out, o, xp);
        out[o + P_LEVEL] = level;
        player_changed = true;
    }
    for &(uid, techs) in &e.techniques {
        let gm = game.ok_or_else(|| String::from(fail("editor.noCartridge")))?;
        let o = record_for(&out, g, uid).ok_or_else(|| bad("player", uid))?;
        for &tid in &techs {
            if tid != 0 && !gm.valid_techniques.contains(&tid) {
                return Err(bad("technique", tid));
            }
        }
        for (slot_i, &tid) in techs.iter().enumerate() {
            let at = o + P_TECHS + slot_i * 2;
            out[at..at + 2].copy_from_slice(&tid.to_le_bytes());
        }
    }
    if player_changed {
        out[S_LEVEL] = team_level_for(&out, g);
    }
    fix_crcs(&mut out);
    d.copy_from_slice(&out);
    Ok(())
}

/// A file name of saves/ (no path, no "..").
fn path_of(saves: &Path, id: &str) -> Result<PathBuf, String> {
    let path = saves.join(id);
    if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") || !path.is_file() {
        return Err(fail("saves.notASave").with("id", id).into());
    }
    Ok(path)
}

fn game_of(cartridge: &Path) -> Option<Game> {
    NdsFile::open(cartridge).ok().and_then(|mut nds| Game::from_nds(&mut nds))
}

pub fn read(saves: &Path, id: &str, cartridge: &Path) -> Result<View, String> {
    let path = path_of(saves, id)?;
    let d = std::fs::read(&path).map_err(|e| fail("fs.readFailed").with("path", id).detail(e))?;
    let mut v = view(&d, game_of(cartridge).as_ref())?;
    v.marks = read_marks(&path);
    Ok(v)
}

/// Writes the changes; a safety copy of the save is made first (backups/<save>/), whose id is
/// returned ("Restore the previous version" puts it back), and the save is permanently marked as
/// modified (decision 0011).
pub fn write(saves: &Path, backups: &Path, id: &str, cartridge: &Path, e: &Edit) -> Result<Option<String>, String> {
    let path = path_of(saves, id)?;
    let mut d = std::fs::read(&path).map_err(|err| fail("fs.readFailed").with("path", id).detail(err))?;
    let before = d.clone();
    apply(&mut d, e, game_of(cartridge).as_ref())?;
    if d == before {
        return Ok(None);
    }
    let copy = crate::backups::backup_save(backups, saves, id)?;
    let copy = match copy {
        Some(c) => Some(c),
        // Nothing new to copy: the last copy already holds this save.
        None => crate::backups::list(backups, id).first().map(|c| c.id.clone()),
    };
    if copy.is_none() {
        return Err(fail("backups.copyFailed").with("detail", "no copy").into());
    }
    let tmp = path.with_extension("sav.tmp");
    if let Err(err) = std::fs::write(&tmp, &d) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeFailed").with("path", id).detail(err).into());
    }
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeFailed").with("path", id).detail(err).into());
    }
    mark_modified(&path)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::code_of;

    /// A made-up IE2 save: header, summary, two items, two players in the team list.
    pub(crate) fn save() -> Vec<u8> {
        let mut d = vec![0xFFu8; SIZE];
        d[0..0x7F4C].fill(0);
        d[4..0x18].copy_from_slice(b"INAZUMA2_12_EU\0\0BEEF");
        put32(&mut d, DATA_SIZE, 0x7F0C);
        put32(&mut d, MONEY, 1200);
        put32(&mut d, S_MONEY, 1200);
        put32(&mut d, FRIENDSHIP, 300);
        d[ITEMS + 1] = 9;
        d[ITEMS + 94] = 1;
        for (k, (uid, xp, level)) in [(1u16, 45u32, 3u8), (7, 10, 2)].into_iter().enumerate() {
            let o = IE2_PLAYERS + k * PLAYER;
            put32(&mut d, o, xp);
            d[o + 4..o + 6].copy_from_slice(&uid.to_le_bytes());
            d[o + P_LEVEL] = level;
            d[IE2_LINEUP + 2 * k..IE2_LINEUP + 2 * k + 2].copy_from_slice(&uid.to_le_bytes());
        }
        d[S_LEVEL] = 3;
        fix_crcs(&mut d);
        d
    }

    /// A synthetic valid European IE1 save matching `docs/modding/IE1-SAVE.md` and `tools/ie1_save.py`,
    /// with deterministic non-zero sentinel bytes in unmapped body ranges so round-trip tests prove
    /// unrelated bytes are never altered.
    fn ie1_save(code: &[u8; 4], sound: u8, b_button: u8, extra_block: bool) -> Vec<u8> {
        let mut d = vec![0xFFu8; SIZE];
        let end = 0x40 + IE1_DATA_SIZE as usize; // 0x7E04
        d[0..end].fill(0);
        d[4..0x14].copy_from_slice(IE1_MAGIC);
        d[0x14..0x18].copy_from_slice(code);
        put32(&mut d, 0x18, IE1_VERSION);
        put32(&mut d, 0x1C, IE1_SUMMARY_OFFSET);
        d[0x24] = 1;
        // Deterministic header sentinel bytes (0x28..0x40).
        for (i, b) in d.iter_mut().enumerate().take(0x40).skip(0x28) {
            *b = ((i * 7) & 0xFF) as u8;
        }
        put32(&mut d, 0x48, IE1_VERSION);
        put32(&mut d, DATA_SIZE, IE1_DATA_SIZE);
        put32(&mut d, S_FRAMES, 266_922);
        d[S_CHAPTER] = 7;
        d[S_LEVEL] = 3; // (3 + 2) / 2 = 2.5 -> 3 (bench Lv 50 ignored)
        d[0x56] = 2; // active lineup count
        d[S_MEMBERS] = 3;
        put32(&mut d, S_MONEY, 1200);
        // "MARK" in full-width Shift-JIS, as the game writes it.
        d[S_USER..S_USER + 8].copy_from_slice(&[0x82, 0x6C, 0x82, 0x60, 0x82, 0x71, 0x82, 0x6A]);
        d[S_TEAM_NAME..S_TEAM_NAME + 6].copy_from_slice(b"Raimon");
        put32(&mut d, S_EXTRA_SIZE, IE1_EXTRA_SIZE);

        // Deterministic sentinel bytes in unmapped body ranges.
        for (i, b) in d.iter_mut().enumerate().take(0x9C0).skip(0x520) {
            *b = ((i * 13 + 5) & 0xFF) as u8;
        }
        for (i, b) in d.iter_mut().enumerate().take(0x4E00).skip(0x4000) {
            *b = ((i * 17 + 3) & 0xFF) as u8;
        }

        // Inventory (0xC0..0x4BF): drink (1), food (5), story (36), key (62).
        d[ITEMS + 1] = 9;
        d[ITEMS + 5] = 2;
        d[ITEMS + 36] = 1;
        d[ITEMS + 62] = 1;
        // Money, friendship, and verified System settings.
        put32(&mut d, MONEY, 1200);
        put32(&mut d, FRIENDSHIP, 300);
        d[IE1_SOUND] = sound;
        d[IE1_B_BUTTON] = b_button;

        // Three players at 0x124C (stride 0x70, 100 slots): uid 1 (Lv 3) & uid 7 (Lv 2) active,
        // uid 9 (Lv 50) on bench. Include FP, TP and techniques to prove they are left untouched.
        struct TestPlayer<'a> {
            uid: u16,
            xp: u32,
            level: u8,
            fp: u16,
            tp: u16,
            techs: &'a [u16],
        }
        let roster = [
            TestPlayer { uid: 1, xp: 45, level: 3, fp: 37, tp: 41, techs: &[146, 162] },
            TestPlayer { uid: 7, xp: 10, level: 2, fp: 30, tp: 35, techs: &[146] },
            TestPlayer { uid: 9, xp: 10 * 49 * 49, level: 50, fp: 90, tp: 95, techs: &[] },
        ];
        for (slot, p) in roster.into_iter().enumerate() {
            let o = IE1_PLAYERS + slot * PLAYER;
            put32(&mut d, o, p.xp);
            d[o + P_UID..o + P_UID + 2].copy_from_slice(&p.uid.to_le_bytes());
            d[o + 0x34..o + 0x36].copy_from_slice(&p.fp.to_le_bytes());
            d[o + 0x36..o + 0x38].copy_from_slice(&p.tp.to_le_bytes());
            for (t_idx, &tid) in p.techs.iter().enumerate() {
                d[o + 0x38 + t_idx * 2..o + 0x3A + t_idx * 2].copy_from_slice(&tid.to_le_bytes());
            }
            d[o + P_LEVEL] = p.level;
        }
        // Team record (0x3E0C) and active lineup (0x3E4C): [1, 7].
        d[IE1_TEAM..IE1_TEAM + 6].copy_from_slice(b"Raimon");
        d[IE1_LINEUP..IE1_LINEUP + 2].copy_from_slice(&1u16.to_le_bytes());
        d[IE1_LINEUP + 2..IE1_LINEUP + 4].copy_from_slice(&7u16.to_le_bytes());

        if extra_block {
            let extra_end = end + IE1_EXTRA_SIZE as usize; // 0xD014
            for (i, b) in d.iter_mut().enumerate().take(extra_end).skip(end) {
                *b = ((i * 11) & 0xFF) as u8;
            }
            let extra_crc = crc32fast::hash(&d[end..extra_end]);
            put32(&mut d, S_EXTRA_CRC, extra_crc);
        }

        fix_crcs(&mut d);
        d
    }

    /// Level n + 1 at 10 n² experience.
    fn game() -> Game {
        let curve: Vec<u32> = (1..=LEVELS as u32).map(|n| 10 * n * n).collect();
        let mut players = HashMap::new();
        players.insert(1, ("Keeper".to_string(), curve.clone()));
        players.insert(7, ("Forward".to_string(), curve.clone()));
        players.insert(9, ("Bench".to_string(), curve.clone()));
        players.insert(12, ("Reserve".to_string(), curve));
        let items = vec![
            (0, "None".into(), "other".into()),
            (1, "Water".into(), "drink".into()),
            (5, "Bar".into(), "food".into()),
            (36, "Soccer Magazine".into(), "story".into()),
            (62, "Keycard 1".into(), "key".into()),
            (94, "Notebook".into(), "key".into()),
            (512, "Friendship Placeholder".into(), "other".into()),
            (513, "Prestige Placeholder".into(), "other".into()),
        ];
        let locked_items = [0, 36, 62, 94, 512, 513].into_iter().collect();
        let techniques = vec![
            (143, "Fire Tornado".into(), "shoot".into()),
            (146, "Grenade Shot".into(), "shoot".into()),
            (162, "God Hand".into(), "catch".into()),
            (182, "Majin The Hand".into(), "catch".into()),
            (265, "The Phoenix".into(), "shoot".into()),
            (422, "Inazuma Break".into(), "shoot".into()),
        ];
        let valid_techniques = techniques.iter().map(|t| t.0).collect();
        Game { items, players, locked_items, techniques, valid_techniques }
    }

    fn crcs_ok(d: &[u8]) -> bool {
        kind(d) == Ok(GameKind::Ie2)
    }

    #[test]
    fn reads() {
        let v = view(&save(), Some(&game())).unwrap();
        assert_eq!((v.money, v.friendship, v.team_level), (1200, 300, 3));
        assert_eq!(v.items[0], ItemCount { id: 1, count: 9, name: "Water".into(), kind: "drink".into(), locked: false });
        assert!(v.items[1].locked);
        assert_eq!((v.players[0].name.as_str(), v.players[0].level, v.players[0].place), ("Keeper", 3, 1));
        assert!(v.catalog.iter().all(|i| !is_locked_item(i.0, &i.2)));
        assert!(v.ie1_settings.is_none());
    }

    #[test]
    fn writes() {
        let mut d = save();
        let e = Edit { money: Some(5000), friendship: Some(7), items: vec![(5, 99)], levels: vec![(7, 10)], ..Default::default() };
        apply(&mut d, &e, Some(&game())).unwrap();
        assert!(crcs_ok(&d));
        let v = view(&d, Some(&game())).unwrap();
        assert_eq!((v.money, u32_at(&d, S_MONEY), v.friendship), (5000, 5000, 7));
        assert_eq!(d[ITEMS + 5], 99);
        let p = &v.players[1];
        assert_eq!((p.level, p.xp), (10, 810));
        assert_eq!(v.team_level, 7); // (3 + 10) / 2 = 6.5, rounded up
    }

    #[test]
    fn refuses() {
        let g = game();
        for e in [
            Edit { money: Some(MONEY_MAX + 1), ..Default::default() },
            Edit { items: vec![(1, 100)], ..Default::default() },
            Edit { items: vec![(2, 1)], ..Default::default() },
            Edit { items: vec![(0, 1)], ..Default::default() },
            Edit { items: vec![(512, 1)], ..Default::default() },
            Edit { items: vec![(513, 1)], ..Default::default() },
            Edit { items: vec![(94, 0)], ..Default::default() },
            Edit { levels: vec![(7, 0)], ..Default::default() },
            Edit { levels: vec![(7, 100)], ..Default::default() },
            Edit { levels: vec![(8, 5)], ..Default::default() },
            Edit { sound: Some(1), ..Default::default() },
            Edit { b_button: Some(1), ..Default::default() },
        ] {
            let mut d = save();
            assert!(apply(&mut d, &e, Some(&g)).is_err(), "{e:?}");
            assert_eq!(d, save(), "nothing changes when refused");
        }
        // Levels and items need the cartridge; a bad checksum is refused.
        assert!(apply(&mut save(), &Edit { levels: vec![(7, 5)], ..Default::default() }, None).is_err());
        assert!(apply(&mut save(), &Edit { items: vec![(1, 5)], ..Default::default() }, None).is_err());
        let mut d = save();
        d[0x200] ^= 1;
        assert!(view(&d, None).is_err());
    }

    /// Verified European IE1 saves (YEEF, YEEP, YEEI): full round-trip read -> edit all confirmed
    /// fields -> 3-CRC verify -> re-read -> revert byte-for-byte, proving NO unrelated byte anywhere
    /// in the 64 KiB image is altered.
    #[test]
    fn ie1_round_trip_all_verified_regions() {
        let g = game();
        for code in IE1_CODES {
            let orig = ie1_save(code, 0, 0, false);
            let v = view(&orig, Some(&g)).unwrap();
            assert_eq!(v.game, "ie1");
            assert!(v.editable && v.checked && v.named);
            assert_eq!((v.money, v.friendship, v.team_level), (1200, 300, 3));
            assert_eq!(
                v.summary,
                SaveSummaryView {
                    code: std::str::from_utf8(code).unwrap().into(),
                    player: "MARK".into(),
                    team: "Raimon".into(),
                    chapter: 7,
                    finished: false,
                    members: 3,
                    play_frames: 266_922,
                }
            );
            assert_eq!(v.ie1_settings, Some(Ie1Settings { sound: 0, b_button: 0 }));
            assert_eq!(v.items.len(), 4);
            assert_eq!(v.items[0], ItemCount { id: 1, count: 9, name: "Water".into(), kind: "drink".into(), locked: false });
            assert_eq!(v.items[1], ItemCount { id: 5, count: 2, name: "Bar".into(), kind: "food".into(), locked: false });
            assert!(v.items[2].locked && v.items[2].id == 36);
            assert!(v.items[3].locked && v.items[3].id == 62);
            assert!(v.catalog.iter().all(|i| !is_locked_item(i.0, &i.2)));
            assert_eq!(v.players.len(), 3);
            assert_eq!((v.players[0].uid, v.players[0].name.as_str(), v.players[0].level, v.players[0].xp, v.players[0].place, v.players[0].editable), (1, "Keeper", 3, 45, 1, true));
            assert_eq!((v.players[1].uid, v.players[1].level, v.players[1].place), (7, 2, 2));
            assert_eq!((v.players[2].uid, v.players[2].level, v.players[2].place), (9, 50, 0));
            assert_eq!(team_level(&orig), 3);

            // Edit money, friendship, item, player level, and both System settings in one atomic call.
            let mut edited = orig.clone();
            let e = Edit {
                money: Some(5000),
                friendship: Some(777),
                items: vec![(5, 99)],
                levels: vec![(7, 10)],
                xps: vec![],
                techniques: vec![],
                sound: Some(1),
                b_button: Some(1),
            };
            apply(&mut edited, &e, Some(&g)).unwrap();
            assert_eq!(kind(&edited), Ok(GameKind::Ie1));
            assert_eq!(u32_at(&edited, 0), crc32fast::hash(&edited[4..0x40]));
            assert_eq!(u32_at(&edited, 0x40), crc32fast::hash(&edited[0x44..0xC0]));
            assert_eq!(u32_at(&edited, 0x44), crc32fast::hash(&edited[0xC0..0x7E04]));
            assert_eq!((u32_at(&edited, MONEY), u32_at(&edited, S_MONEY), u32_at(&edited, FRIENDSHIP)), (5000, 5000, 777));
            assert_eq!(edited[ITEMS + 5], 99);
            assert_eq!((edited[IE1_SOUND], edited[IE1_B_BUTTON]), (1, 1));
            // Player 7 updated to Lv 10 (XP = 10 * 9^2 = 810); FP/TP/techniques untouched; team level = (3 + 10) / 2 = 6.5 -> 7.
            let p7 = IE1_PLAYERS + PLAYER;
            assert_eq!((u32_at(&edited, p7), edited[p7 + P_LEVEL]), (810, 10));
            assert_eq!((u16_at(&edited, p7 + 0x34), u16_at(&edited, p7 + 0x36), u16_at(&edited, p7 + 0x38)), (30, 35, 146));
            assert_eq!(edited[S_LEVEL], 7);
            assert_eq!(team_level(&edited), 7);
            // Header bytes 0x04..0x40 and header CRC stay identical; summary and body CRCs updated.
            assert_eq!(u32_at(&edited, 0), u32_at(&orig, 0));
            assert_ne!(u32_at(&edited, 0x40), u32_at(&orig, 0x40));
            assert_ne!(u32_at(&edited, 0x44), u32_at(&orig, 0x44));

            // Prove NO unrelated byte anywhere in the 64 KiB image changed.
            for i in 0..SIZE {
                let allowed = (0x40..0x48).contains(&i)
                    || i == S_LEVEL
                    || (S_MONEY..S_MONEY + 4).contains(&i)
                    || i == ITEMS + 5
                    || (MONEY..MONEY + 4).contains(&i)
                    || (FRIENDSHIP..FRIENDSHIP + 4).contains(&i)
                    || i == IE1_SOUND
                    || i == IE1_B_BUTTON
                    || (p7..p7 + 4).contains(&i)
                    || i == p7 + P_LEVEL;
                if !allowed {
                    assert_eq!(edited[i], orig[i], "unexpected byte diff at {i:#x} for {:?}", code);
                }
            }

            // Re-read through both save_edit::view and saves::read.
            let v2 = view(&edited, Some(&g)).unwrap();
            assert_eq!((v2.money, v2.friendship, v2.team_level), (5000, 777, 7));
            assert_eq!(v2.ie1_settings, Some(Ie1Settings { sound: 1, b_button: 1 }));
            assert_eq!(v2.summary, v.summary);
            let sum = crate::saves::read(&edited);
            assert!(sum.valid && !sum.empty && !sum.unknown);
            assert_eq!((sum.chapter, sum.level, sum.members, sum.play_frames), (7, 7, 3, 266_922));

            // Direct XP edit on player 1 (1000 -> Lv 11; team level (11 + 10) / 2 = 10.5 -> 11).
            apply(&mut edited, &Edit { xps: vec![(1, 1000)], ..Default::default() }, Some(&g)).unwrap();
            let v3 = view(&edited, Some(&g)).unwrap();
            assert_eq!((v3.players[0].level, v3.players[0].xp, v3.team_level), (11, 1000, 11));

            // Revert every edited field back -> recovers the EXACT original 64 KiB file byte-for-byte!
            apply(
                &mut edited,
                &Edit {
                    money: Some(1200),
                    friendship: Some(300),
                    items: vec![(5, 2)],
                    levels: vec![],
                    xps: vec![(1, 45), (7, 10)],
                    techniques: vec![],
                    sound: Some(0),
                    b_button: Some(0),
                },
                Some(&g),
            )
            .unwrap();
            assert_eq!(edited, orig);
        }
    }

    #[test]
    fn ie1_slot_100_boundary() {
        assert_eq!(IE1_PLAYERS + IE1_PLAYER_SLOTS * PLAYER, IE1_TEAM);
        assert_eq!(IE1_LINEUP, 0x3E4C);
        let g = game();
        let mut d = ie1_save(b"YEEF", 0, 0, false);
        // Slot 99 (0x3D9C) is the last valid IE1 player slot right before the team record (0x3E0C).
        let o99 = IE1_PLAYERS + 99 * PLAYER;
        put32(&mut d, o99, 10);
        d[o99 + P_UID..o99 + P_UID + 2].copy_from_slice(&12u16.to_le_bytes());
        d[o99 + P_LEVEL] = 2;
        // Write a non-zero u16 at 0x3E0C + 0x04 (inside team name, where a 101st slot would sit) to
        // ensure IE1 stops strictly at 100 slots and never reads into the team record.
        let team_before = d[IE1_TEAM..IE1_TEAM + 0x40].to_vec();
        fix_crcs(&mut d);

        let v = view(&d, Some(&g)).unwrap();
        assert_eq!(v.players.len(), 4);
        assert_eq!(v.players[3].uid, 12);
        apply(&mut d, &Edit { levels: vec![(12, 5)], ..Default::default() }, Some(&g)).unwrap();
        assert_eq!((d[o99 + P_LEVEL], u32_at(&d, o99)), (5, 160));
        assert_eq!(&d[IE1_TEAM..IE1_TEAM + 0x40], team_before.as_slice());
    }

    #[test]
    fn ie1_optional_fourth_crc_preserved_and_checked() {
        let g = game();
        let orig = ie1_save(b"YEEI", 0, 0, true);
        let extra_crc_orig = u32_at(&orig, S_EXTRA_CRC);
        assert_ne!(extra_crc_orig, 0);

        // Editing main body preserves the optional extra block (0x7E04..0xD014) and its 4th CRC untouched.
        let mut d = orig.clone();
        apply(
            &mut d,
            &Edit { money: Some(9999), items: vec![(1, 50)], levels: vec![(1, 20)], sound: Some(1), ..Default::default() },
            Some(&g),
        )
        .unwrap();
        assert_eq!(kind(&d), Ok(GameKind::Ie1));
        assert_eq!(u32_at(&d, S_EXTRA_CRC), extra_crc_orig);
        assert_eq!(u32_at(&d, S_EXTRA_SIZE), IE1_EXTRA_SIZE);
        assert_eq!(&d[0x7E04..0xD014], &orig[0x7E04..0xD014]);

        // Corrupting a byte inside the optional extra block fails both view and apply.
        let mut corrupt = d.clone();
        corrupt[0x7E04 + 10] ^= 1;
        assert_eq!(code_of(&view(&corrupt, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.badChecksum"));
        let snap = corrupt.clone();
        assert_eq!(
            code_of(&apply(&mut corrupt, &Edit { money: Some(1), ..Default::default() }, Some(&g)).unwrap_err()).as_deref(),
            Some("saveEdit.badChecksum")
        );
        assert_eq!(corrupt, snap);

        // Wrong extra block size at 0x90 when 0x8C != 0 is also refused.
        let mut bad_extra_sz = orig.clone();
        put32(&mut bad_extra_sz, S_EXTRA_SIZE, 0x100);
        fix_crcs(&mut bad_extra_sz);
        assert_eq!(code_of(&view(&bad_extra_sz, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.badChecksum"));
    }

    #[test]
    fn ie1_refuses_invalid_locked_and_yeej() {
        let g = game();
        // Out-of-range values, unknown/locked/reserved items, unknown players, invalid settings are refused atomically.
        for e in [
            Edit { money: Some(MONEY_MAX + 1), ..Default::default() },
            Edit { friendship: Some(MONEY_MAX + 1), ..Default::default() },
            Edit { items: vec![(1, 100)], ..Default::default() },
            Edit { items: vec![(2, 1)], ..Default::default() },
            Edit { items: vec![(0, 1)], ..Default::default() },
            Edit { items: vec![(512, 1)], ..Default::default() },
            Edit { items: vec![(513, 1)], ..Default::default() },
            Edit { items: vec![(36, 0)], ..Default::default() },
            Edit { items: vec![(36, 5)], ..Default::default() },
            Edit { items: vec![(62, 0)], ..Default::default() },
            Edit { items: vec![(1024, 1)], ..Default::default() },
            Edit { levels: vec![(7, 0)], ..Default::default() },
            Edit { levels: vec![(7, 100)], ..Default::default() },
            Edit { levels: vec![(8, 5)], ..Default::default() },
            Edit { xps: vec![(7, 99_999_999)], ..Default::default() },
            Edit { sound: Some(2), ..Default::default() },
            Edit { b_button: Some(9), ..Default::default() },
            // Atomic rollback when a second edit fails.
            Edit { money: Some(5000), items: vec![(36, 0)], ..Default::default() },
        ] {
            let orig = ie1_save(b"YEEF", 0, 0, false);
            let mut d = orig.clone();
            let err = apply(&mut d, &e, Some(&g)).unwrap_err();
            assert_eq!(code_of(&err).as_deref(), Some("saveEdit.badValue"), "{e:?}");
            assert_eq!(d, orig);
        }

        // Items, levels, and XP edits need the cartridge (money/friendship/settings work without it).
        let orig = ie1_save(b"YEEF", 0, 0, false);
        assert!(apply(&mut orig.clone(), &Edit { items: vec![(1, 5)], ..Default::default() }, None).is_err());
        assert!(apply(&mut orig.clone(), &Edit { levels: vec![(1, 5)], ..Default::default() }, None).is_err());
        assert!(apply(&mut orig.clone(), &Edit { xps: vec![(1, 100)], ..Default::default() }, None).is_err());
        assert!(apply(&mut orig.clone(), &Edit { money: Some(42), friendship: Some(99), sound: Some(1), ..Default::default() }, None).is_ok());

        // Japanese IE1 (YEEJ) is strictly rejected (different 3-slot layout), both with real magic
        // ("INAZUMA_ELEVEN\0\0YEEJ") and synthetic EU magic + YEEJ tag.
        let mut jp = ie1_save(b"YEEJ", 0, 0, false);
        assert_eq!(code_of(&view(&jp, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));
        assert_eq!(code_of(&apply(&mut jp, &Edit { money: Some(1), ..Default::default() }, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));

        let mut jp_real = vec![0xFFu8; SIZE];
        jp_real[4..0x18].copy_from_slice(b"INAZUMA_ELEVEN\0\0YEEJ");
        assert_eq!(code_of(&view(&jp_real, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));
        assert_eq!(code_of(&apply(&mut jp_real, &Edit { money: Some(1), ..Default::default() }, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));

        // IE3 DS ("INAZUMA_ELEVEN3") must still be rejected as saves.notIe2, not regionNotChecked.
        let mut ie3_ds = vec![0xFFu8; SIZE];
        ie3_ds[4..0x14].copy_from_slice(b"INAZUMA_ELEVEN3\0");
        assert_eq!(code_of(&view(&ie3_ds, Some(&g)).unwrap_err()).as_deref(), Some("saves.notIe2"));

        // Unverified European code (e.g. German YEED): read-only summary view, refused on edit.
        let mut de = ie1_save(b"YEED", 0, 0, false);
        let v_de = view(&de, Some(&g)).unwrap();
        assert!(!v_de.checked && !v_de.editable && v_de.items.is_empty() && v_de.players.is_empty());
        assert_eq!(code_of(&apply(&mut de, &Edit { money: Some(1), ..Default::default() }, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));

        // Strict IE1 container checks: wrong DATA_SIZE (e.g. IE2's 0x7F0C or short 0x400), wrong version/offset/occupied.
        for bad_size in [0x7F0Cu32, 0x5400u32, 0x400u32] {
            let mut bad_sz = ie1_save(b"YEEF", 0, 0, false);
            put32(&mut bad_sz, DATA_SIZE, bad_size);
            fix_crcs(&mut bad_sz);
            assert_eq!(code_of(&view(&bad_sz, None).unwrap_err()).as_deref(), Some("saveEdit.badChecksum"));
        }
        for (off, val) in [(0x18usize, 0x1234_5678u32), (0x48, 0x1234_5678), (0x1C, 0x80)] {
            let mut bad_hdr = ie1_save(b"YEEF", 0, 0, false);
            put32(&mut bad_hdr, off, val);
            fix_crcs(&mut bad_hdr);
            assert_eq!(code_of(&view(&bad_hdr, None).unwrap_err()).as_deref(), Some("saveEdit.badChecksum"));
        }
        let mut unoccupied = ie1_save(b"YEEF", 0, 0, false);
        unoccupied[0x24] = 0;
        fix_crcs(&mut unoccupied);
        assert_eq!(code_of(&view(&unoccupied, None).unwrap_err()).as_deref(), Some("saves.notIe2"));

        // Corrupted CRCs (header, summary, body) are refused.
        for flip in [0x28usize, 0x55, 0x200] {
            let mut bad_crc = ie1_save(b"YEEF", 0, 0, false);
            bad_crc[flip] ^= 1;
            assert_eq!(code_of(&view(&bad_crc, None).unwrap_err()).as_deref(), Some("saveEdit.badChecksum"));
        }

        // Existing byte > 1 at 0x9CA: ie1_settings is None and editing sound/bButton is refused,
        // while verified money/friendship fields still edit cleanly.
        let mut bad_val = ie1_save(b"YEEF", 2, 0, false);
        let v_bv = view(&bad_val, Some(&g)).unwrap();
        assert!(v_bv.ie1_settings.is_none() && v_bv.editable);
        assert!(apply(&mut bad_val, &Edit { sound: Some(1), ..Default::default() }, Some(&g)).is_err());
        assert!(apply(&mut bad_val, &Edit { money: Some(2500), ..Default::default() }, Some(&g)).is_ok());
    }

    #[test]
    fn ie1_file_backup_and_permanent_mark() {
        let root = std::env::temp_dir().join(format!("ie-save-edit-ie1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (saves, backups) = (root.join("saves"), root.join("backups"));
        std::fs::create_dir_all(&saves).unwrap();
        let orig = ie1_save(b"YEEP", 0, 0, true);
        std::fs::write(saves.join("mark-1.sav"), &orig).unwrap();
        let none = root.join("no-cartridge.nds");

        // No-op edit: no backup, no mark.
        assert_eq!(write(&saves, &backups, "mark-1.sav", &none, &Edit { money: Some(1200), sound: Some(0), ..Default::default() }).unwrap(), None);
        assert_eq!(read(&saves, "mark-1.sav", &none).unwrap().marks, Marks::default());

        // Real edit: automatic backup before writing + permanent modified mark.
        let copy = write(
            &saves,
            &backups,
            "mark-1.sav",
            &none,
            &Edit { money: Some(8888), friendship: Some(444), sound: Some(1), b_button: Some(1), ..Default::default() },
        )
        .unwrap()
        .unwrap();
        assert_eq!(std::fs::read(backups.join(&copy)).unwrap(), orig);
        let after = read(&saves, "mark-1.sav", &none).unwrap();
        assert_eq!((after.money, after.friendship), (8888, 444));
        assert_eq!(after.ie1_settings, Some(Ie1Settings { sound: 1, b_button: 1 }));
        assert_eq!(after.marks, Marks { modified: true, imported: false });

        // Restoring the pre-edit backup restores the save bytes while keeping the permanent modified mark (decision 0011).
        crate::backups::restore(&backups, &saves, &copy).unwrap();
        let restored = read(&saves, "mark-1.sav", &none).unwrap();
        assert_eq!((restored.money, restored.friendship), (1200, 300));
        assert_eq!(restored.ie1_settings, Some(Ie1Settings { sound: 0, b_button: 0 }));
        assert_eq!(restored.marks, Marks { modified: true, imported: false });
        assert_eq!(std::fs::read(saves.join("mark-1.sav")).unwrap(), orig);

        // Duplicating a modified IE1 save carries the permanent mark to the copy.
        let dup = crate::saves::duplicate(&saves, "mark-1.sav").unwrap();
        assert_eq!(read(&saves, &dup, &none).unwrap().marks, Marks { modified: true, imported: false });
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_and_copy() {
        let root = std::env::temp_dir().join(format!("ie-save-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (saves, backups) = (root.join("saves"), root.join("backups"));
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("mark.sav"), save()).unwrap();
        let none = root.join("no-cartridge.nds");
        let copy = write(&saves, &backups, "mark.sav", &none, &Edit { money: Some(10), ..Default::default() }).unwrap().unwrap();
        assert_eq!(std::fs::read(backups.join(&copy)).unwrap(), save());
        let after = read(&saves, "mark.sav", &none).unwrap();
        assert_eq!(after.money, 10);
        assert!(after.marks.modified);
        crate::backups::restore(&backups, &saves, &copy).unwrap();
        assert_eq!(read(&saves, "mark.sav", &none).unwrap().money, 1200);
        assert!(read(&saves, "mark.sav", &none).unwrap().marks.modified);
        assert!(write(&saves, &backups, "../x.sav", &none, &Edit::default()).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// With a real cartridge (and optional save, local only):
    ///   IE_ROM=... [IE_SAVE=...] cargo test --manifest-path src-tauri/Cargo.toml --lib save_edit::tests::real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real() {
        let Ok(rom_path) = std::env::var("IE_ROM") else { return };
        let mut nds = NdsFile::open(Path::new(&rom_path)).unwrap();
        let code = nds.code();
        let code_str = std::str::from_utf8(&code).unwrap();
        let g = Game::from_nds(&mut nds).unwrap();
        println!("ROM {code_str}: {} players, {} items", g.players.len(), g.items.len());
        assert!(g.players.len() >= 1000, "expected full player roster");
        assert!(g.items.len() >= 500, "expected full item catalog");

        // Reserved kind-0 items (0, 512, 513) and story/key items must be locked.
        for &reserved in &LOCKED_ITEM_IDS {
            assert!(g.item_locked(reserved, g.item_kind(reserved).unwrap_or("")), "reserved item {reserved} must be locked");
        }
        let locked_story = g.items.iter().find(|i| i.2 == "story").expect("story item in item.dat").0;
        let locked_key = g.items.iter().find(|i| i.2 == "key").expect("key item in item.dat").0;
        let editable_drink = g.items.iter().find(|i| i.2 == "drink").expect("drink item in item.dat").0;

        // Verify Mark Evans (uid 1) curve against live-verified IE1-SAVE.md values when running on IE1.
        let (mark_name, _) = g.players.get(&1).expect("Mark Evans uid 1");
        println!("  uid 1: {mark_name:?}, Lv 5 xp={:?}, Lv 25 xp={:?}", g.first_xp(1, 5), g.first_xp(1, 25));
        assert!(!mark_name.is_empty());
        if IE1_CODES.contains(&&code) {
            // IE1-SAVE.md: Mark Evans uses curve 6 (Lv 5 starts at 30 XP; 2768 XP is mid-level Lv 25).
            assert_eq!(g.first_xp(1, 5), Some(30));
            assert_eq!(g.level(1, 30), Some(5));
            assert_eq!(g.level(1, 2768), Some(25));

            // Round-trip a synthetic European IE1 save against the real ROM's tables.
            let mut syn = ie1_save(&code, 0, 0, true);
            let v = view(&syn, Some(&g)).unwrap();
            assert!(v.catalog.iter().all(|(id, _, k)| !g.item_locked(*id, k)));
            assert!(apply(&mut syn, &Edit { items: vec![(0, 1)], ..Default::default() }, Some(&g)).is_err());
            assert!(apply(&mut syn, &Edit { items: vec![(512, 1)], ..Default::default() }, Some(&g)).is_err());
            assert!(apply(&mut syn, &Edit { items: vec![(513, 1)], ..Default::default() }, Some(&g)).is_err());
            assert!(apply(&mut syn, &Edit { items: vec![(locked_story, 1)], ..Default::default() }, Some(&g)).is_err());
            assert!(apply(&mut syn, &Edit { items: vec![(locked_key, 1)], ..Default::default() }, Some(&g)).is_err());
            apply(
                &mut syn,
                &Edit {
                    money: Some(12_345),
                    friendship: Some(6_789),
                    items: vec![(editable_drink, 42)],
                    levels: vec![(1, 25)],
                    xps: vec![],
                    techniques: vec![],
                    sound: Some(1),
                    b_button: Some(1),
                },
                Some(&g),
            )
            .unwrap();
            let v2 = view(&syn, Some(&g)).unwrap();
            assert_eq!((v2.money, u32_at(&syn, S_MONEY), v2.friendship), (12_345, 12_345, 6_789));
            assert_eq!(v2.players[0].level, 25);
            assert_eq!(v2.players[0].xp, g.first_xp(1, 25).unwrap());
            assert_eq!(v2.team_level, 14); // (25 + 2) / 2 = 13.5 -> 14
            assert_eq!(v2.ie1_settings, Some(Ie1Settings { sound: 1, b_button: 1 }));
        }

        let Ok(sav) = std::env::var("IE_SAVE") else { return };
        let mut d = std::fs::read(sav).unwrap();
        let v = view(&d, Some(&g)).unwrap();
        println!("save {} money {} friendship {} level {} items {} players {}", v.game, v.money, v.friendship, v.team_level, v.items.len(), v.players.len());
        for p in v.players.iter().filter(|p| p.place > 0) {
            println!("  {:2} {:5} {:20} Lv {:2} {}", p.place, p.uid, p.name, p.level, p.xp);
            assert!(p.editable);
            assert_eq!(g.level(p.uid, p.xp), Some(p.level), "level from the curve");
        }
        for i in v.items.iter().take(8) {
            println!("  item {:4} x{:2} {} ({})", i.id, i.count, i.name, i.kind);
        }
        assert_eq!(team_level(&d), v.team_level);
        let uid = v.players.iter().find(|p| p.place == 1).unwrap().uid;
        let next_sound = v.ie1_settings.map(|s| 1 - s.sound);
        apply(&mut d, &Edit { money: Some(4321), levels: vec![(uid, 50)], sound: next_sound, ..Default::default() }, Some(&g)).unwrap();
        let after = view(&d, Some(&g)).unwrap();
        assert_eq!(after.money, 4321);
        if let Some(s) = next_sound {
            assert_eq!(after.ie1_settings.unwrap().sound, s);
        }
    }

    #[test]
    fn player_techniques_ie2_and_ie1() {
        let g = game();

        // IE2 save: write 4 learned techniques on uid 1 and verify CRC + round-trip.
        let mut ie2 = save();
        let want = [143, 265, 422, 162, 0, 0];
        apply(&mut ie2, &Edit { techniques: vec![(1, want)], ..Default::default() }, Some(&g)).unwrap();
        assert!(crcs_ok(&ie2));
        let v = view(&ie2, Some(&g)).unwrap();
        assert_eq!(v.players[0].techniques, want);
        assert!(!v.techniques.is_empty());

        // IE1 EU save: reads pre-existing [146, 162, 0, 0, 0, 0], updates cleanly, preserves unrelated bytes & extra CRC.
        let mut ie1 = ie1_save(b"YEEF", 0, 0, true);
        let v1 = view(&ie1, Some(&g)).unwrap();
        assert_eq!(v1.players[0].techniques, [146, 162, 0, 0, 0, 0]);
        apply(&mut ie1, &Edit { techniques: vec![(1, [162, 143, 0, 0, 0, 0])], ..Default::default() }, Some(&g)).unwrap();
        assert_eq!(kind(&ie1), Ok(GameKind::Ie1));
        let v1_after = view(&ie1, Some(&g)).unwrap();
        assert_eq!(v1_after.players[0].techniques, [162, 143, 0, 0, 0, 0]);

        // Rejects unknown technique IDs, unknown players, and missing cartridge without mutating bytes.
        let snap = ie2.clone();
        assert_eq!(code_of(&apply(&mut ie2, &Edit { techniques: vec![(1, [999, 0, 0, 0, 0, 0])], ..Default::default() }, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.badValue"));
        assert_eq!(code_of(&apply(&mut ie2, &Edit { techniques: vec![(99, [162, 0, 0, 0, 0, 0])], ..Default::default() }, Some(&g)).unwrap_err()).as_deref(), Some("saveEdit.badValue"));
        assert_eq!(code_of(&apply(&mut ie2, &Edit { techniques: vec![(1, [162, 0, 0, 0, 0, 0])], ..Default::default() }, None).unwrap_err()).as_deref(), Some("editor.noCartridge"));
        assert_eq!(ie2, snap);
    }

    /// A made-up IE2 save of another European cartridge (`code` at 0x14), with `name` as the
    /// player's name in the summary (the game's one-byte European letters) and sentinel bytes in
    /// uid 7's record (FP/TP at +0x34/+0x36, two learned techniques), so a round trip can prove
    /// nothing else moved.
    fn regional_save(code: &[u8; 4], name: &str) -> Vec<u8> {
        let mut d = save();
        d[0x14..0x18].copy_from_slice(code);
        let raw = crate::editor::encode(name).unwrap();
        d[S_USER..S_USER + 24].fill(0);
        d[S_USER..S_USER + raw.len()].copy_from_slice(&raw);
        d[S_TEAM_NAME..S_TEAM_NAME + 6].copy_from_slice(b"Raimon");
        let o = IE2_PLAYERS + PLAYER;
        for (at, v) in [(0x34usize, 77u16), (0x36, 88), (P_TECHS, 1), (P_TECHS + 2, 3)] {
            d[o + at..o + at + 2].copy_from_slice(&v.to_le_bytes());
        }
        d[o + 0x44] = 0x5A; // first evolution counter, right after the six slots
        fix_crcs(&mut d);
        d
    }

    /// Bug 1.7.c-27 on the Italian and Spanish IE2 cartridges (`BEEI`, `BEBI`, `BEES`, `BEBS`):
    /// the names come from the region's own tables (`data_iz/logic/it`, `data_iz/logic/sp`), the
    /// player's name in the summary keeps its accents, all six learned techniques of a player are
    /// written and read back, the checksums stay valid, no other byte changes, and putting the old
    /// techniques back gives the original file byte for byte.
    #[test]
    fn ie2_italian_spanish_name_and_six_techniques_round_trip() {
        for (code, folder, roster, user) in [
            (*b"BEEI", "data_iz/logic/it", "Nicolò Bàrbaro", "Nicolò"),
            (*b"BEBI", "data_iz/logic/it", "Lùcio Cortés", "Niccolò"),
            (*b"BEES", "data_iz/logic/sp", "Íñigo Muñoz", "Íñigo"),
            (*b"BEBS", "data_iz/logic/sp", "¿Begoña?", "Begoña"),
        ] {
            let tag = std::str::from_utf8(&code).unwrap();
            let ver = crate::cartridge::version_of(tag).unwrap();
            assert!(ver.editor && ver.game == "ie2" && ver.saves == "ie2", "{tag}: the launcher lets the save editor change it");

            let mut t = crate::editor::tests::regional_tables(code, roster);
            assert_eq!(t.logic_dir(), folder, "{tag}");
            t.unit[UNIT + 0x40] = 1; // experience curve 1
            let lvup: Vec<u8> = (0..2u32).flat_map(|_| (1..=LEVELS as u32).flat_map(|n| (10 * n * n).to_le_bytes())).collect();
            let g = Game::from_tables(&t, &lvup);
            assert_eq!(g.techniques.iter().map(|x| x.0).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6], "{tag}");

            let orig = regional_save(&code, user);
            let v = view(&orig, Some(&g)).unwrap();
            assert!(v.editable && v.checked && v.named && v.game == "ie2", "{tag}");
            assert_eq!((v.summary.code.as_str(), v.summary.player.as_str(), v.summary.team.as_str()), (tag, user, "Raimon"));
            let p7 = v.players.iter().find(|p| p.uid == 7).unwrap();
            assert_eq!((p7.name.as_str(), p7.editable, p7.techniques), (roster, true, [1, 3, 0, 0, 0, 0]), "{tag}");

            let all_six = [6, 5, 4, 3, 2, 1];
            let mut d = orig.clone();
            apply(&mut d, &Edit { techniques: vec![(7, all_six)], ..Default::default() }, Some(&g)).unwrap();
            assert!(crcs_ok(&d), "{tag}: valid checksums");
            let rec = IE2_PLAYERS + PLAYER;
            for (slot, want) in all_six.iter().enumerate() {
                assert_eq!(u16_at(&d, rec + P_TECHS + 2 * slot), *want, "{tag}: slot {slot}");
            }
            for i in 0..SIZE {
                let allowed = (0x40..0x48).contains(&i) || (rec + P_TECHS..rec + P_TECHS + 2 * P_TECH_SLOTS).contains(&i);
                if !allowed {
                    assert_eq!(d[i], orig[i], "{tag}: unexpected byte diff at {i:#x}");
                }
            }
            assert_eq!(d[rec + 0x44], 0x5A, "{tag}: the evolution counters stay");
            let after = view(&d, Some(&g)).unwrap();
            assert_eq!(after.players.iter().find(|p| p.uid == 7).unwrap().techniques, all_six, "{tag}");
            assert_eq!(after.summary, v.summary, "{tag}: the summary (name with accents) is kept");
            let listed = crate::saves::read(&d);
            assert!(listed.valid && !listed.empty && !listed.unknown, "{tag}");
            assert_eq!((listed.code.as_str(), listed.player.as_str()), (tag, user));

            // An unknown technique is refused and leaves the save as it was.
            let snap = d.clone();
            assert!(apply(&mut d, &Edit { techniques: vec![(7, [6, 5, 4, 3, 2, 7])], ..Default::default() }, Some(&g)).is_err());
            assert_eq!(d, snap, "{tag}: nothing changes when refused");

            // The old techniques back: the original file, byte for byte.
            apply(&mut d, &Edit { techniques: vec![(7, [1, 3, 0, 0, 0, 0])], ..Default::default() }, Some(&g)).unwrap();
            assert_eq!(d, orig, "{tag}: byte-for-byte revert");
        }
    }

    /// Italian/Spanish IE2 through the files: the safety copy, the permanent mark and the summary
    /// name with accents survive a write; techniques need the cartridge (refused without it).
    #[test]
    fn ie2_italian_spanish_file_write() {
        let root = std::env::temp_dir().join(format!("ie-save-edit-esit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (saves, backups) = (root.join("saves"), root.join("backups"));
        std::fs::create_dir_all(&saves).unwrap();
        let none = root.join("no-cartridge.nds");
        for (code, user) in [(b"BEEI", "Nicolò"), (b"BEBI", "Niccolò"), (b"BEES", "Íñigo"), (b"BEBS", "Begoña")] {
            let id = format!("{}-1.sav", std::str::from_utf8(code).unwrap().to_ascii_lowercase());
            let orig = regional_save(code, user);
            std::fs::write(saves.join(&id), &orig).unwrap();
            let err = write(&saves, &backups, &id, &none, &Edit { techniques: vec![(7, [1, 2, 3, 4, 5, 6])], ..Default::default() }).unwrap_err();
            assert_eq!(code_of(&err).as_deref(), Some("editor.noCartridge"));
            assert_eq!(std::fs::read(saves.join(&id)).unwrap(), orig, "refused: the file is untouched");
            let copy = write(&saves, &backups, &id, &none, &Edit { money: Some(4321), ..Default::default() }).unwrap().unwrap();
            assert_eq!(std::fs::read(backups.join(&copy)).unwrap(), orig);
            let back = read(&saves, &id, &none).unwrap();
            assert_eq!((back.money, back.summary.player.as_str(), back.marks.modified), (4321, user, true));
            assert!(crate::saves::list_for(&saves, std::str::from_utf8(code).unwrap()).iter().any(|s| s.id == id));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Real Italian or Spanish IE2 cartridge, local only (synthetic save over its real tables):
    ///   IE_ROM=…/rom.nds cargo test --lib save_edit::tests::real_ie2_esit -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie2_esit() {
        let Ok(rom_path) = std::env::var("IE_ROM") else { return };
        let mut nds = NdsFile::open(Path::new(&rom_path)).unwrap();
        let code = nds.code();
        assert!(matches!(&code, b"BEEI" | b"BEBI" | b"BEES" | b"BEBS"), "{:?}", std::str::from_utf8(&code));
        let g = Game::from_nds(&mut nds).unwrap();
        assert!(g.players.len() >= 1000 && g.techniques.len() >= 300);
        let (mark, _) = g.players.get(&1).expect("Mark Evans uid 1");
        let six: [u16; 6] = std::array::from_fn(|i| g.techniques[i * 7].0);
        let mut d = regional_save(&code, "Íñigo Nicolò");
        let orig = d.clone();
        apply(&mut d, &Edit { techniques: vec![(1, six)], ..Default::default() }, Some(&g)).unwrap();
        let v = view(&d, Some(&g)).unwrap();
        let p = v.players.iter().find(|p| p.uid == 1).unwrap();
        assert_eq!((p.name.as_str(), p.techniques), (mark.as_str(), six));
        assert_eq!(v.summary.player, "Íñigo Nicolò");
        let names: Vec<&str> = six.iter().map(|id| g.techniques.iter().find(|t| t.0 == *id).unwrap().1.as_str()).collect();
        println!("{}: {mark} learns {names:?}", std::str::from_utf8(&code).unwrap());
        apply(&mut d, &Edit { techniques: vec![(1, [0; 6])], ..Default::default() }, Some(&g)).unwrap();
        assert_eq!(d, orig);
    }
}
