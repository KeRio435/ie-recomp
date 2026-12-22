//! Inazuma Eleven 3's name pictures (roadmap 7.6): some screens do not write a name with the font,
//! they show a picture of it made when the game was built — the special techniques in the menus
//! (`a_data_replace/command_technique`, red; grey when they cannot be used), the teams on the « VS »
//! screen (`vs_school_name`), the scoreboard (`score_school`) and the penalty screen
//! (`pk_school_name`). When the IE3 editor renames a technique or a team, this module draws the new
//! name into those pictures, in the same style: the game's own font read from the cartridge
//! (`font/FONT8.bcfnt`, `font/FONT12.bcfnt`), the colours, outline, shadow and badge read from the
//! picture itself, the place of the old name. The same drawing as the 3DS engine's
//! `tools/ie3_images.py` (its `docs/IE3-IMAGES.md`), reimplemented here.
//!
//! A picture is an `ARCV` file holding a `CTPK` texture pack with one texture in PICA200 8 × 8
//! Morton tiles: RGBA5551, or LA4 for the grey techniques (`bg`); the new picture keeps every byte
//! of the file but the texels.

use std::collections::BTreeSet;

/// The kinds of name pictures, with the file name pattern of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Technique,
    TechniqueGrey,
    Vs,
    Score,
    Penalty,
}

pub const TECHNIQUE_KINDS: [Kind; 2] = [Kind::Technique, Kind::TechniqueGrey];
pub const TEAM_KINDS: [Kind; 3] = [Kind::Vs, Kind::Score, Kind::Penalty];
/// The folders of `a_data_replace` that hold name pictures.
pub const FOLDERS: [&str; 4] = ["command_technique", "vs_school_name", "score_school", "pk_school_name"];

struct Style {
    font: &'static str,
    bold_x: usize,
    outline: i32,
    shadow: bool,
    left: bool,
    /// Capital height (pixels) the font is stretched to.
    tall: usize,
    tracking: i32,
    space: i32,
    /// A name too wide keeps its first words (the penalty screen shows « Royal »).
    short: bool,
    threshold: u8,
    /// The widest name of the kind among the European cartridge's own pictures (outline included):
    /// what the screens show of a picture.
    room: i32,
}

impl Kind {
    fn style(self) -> Style {
        let tech = Style { font: "FONT8", bold_x: 1, outline: 2, shadow: true, left: true, tall: 8, tracking: 1, space: 2, short: false, threshold: 8, room: 79 };
        match self {
            Kind::Technique | Kind::TechniqueGrey => tech,
            Kind::Vs => Style { font: "FONT12", bold_x: 0, shadow: false, left: false, tall: 12, threshold: 6, room: 96, ..tech },
            Kind::Score => Style { outline: 1, shadow: false, left: false, room: 115, ..tech },
            Kind::Penalty => Style { outline: 1, shadow: false, left: false, short: true, room: 48, ..tech },
        }
    }

    /// The archive path of the picture of technique id / team number `n` (`team.pkb` 0x20).
    pub fn path(self, lang: &str, tree: &str, n: u16) -> String {
        let tag = if tree.ends_with("_ogre") { "ie03o" } else { "ie03" };
        let (folder, file) = match self {
            Kind::Technique => ("command_technique", format!("{tag}_command_tec_bc{n:03}.arc")),
            Kind::TechniqueGrey => ("command_technique", format!("{tag}_command_tec_bg{n:03}.arc")),
            Kind::Vs => ("vs_school_name", format!("{tag}_vs_school_name_{n:03}.arc")),
            Kind::Score => ("score_school", format!("{tag}_score_school_td{n:03}.arc")),
            Kind::Penalty => ("pk_school_name", format!("{tag}_pk_school_name_t{n:03}.arc")),
        };
        format!("{lang}/{tree}/data_iz/a_data_replace/{folder}/data/{file}")
    }

    /// The font file the kind is drawn with (`font/<name>.bcfnt` in the archive).
    pub fn font(self) -> &'static str {
        self.style().font
    }
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// (x, y) of texel k of an 8 × 8 tile (Morton order).
fn morton(k: usize) -> (usize, usize) {
    let (mut x, mut y) = (0, 0);
    for i in 0..3 {
        x |= ((k >> (2 * i)) & 1) << i;
        y |= ((k >> (2 * i + 1)) & 1) << i;
    }
    (x, y)
}

fn morton_of(x: usize, y: usize) -> usize {
    (0..64).find(|&k| morton(k) == (x & 7, y & 7)).unwrap_or(0)
}

