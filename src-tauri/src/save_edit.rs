//! The save editor (roadmap 2.3.d, 3.1): confirmed fields of an IE2 save and verified fields of
//! a European IE1 save (`YEEF`, `YEEP`, `YEEI`), never guessing unverified offsets:
//!
//! Shared container and summary (IE2 and European IE1; `runtime/src/savedata.cpp`, `ie-save`):
//!   0x00  CRC32 of 0x04..0x3F             0x40  CRC32 of 0x44..0xBF (the summary)
//!   0x44  CRC32 of 0xC0..0x40 + u32 at 0x4C: the game's data; it is in the summary, so it is
//!         computed first, then the summary's, then the header's
//!   0x50  play time in frames (u32)       0x54  chapter (u8; >10 finished), 0x55 team level
//!   0x57  members (u8)                    0x5C  player name (24 B, Shift-JIS)
//!   0x74  team name (16 B, Shift-JIS)
//!
//! IE2 confirmed body fields (`docs/modding/IE2-SAVE.md`, `tools/ie2_save.py`):
//!   0x58  money (copy of 0x4D4)           0x4D4 money, 0x4D8 friendship points
//!   0xC0  one byte an item (item.dat number), 0 to 99
//!   0x12A8 103 player records of 0x70: +0 experience (u32), +4 uid, +0x4A level
//!   0x3FF8 the team list: 16 uids
//!
//! IE1 verified body fields (`YEEF`, `YEEP`, `YEEI`; confirmed in-game on `YEEF`):
//!   0x9CA in-game System › Sound (0 = speakers, 1 = headphones)
//!   0x9CB in-game System › B button (0 = run, 1 = walk)
//!   Other IE1 body offsets (money, friendship, items, players) are not yet verified and are
//!   never read or modified.
//!
//! Before each write a safety copy is made in `backups/`, and the save is permanently marked as
//! modified (`<stem>.marks.json`, decision 0011).

use crate::art::rom_file;
use crate::editor::Tables;
use crate::error::fail;
use crate::saves::{from_sjis, mark_modified, read_marks, Marks};
use serde::{Deserialize, Serialize};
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
const ITEMS: usize = 0xC0;
const ITEM_COUNT: usize = 1024;
pub const ITEM_MAX: u8 = 99;
const MONEY: usize = 0x4D4;
const FRIENDSHIP: usize = 0x4D8;
/// The tool's limit; the game's own is not known.
pub const MONEY_MAX: u32 = 999_999;
const PLAYERS: usize = 0x12A8;
const PLAYER: usize = 0x70;
const PLAYER_SLOTS: usize = 103;
const P_UID: usize = 0x04;
const P_LEVEL: usize = 0x4A;
const LINEUP: usize = 0x3FF8;
const LINEUP_COUNT: usize = 16;
const LEVELS: usize = 98;
pub const LEVEL_MAX: u8 = 99;
const UNIT: usize = 96;
/// Verified European IE1 cartridges (`INAZUMA_11_EU` layout; `YEEJ` has a different layout).
const IE1_CODES: [&[u8; 4]; 3] = [b"YEEF", b"YEEP", b"YEEI"];
/// Verified IE1 System › Settings bytes in the save body (0 = Speakers / Run, 1 = Headphones / Walk).
const IE1_SOUND: usize = 0x9CA;
const IE1_B_BUTTON: usize = 0x9CB;
/// Item kinds (editor.rs `item_kind`) the editor leaves alone.
const LOCKED_KINDS: [&str; 2] = ["story", "key"];

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
    }
    !c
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

/// The game the save is of, and whether its data is there with all three checksums valid.
fn kind(d: &[u8]) -> Result<&'static str, String> {
    if d.len() != SIZE {
        return Err(fail("saves.notIe2").into());
    }
    let game = if &d[4..13] == b"INAZUMA2_" {
        "ie2"
    } else if &d[4..14] == b"INAZUMA_11" {
        // Japanese IE1 (YEEJ) does not share INAZUMA_11_EU's layout; only European YEE* codes apply.
        if &d[0x14..0x17] != b"YEE" {
            return Err(fail("saves.notIe2").into());
        }
        if d[0x17] == b'J' {
            return Err(fail("saveEdit.regionNotChecked").into());
        }
        "ie1"
    } else {
        return Err(fail("saves.notIe2").into());
    };
    if d[0x40..0xC0].iter().all(|&b| b == 0xFF) {
        return Err(fail("saves.notIe2").into());
    }
    let end = data_end(d);
    let ok = (0xC1..=SIZE).contains(&end)
        && u32_at(d, 0) == crc32(&d[4..0x40])
        && u32_at(d, 0x40) == crc32(&d[0x44..0xC0])
        && u32_at(d, 0x44) == crc32(&d[0xC0..end]);
    if !ok {
        return Err(fail("saveEdit.badChecksum").into());
    }
    Ok(game)
}

