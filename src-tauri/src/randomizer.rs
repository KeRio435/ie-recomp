//! The randomizer of Inazuma Eleven 2 and Inazuma Eleven (roadmap 4.3): a seed and a few options make
//! a normal data mod (`mods/randomizer-<game>-<seed>/`) from the player's own cartridge.
//!
//! This is a port of the engine's `tools/ie_randomizer.py` (its `docs/modding/RANDOMIZER.md` has the
//! rules that keep the story finishable), so that players need no Python: the same cartridge, seed,
//! options and `VERSION` give the same game tables as the tool, byte for byte. To get there it draws
//! its numbers exactly as Python's `random.Random(str)` does (Mersenne Twister seeded from the
//! seed's SHA-512, `shuffle`, `choice`, `sample`, `uniform`, `round` half to even), reads the tables
//! with the same filters as `ie2_data.py export`, and writes them with the same rules as its `apply`.
//! Only the `.bps` patches may differ in their bytes (another encoder): they make the same files.
//!
//! The spoiler (what changed, with the names of the game's players) is never put in the mod: it goes
//! to `randomizer/<mod id>.spoiler.txt` in the player's folder, and is only read when the player asks.

use crate::editor::{self, Tables};
use crate::error::fail;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// `randomizer.json` "version": the tool's; bumped when the same seed and options give another result.
pub const VERSION: u32 = 1;
/// The mods this page makes: `randomizer-<game>-<seed>`.
pub const ID_PREFIX: &str = "randomizer-";
/// The longest seed taken (a seed is any text a player can share).
pub const SEED_MAX: usize = 32;
const EVENT_LEVEL: u16 = 100; // unitstat.dat: a technique learnt by an event or a manual, not by level
const RAIMON: u8 = 1; // unitbase.dat 0x41 and team.pkb 0x20: the player's team
const NOT_RECRUITABLE: u8 = 255; // usearch.dat 0x2C: the line of the story's own players
const FOUR_A_SIDE_RULES: u16 = 80; // gamerule.dat: from 80, the 4 against 4 rules
const UNIT: usize = 96;
const STAT: usize = 80;
const COMMAND: usize = 28;
const TEAM: usize = 320;
const FORMATION: usize = 1568;
const MATCH: usize = 48;
const ITEM: usize = 48;
const SHOP: usize = 64;
const SHOP_ITEMS: usize = 32;
const SEARCH: usize = 56;
const PLACES: usize = 32;
const COMMON: &str = "data_iz/logic";
/// command.dat 0x00 of the special techniques a shuffle moves, with ie2_data's names.
const SPECIAL: [(u8, &str); 5] = [(7, "shoot"), (6, "block"), (5, "dribble"), (8, "catch"), (9, "skill")];
const ELEMENTS: [&str; 5] = ["", "wind", "wood", "fire", "earth"];
const POSITIONS: [&str; 4] = ["GK", "DF", "MF", "FW"];

// ---------- Python's random.Random ----------

/// Python's `random.Random` seeded with a text: Mersenne Twister MT19937 and the methods the tool uses.
pub struct PyRandom {
    mt: [u32; 624],
    index: usize,
}

impl PyRandom {
    /// `random.Random(text)` (seed version 2: the text's bytes and their SHA-512 as one big number).
    pub fn new(text: &str) -> PyRandom {
        let mut bytes = text.as_bytes().to_vec();
        bytes.extend_from_slice(&Sha512::digest(text.as_bytes()));
        // The number's 32-bit words, least significant first (CPython's random_seed).
        let start = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
        let digits = &bytes[start..];
        let mut padded = vec![0u8; (4 - digits.len() % 4) % 4];
        padded.extend_from_slice(digits);
        let mut key: Vec<u32> = padded.chunks(4).rev().map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect();
        if key.is_empty() {
            key.push(0);
        }
        let mut r = PyRandom { mt: [0; 624], index: 624 };
        r.init_by_array(&key);
        r
    }

    /// `random.Random(n)` for a whole number: CPython seeds with `abs(n)`, cut in 32-bit words
    /// (least significant first, as few as the number needs; 0 is one word).
    pub fn from_int(n: u128) -> PyRandom {
        let mut key: Vec<u32> = (0..4).map(|i| (n >> (32 * i)) as u32).collect();
        while key.len() > 1 && key.last() == Some(&0) {
            key.pop();
        }
        let mut r = PyRandom { mt: [0; 624], index: 624 };
        r.init_by_array(&key);
        r
    }

    fn init_genrand(&mut self, s: u32) {
        self.mt[0] = s;
        for i in 1..624 {
            self.mt[i] = 1_812_433_253u32.wrapping_mul(self.mt[i - 1] ^ (self.mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        self.index = 624;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19_650_218);
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..624.max(key.len()) {
            self.mt[i] = (self.mt[i] ^ (self.mt[i - 1] ^ (self.mt[i - 1] >> 30)).wrapping_mul(1_664_525)).wrapping_add(key[j]).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                self.mt[0] = self.mt[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..623 {
            self.mt[i] = (self.mt[i] ^ (self.mt[i - 1] ^ (self.mt[i - 1] >> 30)).wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                self.mt[0] = self.mt[623];
                i = 1;
            }
        }
        self.mt[0] = 0x8000_0000;
    }

    fn next_u32(&mut self) -> u32 {
        if self.index >= 624 {
            for k in 0..624 {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % 624] & 0x7FFF_FFFF);
                self.mt[k] = self.mt[(k + 397) % 624] ^ (y >> 1) ^ if y & 1 != 0 { 0x9908_B0DF } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^ (y >> 18)
    }

    /// `random()`: 53 bits in [0, 1).
    pub fn random(&mut self) -> f64 {
        let a = (self.next_u32() >> 5) as f64;
        let b = (self.next_u32() >> 6) as f64;
        (a * 67_108_864.0 + b) * (1.0 / 9_007_199_254_740_992.0)
    }

    fn getrandbits(&mut self, k: u32) -> u32 {
        if k == 0 {
            0
        } else {
            self.next_u32() >> (32 - k)
        }
    }

    /// `_randbelow(n)`, n > 0.
    pub fn below(&mut self, n: usize) -> usize {
        let k = usize::BITS - n.leading_zeros();
        let mut r = self.getrandbits(k) as usize;
        while r >= n {
            r = self.getrandbits(k) as usize;
        }
        r
    }

    pub fn shuffle<T>(&mut self, x: &mut [T]) {
        for i in (1..x.len()).rev() {
            let j = self.below(i + 1);
            x.swap(i, j);
        }
    }

    pub fn choice<'a, T>(&mut self, seq: &'a [T]) -> &'a T {
        &seq[self.below(seq.len())]
    }

    /// `sample(population, len(population))`: the pool algorithm Python takes for it.
    pub fn sample_all<T: Clone>(&mut self, population: &[T]) -> Vec<T> {
        let n = population.len();
        let mut pool = population.to_vec();
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let j = self.below(n - i);
            out.push(pool[j].clone());
            pool[j] = pool[n - i - 1].clone();
        }
        out
    }

    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }
}

/// Python's `round(x)` for a float: half to even.
fn py_round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// A generator of its own for each section: turning an option off leaves the others' results alone.
fn rng(seed: &str, section: &str) -> PyRandom {
    PyRandom::new(&format!("ie-randomizer/{VERSION}/{seed}/{section}"))
}

// ---------- the options ----------

/// The options of the tool, in its order (`OPTIONS` of ie_randomizer.py), with their defaults.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Options {
    pub techniques: bool,
    pub same_element: bool,
    pub raimon_techniques: bool,
    pub opponents: bool,
    pub keep_captains: bool,
    pub formations: bool,
    pub kits: bool,
    pub shops: bool,
    pub recruits: bool,
    pub recruit_costs: bool,
    pub chaos_techniques: bool,
    pub chaos_opponents: bool,
    pub chaos_elements: bool,
    pub chaos_levels: bool,
    pub chaos_kits: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            techniques: true,
            same_element: false,
            raimon_techniques: true,
            opponents: true,
            keep_captains: true,
            formations: true,
            kits: true,
            shops: true,
            recruits: true,
            recruit_costs: true,
            chaos_techniques: false,
            chaos_opponents: false,
            chaos_elements: false,
            chaos_levels: false,
            chaos_kits: false,
        }
    }
}

