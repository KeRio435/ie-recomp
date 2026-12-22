//! The randomizer of Inazuma Eleven 3 (roadmap 7.6 and 4.3, Mods › Randomizer): a seed and four
//! options make a data mod (`mods/randomizer-<stem>-<seed>/`) from the player's own 3DS cartridge.
//!
//! A port of `randomize` of the 3DS engine's `tools/ie3_data.py` (its `docs/IE3-DATA.md`), so that
//! players need no Python: for the same cartridge, seed and options it writes the same tables, byte
//! for byte. A seed that is a whole number (`42`) seeds Python's `random.Random(42)`, as the tool's
//! `--seed 42`; any other text seeds `random.Random("text")`. The numbers are drawn as Python draws
//! them (`randomizer::PyRandom`: `choice`, `uniform`, `round` half to even).
//!
//! What changes (the tool's rules): players keep their names and positions; each one-player special
//! technique is swapped for another of the same kind (a keeper keeps catches) with no repeat, at the
//! same learning level; elements are drawn again; FP, TP and the seven stats move by −20 % to +25 %
//! (level 1 and level 99 together); techniques' power by −15 % to +20 %.
//!
//! One difference, checked against the cartridge: power is the byte at `command.dat` 0x06 (at most
//! 150 in the game); 0x07 is another field, not zero on 40 techniques (34 to 38 on the five « … Plus »
//! skills, one each), kept here. The tool of 2026-12-22 still reads both bytes as one number, so its
//! mod differs on those 40 techniques until it is fixed the same way.
//!
//! The mod holds whole tables of the player's cartridge (`include/<lang>/<tree>/data_iz/logic/…`,
//! as the editor's): it is for their computer, not for sharing. The spoiler (what changed) goes to
//! `randomizer/<mod id>.spoiler.txt`, out of the mod, read only when the player asks.

use crate::editor_3ds::{
    copy_lang, stat_byte, stat_raw, table_path, u16_at, write_file, Edited, Units, CMD_ELEMENT, CMD_PARTNERS, CMD_POWER, ELEMENT_OFFSET, STAT_PAIRS, STAT_RECORD, STAT_TECHS,
};
use crate::error::fail;
use crate::randomizer::{self, clean_seed, Changed, Generated, PyRandom};
use crate::save_edit::{IE3_COMMAND_NAME_IDX_OFFSET, IE3_COMMAND_RECORD, IE3_COMMAND_STR_RECORD, IE3_UNIT_RECORD};
use crate::saves::from_eu_text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

const POSITION_OFFSET: usize = 0x5D;
const ELEMENTS: [&str; 4] = ["wind", "wood", "fire", "earth"];
const POSITIONS: [(u8, &str); 4] = [(2, "GK"), (4, "DF"), (6, "MF"), (8, "FW")];

/// The tool's options (`--no-elements`, `--no-techniques`, `--no-stats`, `--no-power`): all on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Options {
    pub elements: bool,
    pub techniques: bool,
    pub stats: bool,
    pub power: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { elements: true, techniques: true, stats: true, power: true }
    }
}

