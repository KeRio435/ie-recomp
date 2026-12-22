//! The editor's Inazuma Eleven 3 page (roadmap 4.3.b, owner's rule of 2026-12-20: what IE1 and
//! IE2 have, IE3 gets): the tables the launcher reads from a European 3DS cartridge
//! (`archive_op.fa`, a Level-5 `B123` archive in the RomFS) — players (`unitbase.dat`,
//! `unitno.dat`), special techniques (`command.dat`, `command.STR`), items (`item.dat`) and
//! experience curves (`lvup_exp.dat`).
//!
//! The players can be changed: their names (full and short) in one language, and, in every
//! language, the experience curve, position, element and the girl flag. The 3DS engine's mods
//! replace a file of the archive with `include/<its archive path>` (its `docs/MODS.md`, "Level-5
//! archives"), so the editor writes whole `unitbase.dat` tables:
//! `mods/editor-<stem>/include/<lang>/<tree>/data_iz/logic/unitbase.dat`, plus `editor.json` (the
//! changes, read back here) and `mod.ini` (`game = <code>`). Unlike the DS editor's BPS patches,
//! these tables are the cartridge's own data: the mod is made on the player's computer from their
//! own cartridge and is not for sharing.
//!
//! `unitbase.dat` records (104 bytes, identical in every language but for the names; read from the
//! English, French and German Team Ogre cartridge, both trees):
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
//! The other bytes stay as the cartridge has them. The stats (`unitstat.dat`, 72 bytes a player) are
//! hidden like `item.dat`'s names and are not understood yet: not shown.

use crate::cartridge_3ds::{B123Index, RomFs3ds};
use crate::editor::{ELEMENTS, POSITIONS};
use crate::error::fail;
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
const ELEMENT_OFFSET: usize = 0x62;
/// The longest names (bytes of the game's letters; one byte is left for the NUL).
pub const NAME_MAX: usize = IE3_UNIT_NAME_LEN - 1;
pub const SHORT_MAX: usize = SHORT_LEN - 1;

/// One language's unit table after the edits: (language, game's table, edited table).
pub type EditedTable<'a> = (String, &'a [u8], Vec<u8>);

/// A player of `unitbase.dat`: its record number, its id (`unitno.dat`), names, experience curve,
/// position, element and the girl flag.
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
}

/// A special technique of `command.dat`, named from `command.STR`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Technique {
    pub id: u16,
    pub name: String,
    /// `dribble`, `block`, `shoot`, `catch` or `skill` (`editor.kinds.*`).
    pub kind: &'static str,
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
    /// The cartridge language the names were read in (`en`, `fr`, `de`, `es`, `it`).
    pub lang: String,
    /// The languages that have their own players' names (`unitbase.dat`), in the cartridge's order.
    pub langs: Vec<String>,
    /// The players as the editor mod makes them, names in `lang`.
    pub players: Vec<Player>,
    /// The game's own records of the players the mod changes (names in `lang`).
    pub game_players: Vec<Player>,
    /// Every player the mod changes (names in other languages too).
    pub changed_ids: Vec<u16>,
    pub techniques: Vec<Technique>,
    pub items: Vec<Item>,
    pub curves: Vec<Curve>,
    pub sources: Vec<String>,
    /// The players can be changed (their `unitbase.dat` was found).
    pub editable: bool,
}

/// What the mod changes in every language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Common {
    pub id: u16,
    pub curve: u8,
    pub position: String,
    pub element: String,
    pub female: bool,
}

/// What the mod changes in one language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Names {
    pub id: u16,
    pub name: String,
    pub short: String,
}

/// `editor.json`: the players the mod changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Edits {
    #[serde(default)]
    pub players: Vec<Common>,
    /// Language (`en`…) -> names changed in it.
    #[serde(default)]
    pub names: BTreeMap<String, Vec<Names>>,
}