impl Options {
    fn named(&self) -> [(&'static str, bool); 15] {
        [
            ("techniques", self.techniques),
            ("same_element", self.same_element),
            ("raimon_techniques", self.raimon_techniques),
            ("opponents", self.opponents),
            ("keep_captains", self.keep_captains),
            ("formations", self.formations),
            ("kits", self.kits),
            ("shops", self.shops),
            ("recruits", self.recruits),
            ("recruit_costs", self.recruit_costs),
            ("chaos_techniques", self.chaos_techniques),
            ("chaos_opponents", self.chaos_opponents),
            ("chaos_elements", self.chaos_elements),
            ("chaos_levels", self.chaos_levels),
            ("chaos_kits", self.chaos_kits),
        ]
    }

    /// The tool's `summary()`: "seed hello, default options" or "seed hello, no shops, chaos_levels".
    pub fn summary(&self, seed: &str) -> String {
        let base = Options::default().named();
        let on: Vec<String> = self.named().iter().zip(base).filter(|((_, v), (_, d))| v != d).map(|((k, v), _)| format!("{}{k}", if *v { "" } else { "no " })).collect();
        if on.is_empty() {
            format!("seed {seed}, default options")
        } else {
            format!("seed {seed}, {}", on.join(", "))
        }
    }
}

/// A seed a player can type and share: 1 to `SEED_MAX` characters, no control character, trimmed.
pub fn clean_seed(seed: &str) -> Result<String, String> {
    let s = seed.trim();
    if s.is_empty() || s.chars().count() > SEED_MAX || s.chars().any(|c| c.is_control()) {
        return Err(fail("randomizer.badSeed").with("max", SEED_MAX).into());
    }
    Ok(s.to_string())
}

// ---------- the tables, as ie2_data.py exports them ----------

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn put16(d: &mut [u8], at: usize, v: u16) {
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

#[derive(Clone, Debug)]
struct P {
    id: u16,
    uid: u16,
    name: String,
    team: u8,
    /// "GK", "DF", "MF", "FW", or "" for the others (not field players).
    position: &'static str,
    element: u8,
    fp: [u16; 3],
    tp: [u16; 3],
    stats: [[u8; 3]; 7],
    techniques: [[u16; 2]; 4],
    price: Option<u8>,
}

impl P {
    fn rating(&self) -> u32 {
        self.stats.iter().map(|s| s[1] as u32).sum()
    }
}

struct T {
    id: u16,
    name: String,
    kind: u8,
    power: u16,
    element: u8,
    players: u8,
    /// command.dat 0x0B, 0x0C when it has a partner condition.
    partner: Option<(u8, u16)>,
}

struct Tm {
    id: u16,
    name: String,
    number: u16,
    formation: u16,
    kit: u16,
    captain: u16,
    members: Vec<(u16, u8)>,
}

struct M {
    id: u16,
    opponent: u16,
    opponent_name: String,
    level: u8,
    rule: u16,
}

struct F {
    id: u16,
    name: String,
    roles: Vec<u8>,
}

struct Shop {
    id: u16,
    name: String,
    items: Vec<u16>,
}

struct Price {
    id: u16,
    cost: u16,
}

struct Doc {
    players: Vec<P>,
    techniques: Vec<T>,
    teams: Vec<Tm>,
    matches: Vec<M>,
    formations: Vec<F>,
    /// item id -> (name, kind as Python's str() of its ie2_data kind).
    items: BTreeMap<u16, (String, String)>,
    shops: Vec<Shop>,
    transfer_prices: Vec<Price>,
    search_prices: Vec<Price>,
}

fn search_records(usearch: &[u8], uid: u16) -> Vec<usize> {
    if uid == 0 {
        return Vec::new();
    }
    (0..usearch.len() / SEARCH).map(|k| k * SEARCH).filter(|&at| u16_at(usearch, at + 0x2A) == uid).collect()
}

/// ie2_data.ITEM_KINDS, as Python writes the kind (its str()).
fn item_kind(k: u8) -> String {
    match k {
        1 => "drink",
        2 => "food",
        3 => "meal",
        11 => "story",
        12 => "key",
        14 => "formation",
        15 => "technique manual",
        17 => "tactic",
        21 => "shirt",
        22 => "boots",
        23 => "gloves",
        24 => "bracelet",
        25 => "pendant",
        _ => return k.to_string(),
    }
    .to_string()
}

/// A formation's name as ie2_data reads it: Shift-JIS, full-width forms made plain (NFKC for the
/// characters a formation's name can have), "−" as "-".
fn formation_name(raw: &[u8]) -> String {
    let raw = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
    encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(raw)
        .0
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{2212}' | '\u{2010}' | '\u{2011}' => '-',
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect()
}

fn read_doc(t: &Tables) -> Doc {
    let decode = editor::decode;
    let mut players = Vec::new();
    for k in 0..t.unit.len() / UNIT {
        let u = &t.unit[k * UNIT..][..UNIT];
        let Some(s) = t.stat.get(k * STAT..(k + 1) * STAT) else { break };
        let name = decode(&u[..32]);
        if name.is_empty() || u[0x40..].iter().all(|&b| b == 0) {
            continue;
        }
        let uid = if t.uids.len() >= k * 2 + 2 { u16_at(&t.uids, k * 2) } else { k as u16 };
        let three = |at: usize| [u16_at(s, at), u16_at(s, at + 2), u16_at(s, at + 4)];
        let found = search_records(&t.usearch, uid);
        players.push(P {
            id: k as u16,
            uid,
            name,
            team: u[0x41],
            position: match u[0x55] >> 4 {
                2 => "GK",
                4 => "DF",
                6 => "MF",
                8 => "FW",
                _ => "",
            },
            element: u[0x5A],
            fp: three(0),
            tp: three(8),
            stats: std::array::from_fn(|i| [s[0x10 + i * 4], s[0x11 + i * 4], s[0x12 + i * 4]]),
            techniques: std::array::from_fn(|i| [u16_at(s, 0x2C + i * 4), u16_at(s, 0x2E + i * 4)]),
            price: found.first().map(|&at| t.usearch[at + 0x2C]),
        });
    }
    let mut techniques = Vec::new();
    for k in 0..t.command.len() / COMMAND {
        let r = &t.command[k * COMMAND..][..COMMAND];
        let name = u16_at(r, 0x14) as usize;
        let label = if name == 0 { String::new() } else { t.strs.get(name * 32..(name * 32 + 128).min(t.strs.len())).map(decode).unwrap_or_default() };
        if label.is_empty() {
            continue;
        }
        let partner = (r[0x0A] != 0 && (r[0x0B], u16_at(r, 0x0C)) != (0x17, 1)).then(|| (r[0x0B], u16_at(r, 0x0C)));
        techniques.push(T { id: k as u16, name: label, kind: r[0], power: u16_at(r, 6), element: r[8], players: 1 + r[0x0A], partner });
    }
    let mut record: HashMap<u16, usize> = HashMap::new();
    for k in 0..t.uids.len() / 2 {
        record.insert(u16_at(&t.uids, k * 2), k); // the last record of a uid, as Python's dict
    }
    let mut teams = Vec::new();
    for k in 0..t.team.len() / TEAM {
        let r = &t.team[k * TEAM..][..TEAM];
        let name = decode(&r[..32]);
        if name.is_empty() {
            continue;
        }
        let members = (0..PLACES).map(|i| (u16_at(r, 0x40 + i * 8), r[0x42 + i * 8])).filter(|m| m.0 != 0).collect();
        teams.push(Tm { id: k as u16, name, number: u16_at(r, 0x20), formation: u16_at(r, 0x22), kit: u16_at(r, 0x26), captain: u16_at(r, 0x2E), members });
    }
    let mut names: HashMap<u16, String> = HashMap::new();
    for k in 0..t.team.len() / TEAM {
        names.insert(u16_at(&t.team, k * TEAM + 0x20), decode(&t.team[k * TEAM..k * TEAM + 32]));
    }
    let matches = (0..t.games.len() / MATCH)
        .filter_map(|k| {
            let g = &t.games[k * MATCH..][..MATCH];
            let opponent = u16_at(g, 0);
            (opponent != 0).then(|| M { id: k as u16, opponent, opponent_name: names.get(&opponent).cloned().unwrap_or_default(), level: g[3], rule: g[0x0A] as u16 * 4 })
        })
        .collect();
    let formations = (0..t.fmt.len() / FORMATION)
        .map(|k| {
            let r = &t.fmt[k * FORMATION..][..FORMATION];
            F { id: k as u16 + 1, name: formation_name(&r[5..0x30]), roles: (0..11).map(|i| r[0x40 + i * 136]).filter(|&x| x != 0).collect() }
        })
        .collect();
    let mut items = BTreeMap::new();
    for k in 0..t.item.len() / ITEM {
        let r = &t.item[k * ITEM..][..ITEM];
        if r[0] != 0 {
            items.insert(k as u16, (decode(&r[..32]), item_kind(r[0x21])));
        }
    }
    let lines: Vec<&[u8]> = split_crlf(&t.shopname);
    let shops = (0..t.shop.len() / SHOP)
        .filter_map(|k| {
            let ids: Vec<u16> = (0..SHOP_ITEMS).map(|i| u16_at(&t.shop, k * SHOP + i * 2)).filter(|&i| i != 0).collect();
            (!ids.is_empty()).then(|| Shop { id: k as u16, name: lines.get(k).map(|l| decode(l)).unwrap_or_default(), items: ids })
        })
        .collect();
    let prices = |d: &[u8]| -> Vec<Price> {
        if d.len() < 2 {
            return Vec::new();
        }
        (0..u16_at(d, 0) as usize).take_while(|k| d.len() >= 6 + 4 * k).map(|k| Price { id: k as u16 + 1, cost: u16_at(d, 4 + 4 * k) }).collect()
    };
    Doc { players, techniques, teams, matches, formations, items, shops, transfer_prices: prices(&t.headhunt), search_prices: prices(&t.scout) }
}

fn split_crlf(b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'\r' && b[i + 1] == b'\n' {
            out.push(&b[start..i]);
            start = i + 2;
            i += 2;
        } else {
            i += 1;
        }
    }
    out.push(&b[start..]);
    out
}

// ---------- randomize() ----------

/// A player's FP, TP and 7 stats (each at level 1, at level 99, growth).
type StatSet = ([u16; 3], [u16; 3], [[u8; 3]; 7]);

/// What the randomizer changes, ready to be written into the tables (the edits of the tool's JSON).
#[derive(Default, Debug, PartialEq)]
pub struct Edits {
    /// player id -> techniques, (fp, tp, stats), element.
    techniques: BTreeMap<u16, [[u16; 2]; 4]>,
    stats: BTreeMap<u16, StatSet>,
    elements: BTreeMap<u16, u8>,
    /// team id -> members, formation, kit.
    members: BTreeMap<u16, Vec<(u16, u8)>>,
    formations: BTreeMap<u16, u16>,
    kits: BTreeMap<u16, u16>,
    shops: Vec<(u16, Vec<u16>)>,
    transfer_prices: Vec<(u16, u16)>,
    search_prices: Vec<(u16, u16)>,
    levels: Vec<(u16, u8)>,
}

/// How many records of each kind the mod changes (`randomizer.json` "changed"), in the tool's order.
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
pub struct Changed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shops: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_prices: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_prices: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub players: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teams: Option<usize>,
    /// IE3 (randomizer_3ds.rs): the special techniques whose element or power changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub techniques: Option<usize>,
}

