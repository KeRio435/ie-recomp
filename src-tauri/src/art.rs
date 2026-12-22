//! The launcher's illustrations, read from the player's own cartridge (roadmap 2.3.e-4): nothing
//! of the game ships with the launcher. The pictures are the ending stills of the game:
//! - On DS: `data_iz/pic2d/ending/<lang>/eduNN.pac_` (256 × 192 paletted tilemap, LZ10).
//! - On 3DS (Inazuma Eleven 3 Europe): inside the RomFS Level-5 `B123` archive (`archive_*.fa`),
//!   preferring the 320 × 240 true-color 3DS textures under
//!   `<lang>/inazuma3[_ogre]/data_iz/a_data_replace/ending/data/ie{3,03o}_end_eduNN*.arc`
//!   (`SSZL` LZSS -> `ARCV` -> `CTPK` PICA200 RGBA5551 / RGB565 / ETC1 / ETC1A4) with fallback to
//!   the 256 × 192 `inazuma3[_ogre]/data_iz/pic2d/ending/eduNN*.pac_` stills.
//!
//! Written as `art-<stem>/aNN.png` in the local folder at their native size (the interface enlarges
//! them smoothly and shows a neutral gradient until they are there, src/lib/art.tsx).
//!
//! DS formats (the engine's `tools/ntr/image.py`, `tools/ntr/lz10.py`): the cartridge's file system
//! (FNT at 0x40, FAT at 0x48), LZ10 compression, and the game's 2D picture: u32 count, then
//! (offset, size) of each section: palette (BGR555), map (u16 per 8 × 8 cell: tile, h/v flip in
//! bits 10/11, palette bank in 12-15) and tiles (4 bpp, 8 bpp when the palette has more than 128
//! colours). The stills are 32 cells wide.
//!
//! The version's thumbnail is the cartridge's own icon (`icon.png`): on DS, the 32 × 32 banner
//! bitmap with transparency (u32 at 0x68, 4 bpp 4 × 4 tiles of 8 × 8 at +0x20, 16 BGR555 colours
//! at +0x220, colour 0 transparent); on 3DS, the 48 × 48 RGB565 Morton-tiled SMDH large icon from
//! the decrypted NCCH partition 0 ExeFS `icon` entry (cartridge_3ds.rs).

use crate::cartridge_3ds::{B123Index, RomFs3ds};
use crate::error::fail;
use crate::nds::NdsFile;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

/// The stills: `aNN` comes from `eduNN.pac_` (DS) or `ie{3,03o}_end_eduNN*.arc` (3DS).
pub const COUNT: usize = 26;
const DIR: &str = "data_iz/pic2d/ending";
const FALLBACK_LANGS: &[&str] = &["fr", "en", "it", "sp", "es", "de", "jp", ""];
const IE3_LANGS: &[&str] = &["en", "fr", "de", "es", "it"];
const SCALE: usize = 1;
/// The cartridge's icon, in the version's folder.
pub const ICON: &str = "icon.png";

/// Joins `<prefix>/<lang>/<file>`, or `<prefix>/<file>` when `lang` is empty (Japanese IE1 `YEEJ`
/// stores its assets directly under `data_iz/pic2d/ending/` and `data_iz/sound/` without a
/// language subdirectory).
pub(crate) fn join_lang_path(prefix: &str, lang: &str, file: &str) -> String {
    if lang.is_empty() {
        format!("{prefix}/{file}")
    } else {
        format!("{prefix}/{lang}/{file}")
    }
}

/// Language folders to try inside a cartridge's file system from its 4-byte header game code
/// (at 0x0C), falling back through the other known folders (and root `""` for Japanese IE1).
pub(crate) fn rom_langs_of_code(code_bytes: Option<&[u8]>) -> Vec<&'static str> {
    let mut langs = Vec::new();
    let mut push = |l: &'static str| {
        if !langs.contains(&l) {
            langs.push(l);
        }
    };
    if let Some(code) = code_bytes.and_then(|b| std::str::from_utf8(b).ok()) {
        if let Some(v) = crate::cartridge::version_of(code) {
            for &l in v.languages {
                match l {
                    "ja" => {
                        push("jp");
                        push("");
                    }
                    "es" => {
                        push("sp");
                        push("es");
                    }
                    other => push(other),
                }
            }
        }
        match code.as_bytes().get(3) {
            Some(b'F') => push("fr"),
            Some(b'P' | b'E' | b'X' | b'Y' | b'Z') => push("en"),
            Some(b'I') => push("it"),
            Some(b'S') => {
                push("sp");
                push("es");
            }
            Some(b'D') => push("de"),
            Some(b'J') => {
                push("jp");
                push("");
            }
            _ => {}
        }
    }
    for &l in FALLBACK_LANGS {
        push(l);
    }
    langs
}

/// Language folders to try inside a cartridge's file system: the cartridge's own language(s)
/// first (from its header game code at 0x0C), falling back through the other known folders.
pub(crate) fn rom_langs(rom: &[u8]) -> Vec<&'static str> {
    rom_langs_of_code(rom.get(0x0C..0x10))
}

/// Finds `<prefix>/<lang>/<file>` (or `<prefix>/<file>` for empty `lang`) in `rom`, trying the
/// cartridge's language(s) first.
pub(crate) fn rom_lang_file<'a>(rom: &'a [u8], prefix: &str, file: &str) -> Option<&'a [u8]> {
    rom_langs(rom).into_iter().find_map(|lang| rom_file(rom, &join_lang_path(prefix, lang, file)))
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    d.get(at..end).map(|b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    let end = at.checked_add(4)?;
    d.get(at..end).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// The bytes of a file of the cartridge, by its path (`a/b/c.ext`).
pub fn rom_file<'a>(rom: &'a [u8], path: &str) -> Option<&'a [u8]> {
    let (fnt_off, fnt_sz) = (u32_at(rom, 0x40)?, u32_at(rom, 0x44)?);
    let (fat_off, fat_sz) = (u32_at(rom, 0x48)?, u32_at(rom, 0x4C)?);
    let fnt = if fnt_sz > 0 {
        rom.get(fnt_off..fnt_off.checked_add(fnt_sz)?)?
    } else if fnt_off > 0 {
        rom.get(fnt_off..)?
    } else {
        return None;
    };
    let fat = if fat_sz > 0 {
        rom.get(fat_off..fat_off.checked_add(fat_sz)?)?
    } else if fat_off > 0 {
        rom.get(fat_off..)?
    } else {
        return None;
    };
    let (start, len) = crate::nds::locate_entry(fnt, fat, rom.len() as u64, path)?;
    let start = usize::try_from(start).ok()?;
    let end = start.checked_add(usize::try_from(len).ok()?)?;
    rom.get(start..end)
}

/// Upper bound for decompressed DS art blobs (256x192 ending stills are well under 1 MiB).
const MAX_LZ10_OUT: usize = 4 * 1024 * 1024;

/// LZ10 (0x10, u24 size, then flags MSB first: 1 = (length - 3, distance - 1) on 2 bytes).
pub fn lz10(d: &[u8]) -> Option<Vec<u8>> {
    if d.first() != Some(&0x10) {
        return None;
    }
    let size = u32_at(d, 0)? >> 8;
    if size > MAX_LZ10_OUT {
        return None;
    }
    let mut out = Vec::with_capacity(size.min(64 * 1024));
    let mut at = 4;
    while out.len() < size {
        let flags = *d.get(at)?;
        at += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & (0x80 >> bit) == 0 {
                out.push(*d.get(at)?);
                at += 1;
            } else {
                let (a, b) = (*d.get(at)? as usize, *d.get(at + 1)? as usize);
                at += 2;
                let (len, dist) = ((a >> 4) + 3, ((a & 0xF) << 8 | b) + 1);
                let from = out.len().checked_sub(dist)?;
                for k in 0..len {
                    let c = out[from + k];
                    out.push(c);
                }
            }
        }
    }
    out.truncate(size);
    Some(out)
}

