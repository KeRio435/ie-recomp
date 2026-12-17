//! The launcher's illustrations, read from the player's own cartridge (roadmap 2.3.e-4): nothing
//! of the game ships with the launcher. The pictures are the ending stills of the game
//! (`data_iz/pic2d/ending/fr/eduNN.pac_`, the top screen), written as `art/aNN.png` in the local
//! folder at their size (256 × 192; the interface enlarges them smoothly). The interface shows a neutral gradient until
//! they are there (src/lib/art.tsx).
//!
//! Formats (the engine's `tools/ntr/image.py`, `tools/ntr/lz10.py`): the cartridge's file system
//! (FNT at 0x40, FAT at 0x48), LZ10 compression, and the game's 2D picture: u32 count, then
//! (offset, size) of each section: palette (BGR555), map (u16 per 8 × 8 cell: tile, h/v flip in
//! bits 10/11, palette bank in 12-15) and tiles (4 bpp, 8 bpp when the palette has more than 128
//! colours). The stills are 32 cells wide.
//!
//! The version's thumbnail is the cartridge's own icon (`icon.png`): on DS, the 32 × 32 banner
//! bitmap with transparency (u32 at 0x68, 4 bpp 4 × 4 tiles of 8 × 8 at +0x20, 16 BGR555 colours
//! at +0x220, colour 0 transparent); on 3DS, the 48 × 48 RGB565 Morton-tiled SMDH large icon from
//! the decrypted NCCH partition 0 ExeFS `icon` entry (cartridge_3ds.rs).

use crate::error::fail;
use crate::nds::NdsFile;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

/// The stills: `aNN` comes from `eduNN.pac_`.
pub const COUNT: usize = 26;
const DIR: &str = "data_iz/pic2d/ending";
const FALLBACK_LANGS: &[&str] = &["fr", "en", "it", "sp", "es", "de", "jp", ""];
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
fn png(w: usize, h: usize, px: &[u8], channels: usize, scale: usize) -> Result<Vec<u8>, String> {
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

/// Extracts the 48 × 48 RGB565 SMDH icon from a decrypted Nintendo 3DS `.3ds` / `.cci` dump and
/// writes `icon.png` atomically into `dir` without loading the dump into RAM. Returns `Ok(false)`
/// when the dump has no readable SMDH icon.
pub fn extract_icon_3ds(rom_path: &Path, dir: &Path) -> Result<bool, String> {
    let bytes = crate::cartridge_3ds::read_icon_rgba(rom_path)?
        .map(|rgba| png(crate::cartridge_3ds::SMDH_LARGE_ICON_DIM, crate::cartridge_3ds::SMDH_LARGE_ICON_DIM, &rgba, 4, 1))
        .transpose()?;
    write_icon_bytes(bytes, dir)
}

/// The cartridge's icon of a version's folder, if it is there.
pub fn icon(dir: &Path) -> Option<PathBuf> {
    Some(dir.join(ICON)).filter(|p| p.is_file())
}

fn extract_with(
    dir: &Path,
    mut read_still: impl FnMut(usize) -> Option<Vec<u8>>,
    icon_bytes: Option<Vec<u8>>,
) -> Result<usize, String> {
    let tmp = dir.with_extension("new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| String::from(fail("fs.createFailed").with("path", tmp.display()).detail(e)))?;
    let write_all = || -> Result<usize, String> {
        let mut count = 0;
        for n in 0..COUNT {
            let Some(file) = read_still(n) else { continue };
            let pac = lz10(&file).unwrap_or(file);
            let Some((w, h, rgb)) = picture(&pac, 32) else { continue };
            let path = tmp.join(format!("a{n:02}.png"));
            std::fs::write(&path, png(w, h, &rgb, 3, SCALE)?).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))?;
            count += 1;
        }
        if let Some(bytes) = icon_bytes {
            let path = tmp.join(ICON);
            std::fs::write(&path, bytes).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))?;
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
    let _ = std::fs::remove_dir_all(dir);
    if let Err(e) = std::fs::rename(&tmp, dir) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(fail("fs.writeFailed").with("path", dir.display()).detail(e).into());
    }
    Ok(count)
}

/// Writes `aNN.png` for each still, and the cartridge's icon (`icon.png`), into `dir` (a half-written folder is never left: the pictures
/// go to `dir.new`, then take its place). Returns how many were written.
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

/// The folder of the illustrations, if they are there.
pub fn ready(dir: &Path) -> Option<PathBuf> {
    dir.join("a00.png").is_file().then(|| dir.to_path_buf())
}

#[cfg(test)]
mod tests {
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
}