impl Edits {
    pub fn changed(&self) -> Changed {
        let n = |x: usize| (x > 0).then_some(x);
        let players: HashSet<u16> = self.techniques.keys().chain(self.stats.keys()).chain(self.elements.keys()).copied().collect();
        let teams: HashSet<u16> = self.members.keys().chain(self.formations.keys()).chain(self.kits.keys()).copied().collect();
        Changed {
            shops: n(self.shops.len()),
            transfer_prices: n(self.transfer_prices.len()),
            search_prices: n(self.search_prices.len()),
            matches: n(self.levels.len()),
            players: n(players.len()),
            teams: n(teams.len()),
            techniques: None,
        }
    }
}

fn is_field(p: &P) -> bool {
    !p.position.is_empty()
}

fn element_repr(e: u8) -> String {
    match ELEMENTS.get(e as usize) {
        Some(name) => format!("'{name}'"),
        None => e.to_string(),
    }
}

fn kind_name(kind: u8) -> &'static str {
    SPECIAL.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n).unwrap_or("")
}

/// Single-player special techniques that no other technique needs on a partner.
fn movable(doc: &Doc) -> BTreeMap<u16, &T> {
    let needed: HashSet<u16> = doc.techniques.iter().filter_map(|t| t.partner.filter(|p| p.0 == 0x0E).map(|p| p.1)).collect();
    doc.techniques
        .iter()
        .filter(|t| SPECIAL.iter().any(|(k, _)| *k == t.kind) && t.players == 1 && t.partner.is_none() && !needed.contains(&t.id))
        .map(|t| (t.id, t))
        .collect()
}

fn tiers(techs: &[&T]) -> HashMap<u16, usize> {
    let mut out = HashMap::new();
    for (kind, name) in SPECIAL {
        let mut group: Vec<&&T> = techs.iter().filter(|t| t.kind == kind).collect();
        group.sort_by_key(|t| (t.power, t.id));
        let len = group.len().max(1);
        for (rank, t) in group.iter().enumerate() {
            out.insert(t.id, if name == "skill" { 0 } else { rank * 3 / len });
        }
    }
    out
}

fn shuffle_techniques(doc: &Doc, opt: &Options, r: &mut PyRandom, log: &mut Vec<String>, edits: &mut Edits) {
    let movable = movable(doc);
    let tier = tiers(&movable.values().copied().collect::<Vec<_>>());
    let field: Vec<&P> = doc.players.iter().filter(|p| is_field(p)).collect();
    // group (Python's str() of its tuple) -> slots (index in `field`, technique slot)
    let mut by_group: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
    for (pi, p) in field.iter().enumerate() {
        for (i, &[tech, level]) in p.techniques.iter().enumerate() {
            let Some(t) = movable.get(&tech) else { continue };
            if level == EVENT_LEVEL || (p.team == RAIMON && (level <= 1 || !opt.raimon_techniques)) {
                continue;
            }
            let group = if opt.chaos_techniques {
                if t.kind == 8 { "('catch',)".to_string() } else { "('any',)".to_string() }
            } else if opt.same_element {
                format!("('{}', {}, {})", kind_name(t.kind), tier[&tech], element_repr(t.element))
            } else {
                format!("('{}', {})", kind_name(t.kind), tier[&tech])
            };
            by_group.entry(group).or_default().push((pi, i));
        }
    }
    let mut new: HashMap<(usize, usize), u16> = HashMap::new();
    for members in by_group.values() {
        let mut ids: Vec<u16> = members.iter().map(|&(pi, i)| field[pi].techniques[i][0]).collect();
        r.shuffle(&mut ids);
        for (&slot, tech) in members.iter().zip(ids) {
            new.insert(slot, tech);
        }
    }
    // A player must not learn the same technique twice: swap with another slot of the group.
    let has = |new: &HashMap<(usize, usize), u16>, q: usize, j: usize, tech: u16| (0..4).any(|k| k != j && *new.get(&(q, k)).unwrap_or(&field[q].techniques[k][0]) == tech);
    for members in by_group.values() {
        for &(p, i) in members {
            let tech = new[&(p, i)];
            if !has(&new, p, i, tech) {
                continue;
            }
            for (q, j) in r.sample_all(members) {
                let other = new[&(q, j)];
                if field[q].id != field[p].id && !has(&new, p, i, other) && !has(&new, q, j, tech) {
                    new.insert((p, i), other);
                    new.insert((q, j), tech);
                    break;
                }
            }
        }
    }
    let names: HashMap<u16, &str> = doc.techniques.iter().map(|t| (t.id, t.name.as_str())).collect();
    for (pi, p) in field.iter().enumerate() {
        let moves: [[u16; 2]; 4] = std::array::from_fn(|i| [*new.get(&(pi, i)).unwrap_or(&p.techniques[i][0]), p.techniques[i][1]]);
        if moves != p.techniques {
            edits.techniques.insert(p.id, moves);
            let list: Vec<String> = moves.iter().filter(|m| m[0] != 0).map(|m| format!("{} (lv {})", names.get(&m[0]).map(|s| s.to_string()).unwrap_or_else(|| m[0].to_string()), m[1])).collect();
            log.push(format!("{}: {}", p.name, list.join(", ")));
        }
    }
}