/// RGB pixels (width, height, rows of RGB bytes) of a 2D picture `cols` cells wide.
pub fn picture(pac: &[u8], cols: usize) -> Option<(usize, usize, Vec<u8>)> {
    if cols == 0 {
        return None;
    }
    let n = u32_at(pac, 0)?;
    if !(3..=8).contains(&n) {
        return None;
    }
    let section = |i: usize| -> Option<&[u8]> { pac.get(u32_at(pac, 4 + 8 * i)?..)?.get(..u32_at(pac, 8 + 8 * i)?) };
    let (pal, map, tiles) = (section(0)?, section(1)?, section(2)?);
    let colours: Vec<[u8; 3]> = pal
        .chunks_exact(2)
        .map(|c| {
            let v = u16::from_le_bytes([c[0], c[1]]) as u32;
            [((v & 31) * 255 / 31) as u8, ((v >> 5 & 31) * 255 / 31) as u8, ((v >> 10 & 31) * 255 / 31) as u8]
        })
        .collect();
    let bpp = if pal.len() > 0x100 { 8 } else { 4 };
    let cells = map.len() / 2;
    if cells == 0 {
        return None;
    }
    let rows = cells.div_ceil(cols);
    if rows > 512 {
        return None;
    }
    let w = cols.checked_mul(8)?;
    let h = rows.checked_mul(8)?;
    let total = w.checked_mul(h)?.checked_mul(3)?;
    let mut rgb = vec![0u8; total];
    for i in 0..cells {
        let e = u16_at(map, i * 2)? as usize;
        let (t, hf, vf, bank) = (e & 0x3FF, e >> 10 & 1 == 1, e >> 11 & 1 == 1, e >> 12);
        let size = 8 * bpp;
        let start = t.checked_mul(size)?;
        let end = start.checked_add(size)?;
        let Some(tb) = tiles.get(start..end) else { continue };
        for y in 0..8 {
            for x in 0..8 {
                let (sx, sy) = (if hf { 7 - x } else { x }, if vf { 7 - y } else { y });
                let c = if bpp == 8 { tb[sy * 8 + sx] as usize } else { bank * 16 + (tb[sy * 4 + sx / 2] >> (4 * (sx & 1)) & 15) as usize };
                let px = colours.get(c).copied().unwrap_or([0, 0, 0]);
                let (ox, oy) = (i % cols * 8 + x, i / cols * 8 + y);
                rgb[(oy * w + ox) * 3..][..3].copy_from_slice(&px);
            }
        }
    }
    Some((w, h, rgb))
}

fn decode_banner_icon(bitmap: &[u8], pal: &[u8]) -> Vec<u8> {
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for y in 0..32 {
        for x in 0..32 {
            let tile = (y / 8 * 4 + x / 8) * 32;
            let c = (bitmap[tile + (y % 8) * 4 + (x % 8) / 2] >> (4 * (x & 1)) & 15) as usize;
            if c == 0 {
                continue;
            }
            let v = u16::from_le_bytes([pal[c * 2], pal[c * 2 + 1]]) as u32;
            let px = [((v & 31) * 255 / 31) as u8, ((v >> 5 & 31) * 255 / 31) as u8, ((v >> 10 & 31) * 255 / 31) as u8, 255];
            rgba[(y * 32 + x) * 4..][..4].copy_from_slice(&px);
        }
    }
    rgba
}

/// The cartridge's icon (the DS menu's): 32 × 32 RGBA pixels, colour 0 transparent.
pub fn banner_icon(rom: &[u8]) -> Option<Vec<u8>> {
    let banner = u32_at(rom, 0x68)?;
    if banner == 0 {
        return None;
    }
    let bitmap = rom.get(banner.checked_add(0x20)?..banner.checked_add(0x220)?)?;
    let pal = rom.get(banner.checked_add(0x220)?..banner.checked_add(0x240)?)?;
    Some(decode_banner_icon(bitmap, pal))
}

/// Streaming variant of [`banner_icon`] reading only the banner bitmap and palette from `nds`.
pub fn banner_icon_nds<R: Read + Seek>(nds: &mut NdsFile<R>) -> Option<Vec<u8>> {
    let (bitmap, pal) = nds.read_banner_icon().ok()??;
    Some(decode_banner_icon(&bitmap, &pal))
}

/// PNG of RGB (`channels` = 3) or RGBA (4) pixels, each one `scale` × `scale`.
pub(crate) fn png(w: usize, h: usize, px: &[u8], channels: usize, scale: usize) -> Result<Vec<u8>, String> {
    let mut big = Vec::with_capacity(w * h * channels * scale * scale);
    for y in 0..h {
        let mut row = Vec::with_capacity(w * channels * scale);
        for x in 0..w {
            for _ in 0..scale {
                row.extend_from_slice(&px[(y * w + x) * channels..][..channels]);
            }
        }
        for _ in 0..scale {
            big.extend_from_slice(&row);
        }
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, (w * scale) as u32, (h * scale) as u32);
    enc.set_color(if channels == 4 { png::ColorType::Rgba } else { png::ColorType::Rgb });
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&big).map_err(|e| e.to_string())?;
    drop(writer);
    Ok(out)
}

/// The icon as a PNG file, if the cartridge has one.
fn icon_png(rom: &[u8]) -> Result<Option<Vec<u8>>, String> {
    banner_icon(rom).map(|rgba| png(32, 32, &rgba, 4, 1)).transpose()
}

fn icon_png_nds<R: Read + Seek>(nds: &mut NdsFile<R>) -> Result<Option<Vec<u8>>, String> {
    banner_icon_nds(nds).map(|rgba| png(32, 32, &rgba, 4, 1)).transpose()
}

static ICON_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn write_icon_bytes(bytes: Option<Vec<u8>>, dir: &Path) -> Result<bool, String> {
    let Some(bytes) = bytes else { return Ok(false) };
    std::fs::create_dir_all(dir).map_err(|e| String::from(fail("fs.createFailed").with("path", dir.display()).detail(e)))?;
    let seq = ICON_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (path, tmp) = (dir.join(ICON), dir.join(format!("icon.{}.{seq}.png.new", std::process::id())));
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeFailed").with("path", tmp.display()).detail(e).into());
    }
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("fs.writeFailed").with("path", path.display()).detail(e).into());
    }
    Ok(true)
}

/// Writes the cartridge's icon into `dir` (for a cartridge prepared before the icons, whose
/// stills are already there). Returns whether it was written.
pub fn extract_icon(rom: &[u8], dir: &Path) -> Result<bool, String> {
    write_icon_bytes(icon_png(rom)?, dir)
}

/// Streaming variant of [`extract_icon`] reading only the header and banner from `nds`.
pub fn extract_icon_nds<R: Read + Seek>(nds: &mut NdsFile<R>, dir: &Path) -> Result<bool, String> {
    write_icon_bytes(icon_png_nds(nds)?, dir)
}

/// Streaming variant of [`extract_icon`] opening `rom_path` without reading the full cartridge.
pub fn extract_icon_from_path(rom_path: &Path, dir: &Path) -> Result<bool, String> {
    let mut nds = NdsFile::open(rom_path).map_err(|e| String::from(fail("fs.readFailed").with("path", rom_path.display()).detail(e)))?;
    extract_icon_nds(&mut nds, dir)
}

/// Upper bound for decompressed 3DS `SSZL` art blobs (ending stills decompress to 262,400 bytes).
const MAX_SSZL_OUT: usize = 4 * 1024 * 1024;
/// Upper bound on decoded 3DS CTPK texture dimensions (real IE3 stills are 512 × 256).
const MAX_CTPK_DIM: usize = 1024;

const ETC1_MODIFIERS: [[i32; 2]; 8] = [
    [2, 8],
    [5, 17],
    [9, 29],
    [13, 42],
    [18, 60],
    [24, 80],
    [33, 106],
    [47, 183],
];

fn expand4(v: u32) -> u8 {
    let n = v & 0xF;
    ((n << 4) | n) as u8
}

fn expand5(v: u32) -> u8 {
    let n = v & 0x1F;
    ((n << 3) | (n >> 2)) as u8
}

fn expand6(v: u32) -> u8 {
    let n = v & 0x3F;
    ((n << 2) | (n >> 4)) as u8
}

fn morton_index(x: usize, y: usize) -> usize {
    (x & 1) | ((y & 1) << 1) | ((x & 2) << 1) | ((y & 2) << 2) | ((x & 4) << 2) | ((y & 4) << 3)
}