impl Edits {
    /// The players changed, in any language.
    pub fn ids(&self) -> BTreeSet<u16> {
        self.players.iter().map(|c| c.id).chain(self.names.values().flatten().map(|n| n.id)).collect()
    }
}

/// The players' tables of a cartridge: `unitbase.dat` of every language of its tree.
#[derive(Debug, Clone)]
pub struct Units {
    /// `inazuma3_ogre` or `inazuma3`.
    pub tree: &'static str,
    /// (language, `unitbase.dat`), in `ie3_lang_order` order.
    pub copies: Vec<(String, Vec<u8>)>,
    /// `unitno.dat` (each record's player id).
    pub uids: Vec<u8>,
    /// The curves of `lvup_exp.dat` that have values.
    pub curve_ids: Vec<u8>,
}

/// The archive path of a language's table.
pub fn table_path(lang: &str, tree: &str, name: &str) -> String {
    format!("{lang}/{tree}/data_iz/logic/{name}")
}

/// The editor's mod for a version: `editor-<stem>` (`editor-ie3ogre`…), one per cartridge.
pub fn mod_id(v: &crate::cartridge::Version) -> String {
    format!("editor-{}", v.stem)
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn record(table: &[u8], id: u16) -> Option<&[u8]> {
    table.get(id as usize * IE3_UNIT_RECORD..(id as usize + 1) * IE3_UNIT_RECORD)
}

/// A player as a `unitbase.dat` record has it.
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
    }
}