type Rgba = [u8; 4];

/// The texture formats of the name pictures (PICA200 numbers).
const RGBA5551: usize = 2;
const LA4: usize = 9;

/// The one texture of an `ARCV` + `CTPK` picture: where its texels are, its size and format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    pub offset: usize,
    pub width: usize,
    pub height: usize,
    pub format: usize,
}

impl Texture {
    fn bytes_per_texel(self) -> usize {
        if self.format == LA4 {
            1
        } else {
            2
        }
    }
}

pub fn texture(b: &[u8]) -> Option<Texture> {
    if b.get(0..4) != Some(b"ARCV") || u32_at(b, 4)? == 0 {
        return None;
    }
    let (base, size) = (u32_at(b, 0x0C)?, u32_at(b, 0x10)?);
    let c = b.get(base..base.checked_add(size)?)?;
    if c.get(0..4) != Some(b"CTPK") || u16_at(c, 6)? == 0 {
        return None;
    }
    let tex = u32_at(c, 8)?;
    let (sz, data, fmt) = (u32_at(c, 0x24)?, u32_at(c, 0x28)?, u32_at(c, 0x2C)?);
    let (w, h) = (u16_at(c, 0x30)? as usize, u16_at(c, 0x32)? as usize);
    let offset = base + tex + data;
    let bpp = match fmt {
        RGBA5551 => 2,
        LA4 => 1,
        _ => return None,
    };
    if w == 0 || h == 0 || w % 8 != 0 || h % 8 != 0 || w > 1024 || h > 1024 || w * h * bpp > sz || offset + w * h * bpp > b.len() {
        return None;
    }
    Some(Texture { offset, width: w, height: h, format: fmt })
}

fn c5(v: u16) -> u8 {
    ((v << 3) | (v >> 2)) as u8
}

/// The texels of a picture, row by row from the top.
pub fn decode(b: &[u8], t: Texture) -> Vec<Rgba> {
    let mut px = vec![[0u8; 4]; t.width * t.height];
    let mut i = t.offset;
    for ty in (0..t.height).step_by(8) {
        for tx in (0..t.width).step_by(8) {
            for k in 0..64 {
                let (x, y) = morton(k);
                px[(ty + y) * t.width + tx + x] = if t.format == LA4 {
                    let (l, a) = ((b[i] >> 4) * 17, (b[i] & 15) * 17);
                    [l, l, l, a]
                } else {
                    let v = u16::from_le_bytes([b[i], b[i + 1]]);
                    [c5(v >> 11 & 31), c5(v >> 6 & 31), c5(v >> 1 & 31), if v & 1 != 0 { 255 } else { 0 }]
                };
                i += t.bytes_per_texel();
            }
        }
    }
    px
}