/// The three checksums again: the data's, then the summary's (which holds it), then the header's.
pub fn fix_crcs(d: &mut [u8]) {
    let end = data_end(d);
    let c = crc32(&d[0xC0..end]);
    put32(d, 0x44, c);
    let c = crc32(&d[0x44..0xC0]);
    put32(d, 0x40, c);
    let c = crc32(&d[4..0x40]);
    put32(d, 0, c);
}

/// What the editor needs of the cartridge: names, item kinds, players' experience curves.
pub struct Game {
    pub items: Vec<(u16, String, String)>,
    /// uid -> (name, curve: experience of levels 2 to 99)
    players: std::collections::HashMap<u16, (String, Vec<u32>)>,
}

impl Game {
    pub fn from_tables(t: &Tables, lvup: &[u8]) -> Game {
        let curves: Vec<Vec<u32>> = lvup.chunks_exact(4 * LEVELS).map(|c| c.chunks_exact(4).map(|b| u32_at(b, 0)).collect()).collect();
        let mut players = std::collections::HashMap::new();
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
        let items = t.items().into_iter().filter(|i| !i.name.trim().is_empty()).map(|i| (i.id, i.name, i.kind)).collect();
        Game { items, players }
    }

    pub fn from_rom(rom: &[u8]) -> Option<Game> {
        let t = Tables::from_rom(rom)?;
        let lvup = rom_file(rom, "data_iz/logic/lvup_exp.dat")?;
        Some(Game::from_tables(&t, lvup))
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
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemCount {
    pub id: u16,
    pub count: u8,
    pub name: String,
    pub kind: String,
    /// Story and key items: shown, not changed.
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
    /// Verified IE1 sound output setting (0 = speakers, 1 = headphones, offset 0x9CA).
    pub sound: Option<u8>,
    /// Verified IE1 B button setting (0 = run, 1 = walk, offset 0x9CB).
    pub b_button: Option<u8>,
}

fn lineup(d: &[u8]) -> Vec<u16> {
    (0..LINEUP_COUNT).map(|k| u16_at(d, LINEUP + 2 * k)).collect()
}

fn record(d: &[u8], uid: u16) -> Option<usize> {
    (0..PLAYER_SLOTS).map(|k| PLAYERS + k * PLAYER).find(|&o| u16_at(d, o + P_UID) == uid)
}

fn summary_of(d: &[u8]) -> SaveSummaryView {
    SaveSummaryView {
        code: String::from_utf8_lossy(&d[0x14..0x18]).into_owned(),
        player: from_sjis(&d[S_USER..S_USER + 24]),
        team: from_sjis(&d[S_TEAM_NAME..S_TEAM_NAME + 16]),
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

/// The summary's level, as the game computes it.
pub fn team_level(d: &[u8]) -> u8 {
    let levels: Vec<u32> = lineup(d).into_iter().filter(|&u| u != 0).filter_map(|u| record(d, u)).map(|o| d[o + P_LEVEL] as u32).collect();
    if levels.is_empty() {
        return d[S_LEVEL];
    }
    let n = levels.len() as u32;
    ((2 * levels.iter().sum::<u32>() + n) / (2 * n)) as u8
}

pub fn view(d: &[u8], game: Option<&Game>) -> Result<View, String> {
    let g = kind(d)?;
    let summary = summary_of(d);
    if g == "ie1" {
        let checked = ie1_code_checked(d);
        let ie1_settings = ie1_settings_of(d);
        return Ok(View {
            game: g.into(),
            editable: checked && ie1_settings.is_some(),
            money: 0,
            friendship: 0,
            team_level: d[S_LEVEL],
            items: vec![],
            players: vec![],
            catalog: vec![],
            named: game.is_some(),
            checked,
            summary,
            ie1_settings,
            marks: Marks::default(),
        });
    }
    let name_of = |id: u16| game.and_then(|g| g.items.iter().find(|i| i.0 == id)).map(|i| (i.1.clone(), i.2.clone()));
    let items = (0..ITEM_COUNT as u16)
        .filter(|&k| d[ITEMS + k as usize] != 0)
        .map(|k| {
            let (name, kind) = name_of(k).unwrap_or_default();
            ItemCount { id: k, count: d[ITEMS + k as usize], locked: LOCKED_KINDS.contains(&kind.as_str()), name, kind }
        })
        .collect();
    let list = lineup(d);
    let players = (0..PLAYER_SLOTS)
        .map(|k| PLAYERS + k * PLAYER)
        .filter(|&o| u16_at(d, o + P_UID) != 0)
        .map(|o| {
            let uid = u16_at(d, o + P_UID);
            let place = list.iter().position(|&u| u == uid).map(|p| p as u8 + 1).unwrap_or(0);
            let known = game.and_then(|g| g.players.get(&uid));
            PlayerLevel { uid, name: known.map(|p| p.0.clone()).unwrap_or_default(), level: d[o + P_LEVEL], xp: u32_at(d, o), place, editable: known.is_some() }
        })
        .collect();
    let catalog = game.map(|g| g.items.iter().filter(|i| !LOCKED_KINDS.contains(&i.2.as_str())).cloned().collect()).unwrap_or_default();
    Ok(View {
        game: g.into(),
        editable: true,
        money: u32_at(d, MONEY),
        friendship: u32_at(d, FRIENDSHIP),
        team_level: d[S_LEVEL],
        items,
        players,
        catalog,
        named: game.is_some(),
        checked: true,
        summary,
        ie1_settings: None,
        marks: Marks::default(),
    })
}

fn bad(what: &str, value: impl std::fmt::Display) -> String {
    fail("saveEdit.badValue").with("what", what).with("value", value).into()
}

/// Changes the save in memory; nothing is changed when a value is refused.
pub fn apply(d: &mut [u8], e: &Edit, game: Option<&Game>) -> Result<(), String> {
    let g = kind(d)?;
    if g == "ie1" {
        if !ie1_code_checked(d) {
            return Err(fail("saveEdit.regionNotChecked").into());
        }
        if e.money.is_some() || e.friendship.is_some() || !e.items.is_empty() || !e.levels.is_empty() {
            return Err(fail("saveEdit.ie1").into());
        }
        if ie1_settings_of(d).is_none() {
            return Err(fail("saveEdit.badChecksum").into());
        }
        let mut out = d.to_vec();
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
        fix_crcs(&mut out);
        d.copy_from_slice(&out);
        return Ok(());
    }
    if let Some(v) = e.sound {
        return Err(bad("sound", v));
    }
    if let Some(v) = e.b_button {
        return Err(bad("bButton", v));
    }
    let mut out = d.to_vec();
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
        // Without the cartridge, story items cannot be told apart: counts are read only.
        let g = game.ok_or_else(|| String::from(fail("editor.noCartridge")))?;
        match g.item_kind(id) {
            None => return Err(bad("item", id)),
            Some(k) if LOCKED_KINDS.contains(&k) && out[ITEMS + id as usize] != count => return Err(bad("item", id)),
            _ => {}
        }
        out[ITEMS + id as usize] = count;
    }
    for &(uid, level) in &e.levels {
        let g = game.ok_or_else(|| String::from(fail("editor.noCartridge")))?;
        if !(1..=LEVEL_MAX).contains(&level) {
            return Err(bad("level", level));
        }
        let o = record(&out, uid).ok_or_else(|| bad("player", uid))?;
        if out[o + P_LEVEL] == level {
            continue; // the same level: the experience gained in it stays
        }
        let xp = g.first_xp(uid, level).ok_or_else(|| bad("player", uid))?;
        put32(&mut out, o, xp);
        out[o + P_LEVEL] = g.level(uid, xp).unwrap_or(level);
    }
    out[S_LEVEL] = team_level(&out);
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
    std::fs::read(cartridge).ok().and_then(|rom| Game::from_rom(&rom))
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
    std::fs::write(&tmp, &d).map_err(|err| fail("fs.writeFailed").with("path", id).detail(err))?;
    std::fs::rename(&tmp, &path).map_err(|err| fail("fs.writeFailed").with("path", id).detail(err))?;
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
            let o = PLAYERS + k * PLAYER;
            put32(&mut d, o, xp);
            d[o + 4..o + 6].copy_from_slice(&uid.to_le_bytes());
            d[o + P_LEVEL] = level;
            d[LINEUP + 2 * k..LINEUP + 2 * k + 2].copy_from_slice(&uid.to_le_bytes());
        }
        d[S_LEVEL] = 3;
        fix_crcs(&mut d);
        d
    }

    /// A synthetic valid IE1 save with deterministic non-zero sentinel bytes across the body and
    /// trailing unused area so round-trip tests prove unrelated bytes are never corrupted.
    fn ie1_save(code: &[u8; 4], sound: u8, b_button: u8, data_size: u32) -> Vec<u8> {
        let mut d = vec![0xFFu8; SIZE];
        let end = 0x40 + data_size as usize;
        d[0..end].fill(0);
        d[4..0x14].copy_from_slice(b"INAZUMA_11_EU\0\0\0");
        d[0x14..0x18].copy_from_slice(code);
        // Header sentinel bytes (0x18..0x40)
        for i in 0x18..0x40 {
            d[i] = ((i * 7) & 0xFF) as u8;
        }
        put32(&mut d, DATA_SIZE, data_size);
        put32(&mut d, S_FRAMES, 266_922);
        d[S_CHAPTER] = 7;
        d[S_LEVEL] = 28;
        d[S_MEMBERS] = 16;
        // "MARK" in full-width Shift-JIS, as the game writes it.
        d[S_USER..S_USER + 8].copy_from_slice(&[0x82, 0x6C, 0x82, 0x60, 0x82, 0x71, 0x82, 0x6A]);
        d[S_TEAM_NAME..S_TEAM_NAME + 6].copy_from_slice(b"Raimon");
        // Deterministic body sentinel bytes across 0xC0..end.
        for i in 0xC0..end {
            d[i] = ((i * 13 + 5) & 0xFF) as u8;
        }
        if end > IE1_B_BUTTON {
            d[IE1_SOUND] = sound;
            d[IE1_B_BUTTON] = b_button;
        }
        fix_crcs(&mut d);
        d
    }

    /// Level n + 1 at 10 n² experience.
    fn game() -> Game {
        let curve: Vec<u32> = (1..=LEVELS as u32).map(|n| 10 * n * n).collect();
        let mut players = std::collections::HashMap::new();
        players.insert(1, ("Keeper".to_string(), curve.clone()));
        players.insert(7, ("Forward".to_string(), curve));
        let items = vec![(1, "Water".into(), "drink".into()), (5, "Bar".into(), "food".into()), (94, "Notebook".into(), "key".into())];
        Game { items, players }
    }

    fn crcs_ok(d: &[u8]) -> bool {
        kind(d) == Ok("ie2")
    }

    #[test]
    fn reads() {
        let v = view(&save(), Some(&game())).unwrap();
        assert_eq!((v.money, v.friendship, v.team_level), (1200, 300, 3));
        assert_eq!(v.items[0], ItemCount { id: 1, count: 9, name: "Water".into(), kind: "drink".into(), locked: false });
        assert!(v.items[1].locked);
        assert_eq!((v.players[0].name.as_str(), v.players[0].level, v.players[0].place), ("Keeper", 3, 1));
        assert!(v.catalog.iter().all(|i| i.2 != "key"));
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

    /// Verified European IE1 saves (YEEF, YEEP, YEEI): round-trip read -> edit -> 3-CRC verify -> re-read,
    /// proving that NO unrelated byte anywhere in the 64 KiB image is altered.
    #[test]
    fn ie1_round_trip_all_verified_regions() {
        for (code, data_size) in [(b"YEEF", 0x5400u32), (b"YEEP", 0x6200u32), (b"YEEI", 0x7F0Cu32)] {
            let orig = ie1_save(code, 0, 0, data_size);
            let v = view(&orig, None).unwrap();
            assert_eq!(v.game, "ie1");
            assert!(v.editable && v.checked);
            assert_eq!(v.team_level, 28);
            assert_eq!(
                v.summary,
                SaveSummaryView {
                    code: std::str::from_utf8(code).unwrap().into(),
                    player: "MARK".into(),
                    team: "Raimon".into(),
                    chapter: 7,
                    finished: false,
                    members: 16,
                    play_frames: 266_922,
                }
            );
            assert_eq!(v.ie1_settings, Some(Ie1Settings { sound: 0, b_button: 0 }));
            assert!(v.items.is_empty() && v.players.is_empty() && v.catalog.is_empty());

            // Edit both verified settings (0 -> 1) and verify round-trip + CRC32s + byte preservation.
            let mut edited = orig.clone();
            apply(&mut edited, &Edit { sound: Some(1), b_button: Some(1), ..Default::default() }, None).unwrap();
            assert_eq!(kind(&edited), Ok("ie1"));
            assert_eq!(u32_at(&edited, 0), crc32(&edited[4..0x40]));
            assert_eq!(u32_at(&edited, 0x40), crc32(&edited[0x44..0xC0]));
            let end = 0x40 + data_size as usize;
            assert_eq!(u32_at(&edited, 0x44), crc32(&edited[0xC0..end]));
            assert_eq!((edited[IE1_SOUND], edited[IE1_B_BUTTON]), (1, 1));
            // Summary CRC and body CRC changed; header bytes 0x04..0x40 and header CRC stay identical.
            assert_eq!(u32_at(&edited, 0), u32_at(&orig, 0));
            assert_ne!(u32_at(&edited, 0x40), u32_at(&orig, 0x40));
            assert_ne!(u32_at(&edited, 0x44), u32_at(&orig, 0x44));
            // Every single byte outside the two edited offsets and CRC words 0x40..0x48 is untouched!
            for i in 0..SIZE {
                let allowed = matches!(i, 0x40..=0x47 | IE1_SOUND | IE1_B_BUTTON);
                if !allowed {
                    assert_eq!(edited[i], orig[i], "unexpected byte diff at {i:#x} for {:?}", code);
                }
            }

            // Re-read through both save_edit::view and saves::read.
            let v2 = view(&edited, None).unwrap();
            assert_eq!(v2.ie1_settings, Some(Ie1Settings { sound: 1, b_button: 1 }));
            assert_eq!(v2.summary, v.summary);
            let sum = crate::saves::read(&edited);
            assert!(sum.valid && !sum.empty && !sum.unknown);
            assert_eq!((sum.chapter, sum.level, sum.members, sum.play_frames), (7, 28, 16, 266_922));

            // Edit back to (0, 0) recovers the EXACT original 64 KiB file byte for byte!
            apply(&mut edited, &Edit { sound: Some(0), b_button: Some(0), ..Default::default() }, None).unwrap();
            assert_eq!(edited, orig);
        }
    }

    #[test]
    fn ie1_refuses_invalid_or_unverified() {
        // IE2-only fields are strictly refused on IE1 saves, leaving every byte untouched.
        for e in [
            Edit { money: Some(100), ..Default::default() },
            Edit { friendship: Some(50), ..Default::default() },
            Edit { items: vec![(1, 5)], ..Default::default() },
            Edit { levels: vec![(1, 50)], ..Default::default() },
        ] {
            let orig = ie1_save(b"YEEF", 0, 0, 0x5400);
            let mut d = orig.clone();
            let err = apply(&mut d, &e, Some(&game())).unwrap_err();
            assert_eq!(code_of(&err).as_deref(), Some("saveEdit.ie1"));
            assert_eq!(d, orig);
        }
        // Out-of-range values for sound / bButton are refused.
        for e in [Edit { sound: Some(2), ..Default::default() }, Edit { b_button: Some(9), ..Default::default() }] {
            let orig = ie1_save(b"YEEF", 0, 0, 0x5400);
            let mut d = orig.clone();
            let err = apply(&mut d, &e, None).unwrap_err();
            assert_eq!(code_of(&err).as_deref(), Some("saveEdit.badValue"));
            assert_eq!(d, orig);
        }
        // Japanese IE1 (YEEJ) is rejected (different layout).
        let jp = ie1_save(b"YEEJ", 0, 0, 0x5400);
        assert_eq!(code_of(&view(&jp, None).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));
        // Unverified European code (e.g. German YEED): read-only view, refused on edit.
        let mut de = ie1_save(b"YEED", 0, 0, 0x5400);
        let v_de = view(&de, None).unwrap();
        assert!(!v_de.checked && !v_de.editable);
        assert_eq!(code_of(&apply(&mut de, &Edit { sound: Some(1), ..Default::default() }, None).unwrap_err()).as_deref(), Some("saveEdit.regionNotChecked"));
        // Corrupted CRCs (header, summary, body) are refused.
        for flip in [0x10usize, 0x55, 0x200] {
            let mut bad_crc = ie1_save(b"YEEF", 0, 0, 0x5400);
            bad_crc[flip] ^= 1;
            assert_eq!(code_of(&view(&bad_crc, None).unwrap_err()).as_deref(), Some("saveEdit.badChecksum"));
        }
        // Existing bytes > 1 at 0x9CA/0x9CB or body too short to cover 0x9CB: shown read-only, refused on edit.
        let mut bad_val = ie1_save(b"YEEF", 2, 0, 0x5400);
        let v_bv = view(&bad_val, None).unwrap();
        assert!(v_bv.ie1_settings.is_none() && !v_bv.editable);
        assert!(apply(&mut bad_val, &Edit { sound: Some(1), ..Default::default() }, None).is_err());

        let mut short_body = ie1_save(b"YEEF", 0, 0, 0x400);
        let v_sb = view(&short_body, None).unwrap();
        assert!(v_sb.ie1_settings.is_none() && !v_sb.editable);
        assert!(apply(&mut short_body, &Edit { sound: Some(1), ..Default::default() }, None).is_err());
    }

    #[test]
    fn ie1_file_backup_and_permanent_mark() {
        let root = std::env::temp_dir().join(format!("ie-save-edit-ie1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (saves, backups) = (root.join("saves"), root.join("backups"));
        std::fs::create_dir_all(&saves).unwrap();
        let orig = ie1_save(b"YEEP", 0, 0, 0x5400);
        std::fs::write(saves.join("mark-1.sav"), &orig).unwrap();
        let none = root.join("no-cartridge.nds");

        // No-op edit: no backup, no mark.
        assert_eq!(write(&saves, &backups, "mark-1.sav", &none, &Edit { sound: Some(0), ..Default::default() }).unwrap(), None);
        assert_eq!(read(&saves, "mark-1.sav", &none).unwrap().marks, Marks::default());

        // Real edit: automatic backup before writing + permanent modified mark.
        let copy = write(&saves, &backups, "mark-1.sav", &none, &Edit { sound: Some(1), b_button: Some(1), ..Default::default() }).unwrap().unwrap();
        assert_eq!(std::fs::read(backups.join(&copy)).unwrap(), orig);
        let after = read(&saves, "mark-1.sav", &none).unwrap();
        assert_eq!(after.ie1_settings, Some(Ie1Settings { sound: 1, b_button: 1 }));
        assert_eq!(after.marks, Marks { modified: true, imported: false });

        // Restoring the pre-edit backup restores the save bytes while keeping the permanent modified mark (decision 0011).
        crate::backups::restore(&backups, &saves, &copy).unwrap();
        let restored = read(&saves, "mark-1.sav", &none).unwrap();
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

    /// With a real cartridge and save (local only): IE_ROM=... IE_SAVE=... cargo test --lib -- --ignored real
    #[test]
    #[ignore]
    fn real() {
        let (Ok(rom), Ok(sav)) = (std::env::var("IE_ROM"), std::env::var("IE_SAVE")) else { return };
        let g = Game::from_rom(&std::fs::read(rom).unwrap()).unwrap();
        let mut d = std::fs::read(sav).unwrap();
        let v = view(&d, Some(&g)).unwrap();
        println!("game {} money {} friendship {} level {} items {} players {}", v.game, v.money, v.friendship, v.team_level, v.items.len(), v.players.len());
        if v.game == "ie1" {
            println!("  ie1 settings: {:?}", v.ie1_settings);
            if let Some(s) = v.ie1_settings {
                let next = 1 - s.sound;
                apply(&mut d, &Edit { sound: Some(next), ..Default::default() }, Some(&g)).unwrap();
                assert_eq!(view(&d, Some(&g)).unwrap().ie1_settings.unwrap().sound, next);
            }
            return;
        }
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
        apply(&mut d, &Edit { money: Some(4321), levels: vec![(uid, 50)], ..Default::default() }, Some(&g)).unwrap();
        assert!(view(&d, Some(&g)).is_ok());
    }
}