fn opponent_teams(doc: &Doc) -> Vec<&Tm> {
    let numbers: HashSet<u16> = doc.matches.iter().map(|m| m.opponent).filter(|&n| n != RAIMON as u16).collect();
    doc.teams.iter().filter(|t| numbers.contains(&t.number)).collect()
}

fn randomize_opponents(doc: &Doc, opt: &Options, r: &mut PyRandom, log: &mut Vec<String>, edits: &mut Edits) {
    let mut by_uid: HashMap<u16, &P> = HashMap::new();
    for p in doc.players.iter().filter(|p| is_field(p)) {
        by_uid.insert(p.uid, p);
    }
    let raimon_uids: HashSet<u16> = doc.teams.iter().filter(|t| t.number == RAIMON as u16).flat_map(|t| t.members.iter().map(|m| m.0)).collect();
    let playing: std::collections::BTreeSet<u16> = doc.teams.iter().flat_map(|t| t.members.iter().map(|m| m.0)).collect();
    let mut pool: HashMap<&str, Vec<&P>> = HashMap::new();
    for uid in &playing {
        if let Some(p) = by_uid.get(uid) {
            if p.team != RAIMON && !raimon_uids.contains(uid) {
                pool.entry(p.position).or_default().push(p);
            }
        }
    }
    for group in pool.values_mut() {
        group.sort_by_key(|p| (p.rating(), p.id));
    }
    let rank: HashMap<u16, usize> = pool.values().flat_map(|g| g.iter().enumerate().map(|(i, p)| (p.uid, i))).collect();
    for t in opponent_teams(doc) {
        let mut taken: HashSet<u16> = t.members.iter().map(|m| m.0).collect();
        let mut members = Vec::new();
        for &(uid, number) in &t.members {
            let p = by_uid.get(&uid);
            let group = p.and_then(|p| pool.get(p.position)).filter(|g| !g.is_empty());
            let (Some(p), Some(group)) = (p, group) else {
                members.push((uid, number));
                continue;
            };
            if opt.keep_captains && uid == t.captain {
                members.push((uid, number));
                continue;
            }
            let here = rank.get(&uid).copied().unwrap_or_else(|| {
                // a Raimon player in an opponent's team: by strength (the first closest, as Python's min)
                let mut best = 0;
                for i in 0..group.len() {
                    if group[i].rating().abs_diff(p.rating()) < group[best].rating().abs_diff(p.rating()) {
                        best = i;
                    }
                }
                best
            });
            let width = if opt.chaos_opponents { group.len() } else { 3.max(group.len() / 10) };
            let lo = here.saturating_sub(width);
            let hi = (here + width + 1).min(group.len());
            let choices: Vec<&P> = group[lo.min(hi)..hi].iter().filter(|q| !taken.contains(&q.uid)).copied().collect();
            if choices.is_empty() {
                members.push((uid, number));
                continue;
            }
            let q = *r.choice(&choices);
            taken.insert(q.uid);
            members.push((q.uid, number));
        }
        if members != t.members {
            let list: Vec<String> = members.iter().map(|(uid, _)| by_uid.get(uid).map(|p| p.name.clone()).unwrap_or_else(|| uid.to_string())).collect();
            log.push(format!("{} ({}): {}", t.name, t.id, list.join(", ")));
            edits.members.insert(t.id, members);
        }
    }
}

/// The game's formations with 11 places, one goalkeeper, and a name of numbers whose first is the defenders.
fn eleven_a_side(doc: &Doc) -> Vec<u16> {
    doc.formations
        .iter()
        .filter(|f| {
            let b = f.name.as_bytes();
            let named = b.len() >= 3 && b.len() % 2 == 1 && b.iter().enumerate().all(|(i, c)| if i % 2 == 0 { c.is_ascii_digit() } else { *c == b'-' });
            let roles: Vec<&str> = f.roles.iter().map(|&x| match x {
                1 => "GK",
                2 => "DF",
                3 => "MF",
                4 => "FW",
                _ => "",
            }).collect();
            named
                && roles.len() == 11
                && roles.iter().filter(|r| **r == "GK").count() == 1
                && roles.iter().all(|r| !r.is_empty())
                && roles.iter().filter(|r| **r == "DF").count() == (b[0] - b'0') as usize
        })
        .map(|f| f.id)
        .collect()
}