/// Level-5 3DS `SSZL` wrapper around Okumura LZSS (16-byte header: `"SSZL"`, u32 reserved,
/// u32 compressed size, u32 decompressed size; 4096-byte ring buffer starting at 0xFEE).
pub fn sszl(d: &[u8]) -> Option<Vec<u8>> {
    if d.get(0..4) != Some(b"SSZL") {
        return None;
    }
    let comp_sz = u32_at(d, 8)?;
    let decomp_sz = u32_at(d, 12)?;
    if decomp_sz == 0 || decomp_sz > MAX_SSZL_OUT {
        return None;
    }
    let end = 16usize.checked_add(comp_sz)?;
    let src = d.get(16..end)?;
    let mut ring = [0u8; 4096];
    let mut r: usize = 0xFEE;
    let mut out = Vec::with_capacity(decomp_sz.min(256 * 1024));
    let mut i = 0usize;
    while out.len() < decomp_sz {
        let flags = *src.get(i)?;
        i += 1;
        for bit in 0..8 {
            if out.len() >= decomp_sz {
                break;
            }
            if flags & (1 << bit) != 0 {
                let c = *src.get(i)?;
                i += 1;
                out.push(c);
                ring[r] = c;
                r = (r + 1) & 0xFFF;
            } else {
                let a = *src.get(i)? as usize;
                let b = *src.get(i + 1)? as usize;
                i += 2;
                let pos = a | ((b & 0xF0) << 4);
                let len = (b & 0x0F) + 3;
                for k in 0..len {
                    if out.len() >= decomp_sz {
                        break;
                    }
                    let c = ring[(pos + k) & 0xFFF];
                    out.push(c);
                    ring[r] = c;
                    r = (r + 1) & 0xFFF;
                }
            }
        }
    }
    Some(out)
}

/// Returns the first payload entry of a Level-5 3DS `ARCV` container.
fn arcv_first(d: &[u8]) -> Option<&[u8]> {
    if d.get(0..4) != Some(b"ARCV") {
        return None;
    }
    if u32_at(d, 4)? == 0 {
        return None;
    }
    let off = u32_at(d, 12)?;
    let len = u32_at(d, 16)?;
    let end = off.checked_add(len)?;
    d.get(off..end)
}

fn crop_opaque_rgb(w: usize, h: usize, rgba: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut max_x: Option<usize> = None;
    let mut max_y: Option<usize> = None;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if rgba[(row + x) * 4 + 3] > 0 {
                max_x = Some(max_x.map_or(x, |m| m.max(x)));
                max_y = Some(max_y.map_or(y, |m| m.max(y)));
            }
        }
    }
    let (cw, ch) = (max_x? + 1, max_y? + 1);
    let mut rgb = Vec::with_capacity(cw.checked_mul(ch)?.checked_mul(3)?);
    for y in 0..ch {
        let row = y * w;
        for x in 0..cw {
            let p = (row + x) * 4;
            rgb.extend_from_slice(&rgba[p..p + 3]);
        }
    }
    Some((cw, ch, rgb))
}

fn decode_etc1_texel(blk: u64, lx: usize, ly: usize) -> [u8; 3] {
    let texel = (4 * lx + ly) as u32;
    let flip = ((blk >> 32) & 1) != 0;
    let second = if flip { ly >= 2 } else { lx >= 2 };
    let diff = ((blk >> 33) & 1) != 0;
    let (r, g, b) = if diff {
        let r0 = ((blk >> 59) & 31) as i32;
        let g0 = ((blk >> 51) & 31) as i32;
        let b0 = ((blk >> 43) & 31) as i32;
        let s3 = |shift: u32| -> i32 {
            let n = ((blk >> shift) & 7) as i32;
            if n >= 4 { n - 8 } else { n }
        };
        let (r5, g5, b5) = if second {
            ((r0 + s3(56)) & 31, (g0 + s3(48)) & 31, (b0 + s3(40)) & 31)
        } else {
            (r0, g0, b0)
        };
        (expand5(r5 as u32) as i32, expand5(g5 as u32) as i32, expand5(b5 as u32) as i32)
    } else {
        let shift = if second { 0 } else { 4 };
        (
            expand4(((blk >> (56 + shift)) & 15) as u32) as i32,
            expand4(((blk >> (48 + shift)) & 15) as u32) as i32,
            expand4(((blk >> (40 + shift)) & 15) as u32) as i32,
        )
    };
    let table = (if second { (blk >> 34) & 7 } else { (blk >> 37) & 7 }) as usize;
    let mut m = ETC1_MODIFIERS[table][((blk >> texel) & 1) as usize];
    if ((blk >> (16 + texel)) & 1) != 0 {
        m = -m;
    }
    [
        (r + m).clamp(0, 255) as u8,
        (g + m).clamp(0, 255) as u8,
        (b + m).clamp(0, 255) as u8,
    ]
}

/// Decodes the first 2D texture of a Nintendo 3DS `CTPK` container into RGB888 `(width, height, rgb)`.
/// Supports PICA200 `RGBA5551` (2), `RGB565` (3), `ETC1` (12), and `ETC1A4` (13). Formats with an
/// alpha channel are cropped to their top-left opaque bounding box (turning padded 512 × 256 IE3
/// ending stills into native 320 × 240 illustrations).
pub fn decode_ctpk(ctpk: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    if ctpk.get(0..4) != Some(b"CTPK") {
        return None;
    }
    if u16_at(ctpk, 6)? == 0 {
        return None;
    }
    let tex_base = u32_at(ctpk, 8)?;
    let tex_total = u32_at(ctpk, 12)?;
    let data_size = u32_at(ctpk, 0x24)?;
    let data_off = u32_at(ctpk, 0x28)?;
    let format = u32_at(ctpk, 0x2C)?;
    let w = u16_at(ctpk, 0x30)? as usize;
    let h = u16_at(ctpk, 0x32)? as usize;
    if !(8..=MAX_CTPK_DIM).contains(&w) || !(8..=MAX_CTPK_DIM).contains(&h) || (w & 7) != 0 || (h & 7) != 0 {
        return None;
    }
    if data_off.checked_add(data_size)? > tex_total {
        return None;
    }
    let tex_start = tex_base.checked_add(data_off)?;
    let tex = ctpk.get(tex_start..tex_start.checked_add(data_size)?)?;
    let tiles_x = w / 8;
    let tiles_y = h / 8;

    match format {
        2 => {
            // RGBA5551, 8 × 8 Morton-tiled.
            let need = w.checked_mul(h)?.checked_mul(2)?;
            if tex.len() < need {
                return None;
            }
            let mut rgba = vec![0u8; w.checked_mul(h)?.checked_mul(4)?];
            for ty in 0..tiles_y {
                for tx in 0..tiles_x {
                    let tile_base = (ty * tiles_x + tx) * 64;
                    for ly in 0..8 {
                        for lx in 0..8 {
                            let src = (tile_base + morton_index(lx, ly)) * 2;
                            let px = u16::from_le_bytes([tex[src], tex[src + 1]]) as u32;
                            let dst = ((ty * 8 + ly) * w + (tx * 8 + lx)) * 4;
                            rgba[dst] = expand5(px >> 11);
                            rgba[dst + 1] = expand5(px >> 6);
                            rgba[dst + 2] = expand5(px >> 1);
                            rgba[dst + 3] = if px & 1 != 0 { 255 } else { 0 };
                        }
                    }
                }
            }
            crop_opaque_rgb(w, h, &rgba)
        }
        3 => {
            // RGB565, 8 × 8 Morton-tiled.
            let need = w.checked_mul(h)?.checked_mul(2)?;
            if tex.len() < need {
                return None;
            }
            let mut rgb = vec![0u8; w.checked_mul(h)?.checked_mul(3)?];
            for ty in 0..tiles_y {
                for tx in 0..tiles_x {
                    let tile_base = (ty * tiles_x + tx) * 64;
                    for ly in 0..8 {
                        for lx in 0..8 {
                            let src = (tile_base + morton_index(lx, ly)) * 2;
                            let px = u16::from_le_bytes([tex[src], tex[src + 1]]) as u32;
                            let dst = ((ty * 8 + ly) * w + (tx * 8 + lx)) * 3;
                            rgb[dst] = expand5(px >> 11);
                            rgb[dst + 1] = expand6(px >> 5);
                            rgb[dst + 2] = expand5(px);
                        }
                    }
                }
            }
            Some((w, h, rgb))
        }
        12 | 13 => {
            // ETC1 (4 bpp) / ETC1A4 (8 bpp): 8 × 8 tiles of 2 × 2 4 × 4 blocks.
            let has_alpha = format == 13;
            let tile_stride = if has_alpha { 64 } else { 32 };
            let sub_stride = if has_alpha { 16 } else { 8 };
            let need = tiles_x.checked_mul(tiles_y)?.checked_mul(tile_stride)?;
            if tex.len() < need {
                return None;
            }
            if has_alpha {
                let mut rgba = vec![0u8; w.checked_mul(h)?.checked_mul(4)?];
                for ty in 0..tiles_y {
                    for tx in 0..tiles_x {
                        let tile = (ty * tiles_x + tx) * tile_stride;
                        for sy in 0..2 {
                            for sx in 0..2 {
                                let sub = tile + (sx + 2 * sy) * sub_stride;
                                let alpha_word = u64::from_le_bytes(tex[sub..sub + 8].try_into().ok()?);
                                let blk = u64::from_le_bytes(tex[sub + 8..sub + 16].try_into().ok()?);
                                for ly in 0..4 {
                                    for lx in 0..4 {
                                        let c = decode_etc1_texel(blk, lx, ly);
                                        let a = expand4(((alpha_word >> (4 * (4 * lx + ly))) & 15) as u32);
                                        let dst = ((ty * 8 + sy * 4 + ly) * w + (tx * 8 + sx * 4 + lx)) * 4;
                                        rgba[dst..dst + 3].copy_from_slice(&c);
                                        rgba[dst + 3] = a;
                                    }
                                }
                            }
                        }
                    }
                }
                crop_opaque_rgb(w, h, &rgba)
            } else {
                let mut rgb = vec![0u8; w.checked_mul(h)?.checked_mul(3)?];
                for ty in 0..tiles_y {
                    for tx in 0..tiles_x {
                        let tile = (ty * tiles_x + tx) * tile_stride;
                        for sy in 0..2 {
                            for sx in 0..2 {
                                let sub = tile + (sx + 2 * sy) * sub_stride;
                                let blk = u64::from_le_bytes(tex[sub..sub + 8].try_into().ok()?);
                                for ly in 0..4 {
                                    for lx in 0..4 {
                                        let c = decode_etc1_texel(blk, lx, ly);
                                        let dst = ((ty * 8 + sy * 4 + ly) * w + (tx * 8 + sx * 4 + lx)) * 3;
                                        rgb[dst..dst + 3].copy_from_slice(&c);
                                    }
                                }
                            }
                        }
                    }
                }
                Some((w, h, rgb))
            }
        }
        _ => None,
    }
}