/// Writes `px` over the texels of `t` in `b` (the transparent ones as `clear`).
pub fn encode(b: &mut [u8], t: Texture, px: &[Rgba], clear: Rgba) {
    let mut i = t.offset;
    for ty in (0..t.height).step_by(8) {
        for tx in (0..t.width).step_by(8) {
            for k in 0..64 {
                let (x, y) = morton(k);
                let mut p = px[(ty + y) * t.width + tx + x];
                if p[3] == 0 {
                    p = clear;
                }
                if t.format == LA4 {
                    let l = (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 12;
                    b[i] = (l as u8) << 4 | p[3] >> 4;
                } else {
                    let v = (p[0] as u16 >> 3) << 11 | (p[1] as u16 >> 3) << 6 | (p[2] as u16 >> 3) << 1 | u16::from(p[3] >= 128);
                    b[i..i + 2].copy_from_slice(&v.to_le_bytes());
                }
                i += t.bytes_per_texel();
            }
        }
    }
}

/// A `CFNT` font of the cartridge (A4 sheets).
pub struct Font {
    cell_w: usize,
    cell_h: usize,
    baseline: usize,
    cols: usize,
    rows: usize,
    sheet_w: usize,
    sheets: Vec<Vec<u8>>,
    widths: Vec<(u16, (i8, u8, u8))>,
    map: Vec<(u32, u16)>,
}

/// A letter: alpha rows (0..15), left, glyph width, advance.
type Glyph = (Vec<Vec<u8>>, i32, usize, i32);

impl Font {
    pub fn parse(b: &[u8]) -> Option<Font> {
        if b.get(0..4) != Some(b"CFNT") {
            return None;
        }
        let f = u16_at(b, 6)? as usize;
        let (glyph_at, width_at, map_at) = (u32_at(b, f + 0x10)?.checked_sub(8)?, u32_at(b, f + 0x14)?.checked_sub(8)?, u32_at(b, f + 0x18)?.checked_sub(8)?);
        let t = glyph_at;
        let (cell_w, cell_h, baseline) = (*b.get(t + 8)? as usize, *b.get(t + 9)? as usize, *b.get(t + 10)? as usize);
        let sheet_size = u32_at(b, t + 12)?;
        let (count, fmt, cols, rows, sheet_w) = (u16_at(b, t + 16)?, u16_at(b, t + 18)?, u16_at(b, t + 20)? as usize, u16_at(b, t + 22)? as usize, u16_at(b, t + 24)? as usize);
        let data = u32_at(b, t + 28)?;
        if fmt != 0x0B || cols == 0 || rows == 0 || sheet_w == 0 || sheet_w % 8 != 0 {
            return None;
        }
        let sheets = (0..count as usize).map(|s| b.get(data + s * sheet_size..data + (s + 1) * sheet_size).map(<[u8]>::to_vec)).collect::<Option<Vec<_>>>()?;
        let mut widths = Vec::new();
        let (mut o, mut guard) = (width_at, 0);
        while o > 0 && guard < 64 {
            let (first, last, next) = (u16_at(b, o + 8)?, u16_at(b, o + 10)?, u32_at(b, o + 12)?);
            for i in first..=last {
                let p = o + 16 + (i - first) as usize * 3;
                widths.push((i, (*b.get(p)? as i8, *b.get(p + 1)?, *b.get(p + 2)?)));
            }
            o = next.saturating_sub(8);
            guard += 1;
        }
        let mut map = Vec::new();
        let (mut o, mut guard) = (map_at, 0);
        while o > 0 && guard < 64 {
            let (lo, hi, how, next) = (u16_at(b, o + 8)? as u32, u16_at(b, o + 10)? as u32, u16_at(b, o + 12)?, u32_at(b, o + 16)?);
            let p = o + 20;
            match how {
                0 => {
                    let g = u16_at(b, p)?;
                    map.extend((lo..=hi).map(|c| (c, g + (c - lo) as u16)));
                }
                1 => {
                    for c in lo..=hi {
                        let g = u16_at(b, p + 2 * (c - lo) as usize)?;
                        if g != 0xFFFF {
                            map.push((c, g));
                        }
                    }
                }
                _ => {
                    for j in 0..u16_at(b, p)? as usize {
                        map.push((u16_at(b, p + 2 + 4 * j)? as u32, u16_at(b, p + 4 + 4 * j)?));
                    }
                }
            }
            o = next.saturating_sub(8);
            guard += 1;
        }
        Some(Font { cell_w, cell_h, baseline, cols, rows, sheet_w, sheets, widths, map })
    }

    fn alpha(&self, sheet: &[u8], x: usize, y: usize) -> u8 {
        let tile = (y / 8) * (self.sheet_w / 8) + x / 8;
        let k = tile * 64 + morton_of(x, y);
        let v = sheet.get(k >> 1).copied().unwrap_or(0);
        if k & 1 != 0 {
            v >> 4
        } else {
            v & 15
        }
    }

    fn glyph(&self, ch: char) -> Option<Glyph> {
        let g = self.map.iter().find(|(c, _)| *c == ch as u32)?.1 as usize;
        let per = self.cols * self.rows;
        let sheet = self.sheets.get(g / per)?;
        let (row, col) = ((g % per) / self.cols, (g % per) % self.cols);
        let (x0, y0) = (col * (self.cell_w + 1) + 1, row * (self.cell_h + 1) + 1);
        let (left, gw, adv) = self.widths.iter().find(|(i, _)| *i as usize == g).map(|(_, w)| *w).unwrap_or((0, self.cell_w as u8, self.cell_w as u8));
        let rows = (0..self.cell_h).map(|y| (0..gw as usize).map(|x| self.alpha(sheet, x0 + x, y0 + y)).collect()).collect();
        Some((rows, left as i32, gw as usize, adv as i32))
    }
}

/// The base letter and the accent of a European letter the fonts lack.
fn split_accent(ch: char) -> (char, Option<char>) {
    const TABLE: [(&str, char, char); 6] = [
        ("áéíóúýÁÉÍÓÚÝ", '\u{301}', ' '),
        ("àèìòùÀÈÌÒÙ", '\u{300}', ' '),
        ("âêîôûÂÊÎÔÛ", '\u{302}', ' '),
        ("äëïöüÿÄËÏÖÜŸ", '\u{308}', ' '),
        ("ãñõÃÑÕ", '\u{303}', ' '),
        ("çÇ", '\u{327}', ' '),
    ];
    const BASES: [&str; 6] = ["aeiouyAEIOUY", "aeiouAEIOU", "aeiouAEIOU", "aeiouyAEIOUY", "anoANO", "cC"];
    for ((letters, mark, _), bases) in TABLE.iter().zip(BASES) {
        if let Some(i) = letters.chars().position(|c| c == ch) {
            return (bases.chars().nth(i).unwrap_or(ch), Some(*mark));
        }
    }
    match ch {
        'ß' => ('B', None),
        '’' | '‘' => ('\'', None),
        _ => (ch, None),
    }
}

/// The pixels of an accent: (dx from the letter's middle, dy from its top).
fn mark_pixels(mark: char) -> &'static [(i32, i32)] {
    match mark {
        '\u{301}' => &[(0, -2), (1, -3)],
        '\u{300}' => &[(0, -2), (-1, -3)],
        '\u{302}' => &[(-1, -2), (0, -3), (1, -2)],
        '\u{308}' => &[(-1, -2), (1, -2)],
        '\u{303}' => &[(-1, -2), (0, -3), (1, -2), (2, -3)],
        _ => &[],
    }
}