/// The tool's `randomize()`: the edits and the spoiler log.
fn randomize(doc: &Doc, seed: &str, opt: &Options) -> (Edits, Vec<String>) {
    let mut log = Vec::new();
    let mut edits = Edits::default();
    let field: Vec<&P> = doc.players.iter().filter(|p| is_field(p)).collect();

    if opt.techniques || opt.chaos_techniques {
        log.push("[techniques]".into());
        shuffle_techniques(doc, opt, &mut rng(seed, "techniques"), &mut log, &mut edits);
    }

    if opt.recruits {
        log.push("[recruits]".into());
        let mut r = rng(seed, "recruits");
        for pos in POSITIONS {
            let group: Vec<&&P> = field.iter().filter(|p| p.position == pos && p.team != RAIMON && p.price.is_some_and(|x| x != NOT_RECRUITABLE)).collect();
            let mut sets: Vec<StatSet> = group.iter().map(|p| (p.fp, p.tp, p.stats)).collect();
            r.shuffle(&mut sets);
            for (p, s) in group.iter().zip(sets) {
                if s != (p.fp, p.tp, p.stats) {
                    log.push(format!("{} ({pos}): kick {}, guard {}, speed {} at 99", p.name, s.2[0][1], s.2[3][1], s.2[4][1]));
                    edits.stats.insert(p.id, s);
                }
            }
        }
    }

    if opt.chaos_elements {
        log.push("[elements]".into());
        let mut r = rng(seed, "elements");
        for p in field.iter().filter(|p| p.team != RAIMON) {
            let e = *r.choice(&[1u8, 2, 3, 4]);
            if e != p.element {
                edits.elements.insert(p.id, e);
                log.push(format!("{}: {}", p.name, ELEMENTS[e as usize]));
            }
        }
    }

    if opt.opponents || opt.chaos_opponents {
        log.push("[opponents]".into());
        randomize_opponents(doc, opt, &mut rng(seed, "opponents"), &mut log, &mut edits);
    }

    if opt.formations {
        log.push("[formations]".into());
        let mut r = rng(seed, "formations");
        let allowed = eleven_a_side(doc);
        let names: HashMap<u16, &str> = doc.formations.iter().map(|f| (f.id, f.name.as_str())).collect();
        let mut rules: HashMap<u16, Vec<u16>> = HashMap::new();
        for m in &doc.matches {
            rules.entry(m.opponent).or_default().push(m.rule);
        }
        for t in opponent_teams(doc) {
            // 4 against 4 matches take their formation from the rule, not the team
            if allowed.contains(&t.formation) && rules.get(&t.number).is_none_or(|v| v.iter().all(|&x| x < FOUR_A_SIDE_RULES)) {
                let f = *r.choice(&allowed);
                if f != t.formation {
                    edits.formations.insert(t.id, f);
                    log.push(format!("{} ({}): {} ({f})", t.name, t.id, names.get(&f).unwrap_or(&"")));
                }
            }
        }
    }

    if opt.kits || opt.chaos_kits {
        log.push("[kits]".into());
        let mut r = rng(seed, "kits");
        let raimon_kits: HashSet<u16> = doc.teams.iter().filter(|t| t.number == RAIMON as u16).map(|t| t.kit).collect();
        let kits: Vec<u16> = doc.teams.iter().map(|t| t.kit).filter(|&k| k != 0 && !raimon_kits.contains(&k)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let mut targets: Vec<&Tm> = if opt.chaos_kits { doc.teams.iter().filter(|t| t.number == RAIMON as u16).collect() } else { Vec::new() };
        if opt.kits {
            targets.extend(opponent_teams(doc));
        }
        for t in targets {
            if t.kit != 0 && !kits.is_empty() {
                let k = *r.choice(&kits);
                if k != t.kit {
                    edits.kits.insert(t.id, k);
                    log.push(format!("{} ({}): kit {k}", t.name, t.id));
                }
            }
        }
    }

    if opt.shops {
        log.push("[shops]".into());
        let mut r = rng(seed, "shops");
        let mut slots: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new(); // kind -> (shop index, item index)
        for (si, sh) in doc.shops.iter().enumerate() {
            for (i, it) in sh.items.iter().enumerate() {
                let kind = doc.items.get(it).map(|x| x.1.clone()).unwrap_or_else(|| "None".into());
                if !matches!(kind.as_str(), "key" | "story" | "0") {
                    slots.entry(kind).or_default().push((si, i));
                }
            }
        }
        let mut content: Vec<Vec<u16>> = doc.shops.iter().map(|s| s.items.clone()).collect();
        for group in slots.values() {
            let mut ids: Vec<u16> = group.iter().map(|&(s, i)| content[s][i]).collect();
            for _ in 0..20 {
                r.shuffle(&mut ids);
                let mut trial = content.clone();
                for (&(s, i), &x) in group.iter().zip(&ids) {
                    trial[s][i] = x;
                }
                if trial.iter().all(|v| v.iter().collect::<HashSet<_>>().len() == v.len()) {
                    content = trial;
                    break;
                }
            }
        }
        for (sh, items) in doc.shops.iter().zip(content) {
            if items != sh.items {
                let list: Vec<String> = items.iter().map(|i| doc.items.get(i).map(|x| x.0.clone()).unwrap_or_else(|| i.to_string())).collect();
                log.push(format!("{} ({}): {}", sh.name, sh.id, list.join(", ")));
                edits.shops.push((sh.id, items));
            }
        }
    }

    if opt.recruit_costs {
        log.push("[recruit costs]".into());
        let mut r = rng(seed, "recruit_costs");
        for (key, lines, out) in [("transfer_prices", &doc.transfer_prices, &mut edits.transfer_prices), ("search_prices", &doc.search_prices, &mut edits.search_prices)] {
            for line in lines.iter().filter(|l| l.cost > 1) {
                let cost = (py_round(line.cost as f64 * r.uniform(0.5, 1.5) / 5.0) * 5).max(5);
                if cost != line.cost as i64 {
                    out.push((line.id, cost.clamp(0, 0xFFFF) as u16));
                }
            }
            log.push(format!("{key}: {} lines", out.len()));
        }
    }

    if opt.chaos_levels {
        log.push("[levels]".into());
        let mut r = rng(seed, "levels");
        for m in &doc.matches {
            let level = py_round(m.level as f64 * r.uniform(0.7, 1.3)).clamp(1, 99) as u8;
            if level != m.level {
                edits.levels.push((m.id, level));
                log.push(format!("match {} ({}): level {} -> {level}", m.id, m.opponent_name, m.level));
            }
        }
    }
    (edits, log)
}

/// Writes the edits into a copy of the tables, as ie2_data's `apply` does.
fn apply(game: &Tables, edits: &Edits) -> Tables {
    let mut t = game.clone();
    for (&id, moves) in &edits.techniques {
        let s = id as usize * STAT;
        for (i, [tech, level]) in moves.iter().enumerate() {
            put16(&mut t.stat, s + 0x2C + i * 4, *tech);
            put16(&mut t.stat, s + 0x2E + i * 4, *level);
        }
    }
    for (&id, (fp, tp, stats)) in &edits.stats {
        let s = id as usize * STAT;
        for i in 0..3 {
            put16(&mut t.stat, s + i * 2, fp[i]);
            put16(&mut t.stat, s + 8 + i * 2, tp[i]);
        }
        for (i, st) in stats.iter().enumerate() {
            t.stat[s + 0x10 + i * 4..s + 0x13 + i * 4].copy_from_slice(st);
        }
    }
    for (&id, &e) in &edits.elements {
        t.unit[id as usize * UNIT + 0x5A] = e;
    }
    // apply_search: the player search follows unitbase.dat for every player the edits name.
    let edited: std::collections::BTreeSet<u16> = edits.techniques.keys().chain(edits.stats.keys()).chain(edits.elements.keys()).copied().collect();
    for id in edited {
        let u = id as usize * UNIT;
        let name = editor::decode(&t.unit[u..u + 32]);
        let uid = u16_at(&t.uids, id as usize * 2);
        for at in search_records(&t.usearch, uid) {
            if editor::decode(&t.usearch[at + 0x10..at + 0x10 + 24]) != name {
                if let Some(mut b) = editor::encode(&name).filter(|b| b.len() < 24) {
                    b.resize(24, 0);
                    t.usearch[at + 0x10..at + 0x10 + 24].copy_from_slice(&b);
                }
            }
            t.usearch[at + 0x28] = t.unit[u + 0x5A];
            if t.usearch[at + 0x2D] != 0 {
                t.usearch[at + 0x2D] = t.unit[u + 0x55] >> 5;
            }
        }
    }
    let teams: std::collections::BTreeSet<u16> = edits.members.keys().chain(edits.formations.keys()).chain(edits.kits.keys()).copied().collect();
    for id in teams {
        let r = id as usize * TEAM;
        if let Some(&f) = edits.formations.get(&id) {
            put16(&mut t.team, r + 0x22, f);
        }
        if let Some(&k) = edits.kits.get(&id) {
            put16(&mut t.team, r + 0x26, k);
        }
        if let Some(members) = edits.members.get(&id) {
            for i in 0..PLACES {
                let at = r + 0x40 + i * 8;
                if let Some(&(uid, number)) = members.get(i) {
                    put16(&mut t.team, at, uid);
                    t.team[at + 2] = number;
                } else {
                    put16(&mut t.team, at, 0);
                }
            }
        }
    }
    for (id, items) in &edits.shops {
        for i in 0..SHOP_ITEMS {
            put16(&mut t.shop, *id as usize * SHOP + i * 2, items.get(i).copied().unwrap_or(0));
        }
    }
    for &(line, cost) in &edits.transfer_prices {
        put16(&mut t.headhunt, 4 + 4 * (line as usize - 1), cost);
    }
    for &(line, cost) in &edits.search_prices {
        put16(&mut t.scout, 4 + 4 * (line as usize - 1), cost);
    }
    for &(id, level) in &edits.levels {
        t.games[id as usize * MATCH + 3] = level;
    }
    t
}

// ---------- the mod ----------

/// A randomized run: the tables made, what changed and the spoiler.
pub struct Run {
    pub tables: Tables,
    pub changed: Changed,
    pub spoiler: String,
}

/// Randomizes the game's tables with a seed and options.
pub fn run(game: &Tables, seed: &str, opt: &Options) -> Run {
    let doc = read_doc(game);
    let (edits, log) = randomize(&doc, seed, opt);
    let code = String::from_utf8_lossy(&game.code).into_owned();
    let spoiler = format!("IE randomizer v{VERSION}, {code}, {}\n{}\n", opt.summary(seed), log.join("\n"));
    Run { tables: apply(game, &edits), changed: edits.changed(), spoiler }
}

/// `randomizer.json`: what made the mod (nothing of the game). The same as the tool's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Manifest {
    pub tool: String,
    pub version: u32,
    pub seed: String,
    pub options: Options,
    pub game: String,
    #[serde(default, skip_deserializing)]
    pub changed: Changed,
}

/// The game's own name for a cartridge family in mod ids: `ie2fr`, `ie2en`, `ie1`, `ie1it`...
fn family(game: &Tables) -> String {
    match game.mod_id() {
        editor::MOD_ID => "ie2fr".to_string(),
        id => id.trim_start_matches("editor-").to_string(),
    }
}

/// The mod's folder name: `randomizer-<family>-<seed made plain>` (with a short hash of the seed when
/// it had to be changed: two seeds never share a folder).
pub fn mod_id(game: &Tables, seed: &str) -> String {
    mod_id_for(&family(game), seed)
}

/// `mod_id` for a family name (`ie2fr`, `ie1`, `ie3ogre`…).
pub fn mod_id_for(family: &str, seed: &str) -> String {
    let plain: String = seed.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let plain = plain.split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    if !plain.is_empty() && plain == seed {
        format!("{ID_PREFIX}{family}-{plain}")
    } else {
        let hash = crc32fast::hash(seed.as_bytes());
        let plain = if plain.is_empty() { String::new() } else { format!("{}-", plain.chars().take(20).collect::<String>()) };
        format!("{ID_PREFIX}{family}-{plain}{hash:08x}")
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| String::from(fail("fs.createFailed").with("path", dir.display()).detail(e)))?;
    }
    std::fs::write(path, bytes).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))
}