impl Options {
    fn named(&self) -> [(&'static str, bool); 4] {
        [("elements", self.elements), ("techniques", self.techniques), ("stats", self.stats), ("power", self.power)]
    }

    /// "seed 42, default options" or "seed 42, no elements, no power".
    pub fn summary(&self, seed: &str) -> String {
        let off: Vec<String> = self.named().iter().filter(|(_, on)| !on).map(|(k, _)| format!("no {k}")).collect();
        if off.is_empty() {
            format!("seed {seed}, default options")
        } else {
            format!("seed {seed}, {}", off.join(", "))
        }
    }
}

/// Python's `int(seed)` when the seed is a whole number (sign and digits), else None.
fn whole_number(seed: &str) -> Option<u128> {
    let digits = seed.strip_prefix(['+', '-']).unwrap_or(seed);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The generator the tool uses for a seed: `random.Random(int(seed))` for a whole number (Python
/// seeds with its absolute value), `random.Random(seed)` for any other text.
pub fn rng(seed: &str) -> PyRandom {
    match whole_number(seed) {
        Some(n) => PyRandom::from_int(n),
        None => PyRandom::new(seed),
    }
}

/// What the tool's `randomize` gives for one player.
#[derive(Debug, Default, Clone, PartialEq)]
struct PlayerEdit {
    id: u16,
    element: Option<u8>,
    techniques: Option<[u16; 4]>,
    /// (unitstat.dat offset, value).
    stats: Vec<(usize, u8)>,
}

/// What the tool's `randomize` gives for one technique.
#[derive(Debug, Default, Clone, PartialEq)]
struct TechEdit {
    id: u16,
    element: Option<u8>,
    /// `command.dat` 0x06, one byte (0x07 is another field, kept).
    power: Option<u8>,
}

/// The changes of a seed, and the spoiler's lines.
#[derive(Debug, Default)]
pub struct Run {
    players: Vec<PlayerEdit>,
    techniques: Vec<TechEdit>,
    pub spoiler: Vec<String>,
}

/// Python's `round(x)`: half to even.
fn py_round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// The tool's `randomize` on the tables of the base language (English if the cartridge has it,
/// else the first of `ie3_lang_order`): the same draws, in the same order.
pub fn randomize(units: &Units, seed: &str, opt: &Options) -> Result<Run, String> {
    let Some((lang, unit)) = copy_lang(&units.copies, Some("en")) else { return Err(fail("editor.ie3Tables").into()) };
    let stat: &[u8] = units.stats.iter().find(|(l, _)| l == lang).map(|(_, t)| t.as_slice()).unwrap_or_default();
    let cmd: &[u8] = units.commands.iter().find(|(l, _)| l == lang).map(|(_, t)| t.as_slice()).unwrap_or_default();
    let strs: &[u8] = units.strs.iter().find(|(l, _)| l == lang).map(|(_, t)| t.as_slice()).unwrap_or_default();
    let mut r = rng(seed);

    // The tool's `solo`: special techniques with a name, played alone, in record order.
    let name_at = |rec: &[u8]| -> Option<usize> {
        let at = u16_at(rec, IE3_COMMAND_NAME_IDX_OFFSET) as usize * IE3_COMMAND_STR_RECORD;
        (strs.get(at).is_some_and(|&b| b != 0)).then_some(at)
    };
    let tech_name = |id: u16| -> String {
        let Some(rec) = cmd.get(id as usize * IE3_COMMAND_RECORD..(id as usize + 1) * IE3_COMMAND_RECORD) else { return format!("#{id}") };
        name_at(rec).map(|at| from_eu_text(&strs[at..(at + IE3_COMMAND_STR_RECORD).min(strs.len())])).unwrap_or_else(|| format!("#{id}"))
    };
    let mut solo: Vec<(u16, &[u8])> = Vec::new();
    for (id, rec) in cmd.chunks_exact(IE3_COMMAND_RECORD).enumerate() {
        if (5..=9).contains(&rec[0]) && name_at(rec).is_some() && rec[CMD_PARTNERS] == 0 {
            solo.push((id as u16, rec));
        }
    }
    let mut by_kind: HashMap<u8, Vec<u16>> = HashMap::new();
    for (id, rec) in &solo {
        by_kind.entry(rec[0]).or_default().push(*id);
    }
    let kind_of: HashMap<u16, u8> = solo.iter().map(|(id, rec)| (*id, rec[0])).collect();

    let mut run = Run::default();
    run.spoiler.push("[players]".into());
    for (i, rec) in unit.chunks_exact(IE3_UNIT_RECORD).enumerate() {
        let Some(&(_, pos)) = POSITIONS.iter().find(|(p, _)| *p == rec[POSITION_OFFSET] >> 4) else { continue };
        if rec[0] == 0 {
            continue;
        }
        let st = stat.get(i * STAT_RECORD..(i + 1) * STAT_RECORD);
        let mut e = PlayerEdit { id: i as u16, ..Default::default() };
        if opt.elements {
            e.element = Some(1 + r.below(ELEMENTS.len()) as u8);
        }
        if let (true, Some(st)) = (opt.techniques, st) {
            let old: Vec<u16> = STAT_TECHS.iter().map(|&(lo, hi, _)| stat_byte(st[lo]) as u16 | (stat_byte(st[hi]) as u16) << 8).collect();
            let mut taken: HashSet<u16> = old.iter().copied().collect();
            let mut new = [0u16; 4];
            for (k, t) in old.iter().enumerate() {
                let pool: Vec<u16> = kind_of.get(t).and_then(|kind| by_kind.get(kind)).map(|v| v.iter().copied().filter(|x| !taken.contains(x)).collect()).unwrap_or_default();
                new[k] = if pool.is_empty() {
                    *t
                } else {
                    let pick = *r.choice(&pool);
                    taken.insert(pick);
                    pick
                };
            }
            e.techniques = Some(new);
        }
        if let (true, Some(st)) = (opt.stats, st) {
            for &(a, b) in &STAT_PAIRS {
                let f = r.uniform(0.8, 1.25);
                for o in [a, b] {
                    let v = stat_byte(st[o]);
                    if v > 0 {
                        e.stats.push((o, py_round(v as f64 * f).clamp(1, 255) as u8));
                    }
                }
            }
        }
        if e.element.is_some() || e.techniques.is_some() || !e.stats.is_empty() {
            let mut line = format!("{} ({pos})", from_eu_text(&rec[..28]));
            if let Some(el) = e.element {
                line += &format!(": {}", ELEMENTS[el as usize - 1]);
            }
            if let Some(ts) = e.techniques {
                let names: Vec<String> = ts.iter().filter(|&&t| t != 0).map(|&t| tech_name(t)).collect();
                line += &format!(" · {}", names.join(", "));
            }
            run.spoiler.push(line);
            run.players.push(e);
        }
    }
    if opt.power || opt.elements {
        run.spoiler.push("[techniques]".into());
        for (id, rec) in &solo {
            let mut e = TechEdit { id: *id, ..Default::default() };
            if opt.elements && (1..=4).contains(&rec[CMD_ELEMENT]) {
                e.element = Some(1 + r.below(ELEMENTS.len()) as u8);
            }
            let power = rec[CMD_POWER];
            if opt.power && power != 0 {
                e.power = Some(py_round(power as f64 * r.uniform(0.85, 1.2)).clamp(1, 0xFF) as u8);
            }
            if e.element.is_some() || e.power.is_some() {
                let mut line = tech_name(*id);
                if let Some(el) = e.element {
                    line += &format!(": {}", ELEMENTS[el as usize - 1]);
                }
                if let Some(p) = e.power {
                    line += &format!(", power {power} -> {p}");
                }
                run.spoiler.push(line);
                run.techniques.push(e);
            }
        }
    }
    Ok(run)
}

/// The tables with the run's changes, in every language that has players (as the tool's
/// `build_mod` for each language): `unitbase.dat`, `unitstat.dat` and `command.dat`.
pub fn apply<'a>(units: &'a Units, run: &Run) -> Vec<Edited<'a>> {
    let mut out = Vec::new();
    let find = |c: &'a [(String, Vec<u8>)], lang: &str| c.iter().find(|(l, _)| l == lang).map(|(_, t)| t.as_slice());
    for (lang, unit) in &units.copies {
        let mut u = unit.clone();
        for e in &run.players {
            if let (Some(el), Some(rec)) = (e.element, u.get_mut(e.id as usize * IE3_UNIT_RECORD..(e.id as usize + 1) * IE3_UNIT_RECORD)) {
                rec[ELEMENT_OFFSET] = el;
            }
        }
        out.push(Edited { file: "unitbase.dat", lang: lang.clone(), game: unit, now: u });
        if let Some(stat) = find(&units.stats, lang) {
            let mut s = stat.to_vec();
            for e in &run.players {
                let Some(rec) = s.get_mut(e.id as usize * STAT_RECORD..(e.id as usize + 1) * STAT_RECORD) else { continue };
                if let Some(ts) = e.techniques {
                    for (&(lo, hi, _), t) in STAT_TECHS.iter().zip(ts) {
                        rec[lo] = stat_raw((t & 0xFF) as u8);
                        rec[hi] = stat_raw((t >> 8) as u8);
                    }
                }
                for &(o, v) in &e.stats {
                    rec[o] = stat_raw(v);
                }
            }
            out.push(Edited { file: "unitstat.dat", lang: lang.clone(), game: stat, now: s });
        }
        if let Some(cmd) = find(&units.commands, lang) {
            let mut c = cmd.to_vec();
            for e in &run.techniques {
                let Some(rec) = c.get_mut(e.id as usize * IE3_COMMAND_RECORD..(e.id as usize + 1) * IE3_COMMAND_RECORD) else { continue };
                if let Some(el) = e.element {
                    rec[CMD_ELEMENT] = el;
                }
                if let Some(p) = e.power {
                    rec[CMD_POWER] = p;
                }
            }
            out.push(Edited { file: "command.dat", lang: lang.clone(), game: cmd, now: c });
        }
    }
    out
}

/// `randomizer.json` of an IE3 randomizer mod (read back by `randomizer::manifest_of`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Manifest {
    pub tool: String,
    pub version: u32,
    pub seed: String,
    pub options: Options,
    pub game: String,
    pub changed: Changed,
}