type Ink = BTreeSet<(i32, i32)>;

/// The pixels of `text` in `font` drawn as the style says, from x = 0.
fn text_mask(font: &Font, text: &str, s: &Style) -> (i32, Ink) {
    let mut ink = Ink::new();
    let mut x = 0i32;
    let fallback = font.glyph('?');
    for ch in text.chars() {
        let (base, mark) = split_accent(ch);
        let Some((rows, left, gw, adv)) = font.glyph(base).or_else(|| fallback.clone()) else { continue };
        let mut mine = Ink::new();
        for (gy, row) in rows.iter().enumerate() {
            for (gx, &a) in row.iter().enumerate() {
                if a >= s.threshold {
                    mine.insert((x + left + gx as i32, gy as i32));
                }
            }
        }
        if let (Some(m), Some(&(_, top)), Some(bottom)) = (mark, mine.iter().min_by_key(|p| p.1), mine.iter().map(|p| p.1).max()) {
            let mid = x + left + gw as i32 / 2;
            if m == '\u{327}' {
                mine.insert((mid, bottom + 1));
                mine.insert((mid - 1, bottom + 2));
            }
            for (dx, dy) in mark_pixels(m) {
                mine.insert((mid + dx, top + dy));
            }
        }
        ink.extend(mine);
        x += adv + s.tracking + if base == ' ' { s.space } else { 0 };
    }
    // The game's lettering is taller than the font: the first rows of the capitals (and of the
    // tall letters) are drawn twice, as its thick top bars are; the rest moves down.
    if let Some((rows, ..)) = font.glyph('H') {
        let top = rows.iter().position(|r| r.iter().any(|&a| a >= s.threshold)).unwrap_or(0) as i32;
        let have = font.baseline as i32 - top + 1;
        let extra = s.tall as i32 - have;
        if have > 0 && extra > 0 && extra <= have {
            ink = ink
                .into_iter()
                .flat_map(|(px, py)| {
                    let rows: Vec<i32> = if py < top {
                        vec![py]
                    } else if py < top + extra {
                        vec![top + 2 * (py - top), top + 2 * (py - top) + 1]
                    } else {
                        vec![py + extra]
                    };
                    rows.into_iter().map(move |ny| (px, ny))
                })
                .collect();
        }
    }
    for _ in 0..s.bold_x {
        let more: Vec<_> = ink.iter().map(|&(x, y)| (x + 1, y)).collect();
        ink.extend(more);
    }
    if let Some(x0) = ink.iter().map(|p| p.0).min() {
        ink = ink.into_iter().map(|(x, y)| (x - x0, y)).collect();
    }
    let w = ink.iter().map(|p| p.0 + 1).max().unwrap_or(0);
    (w, ink)
}

/// What a picture looks like: its colours by role, where its text sits, and a badge.
struct Look {
    fill: Rgba,
    edge: Rgba,
    shadow: Option<Rgba>,
    /// left, top, right of the text (outline included)
    box_: (i32, i32, i32),
    extra: Vec<(i32, i32, Rgba)>,
}