/// Writes the mod (`mod.ini`, `randomizer.json`, the `.bps` patches of the tables that change) in `dir`.
pub fn write_mod(game: &Tables, run: &Run, dir: &Path, seed: &str, opt: &Options) -> Result<Manifest, String> {
    let files = dir.join("files");
    if files.exists() {
        std::fs::remove_dir_all(&files).map_err(|e| String::from(fail("fs.writeFailed").with("path", files.display()).detail(e)))?;
    }
    let now = &run.tables;
    let logic = game.logic_dir();
    for (folder, name, before, after) in [
        (logic, "unitbase.dat", &game.unit, &now.unit),
        (logic, "unitstat.dat", &game.stat, &now.stat),
        (logic, "command.dat", &game.command, &now.command),
        (logic, "team.pkb", &game.team, &now.team),
        (game.games_dir(), "games.dat", &game.games, &now.games),
        (logic, "item.dat", &game.item, &now.item),
        (logic, "shop.dat", &game.shop, &now.shop),
        (logic, "usearch.dat", &game.usearch, &now.usearch),
        (logic, "gamerule.dat", &game.gamerule, &now.gamerule),
        (COMMON, "HeadhuntData.dat", &game.headhunt, &now.headhunt),
        (COMMON, "ScoutData.dat", &game.scout, &now.scout),
        (COMMON, "fmt.pkb", &game.fmt, &now.fmt),
    ] {
        if before != after {
            write(&files.join(folder).join(format!("{name}.bps")), &editor::bps(before, after))?;
        }
    }
    let code = String::from_utf8_lossy(&game.code).into_owned();
    write(
        &dir.join("mod.ini"),
        format!(
            "[mod]\nname = Randomizer {seed}\nversion = {VERSION}.0\nauthor = ie_randomizer\ndescription = Randomizer: {}.\ngame = {}\n",
            opt.summary(seed),
            game.mod_games()
        )
        .as_bytes(),
    )?;
    let manifest = Manifest { tool: "ie_randomizer".into(), version: VERSION, seed: seed.to_string(), options: *opt, game: code, changed: run.changed.clone() };
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
    manifest.serialize(&mut ser).map_err(|e| String::from(fail("fs.writeFailed").with("path", dir.display()).detail(e)))?;
    out.push(b'\n');
    write(&dir.join("randomizer.json"), ascii_json(&String::from_utf8_lossy(&out)).as_bytes())?;
    Ok(manifest)
}

/// JSON text with its non-ASCII characters escaped (`\u00e9`), as Python's `json.dumps` writes it.
fn ascii_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

/// The seed of a mod folder made by the randomizer (its `randomizer.json`), if it is one.
pub fn manifest_of(mod_dir: &Path) -> Option<Manifest> {
    let text = std::fs::read(mod_dir.join("randomizer.json")).ok()?;
    let m: Manifest = serde_json::from_slice(&text).ok()?;
    (m.tool == "ie_randomizer").then_some(m)
}

/// Where the spoiler of a randomizer mod is kept: out of the mod, in the player's folder.
pub fn spoiler_path(root: &Path, id: &str) -> PathBuf {
    root.join("randomizer").join(format!("{id}.spoiler.txt"))
}

/// What the page shows of a generated mod.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Generated {
    pub id: String,
    pub name: String,
    pub seed: String,
    pub changed: Changed,
}

/// Makes the mod for the version `v` from its cartridge's tables, installs it in `mods/`, turns it on
/// and turns off the other randomizer mods of that version (two would fight over the same tables).
pub fn generate(game: &Tables, root: &Path, v: &crate::cartridge::Version, seed: &str, opt: &Options) -> Result<Generated, String> {
    let seed = clean_seed(seed)?;
    let id = mod_id(game, &seed);
    let dir = root.join("mods").join(&id);
    let run = run(game, &seed, opt);
    let manifest = write_mod(game, &run, &dir, &seed, opt)?;
    write(&spoiler_path(root, &id), run.spoiler.as_bytes())?;
    for m in crate::mods::list_for(root, v) {
        if m.enabled && m.id != id && manifest_of(&root.join("mods").join(&m.id)).is_some() {
            crate::mods::set_enabled_for(root, v, &m.id, false)?;
        }
    }
    crate::mods::set_enabled_for(root, v, &id, true)?;
    Ok(Generated { id, name: format!("Randomizer {seed}"), seed, changed: manifest.changed })
}

