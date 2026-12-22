//! The online avatar editor's pictures (roadmap 5.2): an IE1 field character built part by part
//! (head, palettes, body type, outfit, colours). The launcher holds no game art: every picture is
//! drawn here at run time from the player's own cartridge, with the same rules as the engine
//! (`runtime/src/ie1_sprite_sheet.cpp`, engine `docs/online/IE1-AVATAR.md`), so the preview is
//! what other players see. Without a cartridge the editor shows a neutral silhouette.
//!
//! How the game builds a field character: the record of `data_iz/logic/<lang>/unitbase.dat`
//! (0x60 bytes, ID at +0x42) gives the head sprite (+0x48, key `id * 100 + 50`), the head palette
//! (+0x4A), the body type (+0x54) and the outfit (+0x50); the outfit's 12-byte entry of
//! `data_iz/logic/wearset.dat` gives the body sprite (+4, key `type * 10000 + body * 100 + 50`) and
//! its palette (+6). Sprites are in `data_iz/spr/char/pch` (heads) and `pcb` (bodies), palettes in
//! `pph` and `ppb` (`.pkh` index, `.pkb` data).

use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::nds::NdsFile;

/// An avatar as the server stores it (`ie_protocol::Ie1Avatar`): the same field names on the
/// wire and in the interface.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Avatar {
    pub head: u16,
    pub head_palette: u16,
    #[serde(default)]
    pub body_type: u8,
    pub outfit: u16,
    #[serde(default)]
    pub body_palette: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hair: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit1: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit2: Option<u16>,
}

impl Avatar {
    /// The server's ranges (`ie_protocol::Ie1Avatar::validate`).
    pub fn in_range(&self) -> bool {
        let colour = |c: Option<u16>| c.is_none_or(|c| c <= 0x7FFF);
        (1..=4095).contains(&self.head)
            && (1..=9999).contains(&self.head_palette)
            && self.body_type <= 1
            && (1..=1023).contains(&self.outfit)
            && self.body_palette <= 9999
            && colour(self.hair)
            && colour(self.skin)
            && colour(self.kit1)
            && colour(self.kit2)
    }
}