fn read_look(px: &[Rgba], w: usize, h: usize, s: &Style) -> Option<Look> {
    let at = |x: i32, y: i32| -> Option<Rgba> { (x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h).then(|| px[y as usize * w + x as usize]) };
    let opaque: Vec<(i32, i32)> = (0..h as i32).flat_map(|y| (0..w as i32).map(move |x| (x, y))).filter(|&(x, y)| at(x, y).is_some_and(|p| p[3] != 0)).collect();
    if opaque.is_empty() {
        return None;
    }
    let mut count: Vec<(Rgba, usize)> = Vec::new();
    let mut edges: Vec<(Rgba, usize)> = Vec::new();
    let bump = |v: &mut Vec<(Rgba, usize)>, p: Rgba| match v.iter_mut().find(|(c, _)| *c == p) {
        Some(e) => e.1 += 1,
        None => v.push((p, 1)),
    };
    for &(x, y) in &opaque {
        let p = at(x, y)?;
        bump(&mut count, p);
        if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| at(x + dx, y + dy).is_none_or(|q| q[3] == 0)) {
            bump(&mut edges, p);
        }
    }
    let edge = edges.iter().max_by_key(|e| e.1)?.0;
    let mut inner: Vec<(Rgba, usize)> = count.into_iter().filter(|(c, _)| *c != edge).collect();
    inner.sort_by_key(|c| std::cmp::Reverse(c.1));
    let (fill, shadow) = if s.shadow && inner.len() >= 2 {
        let score = |c: Rgba| opaque.iter().filter(|&&(x, y)| at(x, y) == Some(c) && at(x - 1, y - 1).is_some_and(|q| q != c && q != edge && q[3] != 0)).count();
        let (a, b) = (inner[0].0, inner[1].0);
        if score(a) > score(b) {
            (b, Some(a))
        } else {
            (a, Some(b))
        }
    } else {
        (inner.first().map(|c| c.0).unwrap_or(edge), None)
    };
    let role = |p: Rgba| p == fill || p == edge || Some(p) == shadow;
    let mut badge: BTreeSet<(i32, i32)> = opaque.iter().copied().filter(|&(x, y)| at(x, y).is_some_and(|p| !role(p))).collect();
    let ring: Vec<(i32, i32)> = badge
        .iter()
        .flat_map(|&(x, y)| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy))))
        .filter(|&(x, y)| at(x, y) == Some(edge))
        .collect();
    badge.extend(ring);
    let extra = badge.iter().map(|&(x, y)| (x, y, at(x, y).unwrap_or_default())).collect();
    let text: Vec<(i32, i32)> = opaque.iter().copied().filter(|p| !badge.contains(p)).collect();
    let text = if text.is_empty() { opaque } else { text };
    let box_ = (text.iter().map(|p| p.0).min()?, text.iter().map(|p| p.1).min()?, text.iter().map(|p| p.0).max()?);
    Some(Look { fill, edge, shadow, box_, extra })
}

fn dilate(ink: &Ink, r: i32) -> Ink {
    let mut out = ink.clone();
    for &(x, y) in ink {
        for dy in -r..=r {
            for dx in -r..=r {
                out.insert((x + dx, y + dy));
            }
        }
    }
    out
}