/// The seed of the randomizer mod turned on for version `v` (the last one in the load order), if any.
pub fn enabled_seed(root: &Path, v: &crate::cartridge::Version) -> Option<String> {
    crate::mods::list_for(root, v).iter().filter(|m| m.enabled && !m.id.ends_with(".zip")).filter_map(|m| manifest_of(&root.join("mods").join(&m.id))).next_back().map(|m| m.seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers Python gives (3.13): `r = random.Random("hello")`, then random(), getrandbits through
    /// randbelow, shuffle and uniform; and Python's seeding of the tool's sections.
    #[test]
    fn draws_like_python() {
        let mut r = PyRandom::new("hello");
        assert_eq!(r.random(), PYTHON_HELLO_RANDOM);
        let mut r = PyRandom::new("hello");
        let mut v: Vec<u32> = (0..10).collect();
        r.shuffle(&mut v);
        assert_eq!(v, PYTHON_HELLO_SHUFFLE);
        let mut r = PyRandom::new("");
        assert_eq!(r.below(1000), PYTHON_EMPTY_BELOW_1000);
        let mut r = rng("hello", "recruit_costs");
        assert_eq!(r.uniform(0.5, 1.5), PYTHON_SECTION_UNIFORM);
        // a text whose bytes start with a zero: the big number has fewer words
        assert_eq!(PyRandom::new("\u{0}a").random(), 0.33944202963739156);
        // round() of Python: half to even
        assert_eq!((py_round(2.5), py_round(3.5), py_round(-0.5)), (2, 4, 0));
        assert_eq!(ascii_json("\"été 🎲\""), "\"\\u00e9t\\u00e9 \\ud83c\\udfb2\"");
    }

    // Filled from Python by `python3 -c` (see the test above); kept as literals so the test needs no Python.
    const PYTHON_HELLO_RANDOM: f64 = 0.3537754404730722;
    const PYTHON_HELLO_SHUFFLE: [u32; 10] = [6, 4, 3, 9, 0, 2, 7, 1, 8, 5];
    const PYTHON_EMPTY_BELOW_1000: usize = 983;
    const PYTHON_SECTION_UNIFORM: f64 = 0.813735118391181;

    /// The same mod as the engine's tool, on a real cartridge (kept out of the repositories):
    ///   IE_TEST_ROM=…/ie2.nds IE_TEST_RANDO_OUT=/tmp/out IE_TEST_RANDO_SEED=hello \
    ///   IE_TEST_RANDO_OPTIONS='{"chaos_levels": true}' cargo test --lib randomizer -- --ignored
    /// then compare with `python3 tools/ie_randomizer.py <rom> <dir> --seed hello --spoiler …`
    /// (the patched tables, mod.ini, randomizer.json and the spoiler).
    #[test]
    #[ignore]
    fn real_cartridge() {
        let (Ok(rom), Ok(out)) = (std::env::var("IE_TEST_ROM"), std::env::var("IE_TEST_RANDO_OUT")) else { return };
        let game = editor::load_tables(Path::new(&rom)).unwrap();
        let seed = std::env::var("IE_TEST_RANDO_SEED").unwrap_or_else(|_| "hello".into());
        let opt: Options = std::env::var("IE_TEST_RANDO_OPTIONS").ok().map(|o| serde_json::from_str(&o).unwrap()).unwrap_or_default();
        let r = run(&game, &seed, &opt);
        let dir = Path::new(&out);
        write_mod(&game, &r, dir, &seed, &opt).unwrap();
        std::fs::write(dir.with_extension("spoiler.txt"), &r.spoiler).unwrap();
        // Raimon's players keep what they know at level 1, and their stats
        let doc = read_doc(&game);
        let after = read_doc(&r.tables);
        for (a, b) in doc.players.iter().zip(&after.players) {
            if a.team == RAIMON {
                assert_eq!((a.fp, a.tp, a.stats, a.element), (b.fp, b.tp, b.stats, b.element), "{}", a.name);
                for i in 0..4 {
                    if a.techniques[i][1] <= 1 {
                        assert_eq!(a.techniques[i], b.techniques[i], "{}", a.name);
                    }
                }
            }
        }
    }

    /// A small game: Raimon (team number 1, players 1 to 16), four opponents, techniques of every kind
    /// (one of two players whose partner needs technique 1), formations, shops, recruits and prices.
    pub(crate) fn synthetic() -> Tables {
        let n = 61;
        let mut unit = vec![0u8; UNIT * n];
        let mut stat = vec![0u8; STAT * n];
        let mut uids = vec![0u8; 2 * n];
        let mut usearch = Vec::new();
        let pos = [0x20u8, 0x40, 0x40, 0x40, 0x40, 0x60, 0x60, 0x60, 0x80, 0x80];
        for i in 1..n {
            let u = &mut unit[i * UNIT..][..UNIT];
            u[..3].copy_from_slice(format!("P{i:02}").as_bytes());
            u[0x40] = 1;
            u[0x41] = if i <= 16 { RAIMON } else { 2 + (i % 4) as u8 };
            u[0x55] = pos[i % 10];
            u[0x5A] = (i % 4) as u8 + 1;
            put16(&mut uids, i * 2, 100 + i as u16);
            let s = &mut stat[i * STAT..][..STAT];
            put16(s, 0, 20 + i as u16);
            put16(s, 2, 100 + i as u16);
            put16(s, 8, 30);
            put16(s, 10, 120 + i as u16);
            for k in 0..7 {
                s[0x10 + k * 4..0x13 + k * 4].copy_from_slice(&[5 + k as u8, 40 + ((i * 7 + k * 13) % 50) as u8, 2]);
            }
            let gk = i % 10 == 0;
            let first = if gk { 27 + (i % 8) as u16 } else { 2 + (i % 9) as u16 };
            let second = if gk { 27 + ((i + 3) % 8) as u16 } else { 11 + (i % 16) as u16 };
            let third = if gk { 35 + (i % 4) as u16 } else { 19 + (i % 8) as u16 };
            let fourth = if i % 5 == 0 { 39 } else if i % 7 == 0 { 1 } else { 35 + (i % 4) as u16 };
            for (k, (t, l)) in [(first, 1u16), (second, 10 + (i % 20) as u16), (third, 30), (fourth, if i % 7 == 0 { 40 } else { EVENT_LEVEL })].into_iter().enumerate() {
                put16(s, 0x2C + k * 4, t);
                put16(s, 0x2E + k * 4, l);
            }
            if (30..50).contains(&i) {
                let mut r = vec![0u8; SEARCH];
                r[0x10..0x13].copy_from_slice(format!("P{i:02}").as_bytes());
                r[0x28] = (i % 4) as u8 + 1;
                put16(&mut r, 0x2A, 100 + i as u16);
                r[0x2C] = if i == 49 { NOT_RECRUITABLE } else { 1 + (i % 5) as u8 };
                r[0x2D] = pos[i % 10] >> 5;
                usearch.extend_from_slice(&r);
            }
        }
        let mut command = vec![0u8; COMMAND * 41];
        let mut strs = vec![0u8; 32 * 41];
        for id in 1..=40usize {
            let c = &mut command[id * COMMAND..][..COMMAND];
            c[0] = match id {
                1..=10 => 7,
                11..=18 => 5,
                19..=26 => 6,
                27..=34 => 8,
                35..=38 => 9,
                39 => 7,
                _ => 6,
            };
            put16(c, 6, 10 + (id as u16 * 37) % 90);
            c[8] = (id % 4) as u8 + 1;
            put16(c, 0x14, id as u16);
            if id == 39 {
                c[0x0A] = 1;
                c[0x0B] = 0x0E;
                put16(c, 0x0C, 1);
            }
            if id == 40 {
                c[0x0A] = 1;
                c[0x0B] = 0x17;
                put16(c, 0x0C, 1);
            }
            strs[id * 32..id * 32 + 3].copy_from_slice(format!("T{id:02}").as_bytes());
        }
        let mut team = vec![0u8; TEAM * 5];
        for k in 0..5 {
            let r = &mut team[k * TEAM..][..TEAM];
            r[..6].copy_from_slice(if k == 0 { b"Raimon" } else { b"Others" });
            put16(r, 0x20, k as u16 + 1);
            put16(r, 0x22, 1);
            put16(r, 0x26, k as u16 + 1);
            let members: Vec<usize> = if k == 0 { (1..=16).collect() } else { (17 + (k - 1) * 11..17 + k * 11).collect() };
            put16(r, 0x2E, 100 + members[0] as u16);
            for (i, p) in members.iter().enumerate() {
                put16(r, 0x40 + i * 8, 100 + *p as u16);
                r[0x42 + i * 8] = i as u8 + 1;
            }
        }
        let mut games = vec![0u8; MATCH * 6];
        for k in 0..5 {
            let g = &mut games[k * MATCH..][..MATCH];
            put16(g, 0, 2 + (k % 4) as u16);
            g[3] = 10 + 7 * k as u8;
            g[0x0A] = if k == 4 { 21 } else { 1 }; // the last match: a 4 against 4 rule (84)
        }
        let mut fmt = vec![0u8; FORMATION * 3];
        for (k, (name, roles)) in [("4-4-2", [1u8, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4]), ("3-5-2", [1, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4]), ("4-3-3", [1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4])].iter().enumerate() {
            fmt[k * FORMATION + 5..k * FORMATION + 5 + name.len()].copy_from_slice(name.as_bytes());
            for (i, r) in roles.iter().enumerate() {
                fmt[k * FORMATION + 0x40 + i * 136] = *r;
            }
        }
        let mut item = vec![0u8; ITEM * 11];
        for id in 1..=10usize {
            item[id * ITEM..id * ITEM + 3].copy_from_slice(format!("I{id:02}").as_bytes());
            item[id * ITEM + 0x21] = match id {
                1..=4 => 22,
                5..=6 => 23,
                7 => 12,
                _ => 1,
            };
        }
        let mut shop = vec![0u8; SHOP * 3];
        for (k, ids) in [vec![1u16, 5, 7, 8], vec![2, 3, 9], vec![4, 6, 10, 8]].iter().enumerate() {
            for (i, x) in ids.iter().enumerate() {
                put16(&mut shop, k * SHOP + i * 2, *x);
            }
        }
        let prices = |costs: &[u16]| {
            let mut d = (costs.len() as u16).to_le_bytes().to_vec();
            for c in costs {
                d.extend_from_slice(&5u16.to_le_bytes());
                d.extend_from_slice(&c.to_le_bytes());
            }
            d
        };
        Tables {
            unit,
            stat,
            command,
            strs,
            uids,
            team,
            fmt,
            games,
            gamerule: Vec::new(),
            bgm: Vec::new(),
            item,
            shop,
            shopname: b"A\r\nB\r\nC".to_vec(),
            wearset: Vec::new(),
            usearch,
            headhunt: prices(&[1, 50, 100, 200, 30]),
            scout: prices(&[1, 40, 80, 120, 15]),
            layout: editor::Layout::Ie2,
            code: *b"BEEF",
        }
    }

    fn all_chaos() -> Options {
        Options { chaos_techniques: true, chaos_opponents: true, chaos_elements: true, chaos_levels: true, chaos_kits: true, ..Options::default() }
    }

    #[test]
    fn same_seed_same_tables() {
        let game = synthetic();
        for opt in [Options::default(), all_chaos(), Options { same_element: true, keep_captains: false, ..Options::default() }] {
            let a = run(&game, "hello", &opt);
            let b = run(&game, "hello", &opt);
            assert!(a.tables.stat == b.tables.stat && a.tables.team == b.tables.team && a.tables.shop == b.tables.shop && a.tables.games == b.tables.games);
            assert_eq!(a.spoiler, b.spoiler);
            assert!(a.changed.players.is_some() && a.changed.teams.is_some());
            let c = run(&game, "another seed", &opt);
            assert!(c.tables.stat != a.tables.stat || c.tables.team != a.tables.team, "another seed, another game");
        }
    }

    #[test]
    fn raimon_and_shared_techniques_stay() {
        let game = synthetic();
        let before = read_doc(&game);
        for opt in [Options::default(), all_chaos(), Options { same_element: true, ..Options::default() }] {
            for seed in ["a", "b", "c", "hello", "42"] {
                let r = run(&game, seed, &opt);
                let after = read_doc(&r.tables);
                let movable = movable(&before);
                assert!(!movable.contains_key(&1) && !movable.contains_key(&39) && !movable.contains_key(&40), "a partner's technique and those of two players stay");
                for (a, b) in before.players.iter().zip(&after.players) {
                    for i in 0..4 {
                        let [tech, level] = a.techniques[i];
                        // what Raimon knows at level 1, techniques learnt by an event, those of several players
                        // and the one a partner needs never move; the level of a slot never changes
                        if (a.team == RAIMON && level <= 1) || level == EVENT_LEVEL || !movable.contains_key(&tech) {
                            assert_eq!(a.techniques[i], b.techniques[i], "{seed}: {} slot {i}", a.name);
                        }
                        assert_eq!(level, b.techniques[i][1]);
                        // goalkeepers keep catches
                        if before.techniques.iter().any(|t| t.id == tech && t.kind == 8) {
                            assert!(before.techniques.iter().any(|t| t.id == b.techniques[i][0] && t.kind == 8), "{seed}: {} lost a catch", a.name);
                        }
                    }
                    let learnt: Vec<u16> = b.techniques.iter().map(|t| t[0]).filter(|&t| t != 0).collect();
                    let unique: HashSet<u16> = learnt.iter().copied().collect();
                    let was: HashSet<u16> = a.techniques.iter().map(|t| t[0]).filter(|&t| t != 0).collect();
                    assert!(unique.len() == learnt.len() || was.len() < 4, "{seed}: {} learns a technique twice", a.name);
                    if a.team == RAIMON {
                        assert_eq!((a.fp, a.tp, a.stats, a.element), (b.fp, b.tp, b.stats, b.element), "{seed}: Raimon's {}", a.name);
                    }
                }
                // Raimon's team keeps its players; no Raimon player joins an opponent
                let raimon: HashSet<u16> = (1..=16).map(|i| 100 + i).collect();
                for (a, b) in before.teams.iter().zip(&after.teams) {
                    if a.number == RAIMON as u16 {
                        assert_eq!(a.members, b.members);
                        if !opt.chaos_kits {
                            assert_eq!(a.kit, b.kit);
                        }
                    } else {
                        assert!(b.members.iter().all(|m| !raimon.contains(&m.0)), "{seed}: a Raimon player in {}", b.id);
                        if opt.keep_captains {
                            assert!(b.members.iter().any(|m| m.0 == a.captain), "{seed}: the captain stays");
                        }
                        let uids: HashSet<u16> = b.members.iter().map(|m| m.0).collect();
                        assert_eq!(uids.len(), b.members.len(), "{seed}: a player twice in a team");
                    }
                }
                // the opponent of a 4 against 4 match keeps its formation (team number 2 plays rule 84)
                assert_eq!(u16_at(&r.tables.team, TEAM + 0x22), u16_at(&game.team, TEAM + 0x22));
                // shops: same items in all, keys stay, no shop sells an item twice
                let mut a_items: Vec<u16> = before.shops.iter().flat_map(|s| s.items.clone()).collect();
                let mut b_items: Vec<u16> = after.shops.iter().flat_map(|s| s.items.clone()).collect();
                a_items.sort();
                b_items.sort();
                assert_eq!(a_items, b_items);
                assert_eq!(after.shops[0].items[2], 7, "the key stays");
                for s in &after.shops {
                    assert_eq!(s.items.iter().collect::<HashSet<_>>().len(), s.items.len());
                }
                // the story's own line of recruitment (cost 1) stays; the others are multiples of 5
                assert_eq!(u16_at(&r.tables.headhunt, 4), 1);
                assert!(after.transfer_prices.iter().skip(1).all(|p| p.cost >= 5 && p.cost % 5 == 0));
                // the player search follows the elements
                for at in (0..r.tables.usearch.len()).step_by(SEARCH) {
                    let uid = u16_at(&r.tables.usearch, at + 0x2A);
                    let p = after.players.iter().find(|p| p.uid == uid).unwrap();
                    assert_eq!(r.tables.usearch[at + 0x28], p.element);
                }
            }
        }
    }

    #[test]
    fn an_option_off_leaves_the_others_alone() {
        let game = synthetic();
        let all = run(&game, "hello", &Options::default());
        let no_shops = run(&game, "hello", &Options { shops: false, ..Options::default() });
        assert_eq!(no_shops.tables.shop, game.shop);
        assert_ne!(all.tables.shop, game.shop);
        assert_eq!(all.tables.stat, no_shops.tables.stat);
        assert_eq!(all.tables.team, no_shops.tables.team);
        let none = Options { techniques: false, opponents: false, formations: false, kits: false, shops: false, recruits: false, recruit_costs: false, ..Options::default() };
        let r = run(&game, "hello", &none);
        assert!(r.tables.stat == game.stat && r.tables.team == game.team && r.tables.headhunt == game.headhunt);
        assert_eq!(r.changed, Changed::default());
        assert_eq!(none.summary("x"), "seed x, no techniques, no opponents, no formations, no kits, no shops, no recruits, no recruit_costs");
        assert_eq!(Options::default().summary("hello"), "seed hello, default options");
    }

    #[test]
    fn seeds_and_mod_ids() {
        let game = synthetic();
        assert_eq!(clean_seed("  hello ").unwrap(), "hello");
        assert!(clean_seed("").is_err() && clean_seed("a\nb").is_err() && clean_seed(&"x".repeat(SEED_MAX + 1)).is_err());
        assert_eq!(mod_id(&game, "hello"), "randomizer-ie2fr-hello");
        let odd = mod_id(&game, "Été 42");
        assert!(odd.starts_with("randomizer-ie2fr-t-42-") && odd != mod_id(&game, "été 42"), "{odd}");
        assert!(mod_id(&game, "雷門").starts_with("randomizer-ie2fr-"));
    }

    #[test]
    fn generate_installs_and_turns_the_others_off() {
        let root = std::env::temp_dir().join(format!("ie-rando-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let v = crate::cartridge::version_of("BEEF").unwrap();
        let game = synthetic();
        let a = generate(&game, &root, v, "hello", &Options::default()).unwrap();
        assert_eq!((a.id.as_str(), a.name.as_str()), ("randomizer-ie2fr-hello", "Randomizer hello"));
        let dir = root.join("mods").join(&a.id);
        let ini = std::fs::read_to_string(dir.join("mod.ini")).unwrap();
        assert!(ini.contains("name = Randomizer hello\n") && ini.contains("game = BEEF, BEBF\n"), "{ini}");
        let m = manifest_of(&dir).unwrap();
        assert_eq!((m.seed.as_str(), m.version, m.options), ("hello", VERSION, Options::default()));
        assert!(dir.join("files/data_iz/logic/fr/unitstat.dat.bps").is_file());
        // the spoiler stays out of the mod
        assert!(spoiler_path(&root, &a.id).is_file());
        assert!(!std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("spoiler")));
        assert_eq!(enabled_seed(&root, v).as_deref(), Some("hello"));
        let b = generate(&game, &root, v, "other", &all_chaos()).unwrap();
        let mods = crate::mods::list_for(&root, v);
        assert!(mods.iter().any(|m| m.id == b.id && m.enabled) && mods.iter().any(|m| m.id == a.id && !m.enabled));
        assert_eq!(enabled_seed(&root, v).as_deref(), Some("other"));
        // the mod is read back by the engine's own reader of patches
        let patch = std::fs::read(root.join("mods").join(&b.id).join("files/data_iz/logic/fr/team.pkb.bps")).unwrap();
        assert_eq!(crate::editor::bps_apply(&patch, &game.team).unwrap(), run(&game, "other", &all_chaos()).tables.team);
        let _ = std::fs::remove_dir_all(&root);
    }
}