/// Decodes a 3DS ending illustration payload: `SSZL` -> `ARCV` -> `CTPK` (320 × 240 true color),
/// unwrapped `ARCV` / `CTPK`, or DS-compatible `LZ10` + 2D tilemap `pac_` (256 × 192).
pub fn decode_ie3_still(raw: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    if raw.starts_with(b"SSZL") {
        let dec = sszl(raw)?;
        return arcv_first(&dec).and_then(decode_ctpk);
    }
    if raw.starts_with(b"ARCV") {
        return arcv_first(raw).and_then(decode_ctpk);
    }
    if raw.starts_with(b"CTPK") {
        return decode_ctpk(raw);
    }
    let pac = lz10(raw).unwrap_or_else(|| raw.to_vec());
    picture(&pac, 32)
}

/// Ordered candidate `B123` archive paths for IE3 3DS ending still `n` (`0..COUNT`), matching each
/// of the 6 EU editions:
/// - Team Ogre Attacks! (`AXGP`, `AXGZ`): `inazuma3_ogre` (`edu00f`/`edu01f`, `edu02`..`edu25`)
/// - Bomb Blast (`AXBP`, `AXBZ`): `inazuma3` (`edu00b`/`edu01b`, `edu02`..`edu25`)
/// - Lightning Bolt (`AXSP`, `AXSZ`): `inazuma3` (`edu00f`/`edu01f`, `edu02`..`edu25`)
fn ie3_still_candidates(product_code: &str, n: usize) -> Vec<String> {
    let is_ogre = product_code.ends_with("AXGP") || product_code.ends_with("AXGZ");
    let is_bomb = product_code.ends_with("AXBP") || product_code.ends_with("AXBZ");
    let suffixes: &[&str] = if n < 2 {
        if is_bomb { &["b", "f", ""] } else { &["f", "b", ""] }
    } else {
        &[""]
    };
    let (primary_sub, primary_pfx, alt_sub, alt_pfx) = if is_ogre {
        ("inazuma3_ogre", "ie03o_end_", "inazuma3", "ie3_end_")
    } else {
        ("inazuma3", "ie3_end_", "inazuma3_ogre", "ie03o_end_")
    };

    let mut out = Vec::new();
    // 1. Native 3DS 320 × 240 true-color CTPK stills for this edition.
    for &suf in suffixes {
        for &lang in IE3_LANGS {
            out.push(format!("{lang}/{primary_sub}/data_iz/a_data_replace/ending/data/{primary_pfx}edu{n:02}{suf}.arc"));
        }
    }
    // 2. DS-original 256 × 192 paletted stills for this edition.
    for &suf in suffixes {
        out.push(format!("{primary_sub}/data_iz/pic2d/ending/edu{n:02}{suf}.pac_"));
    }
    // 3. Fallback to sibling edition tree if the primary tree is incomplete.
    for &suf in suffixes {
        for &lang in IE3_LANGS {
            out.push(format!("{lang}/{alt_sub}/data_iz/a_data_replace/ending/data/{alt_pfx}edu{n:02}{suf}.arc"));
        }
    }
    for &suf in suffixes {
        out.push(format!("{alt_sub}/data_iz/pic2d/ending/edu{n:02}{suf}.pac_"));
    }
    out
}

fn icon_png_3ds(rom_path: &Path) -> Result<Option<Vec<u8>>, String> {
    crate::cartridge_3ds::read_icon_rgba(rom_path)?
        .map(|rgba| png(crate::cartridge_3ds::SMDH_LARGE_ICON_DIM, crate::cartridge_3ds::SMDH_LARGE_ICON_DIM, &rgba, 4, 1))
        .transpose()
}

/// Extracts the 48 × 48 RGB565 SMDH icon from a decrypted Nintendo 3DS `.3ds` / `.cci` dump and
/// writes `icon.png` atomically into `dir` without loading the dump into RAM. Returns `Ok(false)`
/// when the dump has no readable SMDH icon.
pub fn extract_icon_3ds(rom_path: &Path, dir: &Path) -> Result<bool, String> {
    write_icon_bytes(icon_png_3ds(rom_path)?, dir)
}

/// The cartridge's icon of a version's folder, if it is there.
pub fn icon(dir: &Path) -> Option<PathBuf> {
    Some(dir.join(ICON)).filter(|p| p.is_file())
}

static ART_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn unique_tmp_dir(dir: &Path) -> PathBuf {
    let seq = ART_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = dir.file_name().map(|n| n.to_string_lossy()).unwrap_or_else(|| "art".into());
    let tmp_name = format!("{name}.{}.{seq}.new", std::process::id());
    match dir.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    }
}

fn extract_decoded_with(
    dir: &Path,
    mut read_rgb: impl FnMut(usize) -> Option<(usize, usize, Vec<u8>)>,
    icon_bytes: Option<Vec<u8>>,
    preserve_if_empty: bool,
) -> Result<usize, String> {
    let tmp = unique_tmp_dir(dir);
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| String::from(fail("fs.createFailed").with("path", tmp.display()).detail(e)))?;
    let mut write_all = || -> Result<usize, String> {
        let mut count = 0;
        for n in 0..COUNT {
            let Some((w, h, rgb)) = read_rgb(n) else { continue };
            let path = tmp.join(format!("a{n:02}.png"));
            std::fs::write(&path, png(w, h, &rgb, 3, SCALE)?).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))?;
            count += 1;
        }
        if count > 0 || !preserve_if_empty {
            if let Some(bytes) = icon_bytes.as_deref() {
                let path = tmp.join(ICON);
                std::fs::write(&path, bytes).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))?;
            }
        }
        Ok(count)
    };
    let count = match write_all() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    if count == 0 && preserve_if_empty {
        let _ = std::fs::remove_dir_all(&tmp);
        write_icon_bytes(icon_bytes, dir)?;
        return Ok(0);
    }
    let _ = std::fs::remove_dir_all(dir);
    if let Err(e) = std::fs::rename(&tmp, dir) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(fail("fs.writeFailed").with("path", dir.display()).detail(e).into());
    }
    Ok(count)
}

fn extract_with(
    dir: &Path,
    mut read_still: impl FnMut(usize) -> Option<Vec<u8>>,
    icon_bytes: Option<Vec<u8>>,
) -> Result<usize, String> {
    extract_decoded_with(
        dir,
        |n| {
            let file = read_still(n)?;
            let pac = lz10(&file).unwrap_or(file);
            picture(&pac, 32)
        },
        icon_bytes,
        false,
    )
}

/// Writes `aNN.png` for each still, and the cartridge's icon (`icon.png`), into `dir` (a half-written folder is never left: the pictures
/// go to a staging folder, then take its place). Returns how many were written.
pub fn extract(rom: &[u8], dir: &Path) -> Result<usize, String> {
    let langs = rom_langs(rom);
    let icon_bytes = icon_png(rom)?;
    extract_with(
        dir,
        |n| {
            let file = format!("edu{n:02}.pac_");
            langs.iter().find_map(|lang| rom_file(rom, &join_lang_path(DIR, lang, &file))).map(|b| b.to_vec())
        },
        icon_bytes,
    )
}

