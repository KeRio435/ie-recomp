//! The editor's Inazuma Eleven 3 browser (roadmap 4.3.b, owner's rule of 2026-12-20: what IE1 and
//! IE2 have, IE3 gets): the tables the launcher already reads from a European 3DS cartridge
//! (`archive_op.fa`, a Level-5 `B123` archive in the RomFS), shown read only — players
//! (`unitbase.dat`, `unitno.dat`), special techniques (`command.dat`, `command.STR`), items
//! (`item.dat`) and experience curves (`lvup_exp.dat`).
//!
//! Read only on purpose: the 3DS engine's mod loader replaces files inside `ARC0` archives
//! (`include/`), and IE3's archive is `B123`, so an edited table could not reach the game yet.

use crate::cartridge_3ds::{B123Index, RomFs3ds};
use crate::save_edit::{
    ie3_item_name, ie3_lang_order, ie3_tree_order, read_b123_table, IE3_COMMAND_NAME_IDX_OFFSET, IE3_COMMAND_RECORD,
    IE3_COMMAND_STR_RECORD, IE3_ITEM_RECORD, IE3_TECH_KINDS, IE3_UNIT_CURVE_OFFSET, IE3_UNIT_NAME_LEN, IE3_UNIT_RECORD,
    ITEM_COUNT, LEVELS,
};
use crate::saves::from_eu_text;
use serde::Serialize;
use std::io::{Read, Seek};

/// A player of `unitbase.dat`: its record number, its id (`unitno.dat`), name and experience curve.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Player {
    pub id: u16,
    pub uid: u16,
    pub name: String,
    /// The `lvup_exp.dat` curve it levels up with (0: none).
    pub curve: u8,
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
    /// How many players use it.
    pub players: u32,
}

/// What the browser shows, and where each table was read (`<lang>/<tree>/data_iz/logic/…`).
#[derive(Debug, Clone, Serialize)]
pub struct Data {
    pub game: &'static str,
    /// The cartridge language the names were read in (`en`, `fr`, `de`, `es`, `it`).
    pub lang: String,
    pub players: Vec<Player>,
    pub techniques: Vec<Technique>,
    pub items: Vec<Item>,
    pub curves: Vec<Curve>,
    pub sources: Vec<String>,
    /// Always false for now: see the module's note.
    pub editable: bool,
}