fn bad(what: &str, value: impl std::fmt::Display) -> String {
    fail("editor.badValue").with("what", what).with("value", value).into()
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
    let mut put = |at: usize, len: usize, b: Vec<u8>| {
        rec[at..at + len].fill(0);
        rec[at..at + b.len()].copy_from_slice(&b);
    };
    if let Some(b) = name {
        put(0, IE3_UNIT_NAME_LEN, b);
    }
    if let Some(b) = short {
        put(SHORT_OFFSET, SHORT_LEN, b);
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

impl Units {
    /// Reads the players' tables of an opened IE3 RomFS (the cartridge's own tree first).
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
            let copies: Vec<(String, Vec<u8>)> = ie3_lang_order(None)
                .into_iter()
                .filter_map(|lang| read_b123_table(b123, romfs, &table_path(lang, tree, "unitbase.dat")).map(|t| (lang.to_string(), t)))
                .collect();
            let Some((first, _)) = copies.first() else { continue };
            let uids = read_b123_table(b123, romfs, &table_path(first, tree, "unitno.dat")).unwrap_or_default();
            return Some(Units { tree, copies, uids, curve_ids });
        }
        None
    }

    /// The copy of a language, or of the first language in `ie3_lang_order(lang)` that has one.
    fn copy(&self, lang: Option<&str>) -> Option<&(String, Vec<u8>)> {
        ie3_lang_order(lang).into_iter().find_map(|l| self.copies.iter().find(|(c, _)| c == l))
    }

    fn uid(&self, id: u16) -> u16 {
        self.uids.get(id as usize * 2..id as usize * 2 + 2).map(|b| u16_at(b, 0)).unwrap_or(0)
    }

    /// The player `id` as `table` has it.
    fn player(&self, table: &[u8], id: u16) -> Option<Player> {
        record(table, id).map(|r| player_of(r, id, self.uid(id)))
    }

    /// The tables with the edits: (language, game's table, edited table), every language.
    pub fn apply(&self, edits: &Edits) -> Result<Vec<EditedTable<'_>>, String> {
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
            out.push((lang.clone(), table.as_slice(), now));
        }
        Ok(out)
    }

    /// The edits that make the players `sent` (names in `lang`), over `before`: the changes in
    /// every language and those of `lang` are replaced by what differs from the game in `sent`
    /// (the editor sends every player the mod changes), the names of the other languages are kept.
    pub fn edits_from(&self, before: &Edits, lang: &str, sent: &[Player]) -> Result<Edits, String> {
        let Some((lang, table)) = self.copy(Some(lang)) else { return Err(fail("editor.ie3Tables").into()) };
        let mut edits = before.clone();
        edits.players.clear();
        edits.names.remove(lang);
        let mut names = Vec::new();
        let mut seen = BTreeSet::new();
        for p in sent {
            if !seen.insert(p.id) {
                continue;
            }
            let Some(game) = self.player(table, p.id) else { return Err(bad("player", p.id)) };
            if (p.curve, &p.position, &p.element, p.female) != (game.curve, &game.position, &game.element, game.female) {
                edits.players.push(Common { id: p.id, curve: p.curve, position: p.position.clone(), element: p.element.clone(), female: p.female });
            }
            if (&p.name, &p.short) != (&game.name, &game.short) {
                names.push(Names { id: p.id, name: p.name.trim().to_string(), short: p.short.trim().to_string() });
            }
        }
        if !names.is_empty() {
            edits.names.insert(lang.clone(), names);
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

/// Reads the editor's tables from an opened IE3 RomFS, the players with `edits`, names in `lang`
/// when the cartridge has it (else English, then the others). None when neither players nor
/// techniques are found.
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
    let mut langs_found = Vec::new();
    if let Some(u) = Units::read(&b123, romfs) {
        let (ulang, game) = u.copy(lang).expect("Units has a copy");
        let tables = u.apply(edits)?;
        let now = &tables.iter().find(|(l, _, _)| l == ulang).expect("every copy").2;
        used_lang = Some(ulang.clone());
        langs_found = u.copies.iter().map(|(l, _)| l.clone()).collect();
        let changed: BTreeSet<u16> = edits.players.iter().map(|c| c.id).chain(edits.names.get(ulang).into_iter().flatten().map(|n| n.id)).collect();
        let mut seen = BTreeSet::new();
        for id in 0..(now.len() / IE3_UNIT_RECORD).min(u.uids.len() / 2) {
            let id = id as u16;
            let p = u.player(now, id).expect("in range");
            if p.uid == 0 || p.name.trim().is_empty() || !seen.insert(p.uid) {
                continue;
            }
            if let Some(c) = curves.iter_mut().find(|c| c.id == p.curve) {
                c.players += 1;
            }
            if changed.contains(&id) {
                game_players.push(u.player(game, id).expect("in range"));
            }
            players.push(p);
        }
        sources.push(table_path(ulang, u.tree, "unitbase.dat"));
        sources.push(table_path(ulang, u.tree, "unitno.dat"));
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

    let mut techniques = Vec::new();
    if let (Some((cmd_path, cmd)), Some((str_path, strs))) = (first("command.dat"), first("command.STR")) {
        for id in 1..(cmd.len() / IE3_COMMAND_RECORD).min(u16::MAX as usize) {
            let rec = &cmd[id * IE3_COMMAND_RECORD..(id + 1) * IE3_COMMAND_RECORD];
            let Some(&(_, kind)) = IE3_TECH_KINDS.iter().find(|(k, _)| *k == rec[0]) else { continue };
            let at = u16_at(rec, IE3_COMMAND_NAME_IDX_OFFSET) as usize * IE3_COMMAND_STR_RECORD;
            let Some(raw) = strs.get(at..at + IE3_COMMAND_STR_RECORD) else { continue };
            let name = from_eu_text(raw);
            if !name.trim().is_empty() {
                techniques.push(Technique { id: id as u16, name, kind });
            }
        }
        sources.push(cmd_path);
        sources.push(str_path);
    }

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
    let lang = used_lang.or_else(|| sources.iter().find(|s| s.matches('/').count() > 3).and_then(|s| s.split('/').next().map(str::to_string)));
    let editable = !players.is_empty();
    Ok(Some(Data {
        game: "ie3",
        lang: lang.unwrap_or_default(),
        langs: langs_found,
        players,
        game_players,
        changed_ids: edits.ids().into_iter().collect(),
        techniques,
        items,
        curves,
        sources,
        editable,
    }))
}

/// `editor.json` of the editor's mod folder (none: no change).
pub fn read_edits(dir: &Path) -> Edits {
    std::fs::read(dir.join("editor.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes the editor's mod in `dir` for the cartridge `code`: the edited `unitbase.dat` of every
/// language it changes (the others are removed), `editor.json` and `mod.ini`. Returns how many
/// players it changes (0: nothing left to load; the caller turns the mod off).
pub fn write_mod(units: &Units, code: &str, dir: &Path, edits: &Edits) -> Result<usize, String> {
    let tables = units.apply(edits)?;
    let write = |path: &Path, bytes: &[u8]| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| String::from(fail("fs.createFailed").with("path", parent.display()).detail(e)))?;
        }
        std::fs::write(path, bytes).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))
    };
    let mut changed = BTreeSet::new();
    for (lang, game, now) in &tables {
        let path = dir.join("include").join(table_path(lang, units.tree, "unitbase.dat"));
        if *game == now.as_slice() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        for (id, (a, b)) in game.chunks_exact(IE3_UNIT_RECORD).zip(now.chunks_exact(IE3_UNIT_RECORD)).enumerate() {
            if a != b {
                changed.insert(id);
            }
        }
        write(&path, now)?;
    }
    // Only the changes that still change a table are kept (a name typed back as the game's is not).
    let mut kept = edits.clone();
    kept.players.retain(|c| changed.contains(&(c.id as usize)));
    for names in kept.names.values_mut() {
        names.retain(|n| changed.contains(&(n.id as usize)));
    }
    kept.names.retain(|_, v| !v.is_empty());
    let count = changed.len();
    write(
        &dir.join("mod.ini"),
        format!("[mod]\nname = Editor\nversion = 1\nauthor = \ngame = {code}\ndescription = Players changed in the launcher's editor: {count}. Made from your own cartridge: not for sharing.\n").as_bytes(),
    )?;
    let json = serde_json::to_vec_pretty(&kept).map_err(|e| String::from(fail("fs.writeFailed").with("path", dir.display()).detail(e)))?;
    write(&dir.join("editor.json"), &json)?;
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
        assert_eq!(p, Player { id: 1, uid: 7, name: "Mark Evans".into(), short: "Mark".into(), curve: 2, position: "GK".into(), element: "earth".into(), female: false });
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
        assert_eq!(edits.players, [Common { id: 1, curve: 3, position: "GK".into(), element: "earth".into(), female: false }]);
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
        assert_eq!(d.techniques, vec![Technique { id: 1, name: "Main Celeste".into(), kind: "catch" }]);
        assert_eq!(d.items, vec![Item { id: 2, name: "Rice Ball".into() }], "an item record without a name is not listed");
        assert_eq!(d.curves.iter().map(|c| (c.id, c.players, c.xp[0], c.xp.len())).collect::<Vec<_>>(), [(2, 2, 20, LEVELS), (3, 0, 30, LEVELS)]);
        assert_eq!(d.lang, "en", "the players' names come from the English tables (no French copy)");
        assert_eq!(d.langs, ["en", "de"]);
        assert!(d.sources.contains(&"fr/inazuma3_ogre/data_iz/logic/command.STR".to_string()));
        assert!(d.editable && d.game_players.is_empty() && d.changed_ids.is_empty());

        // With the mod's changes: the players as changed, the game's records beside them.
        let edits = Edits {
            players: vec![Common { id: 2, curve: 3, position: "MF".into(), element: "wind".into(), female: true }],
            names: BTreeMap::from([("de".to_string(), vec![Names { id: 1, name: "Mark Evans".into(), short: "Marki".into() }])]),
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
            for (l, game, now) in &u.apply(&edits).unwrap() {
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