/// Streaming variant of [`extract`] reading only the ending stills and banner from `nds`.
pub fn extract_nds<R: Read + Seek>(nds: &mut NdsFile<R>, dir: &Path) -> Result<usize, String> {
    let langs = nds.langs();
    let icon_bytes = icon_png_nds(nds)?;
    extract_with(
        dir,
        |n| {
            let file = format!("edu{n:02}.pac_");
            langs.iter().find_map(|lang| nds.read_file(&join_lang_path(DIR, lang, &file)).ok().flatten())
        },
        icon_bytes,
    )
}

/// Streaming variant of [`extract`] opening `rom_path` without reading the full cartridge into RAM.
pub fn extract_from_path(rom_path: &Path, dir: &Path) -> Result<usize, String> {
    let mut nds = NdsFile::open(rom_path).map_err(|e| String::from(fail("fs.readFailed").with("path", rom_path.display()).detail(e)))?;
    extract_nds(&mut nds, dir)
}

/// Streaming 3DS still + icon extractor reading from an already-opened [`RomFs3ds`].
/// If the RomFS has no readable `B123` archive (or no decodable stills), still writes `icon.png`
/// atomically when `icon_bytes` is present and returns `Ok(0)`.
pub fn extract_3ds_from<R: Read + Seek>(
    romfs: &mut RomFs3ds<R>,
    icon_bytes: Option<Vec<u8>>,
    dir: &Path,
) -> Result<usize, String> {
    let Ok(Some(b123)) = B123Index::open(romfs) else {
        write_icon_bytes(icon_bytes, dir)?;
        return Ok(0);
    };
    let product_code = romfs.product_code().to_string();
    extract_decoded_with(
        dir,
        |n| {
            for cand in ie3_still_candidates(&product_code, n) {
                let Ok(Some(raw)) = b123.read_file(romfs, &cand) else { continue };
                if let Some(img) = decode_ie3_still(&raw) {
                    return Some(img);
                }
            }
            None
        },
        icon_bytes,
        true,
    )
}

/// Streams ending illustrations (`a00.png`..`a25.png`) and the 48 × 48 SMDH icon (`icon.png`)
/// from a decrypted Nintendo 3DS `.3ds` / `.cci` dump into `dir` without loading the dump into
/// RAM. Returns how many ending stills were written (`0..=COUNT`).
pub fn extract_3ds(rom_path: &Path, dir: &Path) -> Result<usize, String> {
    let icon_bytes = icon_png_3ds(rom_path)?;
    let Ok(mut romfs) = RomFs3ds::open(rom_path) else {
        write_icon_bytes(icon_bytes, dir)?;
        return Ok(0);
    };
    extract_3ds_from(&mut romfs, icon_bytes, dir)
}