/// Reads the browser's tables from an opened IE3 RomFS, names in `lang` when the cartridge has it
/// (else English, then the others). None when neither players nor techniques are found.
pub fn read<R: Read + Seek>(romfs: &mut RomFs3ds<R>, lang: Option<&str>) -> Option<Data> {
    let b123 = B123Index::open(romfs).ok()??;
    let trees = ie3_tree_order(romfs.product_code());
    let langs = ie3_lang_order(lang);
    let mut sources = Vec::new();
    let mut found = |path: String| sources.push(path);
    let u16_at = |d: &[u8], at: usize| u16::from_le_bytes([d[at], d[at + 1]]);

    let mut curves: Vec<Curve> = Vec::new();
    for tree in trees {
        let path = format!("{tree}/data_iz/logic/lvup_exp.dat");
        if let Some(lvup) = read_b123_table(&b123, romfs, &path) {
            curves = lvup
                .chunks_exact(4 * LEVELS)
                .enumerate()
                .filter_map(|(i, c)| {
                    let xp: Vec<u32> = c.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
                    (i > 0 && i <= u8::MAX as usize && xp.iter().any(|&x| x > 0)).then(|| Curve { id: i as u8, xp, players: 0 })
                })
                .collect();
            found(path);
            break;
        }
    }

    // Each table in the first language (then tree) that has it: the language that names things.
    let mut first = |name: &str| -> Option<(String, Vec<u8>)> {
        langs.iter().find_map(|lang| {
            trees.iter().find_map(|tree| {
                let path = format!("{lang}/{tree}/data_iz/logic/{name}");
                read_b123_table(&b123, romfs, &path).map(|d| (path, d))
            })
        })
    };

    let mut players = Vec::new();
    let mut used_lang = None;
    if let (Some((ub_path, ub)), Some((no_path, no))) = (first("unitbase.dat"), first("unitno.dat")) {
        used_lang = ub_path.split('/').next().map(str::to_string);
        let mut seen = std::collections::HashSet::new();
        for id in 0..(ub.len() / IE3_UNIT_RECORD).min(no.len() / 2) {
            let uid = u16_at(&no, id * 2);
            let rec = &ub[id * IE3_UNIT_RECORD..(id + 1) * IE3_UNIT_RECORD];
            let name = from_eu_text(&rec[..IE3_UNIT_NAME_LEN]);
            if uid == 0 || name.trim().is_empty() || !seen.insert(uid) {
                continue;
            }
            let curve = rec[IE3_UNIT_CURVE_OFFSET];
            if let Some(c) = curves.iter_mut().find(|c| c.id == curve) {
                c.players += 1;
            }
            players.push(Player { id: id as u16, uid, name, curve });
        }
        found(ub_path);
        found(no_path);
    }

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
        found(cmd_path);
        found(str_path);
    }

    let mut items = Vec::new();
    if let Some((path, raw)) = first("item.dat") {
        for (id, rec) in raw.chunks_exact(IE3_ITEM_RECORD).enumerate().take(ITEM_COUNT).skip(1) {
            let name = ie3_item_name(rec);
            if !name.trim().is_empty() {
                items.push(Item { id: id as u16, name });
            }
        }
        found(path);
    }

    if players.is_empty() && techniques.is_empty() {
        return None;
    }
    let lang = used_lang.or_else(|| sources.iter().find(|s| s.matches('/').count() > 3).and_then(|s| s.split('/').next().map(str::to_string)));
    Some(Data { game: "ie3", lang: lang.unwrap_or_default(), players, techniques, items, curves, sources, editable: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cartridge_3ds::tests::{synthetic_3ds_with_romfs, synthetic_b123};

    fn put16(d: &mut [u8], at: usize, v: u16) {
        d[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    /// The browser reads every table of a synthetic IE3 cartridge (no game data), in the asked
    /// language when it is there, counts each curve's players and lists where it read.
    #[test]
    fn reads_players_techniques_items_and_curves() {
        let mut lvup = vec![0u8; 3 * LEVELS * 4];
        for lv in 0..LEVELS {
            lvup[(2 * LEVELS + lv) * 4..(2 * LEVELS + lv) * 4 + 4].copy_from_slice(&(((lv + 1) * 10) as u32).to_le_bytes());
        }
        let mut ub = vec![0u8; 3 * IE3_UNIT_RECORD];
        ub[IE3_UNIT_RECORD..IE3_UNIT_RECORD + 10].copy_from_slice(b"Mark Evans");
        ub[IE3_UNIT_RECORD + IE3_UNIT_CURVE_OFFSET] = 2;
        ub[2 * IE3_UNIT_RECORD..2 * IE3_UNIT_RECORD + 4].copy_from_slice(b"Gro{");
        ub[2 * IE3_UNIT_RECORD + IE3_UNIT_CURVE_OFFSET] = 2;
        let mut no = vec![0u8; 6];
        put16(&mut no, 2, 7);
        put16(&mut no, 4, 9);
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
        let b123 = synthetic_b123(&[
            ("inazuma3_ogre/data_iz/logic/lvup_exp.dat", &lvup),
            ("en/inazuma3_ogre/data_iz/logic/unitbase.dat", &ub),
            ("en/inazuma3_ogre/data_iz/logic/unitno.dat", &no),
            ("en/inazuma3_ogre/data_iz/logic/command.dat", &cmd),
            ("en/inazuma3_ogre/data_iz/logic/command.STR", &strs_en),
            ("en/inazuma3_ogre/data_iz/logic/item.dat", &item),
            ("fr/inazuma3_ogre/data_iz/logic/command.dat", &cmd),
            ("fr/inazuma3_ogre/data_iz/logic/command.STR", &strs_fr),
        ]);
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &b123)]);

        let d = read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("fr")).unwrap();
        assert_eq!(d.players, vec![Player { id: 1, uid: 7, name: "Mark Evans".into(), curve: 2 }, Player { id: 2, uid: 9, name: "Groß".into(), curve: 2 }]);
        assert_eq!(d.techniques, vec![Technique { id: 1, name: "Main Celeste".into(), kind: "catch" }]);
        assert_eq!(d.items, vec![Item { id: 2, name: "Rice Ball".into() }], "an item record without a name is not listed");
        assert_eq!(d.curves.len(), 1);
        assert_eq!((d.curves[0].id, d.curves[0].players, d.curves[0].xp[0], d.curves[0].xp.len()), (2, 2, 10, LEVELS));
        assert_eq!(d.lang, "en", "the players' names come from the English tables, the only ones");
        assert!(d.sources.contains(&"fr/inazuma3_ogre/data_iz/logic/command.STR".to_string()));
        assert!(!d.editable);

        let d = read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("ja")).unwrap();
        assert_eq!(d.techniques[0].name, "God Hand", "a language the cartridge lacks falls back to English");

        let empty = synthetic_b123(&[("en/inazuma3_ogre/other.bin", b"noop")]);
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &empty)]);
        assert!(read(&mut RomFs3ds::from_bytes(&img).unwrap(), Some("en")).is_none());
    }

    /// Live read against a local IE3 dump (never in the repository):
    ///   IE3_ROM=... cargo test --lib editor_3ds::tests::real_ie3 -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie3() {
        let Ok(rom) = std::env::var("IE3_ROM") else { return };
        for lang in ["en", "fr", "de"] {
            let d = read(&mut RomFs3ds::open(std::path::Path::new(&rom)).unwrap(), Some(lang)).unwrap();
            println!(
                "{lang}: {} players, {} techniques, {} items, {} curves; read in {}; {:?}",
                d.players.len(),
                d.techniques.len(),
                d.items.len(),
                d.curves.len(),
                d.lang,
                d.sources
            );
            assert!(d.players.len() > 100 && d.techniques.len() > 50 && d.items.len() > 50 && !d.curves.is_empty());
        }
    }
}