/// Writes the mod (`mod.ini`, `randomizer.json`, the tables that change) in `dir` for the
/// cartridge `code`; returns what changed.
pub fn write_mod(units: &Units, run: &Run, dir: &Path, code: &str, seed: &str, opt: &Options) -> Result<Changed, String> {
    let include = dir.join("include");
    if include.exists() {
        std::fs::remove_dir_all(&include).map_err(|e| String::from(fail("fs.writeFailed").with("path", include.display()).detail(e)))?;
    }
    let (mut players, mut techniques) = (BTreeSet::new(), BTreeSet::new());
    for e in apply(units, run) {
        if e.game == e.now.as_slice() {
            continue;
        }
        let size = match e.file {
            "unitbase.dat" => IE3_UNIT_RECORD,
            "unitstat.dat" => STAT_RECORD,
            _ => IE3_COMMAND_RECORD,
        };
        let ids = e.game.chunks_exact(size).zip(e.now.chunks_exact(size)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i);
        if e.file == "command.dat" { techniques.extend(ids) } else { players.extend(ids) }
        write_file(&include.join(table_path(&e.lang, units.tree, e.file)), &e.now)?;
    }
    let n = |x: usize| (x > 0).then_some(x);
    let changed = Changed { players: n(players.len()), techniques: n(techniques.len()), ..Default::default() };
    write_file(
        &dir.join("mod.ini"),
        format!(
            "[mod]\nname = Randomizer {seed}\nversion = {}.0\nauthor = ie_randomizer\ndescription = Randomizer: {}. Made from your own cartridge: not for sharing.\ngame = {code}\n",
            randomizer::VERSION,
            opt.summary(seed)
        )
        .as_bytes(),
    )?;
    let manifest = Manifest { tool: "ie_randomizer".into(), version: randomizer::VERSION, seed: seed.to_string(), options: *opt, game: code.to_string(), changed: changed.clone() };
    let mut json = serde_json::to_vec_pretty(&manifest).map_err(|e| String::from(fail("fs.writeFailed").with("path", dir.display()).detail(e)))?;
    json.push(b'\n');
    write_file(&dir.join("randomizer.json"), &json)?;
    Ok(changed)
}