fn rd16(d: &[u8], at: usize) -> u16 {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
fn rd32(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// A pack of sprites or palettes (`.pkh` index + `.pkb` data).
#[derive(Default)]
struct Pack {
    entries: BTreeMap<u32, (usize, usize)>,
    data: Vec<u8>,
    palettes: bool,
}

impl Pack {
    fn parse(pkh: &[u8], data: Vec<u8>, palettes: bool) -> Option<Pack> {
        if pkh.len() < 0x30 || &pkh[..8] != b"PackNum " {
            return None;
        }
        let count = rd16(pkh, 0x16) as usize;
        let stride = if palettes { 4 } else { 12 };
        if count == 0 || 0x30 + count * stride > pkh.len() {
            return None;
        }
        let mut entries = BTreeMap::new();
        for i in 0..count {
            let at = 0x30 + i * stride;
            let (off, size) = if palettes { (i * 32, 32) } else { (rd32(pkh, at + 4) as usize, rd32(pkh, at + 8) as usize) };
            if off.checked_add(size)? > data.len() {
                return None;
            }
            entries.insert(rd32(pkh, at), (off, size));
        }
        Some(Pack { entries, data, palettes })
    }

    fn has(&self, key: u32) -> bool {
        self.entries.contains_key(&key)
    }

    fn sprite(&self, key: u32) -> Option<Sheet> {
        if self.palettes {
            return None;
        }
        let &(off, size) = self.entries.get(&key)?;
        Sheet::parse(&crate::art::lz10(&self.data[off..off + size])?)
    }

    fn palette(&self, key: u32) -> Option<[u16; 16]> {
        if !self.palettes {
            return None;
        }
        let &(off, _) = self.entries.get(&key)?;
        let mut p = [0u16; 16];
        for (i, c) in p.iter_mut().enumerate() {
            *c = rd16(&self.data, off + 2 * i);
        }
        Some(p)
    }
}

struct Piece {
    x: i16,
    y: i16,
    w: usize,
    h: usize,
    offset: usize,
}

/// The head sheet and palette, the body sheet and palette, and the colours of one avatar.
type CharacterParts = (Sheet, [u16; 16], Sheet, [u16; 16], Colours);

/// One sprite file: animations (cell, length in 60 Hz frames; mirrored flag), cells, 4-bit pixels.
struct Sheet {
    anims: Vec<(bool, Vec<(u16, u32)>)>,
    cells: Vec<Vec<Piece>>,
    pixels: Vec<u8>,
}

impl Sheet {
    fn parse(d: &[u8]) -> Option<Sheet> {
        if rd32(d, 0) < 2 {
            return None;
        }
        let (a_off, a_size, p_off, p_size) = (rd32(d, 4) as usize, rd32(d, 8) as usize, rd32(d, 12) as usize, rd32(d, 16) as usize);
        if a_off.checked_add(a_size)? > d.len() || p_off.checked_add(p_size)? > d.len() {
            return None;
        }
        let base = a_off;
        let (anim_table, cell_table) = (rd32(d, base) as usize, rd32(d, base + 4) as usize);
        if anim_table >= a_size || cell_table >= a_size {
            return None;
        }
        let nanim = rd32(d, base + anim_table) as usize;
        if nanim == 0 || nanim > 512 || anim_table + 4 + 4 * nanim > a_size {
            return None;
        }
        let mut anims = Vec::with_capacity(nanim);
        for i in 0..nanim {
            let p = rd32(d, base + anim_table + 4 + 4 * i) as usize;
            if p + 8 > a_size {
                return None;
            }
            let at = base + p;
            let nframes = rd32(d, at) as usize;
            if nframes == 0 || nframes > 64 || p + 8 + 8 * nframes > a_size {
                return None;
            }
            let mirrored = rd32(d, at + 4) & 0x1000_0000 != 0;
            let frames = (0..nframes).map(|f| (rd16(d, at + 8 + 8 * f), rd32(d, at + 12 + 8 * f).clamp(1, 600))).collect();
            anims.push((mirrored, frames));
        }
        let ncells = rd16(d, base + cell_table) as usize;
        if ncells == 0 || ncells > 1024 || cell_table + 4 + 4 * ncells > a_size {
            return None;
        }
        const DIMS: [[(usize, usize); 4]; 3] = [
            [(8, 8), (16, 16), (32, 32), (64, 64)],
            [(16, 8), (32, 8), (32, 16), (64, 32)],
            [(8, 16), (8, 32), (16, 32), (32, 64)],
        ];
        let mut cells = Vec::with_capacity(ncells);
        for i in 0..ncells {
            let p = rd32(d, base + cell_table + 4 + 4 * i) as usize;
            if p + 12 > a_size {
                return None;
            }
            let at = base + p;
            let npieces = rd32(d, at + 8) as usize;
            if npieces > 16 || p + 12 + 16 * npieces > a_size {
                return None;
            }
            let mut pieces = Vec::with_capacity(npieces);
            for k in 0..npieces {
                let q = at + 12 + 16 * k;
                let attr = rd32(d, q + 4);
                let shape = ((attr >> 14) & 3) as usize;
                if shape == 3 {
                    return None;
                }
                let (w, h) = DIMS[shape][(attr >> 30) as usize];
                let offset = rd32(d, q + 12) as usize;
                if offset + w * h / 2 > p_size {
                    return None;
                }
                pieces.push(Piece { x: rd16(d, q) as i16, y: rd16(d, q + 2) as i16, w, h, offset });
            }
            cells.push(pieces);
        }
        if anims.iter().any(|(_, f): &(bool, Vec<(u16, u32)>)| f.iter().any(|&(c, _)| c as usize >= cells.len())) {
            return None;
        }
        Some(Sheet { anims, cells, pixels: d[p_off..p_off + p_size].to_vec() })
    }

    fn frame_index(&self, anim: usize, t60: u64) -> Option<usize> {
        let frames = &self.anims.get(anim)?.1;
        let total: u64 = frames.iter().map(|f| u64::from(f.1)).sum();
        let mut t = t60 % total.max(1);
        for (i, f) in frames.iter().enumerate() {
            if t < u64::from(f.1) {
                return Some(i);
            }
            t -= u64::from(f.1);
        }
        Some(frames.len() - 1)
    }

    /// How many pixels use each colour in the field animations (0..15).
    fn usage(&self) -> [u32; 16] {
        let mut n = [0u32; 16];
        let mut seen = vec![false; self.cells.len()];
        for (_, frames) in self.anims.iter().take(16) {
            for &(c, _) in frames {
                let c = c as usize;
                if seen[c] {
                    continue;
                }
                seen[c] = true;
                for pc in &self.cells[c] {
                    for i in 0..pc.w * pc.h {
                        let b = self.pixels[pc.offset + i / 2];
                        n[usize::from(if i & 1 == 1 { b >> 4 } else { b & 15 })] += 1;
                    }
                }
            }
        }
        n
    }

    fn draw(&self, anim: usize, frame: usize, pal: &[u16; 16], rgba: &mut [u8]) {
        let (mirrored, frames) = &self.anims[anim];
        for pc in &self.cells[frames[frame].0 as usize] {
            for y in 0..pc.h {
                for x in 0..pc.w {
                    let i = y * pc.w + x;
                    let b = self.pixels[pc.offset + i / 2];
                    let c = if i & 1 == 1 { b >> 4 } else { b & 15 };
                    if c == 0 {
                        continue;
                    }
                    let mut px = i32::from(pc.x) + x as i32;
                    let py = i32::from(pc.y) + y as i32;
                    if *mirrored {
                        px = 31 - px;
                    }
                    if !(0..32).contains(&px) || !(0..32).contains(&py) {
                        continue;
                    }
                    let col = pal[usize::from(c)];
                    let t = &mut rgba[(py as usize * 32 + px as usize) * 4..][..4];
                    t.copy_from_slice(&[expand5(col), expand5(col >> 5), expand5(col >> 10), 255]);
                }
            }
        }
    }
}

fn expand5(v: u16) -> u8 {
    let v = (v & 31) as u8;
    (v << 3) | (v >> 2)
}

// --- Colours (the same integer maths as the engine, so the ramps found are the same) -----------

fn luma(c: u16) -> i32 {
    3 * i32::from(c & 31) + 6 * i32::from((c >> 5) & 31) + i32::from((c >> 10) & 31)
}

/// Hue in degrees, -1 for a grey (saturation under 20 %).
fn hue(c: u16) -> i32 {
    let (r, g, b) = (i32::from(c & 31), i32::from((c >> 5) & 31), i32::from((c >> 10) & 31));
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    if mx == 0 || d * 5 < mx {
        return -1;
    }
    let h = if mx == r {
        if g >= b { 60 * (g - b) / d } else { 360 - 60 * (b - g) / d }
    } else if mx == g {
        120 + 60 * (b - r) / d
    } else {
        240 + 60 * (r - g) / d
    };
    h % 360
}

fn same_ramp(a: u16, b: u16) -> bool {
    let (ha, hb) = (hue(a), hue(b));
    if ha < 0 || hb < 0 {
        return ha < 0 && hb < 0;
    }
    let d = (ha - hb).abs();
    d.min(360 - d) <= 40
}

pub const HAIR_RAMP: [usize; 3] = [10, 11, 12];
pub const SKIN_RAMP: [usize; 3] = [13, 14, 15];

/// The outfit's colour ramps: runs of used indices 4..12 that get lighter with a close hue,
/// most pixels first (0 transparent, 1 outline, 2..3 shoes, 13..15 skin).
fn kit_ramps(pal: &[u16; 16], usage: &[u32; 16]) -> Vec<Vec<usize>> {
    let mut ramps: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    for i in 4..=12 {
        if usage[i] == 0 {
            if !cur.is_empty() {
                ramps.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let continues = cur.last().is_some_and(|&p| luma(pal[i]) > luma(pal[p]) && same_ramp(pal[i], pal[p]));
        if !continues && !cur.is_empty() {
            ramps.push(std::mem::take(&mut cur));
        }
        cur.push(i);
    }
    if !cur.is_empty() {
        ramps.push(cur);
    }
    let weight = |r: &Vec<usize>| r.iter().map(|&i| u64::from(usage[i])).sum::<u64>();
    ramps.sort_by_key(|r| std::cmp::Reverse(weight(r))); // stable: equal weights keep their order
    ramps
}

/// Gives a ramp the colour `c` as its lightest shade, the others darkened as they were.
fn recolor(pal: &mut [u16; 16], idx: &[usize], c: u16) {
    let rf = idx.iter().map(|&i| luma(pal[i])).max().unwrap_or(0);
    let (cr, cg, cb) = (i32::from(c & 31), i32::from((c >> 5) & 31), i32::from((c >> 10) & 31));
    for &i in idx {
        if rf == 0 {
            pal[i] = c & 0x7FFF;
            continue;
        }
        let l = luma(pal[i]);
        let f = |v: i32| ((v * l + rf / 2) / rf).min(31) as u16;
        pal[i] = f(cr) | (f(cg) << 5) | (f(cb) << 10);
    }
}

/// The lightest colour of a ramp (what the editor's swatch shows).
fn lightest(pal: &[u16; 16], idx: &[usize]) -> Option<u16> {
    idx.iter().map(|&i| pal[i]).max_by_key(|&c| luma(c))
}

// --- The cartridge's files ---------------------------------------------------------------------

struct Files {
    unitbase: Vec<u8>,
    wearset: Vec<u8>,
    heads: Pack,
    head_pals: Pack,
    bodies: Pack,
    body_pals: Pack,
}

impl Files {
    fn read<R: Read + Seek>(nds: &mut NdsFile<R>) -> Option<Files> {
        let mut file = |p: &str| nds.read_file(p).ok().flatten();
        let mut pack = |name: &str, palettes: bool| {
            let base = format!("data_iz/spr/char/{name}");
            Pack::parse(&file(&format!("{base}.pkh"))?, file(&format!("{base}.pkb"))?, palettes)
        };
        let heads = pack("pch", false)?;
        let head_pals = pack("pph", true)?;
        let bodies = pack("pcb", false)?;
        let body_pals = pack("ppb", true)?;
        let wearset = nds.read_file("data_iz/logic/wearset.dat").ok().flatten()?;
        let lang = nds.langs().first().copied().unwrap_or("en");
        let unitbase = nds
            .read_lang_file("data_iz/logic", "unitbase.dat")
            .ok()
            .flatten()
            .or_else(|| nds.read_file(&format!("data_iz/logic/{lang}/unitbase.dat")).ok().flatten())?;
        Some(Files { unitbase, wearset, heads, head_pals, bodies, body_pals })
    }

    fn outfit_body(&self, outfit: u16) -> Option<(u8, u16)> {
        let w = usize::from(outfit) * 12;
        let e = self.wearset.get(w..w + 12)?;
        (e[4] != 0).then(|| (e[4], u16::from_le_bytes([e[6], e[7]])))
    }

    fn body_key(body_type: u8, body: u8) -> u32 {
        u32::from(if body_type == 2 { 0 } else { body_type }) * 10000 + u32::from(body) * 100 + 50
    }

    /// The avatar's sheets and palettes (colours applied); `None` when a part is not on this cartridge.
    fn character(&self, a: &Avatar) -> Option<CharacterParts> {
        if !a.in_range() {
            return None;
        }
        let (body, own_pal) = self.outfit_body(a.outfit)?;
        let head = self.heads.sprite(u32::from(a.head) * 100 + 50)?;
        let body = self.bodies.sprite(Self::body_key(a.body_type, body))?;
        let mut hp = self.head_pals.palette(u32::from(a.head_palette))?;
        let mut bp = self.body_pals.palette(u32::from(if a.body_palette != 0 { a.body_palette } else { own_pal }))?;
        if head.anims.len() < 16 || body.anims.len() < 16 {
            return None;
        }
        let ramps = kit_ramps(&bp, &body.usage());
        if let Some(c) = a.hair {
            recolor(&mut hp, &HAIR_RAMP, c);
        }
        if let Some(c) = a.skin {
            recolor(&mut hp, &SKIN_RAMP, c);
            recolor(&mut bp, &SKIN_RAMP, c);
        }
        if let (Some(c), Some(r)) = (a.kit1, ramps.first()) {
            recolor(&mut bp, r, c);
        }
        if let (Some(c), Some(r)) = (a.kit2, ramps.get(1)) {
            recolor(&mut bp, r, c);
        }
        let colours = Colours {
            hair: lightest(&hp, &HAIR_RAMP),
            skin: lightest(&hp, &SKIN_RAMP),
            kit1: ramps.first().and_then(|r| lightest(&bp, r)),
            kit2: ramps.get(1).and_then(|r| lightest(&bp, r)),
        };
        Some((head, hp, body, bp, colours))
    }
}

/// The colours an avatar shows now (lightest shade of each ramp), for the editor's swatches.
#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
pub struct Colours {
    pub hair: Option<u16>,
    pub skin: Option<u16>,
    pub kit1: Option<u16>,
    pub kit2: Option<u16>,
}

/// Draws an avatar's animation `anim` (0..7 standing facing north clockwise, 8..15 walking) at
/// `t60` into 32x32 RGBA. `None` when a part is not on this cartridge.
fn render_parts(head: &Sheet, hp: &[u16; 16], body: &Sheet, bp: &[u16; 16], anim: usize, t60: u64) -> Option<Vec<u8>> {
    let (b, h) = (body.frame_index(anim, t60)?, head.frame_index(anim, t60)?);
    let mut rgba = vec![0u8; 32 * 32 * 4];
    body.draw(anim, b, bp, &mut rgba);
    head.draw(anim, h, hp, &mut rgba);
    Some(rgba)
}

/// Standard base64 (RFC 4648, with padding).
fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(char::from(ABC[(n >> (18 - 6 * k)) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn data_url(png: Vec<u8>) -> String {
    format!("data:image/png;base64,{}", base64(&png))
}

// --- What the editor asks for -----------------------------------------------------------------

/// A head the editor offers: its sprite, the palettes the game's characters give it, and the
/// name of the first character that has it (in the cartridge's language).
#[derive(Debug, Clone, Serialize)]
pub struct HeadChoice {
    pub head: u16,
    pub palettes: Vec<u16>,
    pub name: String,
}

/// An outfit the editor offers: its `wearset.dat` entry, the body types it exists in, and the
/// palettes of the other outfits drawn with the same body (its colour variants).
#[derive(Debug, Clone, Serialize)]
pub struct OutfitChoice {
    pub outfit: u16,
    pub body_types: Vec<u8>,
    pub palette: u16,
    pub variants: Vec<u16>,
}

/// Everything the editor can choose from on this cartridge, with two pictures to cut the
/// thumbnails from (`heads_sheet`: each head on its own, `outfits_sheet`: each outfit on its own,
/// 32x32 cells, 16 per row, in list order).
#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    pub cartridge: String,
    pub heads: Vec<HeadChoice>,
    pub outfits: Vec<OutfitChoice>,
    /// Each look of the server's list as an avatar (its head, palette, outfit, body type), the
    /// starting point of a made-to-measure character.
    pub looks: Vec<LookParts>,
    pub heads_sheet: String,
    pub outfits_sheet: String,
    pub columns: usize,
}

/// A look (`ie_protocol::IE1_LOOKS`) as the parts of an avatar.
#[derive(Debug, Clone, Serialize)]
pub struct LookParts {
    pub look: u16,
    pub avatar: Avatar,
}

/// The looks of the server's list (`ie_protocol::IE1_LOOKS`).
const LOOKS: [u16; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 30];

/// An avatar drawn for the editor: the 8 standing facings (north, then clockwise) and the
/// walk facing the screen, each a PNG of 32x32 enlarged 4 times, and the colours it shows.
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub standing: Vec<String>,
    pub walking: Vec<String>,
    /// How long each walking frame lasts (60 Hz frames).
    pub walking_lengths: Vec<u32>,
    pub colours: Colours,
}

const COLUMNS: usize = 16;

/// Packs cells of 32x32 RGBA into one picture, `COLUMNS` per row.
fn sheet_png(cells: &[Vec<u8>]) -> Result<String, String> {
    let rows = cells.len().div_ceil(COLUMNS).max(1);
    let (w, h) = (COLUMNS * 32, rows * 32);
    let mut px = vec![0u8; w * h * 4];
    for (i, c) in cells.iter().enumerate() {
        let (cx, cy) = ((i % COLUMNS) * 32, (i / COLUMNS) * 32);
        for y in 0..32 {
            let dst = ((cy + y) * w + cx) * 4;
            px[dst..dst + 128].copy_from_slice(&c[y * 128..y * 128 + 128]);
        }
    }
    crate::art::png(w, h, &px, 4, 1).map(data_url)
}

/// Decodes a name of unitbase.dat (Latin-1 on the European cartridges); empty when unreadable.
fn record_name(rec: &[u8]) -> String {
    let raw = &rec[..0x20.min(rec.len())];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let s: String = raw[..end].iter().map(|&b| char::from(b)).collect();
    if s.chars().all(|c| c == ' ' || (!c.is_control() && c != '\u{7f}')) {
        s.trim().to_string()
    } else {
        String::new()
    }
}

impl Files {
    fn catalog(&self, cartridge: &str) -> Result<Catalog, String> {
        // Heads: by sprite, palettes in the order the characters give them.
        let mut heads: Vec<HeadChoice> = Vec::new();
        let mut at_head: BTreeMap<u16, usize> = BTreeMap::new();
        for rec in self.unitbase.chunks_exact(0x60) {
            let (head, pal) = (rd16(rec, 0x48), rd16(rec, 0x4A));
            if head == 0 || pal == 0 || !self.heads.has(u32::from(head) * 100 + 50) || !self.head_pals.has(u32::from(pal)) {
                continue;
            }
            let name = record_name(rec);
            match at_head.get(&head) {
                Some(&i) => {
                    if !heads[i].palettes.contains(&pal) {
                        heads[i].palettes.push(pal);
                    }
                    if heads[i].name.is_empty() {
                        heads[i].name = name;
                    }
                }
                None => {
                    at_head.insert(head, heads.len());
                    heads.push(HeadChoice { head, palettes: vec![pal], name });
                }
            }
        }
        // Outfits: one per (body, palette), with the body types it exists in.
        let mut outfits: Vec<OutfitChoice> = Vec::new();
        let mut seen: BTreeMap<(u8, u16), usize> = BTreeMap::new();
        let mut by_body: BTreeMap<u8, Vec<u16>> = BTreeMap::new();
        for outfit in 1..(self.wearset.len() / 12).min(1024) as u16 {
            let Some((body, pal)) = self.outfit_body(outfit) else { continue };
            let types: Vec<u8> = (0..=1).filter(|&t| self.bodies.has(Self::body_key(t, body))).collect();
            if types.is_empty() || !self.body_pals.has(u32::from(pal)) || seen.contains_key(&(body, pal)) {
                continue;
            }
            seen.insert((body, pal), outfits.len());
            by_body.entry(body).or_default().push(pal);
            outfits.push(OutfitChoice { outfit, body_types: types, palette: pal, variants: Vec::new() });
        }
        for o in &mut outfits {
            if let Some((body, _)) = self.outfit_body(o.outfit) {
                o.variants = by_body.get(&body).cloned().unwrap_or_default();
            }
        }
        let mut looks = Vec::new();
        for rec in self.unitbase.chunks_exact(0x60) {
            let id = rd16(rec, 0x42) & 0xFFF;
            if !LOOKS.contains(&id) || looks.iter().any(|l: &LookParts| l.look == id) {
                continue;
            }
            let a = Avatar {
                head: rd16(rec, 0x48),
                head_palette: rd16(rec, 0x4A),
                body_type: if rec[0x54] == 1 { 1 } else { 0 },
                outfit: rd16(rec, 0x50),
                ..Default::default()
            };
            if self.character(&a).is_some() {
                looks.push(LookParts { look: id, avatar: a });
            }
        }
        // Thumbnails, standing and facing the screen (animation 4).
        let mut head_cells = Vec::with_capacity(heads.len());
        for h in &heads {
            let mut rgba = vec![0u8; 32 * 32 * 4];
            if let (Some(s), Some(p)) = (self.heads.sprite(u32::from(h.head) * 100 + 50), self.head_pals.palette(u32::from(h.palettes[0]))) {
                if s.anims.len() > 4 {
                    s.draw(4, 0, &p, &mut rgba);
                }
            }
            head_cells.push(rgba);
        }
        let mut outfit_cells = Vec::with_capacity(outfits.len());
        for o in &outfits {
            let mut rgba = vec![0u8; 32 * 32 * 4];
            if let Some((body, _)) = self.outfit_body(o.outfit) {
                if let (Some(s), Some(p)) = (self.bodies.sprite(Self::body_key(o.body_types[0], body)), self.body_pals.palette(u32::from(o.palette))) {
                    if s.anims.len() > 4 {
                        s.draw(4, 0, &p, &mut rgba);
                    }
                }
            }
            outfit_cells.push(rgba);
        }
        Ok(Catalog {
            cartridge: cartridge.to_string(),
            heads,
            outfits,
            looks,
            heads_sheet: sheet_png(&head_cells)?,
            outfits_sheet: sheet_png(&outfit_cells)?,
            columns: COLUMNS,
        })
    }

    fn preview(&self, a: &Avatar) -> Result<Option<Preview>, String> {
        let Some((head, hp, body, bp, colours)) = self.character(a) else { return Ok(None) };
        let picture = |anim: usize, t: u64| -> Result<String, String> {
            let rgba = render_parts(&head, &hp, &body, &bp, anim, t).unwrap_or_else(|| vec![0; 32 * 32 * 4]);
            crate::art::png(32, 32, &rgba, 4, 4).map(data_url)
        };
        let standing = (0..8).map(|f| picture(f, 0)).collect::<Result<Vec<_>, _>>()?;
        // The walk facing the screen (animation 12), one picture per frame of the body.
        let mut walking = Vec::new();
        let mut walking_lengths = Vec::new();
        let mut t = 0u64;
        for &(_, len) in &body.anims[12].1 {
            walking.push(picture(12, t)?);
            walking_lengths.push(len);
            t += u64::from(len);
        }
        Ok(Some(Preview { standing, walking, walking_lengths, colours }))
    }
}

/// The last cartridge read (the editor asks many times for the same one).
static CACHE: Mutex<Option<(PathBuf, Arc<Files>)>> = Mutex::new(None);

/// The sprite files of the cartridge `rom`; `None` when it cannot be read or lacks them (the
/// editor then shows a silhouette).
fn files(rom: &Path) -> Option<Arc<Files>> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, f)) = cache.as_ref() {
        if p == rom {
            return Some(f.clone());
        }
    }
    let mut nds = NdsFile::open(rom).ok()?;
    let f = Arc::new(Files::read(&mut nds)?);
    *cache = Some((rom.to_path_buf(), f.clone()));
    Some(f)
}

/// The choices of the player's cartridge `rom` (`cartridge`: its code, echoed back); `None`
/// without a readable cartridge.
pub fn catalog(rom: &Path, cartridge: &str) -> Result<Option<Catalog>, String> {
    files(rom).map(|f| f.catalog(cartridge)).transpose()
}

/// An avatar drawn from the player's cartridge `rom`; `None` without a readable cartridge or
/// when a part is not on it.
pub fn preview(rom: &Path, avatar: &Avatar) -> Result<Option<Preview>, String> {
    if !avatar.in_range() {
        return Ok(None);
    }
    files(rom).map_or(Ok(None), |f| f.preview(avatar))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_match_the_server() {
        let a = Avatar { head: 30, head_palette: 30, body_type: 0, outfit: 431, ..Default::default() };
        assert!(a.in_range());
        assert!(!Avatar { head: 0, ..a }.in_range());
        assert!(!Avatar { head: 4096, ..a }.in_range());
        assert!(!Avatar { body_type: 2, ..a }.in_range());
        assert!(!Avatar { outfit: 1024, ..a }.in_range());
        assert!(!Avatar { body_palette: 10_000, ..a }.in_range());
        assert!(!Avatar { kit2: Some(0x8000), ..a }.in_range());
        // The wire form leaves out the colours that are not set.
        assert_eq!(
            serde_json::to_string(&Avatar { skin: Some(12), ..a }).unwrap(),
            r#"{"head":30,"head_palette":30,"body_type":0,"outfit":431,"body_palette":0,"skin":12}"#
        );
    }

    #[test]
    fn ramps_and_recolour_match_the_engine() {
        // The same cases as the engine's test_online_avatar.
        let mut pal = [0u16; 16];
        pal[10] = 5 | 5 << 5 | 5 << 10;
        pal[11] = 10 | 10 << 5 | 10 << 10;
        recolor(&mut pal, &HAIR_RAMP[..2], 31);
        assert_eq!((pal[11], pal[10]), (31, 16));
        let mut body = [0u16; 16];
        let mut usage = [0u32; 16];
        body[4] = 8 | 2 << 5 | 2 << 10;
        body[5] = 16 | 4 << 5 | 4 << 10;
        body[6] = 2 | 2 << 5 | 16 << 10;
        body[7] = 4 | 4 << 5 | 28 << 10;
        body[9] = 20 | 20 << 5 | 20 << 10;
        usage[4] = 10;
        usage[5] = 10;
        usage[6] = 30;
        usage[7] = 30;
        usage[9] = 5;
        usage[2] = 999;
        assert_eq!(kit_ramps(&body, &usage), vec![vec![6, 7], vec![4, 5], vec![9]]);
        assert_eq!(hue(31), 0);
        assert_eq!(hue(31 << 10), 240);
        assert_eq!(hue(20 | 20 << 5 | 20 << 10), -1);
        assert_eq!(lightest(&body, &[6, 7]), Some(body[7]));
    }

    #[test]
    fn packs_and_names() {
        let mut h = vec![0u8; 0x30 + 8];
        h[..16].copy_from_slice(b"PackNum 20080626");
        h[0x16] = 2;
        h[0x30] = 3;
        h[0x34] = 4;
        let mut data = vec![0u8; 64];
        data[32] = 0x1F;
        let p = Pack::parse(&h, data, true).unwrap();
        assert!(p.has(3) && p.has(4) && !p.has(5));
        assert_eq!(p.palette(4).unwrap()[0], 0x1F);
        assert!(Pack::parse(&h[..0x20], vec![], true).is_none());
        let mut rec = vec![0u8; 0x60];
        rec[..10].copy_from_slice(b"Mark Evans");
        assert_eq!(record_name(&rec), "Mark Evans");
        rec[0] = 0x96;
        rec[1] = 0x01;
        assert_eq!(record_name(&rec), "");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }

    /// With a real dump (development only): `IE1_ROM=<path to a European IE1 .nds>`.
    #[test]
    fn real_cartridge_when_given() {
        let Ok(rom) = std::env::var("IE1_ROM") else { return };
        let c = catalog(Path::new(&rom), "YEEF").expect("catalog").expect("files");
        assert!(c.heads.len() > 100 && c.outfits.len() > 50, "{} heads, {} outfits", c.heads.len(), c.outfits.len());
        assert!(c.heads.iter().any(|h| h.head == 10));
        assert_eq!(c.looks.len(), 16, "every look of the list is on the cartridge");
        let p = preview(Path::new(&rom), &Avatar { head: 10, head_palette: 10, outfit: 401, hair: Some(0x7C1F), ..Default::default() }).expect("preview").expect("parts");
        assert_eq!(p.standing.len(), 8);
        assert!(!p.walking.is_empty());
        assert_eq!(p.colours.hair, Some(0x7C1F));
    }
}