/// The folder of the illustrations, if they are there.
pub fn ready(dir: &Path) -> Option<PathBuf> {
    dir.join("a00.png").is_file().then(|| dir.to_path_buf())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn lz10_round() {
        // "abcabcabc": 3 literals, then (length 6, distance 3).
        let d = [0x10, 9, 0, 0, 0b0001_0000, b'a', b'b', b'c', 0x30, 0x02];
        assert_eq!(lz10(&d).unwrap(), b"abcabcabc");
        assert!(lz10(b"xyz").is_none());
    }

    #[test]
    fn small_picture() {
        // 1 cell, 4 bpp: palette of 2 colours, map (tile 0, bank 0, h flip), one tile.
        let pal = [0x00, 0x00, 0x1F, 0x00]; // black, red
        let map = 0x0400u16.to_le_bytes(); // tile 0, h flip
        let mut tile = [0u8; 32];
        tile[0] = 0x01; // x = 0 of row 0: colour 1
        let mut pac = vec![0u8; 0x20];
        pac[0..4].copy_from_slice(&3u32.to_le_bytes());
        for (i, (o, s)) in [(0x20, 4), (0x40, 2), (0x60, 32)].iter().enumerate() {
            pac[4 + 8 * i..8 + 8 * i].copy_from_slice(&(*o as u32).to_le_bytes());
            pac[8 + 8 * i..12 + 8 * i].copy_from_slice(&(*s as u32).to_le_bytes());
        }
        pac.resize(0x80, 0);
        pac[0x20..0x24].copy_from_slice(&pal);
        pac[0x40..0x42].copy_from_slice(&map);
        pac[0x60..0x80].copy_from_slice(&tile);
        let (w, h, rgb) = picture(&pac, 1).unwrap();
        assert_eq!((w, h), (8, 8));
        assert_eq!(&rgb[7 * 3..8 * 3], &[255, 0, 0]); // flipped: x = 7
        assert_eq!(&rgb[0..3], &[0, 0, 0]);
    }

    #[test]
    fn small_icon() {
        // A banner at 0x200: pixel (0, 0) colour 0 (transparent), (1, 0) colour 1 (red), and
        // (8, 0) - the second tile - colour 2 (blue); the rest colour 0.
        let mut rom = vec![0u8; 0x200 + 0x240];
        rom[0x68..0x6C].copy_from_slice(&0x200u32.to_le_bytes());
        rom[0x220] = 0x10; // tile 0, row 0: x = 0 -> 0, x = 1 -> 1
        rom[0x220 + 32] = 0x02; // tile 1, row 0: x = 8 -> 2
        rom[0x200 + 0x222..0x200 + 0x224].copy_from_slice(&0x001Fu16.to_le_bytes());
        rom[0x200 + 0x224..0x200 + 0x226].copy_from_slice(&0x7C00u16.to_le_bytes());
        let px = banner_icon(&rom).unwrap();
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(&px[0..4], &[0, 0, 0, 0]);
        assert_eq!(&px[4..8], &[255, 0, 0, 255]);
        assert_eq!(&px[8 * 4..9 * 4], &[0, 0, 255, 255]);
        assert_eq!(px[(31 * 32 + 31) * 4 + 3], 0);
        // Streaming reader matches in-memory banner decoding byte-for-byte.
        let mut nds = NdsFile::from_bytes(&rom).unwrap();
        assert_eq!(banner_icon_nds(&mut nds).as_deref(), Some(px.as_slice()));
        let file = png(32, 32, &px, 4, 1).unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(file)).read_info().unwrap();
        assert_eq!(dec.info().color_type, png::ColorType::Rgba);
        // No banner, or one past the end: no icon.
        assert!(banner_icon(&[0u8; 0x200]).is_none());
        assert!(banner_icon_nds(&mut NdsFile::from_bytes(&[0u8; 0x200]).unwrap()).is_none());
        rom[0x68..0x6C].copy_from_slice(&0x300u32.to_le_bytes());
        assert!(banner_icon(&rom).is_none());
        assert!(banner_icon_nds(&mut NdsFile::from_bytes(&rom).unwrap()).is_none());
    }

    /// With a real cartridge: IE_TEST_ROM=…/ie2.nds cargo test --lib art -- --ignored
    #[test]
    #[ignore]
    fn real_cartridge() {
        let rom_path = PathBuf::from(std::env::var("IE_TEST_ROM").unwrap());
        let dir = std::env::temp_dir().join(format!("ie-art-{}", std::process::id()));
        assert_eq!(extract_from_path(&rom_path, &dir).unwrap(), COUNT);
        let img = std::fs::read(dir.join("a05.png")).unwrap();
        assert_eq!(&img[1..4], b"PNG");
        assert!(icon(&dir).is_some());
        if let Ok(keep) = std::env::var("IE_TEST_ART_OUT") {
            let _ = std::fs::remove_dir_all(&keep);
            std::fs::rename(&dir, keep).unwrap();
        } else {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The cartridge's icon alone: IE_TEST_ROM=…/ie2.nds [IE_TEST_ICON_OUT=icon.png] cargo test --lib art -- --ignored
    #[test]
    #[ignore]
    fn real_cartridge_icon() {
        let rom_path = PathBuf::from(std::env::var("IE_TEST_ROM").unwrap());
        let mut nds = NdsFile::open(&rom_path).unwrap();
        let px = banner_icon_nds(&mut nds).unwrap();
        // A picture, not a blank square (the IE2 icons fill the whole square: no colour 0).
        assert!(px.chunks_exact(4).filter(|p| p[3] == 255).count() > 512);
        assert!(px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect::<std::collections::HashSet<_>>().len() > 4);
        let dir = std::env::temp_dir().join(format!("ie-icon-{}", std::process::id()));
        assert!(extract_icon_from_path(&rom_path, &dir).unwrap());
        if let Ok(keep) = std::env::var("IE_TEST_ICON_OUT") {
            std::fs::copy(dir.join(ICON), keep).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rom_langs_and_corrupt_fnt() {
        let header = |code: &[u8; 4]| {
            let mut rom = vec![0u8; 0x20];
            rom[0x0C..0x10].copy_from_slice(code);
            rom
        };
        assert_eq!(rom_langs(&header(b"BEEP"))[0], "en");
        assert_eq!(rom_langs(&header(b"YEEI"))[0], "it");
        assert_eq!(rom_langs(&header(b"BEEI"))[0], "it");
        assert_eq!(rom_langs(&header(b"BEES"))[0], "sp");
        assert_eq!(rom_langs(&header(b"YEES"))[0], "sp");
        assert_eq!(&rom_langs(&header(b"YEEJ"))[..2], &["jp", ""]);
        assert_eq!(rom_langs(&header(b"BEEF"))[0], "fr");
        assert_eq!(rom_langs(&[]), FALLBACK_LANGS);
        assert_eq!(join_lang_path("data_iz/sound", "sp", "TITLE.SAD"), "data_iz/sound/sp/TITLE.SAD");
        assert_eq!(join_lang_path("data_iz/sound", "", "TITLE.SAD"), "data_iz/sound/TITLE.SAD");

        // A corrupt FNT directory id < 0xF000 returns None instead of panicking.
        let mut rom = vec![0u8; 0x240];
        rom[0x40..0x44].copy_from_slice(&0x200u32.to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&0x30u32.to_le_bytes());
        rom[0x48..0x4C].copy_from_slice(&0x230u32.to_le_bytes());
        rom[0x4C..0x50].copy_from_slice(&0x10u32.to_le_bytes());
        rom[0x200..0x204].copy_from_slice(&8u32.to_le_bytes()); // root subtable offset
        rom[0x208] = 0x81; // dir, len 1
        rom[0x209] = b'a';
        rom[0x20A..0x20C].copy_from_slice(&0x0001u16.to_le_bytes()); // invalid child < 0xF000
        assert!(rom_file(&rom, "a/b").is_none());
        let mut nds = NdsFile::from_bytes(&rom).unwrap();
        assert!(nds.read_file("a/b").unwrap().is_none());
    }

    #[test]
    fn lz10_and_picture_reject_malformed_inputs() {
        // Claimed output size > MAX_LZ10_OUT is rejected immediately without allocating.
        let huge_hdr = ((MAX_LZ10_OUT as u32 + 1) << 8 | 0x10).to_le_bytes();
        assert!(lz10(&huge_hdr).is_none());
        // Zero cols or empty map in picture() returns None instead of dividing by zero.
        let mut pac = Vec::new();
        pac.extend_from_slice(&3u32.to_le_bytes());
        // pal (offset 28, len 2), map (offset 30, len 0), tiles (offset 30, len 32)
        pac.extend_from_slice(&28u32.to_le_bytes());
        pac.extend_from_slice(&2u32.to_le_bytes());
        pac.extend_from_slice(&30u32.to_le_bytes());
        pac.extend_from_slice(&0u32.to_le_bytes());
        pac.extend_from_slice(&30u32.to_le_bytes());
        pac.extend_from_slice(&32u32.to_le_bytes());
        pac.extend_from_slice(&[0u8; 34]);
        assert!(picture(&pac, 0).is_none());
        assert!(picture(&pac, 32).is_none());
    }

    #[test]
    fn extract_icon_3ds_writes_48x48_png_and_handles_missing_icon() {
        let root = std::env::temp_dir().join(format!("ie-art-3ds-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let smdh = crate::cartridge_3ds::tests::synthetic_smdh_landmarks();
        let valid_rom = root.join("ogre.3ds");
        std::fs::write(&valid_rom, crate::cartridge_3ds::tests::synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&smdh))).unwrap();
        let art_dir = root.join("art-ie3ogre");
        assert!(extract_icon_3ds(&valid_rom, &art_dir).unwrap());
        let icon_path = icon(&art_dir).expect("icon.png must exist");
        let bytes = std::fs::read(&icon_path).unwrap();
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        assert_eq!((dec.info().width, dec.info().height), (48, 48));
        assert_eq!(dec.info().color_type, png::ColorType::Rgba);
        let mut buf = vec![0u8; dec.output_buffer_size()];
        let frame = dec.next_frame(&mut buf).unwrap();
        let px = &buf[..frame.buffer_size()];
        let at = |x: usize, y: usize| &px[(y * 48 + x) * 4..(y * 48 + x) * 4 + 4];
        assert_eq!(at(0, 0), &[255, 0, 0, 255]);
        assert_eq!(at(1, 0), &[0, 255, 0, 255]);
        assert_eq!(at(0, 1), &[0, 0, 255, 255]);
        assert_eq!(at(7, 7), &[255, 255, 0, 255]);
        assert_eq!(at(8, 0), &[0, 255, 255, 255]);
        assert_eq!(at(0, 8), &[255, 0, 255, 255]);
        assert_eq!(at(47, 47), &[140, 138, 74, 255]);

        // Dump without ExeFS icon entry -> Ok(false), no icon written.
        let no_icon_rom = root.join("no_icon.3ds");
        std::fs::write(&no_icon_rom, crate::cartridge_3ds::tests::synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, None)).unwrap();
        let empty_dir = root.join("art-empty");
        assert!(!extract_icon_3ds(&no_icon_rom, &empty_dir).unwrap());
        assert!(icon(&empty_dir).is_none());

        // Non-existent ROM -> Err.
        assert!(extract_icon_3ds(&root.join("nonexistent.3ds"), &empty_dir).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    pub(crate) fn synthetic_sszl_literals(payload: &[u8]) -> Vec<u8> {
        let mut comp = Vec::new();
        for chunk in payload.chunks(8) {
            comp.push(0xFFu8); // all 8 bits = literal
            comp.extend_from_slice(chunk);
        }
        let mut out = Vec::with_capacity(16 + comp.len());
        out.extend_from_slice(b"SSZL");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&comp);
        out
    }

    fn synthetic_arcv(inner: &[u8]) -> Vec<u8> {
        let off = 0x80usize;
        let total = off + inner.len();
        let mut out = vec![0u8; total];
        out[0..4].copy_from_slice(b"ARCV");
        out[4..8].copy_from_slice(&1u32.to_le_bytes());
        out[8..12].copy_from_slice(&(total as u32).to_le_bytes());
        out[12..16].copy_from_slice(&(off as u32).to_le_bytes());
        out[16..20].copy_from_slice(&(inner.len() as u32).to_le_bytes());
        out[off..].copy_from_slice(inner);
        out
    }

    fn synthetic_ctpk(format: u32, w: u16, h: u16, tex: &[u8]) -> Vec<u8> {
        let tex_base = 0x80usize;
        let mut out = vec![0u8; tex_base + tex.len()];
        out[0..4].copy_from_slice(b"CTPK");
        out[4..6].copy_from_slice(&1u16.to_le_bytes());
        out[6..8].copy_from_slice(&1u16.to_le_bytes());
        out[8..12].copy_from_slice(&(tex_base as u32).to_le_bytes());
        out[12..16].copy_from_slice(&(tex.len() as u32).to_le_bytes());
        out[0x24..0x28].copy_from_slice(&(tex.len() as u32).to_le_bytes());
        out[0x28..0x2C].copy_from_slice(&0u32.to_le_bytes());
        out[0x2C..0x30].copy_from_slice(&format.to_le_bytes());
        out[0x30..0x32].copy_from_slice(&w.to_le_bytes());
        out[0x32..0x34].copy_from_slice(&h.to_le_bytes());
        out[tex_base..].copy_from_slice(tex);
        out
    }

    /// Builds a tiny synthetic `SSZL` -> `ARCV` -> `CTPK` RGBA5551 texture of size `w` × `h`
    /// where pixels `(0..cw, 0..ch)` hold `rgba5551` (alpha=1) and outer pixels hold `0xFFFE`
    /// (alpha=0 padding, matching real IE3 3DS ending stills).
    pub(crate) fn synthetic_sszl_ctpk_rgba5551(w: usize, h: usize, cw: usize, ch: usize, rgba5551: u16) -> Vec<u8> {
        let tiles_x = w / 8;
        let mut tex = vec![0u8; w * h * 2];
        for y in 0..h {
            for x in 0..w {
                let px = if x < cw && y < ch { rgba5551 | 1 } else { 0xFFFE };
                let idx = ((y / 8) * tiles_x + (x / 8)) * 64 + morton_index(x & 7, y & 7);
                tex[idx * 2..idx * 2 + 2].copy_from_slice(&px.to_le_bytes());
            }
        }
        synthetic_sszl_literals(&synthetic_arcv(&synthetic_ctpk(2, w as u16, h as u16, &tex)))
    }

    /// Builds a tiny valid 32-cell wide DS-format `pac_` still (256 × 8) filled with `bgr555`.
    fn synthetic_pac_still(bgr555: u16) -> Vec<u8> {
        let pal = [0u8, 0u8, (bgr555 & 0xFF) as u8, (bgr555 >> 8) as u8];
        let map = vec![0u8; 32 * 2]; // 32 cells of tile 0
        let tile = vec![0x11u8; 32]; // 4 bpp, every pixel = colour 1
        let mut pac = vec![0u8; 0x20];
        pac[0..4].copy_from_slice(&3u32.to_le_bytes());
        for (i, (o, s)) in [(0x20, pal.len()), (0x40, map.len()), (0x80, tile.len())].iter().enumerate() {
            pac[4 + 8 * i..8 + 8 * i].copy_from_slice(&(*o as u32).to_le_bytes());
            pac[8 + 8 * i..12 + 8 * i].copy_from_slice(&(*s as u32).to_le_bytes());
        }
        pac.resize(0x80 + tile.len(), 0);
        pac[0x20..0x20 + pal.len()].copy_from_slice(&pal);
        pac[0x40..0x40 + map.len()].copy_from_slice(&map);
        pac[0x80..0x80 + tile.len()].copy_from_slice(&tile);
        pac
    }

    #[test]
    fn sszl_and_ctpk_decode_rgba5551_rgb565_etc1_and_etc1a4() {
        // 1. SSZL with Okumura LZSS backreference ("ABCABCABC": 3 literals then copy 6 bytes from 0xFEE).
        let mut sszl_backref = Vec::new();
        sszl_backref.extend_from_slice(b"SSZL");
        sszl_backref.extend_from_slice(&0u32.to_le_bytes());
        sszl_backref.extend_from_slice(&6u32.to_le_bytes()); // comp_sz
        sszl_backref.extend_from_slice(&9u32.to_le_bytes()); // decomp_sz
        sszl_backref.push(0b0000_0111); // 3 literals, then 1 backreference
        sszl_backref.extend_from_slice(b"ABC");
        // pos = 0xFEE => low=0xEE, high=0xF0; len = 6 => (len-3) = 3 => second byte = 0xF3.
        sszl_backref.extend_from_slice(&[0xEE, 0xF3]);
        assert_eq!(sszl(&sszl_backref).unwrap(), b"ABCABCABC");

        // 2. SSZL -> ARCV -> CTPK RGBA5551 (16x16 padded, opaque 10x9 red region).
        let red_5551 = (31u16 << 11) | 1;
        let arc_rgba5551 = synthetic_sszl_ctpk_rgba5551(16, 16, 10, 9, red_5551);
        let (w, h, rgb) = decode_ie3_still(&arc_rgba5551).unwrap();
        assert_eq!((w, h), (10, 9));
        assert_eq!(&rgb[0..3], &[255, 0, 0]);
        assert_eq!(&rgb[(9 * 10 - 1) * 3..], &[255, 0, 0]);

        // 3. CTPK RGB565 (8x8): pixel (0,0) green, pixel (7,7) blue.
        let mut tex_565 = vec![0u8; 8 * 8 * 2];
        tex_565[0..2].copy_from_slice(&0x07E0u16.to_le_bytes());
        let last_m = morton_index(7, 7) * 2;
        tex_565[last_m..last_m + 2].copy_from_slice(&0x001Fu16.to_le_bytes());
        let (w, h, rgb) = decode_ctpk(&synthetic_ctpk(3, 8, 8, &tex_565)).unwrap();
        assert_eq!((w, h), (8, 8));
        assert_eq!(&rgb[0..3], &[0, 255, 0]);
        assert_eq!(&rgb[(7 * 8 + 7) * 3..(7 * 8 + 7) * 3 + 3], &[0, 0, 255]);

        // 4. CTPK ETC1 (8x8): individual mode (diff=0, flip=0), table 0 (+2), base0=(0xF,0,0), base1=(0,0,0xF).
        let blk_indiv: u64 = (0xFu64 << 60) | (0xFu64 << 40);
        let mut tex_etc1 = Vec::new();
        for _ in 0..4 {
            tex_etc1.extend_from_slice(&blk_indiv.to_le_bytes());
        }
        let (w, h, rgb) = decode_ctpk(&synthetic_ctpk(12, 8, 8, &tex_etc1)).unwrap();
        assert_eq!((w, h), (8, 8));
        assert_eq!(&rgb[0..3], &[255, 2, 2]); // sub-block 0 (lx=0 < 2): base (255,0,0) + 2 clamped
        assert_eq!(&rgb[2 * 3..3 * 3], &[2, 2, 255]); // sub-block 1 (lx=2 >= 2): base (0,0,255) + 2

        // 5. CTPK ETC1A4 (8x8) with alpha=0xF only in top-left 4x4 sub-block -> crops cleanly to 4x4.
        let mut tex_etc1a4 = Vec::new();
        for sub in 0..4 {
            let alpha_word: u64 = if sub == 0 { u64::MAX } else { 0 };
            tex_etc1a4.extend_from_slice(&alpha_word.to_le_bytes());
            tex_etc1a4.extend_from_slice(&blk_indiv.to_le_bytes());
        }
        let (w, h, rgb) = decode_ctpk(&synthetic_ctpk(13, 8, 8, &tex_etc1a4)).unwrap();
        assert_eq!((w, h), (4, 4));
        assert_eq!(&rgb[0..3], &[255, 2, 2]);
        assert_eq!(&rgb[2 * 3..3 * 3], &[2, 2, 255]);
    }

    #[test]
    fn sszl_and_ctpk_reject_malformed_inputs() {
        // Bad magic / oversized decompressed size / truncated payload.
        assert!(sszl(b"NOPE000000000000").is_none());
        let mut huge_sszl = b"SSZL".to_vec();
        huge_sszl.extend_from_slice(&0u32.to_le_bytes());
        huge_sszl.extend_from_slice(&4u32.to_le_bytes());
        huge_sszl.extend_from_slice(&((MAX_SSZL_OUT as u32) + 1).to_le_bytes());
        huge_sszl.extend_from_slice(&[0xFF, 1, 2, 3]);
        assert!(sszl(&huge_sszl).is_none());
        let mut trunc_sszl = b"SSZL".to_vec();
        trunc_sszl.extend_from_slice(&0u32.to_le_bytes());
        trunc_sszl.extend_from_slice(&100u32.to_le_bytes());
        trunc_sszl.extend_from_slice(&16u32.to_le_bytes());
        assert!(sszl(&trunc_sszl).is_none());

        // Malformed ARCV / CTPK (bad magic, non-multiple-of-8 dims, oversized dims, truncated tex,
        // unknown format, all-transparent RGBA5551).
        assert!(arcv_first(b"NOPE\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").is_none());
        assert!(decode_ctpk(b"NOPE").is_none());
        assert!(decode_ctpk(&synthetic_ctpk(2, 10, 8, &[0u8; 256])).is_none()); // width not multiple of 8
        assert!(decode_ctpk(&synthetic_ctpk(2, 2048, 8, &[0u8; 256])).is_none()); // width > MAX_CTPK_DIM
        assert!(decode_ctpk(&synthetic_ctpk(2, 8, 8, &[0u8; 16])).is_none()); // truncated tex data
        assert!(decode_ctpk(&synthetic_ctpk(99, 8, 8, &[0u8; 128])).is_none()); // unsupported format
        assert!(decode_ctpk(&synthetic_ctpk(2, 8, 8, &[0u8; 128])).is_none()); // all alpha=0 -> None
    }

    #[test]
    fn extract_3ds_handles_all_six_editions_and_pac_fallback() {
        let root = std::env::temp_dir().join(format!("ie-art-3ds-extract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let smdh = crate::cartridge_3ds::tests::synthetic_smdh_landmarks();
        let blue_still = synthetic_sszl_ctpk_rgba5551(16, 16, 12, 8, 31u16 << 1); // blue (Ogre)
        let orange_still = synthetic_sszl_ctpk_rgba5551(16, 16, 12, 8, (31u16 << 11) | (15u16 << 6)); // orange (Bomb)
        let green_still = synthetic_sszl_ctpk_rgba5551(16, 16, 12, 8, 31u16 << 6); // green (Spark)
        let pac_fallback = synthetic_pac_still(0x001F); // DS-format red fallback for edu05

        // (code, title id, archive, ending arc path, edu05 picture path, still, expected colour)
        type Case<'a> = (&'a str, u64, &'a str, &'a str, &'a str, &'a [u8], [u8; 3]);
        let cases: &[Case] = &[
            ("AXGP", 0x0004_0000_000F_7F00, "archive_op.fa", "en/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu00f.arc", "inazuma3_ogre/data_iz/pic2d/ending/edu05.pac_", &blue_still, [0, 0, 255]),
            ("AXGZ", 0x0004_0000_000F_8000, "archive_oz.fa", "es/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu00f.arc", "inazuma3_ogre/data_iz/pic2d/ending/edu05.pac_", &blue_still, [0, 0, 255]),
            ("AXBP", 0x0004_0000_000F_7B00, "archive_bp.fa", "en/inazuma3/data_iz/a_data_replace/ending/data/ie3_end_edu00b.arc", "inazuma3/data_iz/pic2d/ending/edu05.pac_", &orange_still, [255, 123, 0]),
            ("AXBZ", 0x0004_0000_000F_7C00, "archive_bz.fa", "it/inazuma3/data_iz/a_data_replace/ending/data/ie3_end_edu00b.arc", "inazuma3/data_iz/pic2d/ending/edu05.pac_", &orange_still, [255, 123, 0]),
            ("AXSP", 0x0004_0000_000F_7D00, "archive_sp.fa", "fr/inazuma3/data_iz/a_data_replace/ending/data/ie3_end_edu00f.arc", "inazuma3/data_iz/pic2d/ending/edu05.pac_", &green_still, [0, 255, 0]),
            ("AXSZ", 0x0004_0000_000F_7E00, "archive_sz.fa", "en/inazuma3/data_iz/a_data_replace/ending/data/ie3_end_edu00f.arc", "inazuma3/data_iz/pic2d/ending/edu05.pac_", &green_still, [0, 255, 0]),
        ];

        for &(code, pid, fa_name, p0, p5, still0, want_rgb) in cases {
            let prod = format!("CTR-P-{code}");
            // Put both editions' edu00 in the archive to verify each edition selects its own art.
            let fa = crate::cartridge_3ds::tests::synthetic_b123(&[
                (p0, still0),
                (p5, &pac_fallback),
            ]);
            let rom_path = root.join(format!("{code}.3ds"));
            std::fs::write(
                &rom_path,
                crate::cartridge_3ds::tests::synthetic_3ds_with_icon_and_romfs(pid, &prod, Some(&smdh), &[(fa_name, &fa)]),
            )
            .unwrap();

            let art_dir = root.join(format!("art-{code}"));
            let n = extract_3ds(&rom_path, &art_dir).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert_eq!(n, 2, "{code}: expected a00 + a05");
            assert!(ready(&art_dir).is_some(), "{code}: ready() must detect a00.png");
            assert!(icon(&art_dir).is_some(), "{code}: icon.png must exist alongside stills");

            // Check a00.png decoded from CTPK RGBA5551 cropped to 12x8.
            let a00_bytes = std::fs::read(art_dir.join("a00.png")).unwrap();
            let mut dec = png::Decoder::new(std::io::Cursor::new(&a00_bytes)).read_info().unwrap();
            assert_eq!((dec.info().width, dec.info().height), (12, 8), "{code}");
            let mut buf = vec![0u8; dec.output_buffer_size()];
            let info = dec.next_frame(&mut buf).unwrap();
            assert_eq!(&buf[..3], &want_rgb, "{code}: wrong edition color");
            assert_eq!(info.buffer_size(), 12 * 8 * 3);

            // Check a05.png decoded from DS-format pac_ fallback (256x8 red).
            let a05_bytes = std::fs::read(art_dir.join("a05.png")).unwrap();
            let mut dec5 = png::Decoder::new(std::io::Cursor::new(&a05_bytes)).read_info().unwrap();
            assert_eq!((dec5.info().width, dec5.info().height), (256, 8), "{code}");
            let mut buf5 = vec![0u8; dec5.output_buffer_size()];
            dec5.next_frame(&mut buf5).unwrap();
            assert_eq!(&buf5[..3], &[255, 0, 0]);
        }

        // Dump with SMDH icon but NO archive_*.fa still writes icon.png and returns Ok(0).
        let icon_only_rom = root.join("icon_only.3ds");
        std::fs::write(
            &icon_only_rom,
            crate::cartridge_3ds::tests::synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&smdh)),
        )
        .unwrap();
        let icon_only_dir = root.join("art-icon-only");
        assert_eq!(extract_3ds(&icon_only_rom, &icon_only_dir).unwrap(), 0);
        assert!(ready(&icon_only_dir).is_none());
        assert!(icon(&icon_only_dir).is_some());

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Live verification across local decrypted EU IE3 `.3ds` dumps (strictly outside git).
    /// Usage:
    ///   IE3_TEST_ROMS="/path/a.3ds:/path/b.3ds" cargo test --manifest-path src-tauri/Cargo.toml --lib real_ie3_3ds_art_extraction -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie3_3ds_art_extraction() {
        let roms: Vec<PathBuf> = if let Some(list) = std::env::var_os("IE3_TEST_ROMS").filter(|v| !v.is_empty()) {
            std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()).collect()
        } else {
            vec![PathBuf::from(std::env::var("IE3_ROM").expect("set IE3_TEST_ROMS or IE3_ROM"))]
        };
        assert!(!roms.is_empty());

        let out_root = std::env::var_os("IE3_ART_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join(format!("ie3-art-verify-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&out_root);
        std::fs::create_dir_all(&out_root).unwrap();

        let mut edition_a00: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
        for rom_path in &roms {
            let checked = crate::cartridge_3ds::check_file(rom_path).unwrap_or_else(|e| panic!("{}: {e}", rom_path.display()));
            let code = checked.code;
            let dir = out_root.join(&code);
            let t0 = std::time::Instant::now();
            let count = extract_3ds(rom_path, &dir).unwrap_or_else(|e| panic!("{code}: {e}"));
            let elapsed_ms = t0.elapsed().as_millis();
            assert_eq!(count, COUNT, "{code}: expected {COUNT} ending stills, got {count}");
            assert!(ready(&dir).is_some(), "{code}: ready() false");
            assert!(icon(&dir).is_some(), "{code}: icon.png missing");

            let mut dims = std::collections::BTreeSet::new();
            let mut min_colors = usize::MAX;
            for n in 0..COUNT {
                let bytes = std::fs::read(dir.join(format!("a{n:02}.png"))).unwrap();
                let mut dec = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().unwrap();
                assert_eq!(dec.info().color_type, png::ColorType::Rgb);
                dims.insert((dec.info().width, dec.info().height));
                let mut buf = vec![0u8; dec.output_buffer_size()];
                let info = dec.next_frame(&mut buf).unwrap();
                let uniq: std::collections::HashSet<[u8; 3]> =
                    buf[..info.buffer_size()].chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
                assert!(uniq.len() > 100, "{code} a{n:02}: too few unique colors ({})", uniq.len());
                min_colors = min_colors.min(uniq.len());
                if n == 0 {
                    edition_a00.insert(code.clone(), bytes);
                }
            }
            println!(
                "[art-3ds] {code}: {count}/{COUNT} PNGs + icon.png in {elapsed_ms} ms, dims={dims:?}, min_unique_colors={min_colors}"
            );
        }

        // Verify Team Ogre, Bomb Blast, and Lightning Bolt produce distinct edition-specific a00.png!
        if let (Some(ogre), Some(bomb)) = (edition_a00.get("AXGP"), edition_a00.get("AXBP")) {
            assert_ne!(ogre, bomb, "Ogre and Bomb Blast a00.png must differ");
        }
        if let (Some(ogre), Some(spark)) = (edition_a00.get("AXGP"), edition_a00.get("AXSP")) {
            assert_ne!(ogre, spark, "Ogre and Lightning Bolt a00.png must differ");
        }
        if let (Some(bomb), Some(spark)) = (edition_a00.get("AXBP"), edition_a00.get("AXSP")) {
            assert_ne!(bomb, spark, "Bomb Blast and Lightning Bolt a00.png must differ");
        }

        if std::env::var_os("IE3_ART_OUT").is_none() {
            let _ = std::fs::remove_dir_all(&out_root);
        }
    }
}