/// Draws `new_name` into the picture file `arcv` (which shows `old_name`) in the style of `kind`;
/// returns the new file (same size), or None if the picture is not one this module knows.
pub fn render(arcv: &[u8], kind: Kind, font: &Font, new_name: &str, old_name: &str) -> Option<Vec<u8>> {
    let s = kind.style();
    let t = texture(arcv)?;
    let before = decode(arcv, t);
    let look = read_look(&before, t.width, t.height, &s)?;
    let mut clear_count: Vec<(Rgba, usize)> = Vec::new();
    for p in before.iter().filter(|p| p[3] == 0) {
        match clear_count.iter_mut().find(|(c, _)| c == p) {
            Some(e) => e.1 += 1,
            None => clear_count.push((*p, 1)),
        }
    }
    let clear = clear_count.iter().max_by_key(|e| e.1).map(|e| e.0).unwrap_or([0; 4]);
    // vertical place: the old name drawn by us sits where the picture's letters are
    let (_, old_ink) = text_mask(font, if old_name.trim().is_empty() { "A" } else { old_name.trim() }, &s);
    let top = look.box_.1 + s.outline - old_ink.iter().map(|p| p.1).min().unwrap_or(0);
    let mut max_w = s.room;
    if let Some(r) = look.extra.iter().map(|e| e.0).max() {
        max_w -= r - look.box_.2;
    }
    max_w = max_w.min(if s.left { t.width as i32 - look.box_.0 } else { t.width as i32 });
    // what the outline and the shadow add on the right of the letters
    let pad = s.outline.max(i32::from(s.shadow));
    let room = max_w - s.outline - pad;
    let text = new_name.trim();
    let (mut w, mut ink) = text_mask(font, text, &s);
    if s.short && w > room {
        let words: Vec<&str> = text.split_whitespace().collect();
        if let Some((w2, ink2)) = (1..words.len()).rev().map(|k| text_mask(font, &words[..k].join(" "), &s)).find(|(w2, _)| *w2 <= room) {
            (w, ink) = (w2, ink2);
        } else if words.len() > 1 {
            (w, ink) = text_mask(font, words[0], &s);
        }
    }
    if w > room && room > 0 {
        // narrowed to fit (nearest column), as the game's own long names are
        ink = ink.into_iter().map(|(x, y)| (x * room / w, y)).collect();
        w = room;
    }
    let shadow: Ink = if s.shadow { ink.iter().map(|&(x, y)| (x + 1, y + 1)).collect() } else { Ink::new() };
    let edge = dilate(&ink, s.outline);
    let full_w = w + s.outline + pad;
    let ox = if s.left { look.box_.0 + s.outline } else { (look.box_.0 + look.box_.2 + 1) / 2 - full_w / 2 + s.outline };
    let mut px = vec![[0u8; 4]; t.width * t.height];
    let mut put = |x: i32, y: i32, c: Rgba| {
        if x >= 0 && y >= 0 && (x as usize) < t.width && (y as usize) < t.height {
            px[y as usize * t.width + x as usize] = c;
        }
    };
    for &(x, y) in &edge {
        put(x + ox, y + top, look.edge);
    }
    if let Some(c) = look.shadow {
        for &(x, y) in &shadow {
            put(x + ox, y + top, c);
        }
    }
    for &(x, y) in &ink {
        put(x + ox, y + top, look.fill);
    }
    let dx = (ox + w - 1 + pad) - look.box_.2;
    for &(x, y, c) in &look.extra {
        put(x + dx, y, c);
    }
    let mut out = arcv.to_vec();
    encode(&mut out, t, &px, clear);
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const CELL_W: usize = 6;
    const CELL_H: usize = 9;
    const LETTERS: [(char, [&str; 7]); 4] = [
        ('H', ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
        ('A', [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
        ('?', [".###.", "#...#", "...#.", "..#..", "..#..", ".....", "..#.."]),
        (' ', ["....."; 7]),
    ];

    /// A synthetic CFNT (no game data): one A4 sheet of 32 × 16 with the letters above.
    pub(crate) fn font_bytes() -> Vec<u8> {
        let (sw, sh, cols) = (32usize, 16usize, 4usize);
        let mut sheet = vec![0u8; sw * sh / 2];
        for (g, (_, rows)) in LETTERS.iter().enumerate() {
            let (x0, y0) = ((g % cols) * (CELL_W + 1) + 1, (g / cols) * (CELL_H + 1) + 1);
            for (y, row) in rows.iter().enumerate() {
                for (x, c) in row.chars().enumerate() {
                    if c == '#' {
                        let (px, py) = (x0 + x, y0 + 1 + y);
                        let i = ((py / 8) * (sw / 8) + px / 8) * 64 + morton_of(px, py);
                        sheet[i >> 1] |= 0xF << if i & 1 != 0 { 4 } else { 0 };
                    }
                }
            }
        }
        let (finf, tglp, data) = (0x14usize, 0x34usize, 0x80usize);
        let cwdh = data + sheet.len();
        let cmap = cwdh + 16 + 3 * LETTERS.len() + 1;
        let mut out = vec![0u8; cmap + 22 + 4 * LETTERS.len()];
        let put16 = |o: &mut Vec<u8>, at: usize, v: u16| o[at..at + 2].copy_from_slice(&v.to_le_bytes());
        let put32 = |o: &mut Vec<u8>, at: usize, v: usize| o[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
        out[..4].copy_from_slice(b"CFNT");
        put16(&mut out, 6, finf as u16);
        out[finf..finf + 4].copy_from_slice(b"FINF");
        put32(&mut out, finf + 0x10, tglp + 8);
        put32(&mut out, finf + 0x14, cwdh + 8);
        put32(&mut out, finf + 0x18, cmap + 8);
        out[tglp..tglp + 4].copy_from_slice(b"TGLP");
        out[tglp + 8] = CELL_W as u8;
        out[tglp + 9] = CELL_H as u8;
        out[tglp + 10] = 7;
        put32(&mut out, tglp + 12, sheet.len());
        for (at, v) in [(16, 1u16), (18, 0x0B), (20, cols as u16), (22, 1), (24, sw as u16), (26, sh as u16)] {
            put16(&mut out, tglp + at, v);
        }
        put32(&mut out, tglp + 28, data);
        out[data..data + sheet.len()].copy_from_slice(&sheet);
        out[cwdh..cwdh + 4].copy_from_slice(b"CWDH");
        put16(&mut out, cwdh + 10, LETTERS.len() as u16 - 1);
        for g in 0..LETTERS.len() {
            out[cwdh + 16 + 3 * g..cwdh + 19 + 3 * g].copy_from_slice(&[0, 5, 6]);
        }
        out[cmap..cmap + 4].copy_from_slice(b"CMAP");
        put16(&mut out, cmap + 10, 0xFFFF);
        put16(&mut out, cmap + 12, 2);
        put16(&mut out, cmap + 20, LETTERS.len() as u16);
        for (g, (c, _)) in LETTERS.iter().enumerate() {
            put16(&mut out, cmap + 22 + 4 * g, *c as u16);
            put16(&mut out, cmap + 24 + 4 * g, g as u16);
        }
        out
    }

    /// A synthetic picture: an `ARCV` with one `CTPK` of one RGBA5551 texture of `w` × `h`.
    pub(crate) fn picture_bytes(w: usize, h: usize, px: &[Rgba]) -> Vec<u8> {
        picture_bytes_as(w, h, px, RGBA5551)
    }

    fn picture_bytes_as(w: usize, h: usize, px: &[Rgba], format: usize) -> Vec<u8> {
        let bpp = if format == LA4 { 1 } else { 2 };
        let mut ctpk = vec![0u8; 0x80 + w * h * bpp];
        ctpk[..4].copy_from_slice(b"CTPK");
        ctpk[6] = 1;
        ctpk[8] = 0x80;
        ctpk[0x24..0x28].copy_from_slice(&((w * h * bpp) as u32).to_le_bytes());
        ctpk[0x2C] = format as u8;
        ctpk[0x30..0x32].copy_from_slice(&(w as u16).to_le_bytes());
        ctpk[0x32..0x34].copy_from_slice(&(h as u16).to_le_bytes());
        let mut arcv = vec![0u8; 0x80];
        arcv[..4].copy_from_slice(b"ARCV");
        arcv[4] = 1;
        arcv[0x0C] = 0x80;
        arcv[0x10..0x14].copy_from_slice(&(ctpk.len() as u32).to_le_bytes());
        arcv.extend(ctpk);
        let t = texture(&arcv).unwrap();
        encode(&mut arcv, t, px, [0; 4]);
        arcv
    }

    const RED: Rgba = [247, 8, 8, 255];
    const WHITE: Rgba = [255, 255, 255, 255];
    const GREY: Rgba = [165, 165, 165, 255];
    const BLUE: Rgba = [74, 107, 214, 255];

    /// A technique picture of `text`, with a blue badge after it when `badge`.
    pub(crate) fn technique_picture(font: &Font, text: &str, badge: bool) -> Vec<u8> {
        let s = Kind::Technique.style();
        let (w, ink) = text_mask(font, text, &s);
        let mut px = vec![[0u8; 4]; 128 * 16];
        let mut put = |x: i32, y: i32, c: Rgba| px[y as usize * 128 + x as usize] = c;
        for &(x, y) in &dilate(&ink, 2) {
            put(x + 7, y + 2, WHITE);
        }
        for &(x, y) in &ink {
            put(x + 8, y + 3, GREY);
        }
        for &(x, y) in &ink {
            put(x + 7, y + 2, RED);
        }
        if badge {
            for (x, y) in [(w + 12, 1), (w + 13, 1), (w + 12, 2)] {
                put(x, y, BLUE);
            }
        }
        picture_bytes(128, 16, &px)
    }

    #[test]
    fn texels_round_trip() {
        let px: Vec<Rgba> = (0..256).map(|i| if i % 3 == 0 { [0; 4] } else { [c5((i % 32) as u16), c5((i / 8 % 32) as u16), 132, 255] }).collect();
        let b = picture_bytes(16, 16, &px);
        let t = texture(&b).unwrap();
        assert_eq!((t.width, t.height), (16, 16));
        assert_eq!(decode(&b, t), px);
        assert!(texture(b"ARCV\0\0\0\0").is_none());
        // LA4 (the grey techniques): grey levels and alpha in 16 steps
        let grey: Vec<Rgba> = (0..64).map(|i| { let l = (i % 16) as u8 * 17; [l, l, l, (i / 4 % 15 + 1) as u8 * 17] }).collect();
        let b = picture_bytes_as(8, 8, &grey, LA4);
        let t = texture(&b).unwrap();
        assert_eq!((t.format, t.bytes_per_texel()), (LA4, 1));
        assert_eq!(decode(&b, t), grey);
    }

    #[test]
    fn font_and_text() {
        let f = Font::parse(&font_bytes()).unwrap();
        let (rows, left, gw, adv) = f.glyph('H').unwrap();
        assert_eq!((left, gw, adv), (0, 5, 6));
        assert_eq!(rows[1].iter().map(|&a| if a > 0 { '#' } else { '.' }).collect::<String>(), "#...#");
        let s = Kind::Technique.style();
        let (w1, _) = text_mask(&f, "H", &s);
        let (w2, _) = text_mask(&f, "HH", &s);
        assert_eq!(w2 - w1, 7); // advance 6 + tracking 1
        let (_, plain) = text_mask(&f, "A", &s);
        let (_, acute) = text_mask(&f, "Á", &s);
        assert!(plain.is_subset(&acute) && acute.len() > plain.len());
        let (_, unknown) = text_mask(&f, "Z", &s);
        assert_eq!(unknown, text_mask(&f, "?", &s).1);
        // stretched: 7-pixel capitals drawn 8 tall
        let (_, h) = text_mask(&f, "H", &s);
        assert_eq!(h.iter().map(|p| p.1).max().unwrap() - h.iter().map(|p| p.1).min().unwrap() + 1, 8);
    }

    #[test]
    fn new_name_keeps_colours_place_and_badge() {
        let f = Font::parse(&font_bytes()).unwrap();
        let before = technique_picture(&f, "HA", true);
        let after = render(&before, Kind::Technique, &f, "AHA", "HA").unwrap();
        assert_eq!(after.len(), before.len());
        assert_eq!(after[..texture(&after).unwrap().offset], before[..texture(&before).unwrap().offset]);
        let t = texture(&after).unwrap();
        let px = decode(&after, t);
        let colours: BTreeSet<Rgba> = px.iter().filter(|p| p[3] != 0).copied().collect();
        assert_eq!(colours, BTreeSet::from([RED, WHITE, GREY, BLUE]));
        let s = Kind::Technique.style();
        let old = read_look(&decode(&before, t), t.width, t.height, &s).unwrap();
        let new = read_look(&px, t.width, t.height, &s).unwrap();
        assert_eq!((new.box_.0, new.box_.1), (old.box_.0, old.box_.1));
        assert!(new.box_.2 > old.box_.2);
        // the badge moved with the end of the name
        let blue_x = |p: &[Rgba]| p.iter().position(|c| *c == BLUE).unwrap() % 128;
        assert_eq!(blue_x(&px) - blue_x(&decode(&before, t)), (new.box_.2 - old.box_.2) as usize);
        // the same name gives the same picture
        assert_eq!(render(&before, Kind::Technique, &f, "HA", "HA").unwrap(), before);
    }

    #[test]
    fn long_names_fit() {
        let f = Font::parse(&font_bytes()).unwrap();
        let before = technique_picture(&f, "HA", false);
        let after = render(&before, Kind::Technique, &f, "HAHAHAHAHAHAHAHAHAHAHAHA", "HA").unwrap();
        let t = texture(&after).unwrap();
        let px = decode(&after, t);
        let xs: Vec<usize> = (0..px.len()).filter(|&i| px[i][3] != 0).map(|i| i % 128).collect();
        assert!(xs.iter().max().unwrap() - xs.iter().min().unwrap() < 79);
        assert!(render(b"ARCV", Kind::Vs, &f, "A", "B").is_none());
    }

    #[test]
    fn paths() {
        assert_eq!(Kind::Technique.path("en", "inazuma3_ogre", 7), "en/inazuma3_ogre/data_iz/a_data_replace/command_technique/data/ie03o_command_tec_bc007.arc");
        assert_eq!(Kind::Penalty.path("fr", "inazuma3", 663), "fr/inazuma3/data_iz/a_data_replace/pk_school_name/data/ie03_pk_school_name_t663.arc");
        assert_eq!(Kind::Vs.font(), "FONT12");
    }
}