/// Makes the mod for the IE3 version `v` from its cartridge's tables, installs it in `mods/`, turns
/// it on and turns off the version's other randomizer mods (two would fight over the same tables).
pub fn generate(units: &Units, root: &Path, v: &crate::cartridge::Version, seed: &str, opt: &Options) -> Result<Generated, String> {
    let seed = clean_seed(seed)?;
    let id = randomizer::mod_id_for(v.stem, &seed);
    let dir = root.join("mods").join(&id);
    let run = randomize(units, &seed, opt)?;
    let changed = write_mod(units, &run, &dir, v.code, &seed, opt)?;
    let spoiler = format!("IE3 randomizer v{}, {}, {}\n{}\n", randomizer::VERSION, v.code, opt.summary(&seed), run.spoiler.join("\n"));
    write_file(&randomizer::spoiler_path(root, &id), spoiler.as_bytes())?;
    for m in crate::mods::list_for(root, v) {
        if m.enabled && m.id != id && randomizer::manifest_of(&root.join("mods").join(&m.id)).is_some() {
            crate::mods::set_enabled_for(root, v, &m.id, false)?;
        }
    }
    crate::mods::set_enabled_for(root, v, &id, true)?;
    Ok(Generated { id, name: format!("Randomizer {seed}"), seed, changed })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic IE3 cartridge's tables (no game data), drawn from a little generator so that the
    /// tool can be fed the same bytes: 40 players, 64 techniques, English and French.
    pub(crate) fn synthetic_units() -> Units {
        let mut x: u32 = 12345;
        let mut next = move || {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (x >> 16) & 0x7FFF
        };
        let (players, techs) = (40usize, 64usize);
        let mut unit = vec![0u8; players * IE3_UNIT_RECORD];
        let mut stat = vec![0u8; players * STAT_RECORD];
        for i in 0..players {
            let r = &mut unit[i * IE3_UNIT_RECORD..(i + 1) * IE3_UNIT_RECORD];
            if i % 7 != 3 {
                let name = format!("Player {i}");
                r[..name.len()].copy_from_slice(name.as_bytes());
            }
            r[POSITION_OFFSET] = [0x20u8, 0x40, 0x60, 0x80, 0x00, 0x63][i % 6];
            r[ELEMENT_OFFSET] = (i % 5) as u8;
            r[0x4C] = 1 + (i % 3) as u8;
            let s = &mut stat[i * STAT_RECORD..(i + 1) * STAT_RECORD];
            for b in s.iter_mut() {
                *b = stat_raw(0);
            }
            for &(a, b) in &STAT_PAIRS {
                s[a] = stat_raw((next() % 60) as u8);
                s[b] = stat_raw((60 + next() % 196) as u8);
            }
            for &(lo, hi, lv) in &STAT_TECHS {
                let id = if next() % 5 == 0 { 0 } else { (next() % techs as u32) as u16 };
                s[lo] = stat_raw((id & 0xFF) as u8);
                s[hi] = stat_raw((id >> 8) as u8);
                s[lv] = stat_raw(if id == 0 { 0 } else { [1u8, 5, 12, 30, 100][(next() % 5) as usize] });
            }
        }
        let mut cmd = vec![0u8; techs * IE3_COMMAND_RECORD];
        let mut strs = vec![0u8; (techs + 1) * IE3_COMMAND_STR_RECORD];
        for i in 0..techs {
            let r = &mut cmd[i * IE3_COMMAND_RECORD..(i + 1) * IE3_COMMAND_RECORD];
            r[0] = [5u8, 6, 7, 8, 9, 3][i % 6];
            r[CMD_ELEMENT] = (i % 5) as u8;
            r[CMD_PARTNERS] = if i % 11 == 4 { 1 } else { 0 };
            let power = if i % 13 == 6 { 0 } else { 10 + next() % 90 } as u16;
            r[CMD_POWER..CMD_POWER + 2].copy_from_slice(&power.to_le_bytes());
            r[4..6].copy_from_slice(&(5 + i as u16).to_le_bytes());
            let idx = if i % 17 == 9 { techs as u16 } else { i as u16 }; // record `techs` of command.STR is empty
            r[0x18..0x1A].copy_from_slice(&idx.to_le_bytes());
            if idx as usize == i {
                let name = format!("Tech {i}");
                strs[i * 32..i * 32 + name.len()].copy_from_slice(name.as_bytes());
            }
        }
        let two = |t: &Vec<u8>| vec![("en".to_string(), t.clone()), ("fr".to_string(), t.clone())];
        Units { tree: "inazuma3_ogre", copies: two(&unit), stats: two(&stat), commands: two(&cmd), strs: two(&strs), uids: vec![0; 2 * players], ..Default::default() }
    }

    fn digest(units: &Units, seed: &str, opt: &Options) -> Vec<(String, String, u32)> {
        let run = randomize(units, seed, opt).unwrap();
        apply(units, &run).into_iter().filter(|e| e.game != e.now.as_slice()).map(|e| (e.lang, e.file.to_string(), crc32fast::hash(&e.now))).collect()
    }

    /// The same tables as the engine's `ie3_data.py randomize` on the same synthetic tables: CRC-32
    /// of each table the tool writes, filled from Python (`tools/ie3_data.py` of the 3DS engine,
    /// `randomize` then `build_mod` on these bytes); kept as literals so the test needs no Python.
    #[test]
    fn same_tables_as_the_python_tool() {
        let u = synthetic_units();
        for (seed, opt, want) in PYTHON_DIGESTS {
            let got = digest(&u, seed, opt);
            let got: Vec<(&str, &str, u32)> = got.iter().map(|(l, f, c)| (l.as_str(), f.as_str(), *c)).collect();
            assert_eq!(got, want.to_vec(), "seed {seed} {opt:?}");
        }
    }

    const ALL: Options = Options { elements: true, techniques: true, stats: true, power: true };
    const NO_STATS: Options = Options { elements: true, techniques: true, stats: false, power: true };
    const ONLY_TECHS: Options = Options { elements: false, techniques: true, stats: false, power: false };
    /// (seed, options, [(language, table, CRC-32 of the table the tool writes)]).
    type Digest = (&'static str, &'static Options, &'static [(&'static str, &'static str, u32)]);
    include!("randomizer_3ds_python.in");

    /// Seeds: a whole number seeds Python's `random.Random(int)`, any other text `random.Random(str)`.
    #[test]
    fn seeds_like_python() {
        assert_eq!(whole_number("42"), Some(42));
        assert_eq!(whole_number("-42"), Some(42));
        assert_eq!(whole_number("+0"), Some(0));
        assert_eq!(whole_number("4a"), None);
        assert_eq!(whole_number("-"), None);
        assert_eq!(rng("42").random(), PYTHON_42_RANDOM);
        assert_eq!(rng("0").random(), PYTHON_0_RANDOM);
        assert_eq!(rng("123456789012345678901234567890").random(), PYTHON_BIG_RANDOM);
        assert_eq!(rng("hello").random(), 0.3537754404730722, "text: as the DS randomizer");
    }

    /// The same seed gives the same mod; the options keep their parts; every byte the tool does
    /// not change stays; the mod's layout is the engine's.
    #[test]
    fn options_and_mod_layout() {
        let u = synthetic_units();
        assert_eq!(digest(&u, "abc", &ALL), digest(&u, "abc", &ALL));
        assert_ne!(digest(&u, "abc", &ALL), digest(&u, "abd", &ALL));
        let none = Options { elements: false, techniques: false, stats: false, power: false };
        assert!(digest(&u, "abc", &none).is_empty());
        let run = randomize(&u, "7", &ONLY_TECHS).unwrap();
        for e in apply(&u, &run) {
            assert_eq!(e.file == "unitstat.dat", e.game != e.now.as_slice(), "{}", e.file);
        }
        // A keeper keeps catches; no technique twice in a player; levels stay.
        let en = apply(&u, &run).into_iter().find(|e| e.file == "unitstat.dat" && e.lang == "en").unwrap();
        let cmd = &u.commands[0].1;
        for (old, new) in en.game.chunks_exact(STAT_RECORD).zip(en.now.chunks_exact(STAT_RECORD)) {
            let ids = |r: &[u8]| STAT_TECHS.map(|(lo, hi, _)| stat_byte(r[lo]) as u16 | (stat_byte(r[hi]) as u16) << 8);
            for (a, b) in ids(old).iter().zip(ids(new)) {
                assert_eq!(cmd[*a as usize * IE3_COMMAND_RECORD], cmd[b as usize * IE3_COMMAND_RECORD], "same kind");
            }
            // A technique drawn is in no other place of the player.
            let (o, n) = (ids(old), ids(new));
            for k in (0..4).filter(|&k| o[k] != n[k]) {
                assert_eq!(n.iter().filter(|&&x| x == n[k]).count(), 1, "{n:?}");
                assert!(!o.contains(&n[k]));
            }
            for (_, _, lv) in STAT_TECHS {
                assert_eq!(old[lv], new[lv]);
            }
        }
        let dir = std::env::temp_dir().join(format!("ie3-rando-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let run = randomize(&u, "42", &ALL).unwrap();
        let changed = write_mod(&u, &run, &dir, "AXGP", "42", &ALL).unwrap();
        assert!(changed.players.is_some() && changed.techniques.is_some());
        for lang in ["en", "fr"] {
            for f in ["unitbase.dat", "unitstat.dat", "command.dat"] {
                assert!(dir.join("include").join(table_path(lang, "inazuma3_ogre", f)).exists(), "{lang} {f}");
            }
        }
        let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
        assert!(ini.contains("game = AXGP\n") && ini.contains("name = Randomizer 42"));
        let m = randomizer::manifest_of(&dir).unwrap();
        assert_eq!(m.seed, "42");
        assert_eq!(Options { power: false, ..ALL }.summary("x"), "seed x, no power");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Power is the byte at 0x06: the byte after it (another field, « Keeper Plus » has 0x22) stays,
    /// and a power stays within a byte.
    #[test]
    fn power_is_one_byte() {
        let mut u = synthetic_units();
        let ids: Vec<usize> = (0..64).filter(|&i| u.commands[0].1[i * IE3_COMMAND_RECORD + CMD_POWER] != 0).collect();
        for (_, cmd) in u.commands.iter_mut() {
            for &i in &ids {
                cmd[i * IE3_COMMAND_RECORD + CMD_POWER] = 250;
                cmd[i * IE3_COMMAND_RECORD + CMD_POWER + 1] = 0x22;
            }
        }
        let run = randomize(&u, "42", &Options { elements: false, techniques: false, stats: false, power: true }).unwrap();
        assert!(!run.techniques.is_empty());
        for e in apply(&u, &run).into_iter().filter(|e| e.file == "command.dat") {
            assert_ne!(e.game, e.now.as_slice());
            for &i in &ids {
                assert_eq!(e.now[i * IE3_COMMAND_RECORD + CMD_POWER + 1], 0x22, "technique {i}");
            }
        }
    }

    /// Writes the synthetic tables for the Python tool (local check, see `same_tables_as_the_python_tool`):
    ///   IE3_RANDO_SYNTH=/tmp/synth cargo test --lib randomizer_3ds::tests::dump_synthetic -- --ignored
    #[test]
    #[ignore]
    fn dump_synthetic() {
        let Ok(out) = std::env::var("IE3_RANDO_SYNTH") else { return };
        let u = synthetic_units();
        let dir = Path::new(&out);
        std::fs::create_dir_all(dir).unwrap();
        for (name, t) in [("unitbase.dat", &u.copies[0].1), ("unitstat.dat", &u.stats[0].1), ("command.dat", &u.commands[0].1), ("command.STR", &u.strs[0].1)] {
            std::fs::write(dir.join(name), t).unwrap();
        }
    }

    /// The same mod as the tool on a real cartridge (kept out of the repositories):
    ///   IE3_ROM=…/ie3.3ds IE3_RANDO_OUT=/tmp/out IE3_RANDO_SEED=42 [IE3_RANDO_OPTIONS='{"stats":false}'] cargo test --lib randomizer_3ds::tests::real_ie3 -- --ignored
    /// then compare `include/` with `python3 tools/ie3_data.py randomize <rom> <dir> --seed 42`.
    #[test]
    #[ignore]
    fn real_ie3() {
        let (Ok(rom), Ok(out)) = (std::env::var("IE3_ROM"), std::env::var("IE3_RANDO_OUT")) else { return };
        let seed = std::env::var("IE3_RANDO_SEED").unwrap_or_else(|_| "42".into());
        let mut romfs = crate::cartridge_3ds::RomFs3ds::open(Path::new(&rom)).unwrap();
        let b123 = crate::cartridge_3ds::B123Index::open(&mut romfs).unwrap().unwrap();
        let u = Units::read(&b123, &mut romfs).unwrap();
        let opt: Options = std::env::var("IE3_RANDO_OPTIONS").ok().map(|o| serde_json::from_str(&o).unwrap()).unwrap_or_default();
        let run = randomize(&u, &seed, &opt).unwrap();
        let changed = write_mod(&u, &run, Path::new(&out), "AXGP", &seed, &opt).unwrap();
        println!("{changed:?} -> {out}");
    }
}
