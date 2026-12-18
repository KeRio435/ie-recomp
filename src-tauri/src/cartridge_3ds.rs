//! Streaming `.3ds` / `.cci` header validation, SMDH icon extraction, RomFS file access, and dump
//! path storage for Nintendo 3DS titles (Inazuma Eleven 3 Europe).
//!
//! 3DS cartridge dumps are ~1.6 GiB (untrimmed up to 4 GiB), so validation, icon extraction, and
//! RomFS lookups read only the NCSD/NCCH headers, ExeFS/SMDH or RomFS metadata tables, and the
//! exact requested file byte ranges by seeking; the full file is never loaded into RAM.

use crate::cartridge::Version;
use crate::error::fail;
use crate::paths::Paths;
use serde::Serialize;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// One 3DS cartridge media unit (512 bytes).
pub const MEDIA_UNIT: u64 = 0x200;
/// Upper bound on a RomFS Level 3 directory or file metadata table read into memory (16 MiB;
/// real IE3 3DS dumps use ~96 KiB combined).
pub const MAX_ROMFS_META_SIZE: u64 = 16 * 1024 * 1024;
/// Upper bound on a single RomFS file read into memory (64 MiB; IE3 soundtrack streams are <= 10 MiB).
pub const MAX_ROMFS_ENTRY_SIZE: u64 = 64 * 1024 * 1024;
/// Sentinel offset used for empty sibling/child/file links in RomFS Level 3 metadata tables.
const ROMFS_NONE: u32 = 0xFFFF_FFFF;
/// Maximum number of sibling links followed in a single directory/file chain (cycle/DoS guard).
const MAX_ROMFS_STEPS: usize = 65_536;
/// Upper bound on Level-5 `B123` archive metadata tables read into memory (16 MiB;
/// real IE3 3DS `archive_*.fa` files use ~831 KiB combined).
pub const MAX_B123_META_SIZE: u64 = 16 * 1024 * 1024;
/// Upper bound on a single file read from a Level-5 `B123` archive (4 MiB;
/// ending stills are <= 128 KiB).
pub const MAX_B123_ENTRY_SIZE: u32 = 4 * 1024 * 1024;
/// Maximum directory and file entry counts accepted in a `B123` archive header.
const MAX_B123_DIRS: usize = 65_536;
const MAX_B123_FILES: usize = 262_144;

/// Full Nintendo 3DS SMDH payload size (`0x36C0` = 14,016 bytes).
pub const SMDH_SIZE: usize = 0x36C0;
/// Byte offset of the large 48 × 48 RGB565 Morton-tiled icon inside an SMDH payload.
pub const SMDH_LARGE_ICON_OFFSET: usize = 0x24C0;
/// Width and height in pixels of a large 3DS SMDH icon.
pub const SMDH_LARGE_ICON_DIM: usize = 48;
/// Byte size of the large 48 × 48 RGB565 icon (`48 * 48 * 2 = 0x1200`).
pub const SMDH_LARGE_ICON_SIZE: usize = SMDH_LARGE_ICON_DIM * SMDH_LARGE_ICON_DIM * 2;
/// Number of 16-byte file entries in an ExeFS header.
const EXEFS_MAX_ENTRIES: usize = 10;

/// Supported Inazuma Eleven 3 (Europe) dumps: `(program_id, product_code, game_code, region)`.
pub const KNOWN_3DS: &[(u64, &str, &str, &str)] = &[
    (0x0004_0000_000F_7F00, "CTR-P-AXGP", "AXGP", "EU"), // Team Ogre Attacks! (EN/FR/DE)
    (0x0004_0000_000F_8000, "CTR-P-AXGZ", "AXGZ", "EU"), // Team Ogre Attacks! (EN/ES/IT)
    (0x0004_0000_000F_7B00, "CTR-P-AXBP", "AXBP", "EU"), // Bomb Blast (EN/FR/DE)
    (0x0004_0000_000F_7C00, "CTR-P-AXBZ", "AXBZ", "EU"), // Bomb Blast (EN/ES/IT)
    (0x0004_0000_000F_7D00, "CTR-P-AXSP", "AXSP", "EU"), // Lightning Bolt (EN/FR/DE)
    (0x0004_0000_000F_7E00, "CTR-P-AXSZ", "AXSZ", "EU"), // Lightning Bolt (EN/ES/IT)
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked3ds {
    /// Four-letter game code (`AXGP`, `AXGZ`, `AXBP`, `AXBZ`, `AXSP`, `AXSZ`).
    pub code: String,
    /// Full CTR product code (`CTR-P-AXGP`, ...).
    pub product_code: String,
    /// 64-bit NCCH program ID.
    pub program_id: u64,
    /// Launcher region badge (`EU`).
    pub region: String,
}

fn u32_le(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

fn u64_le(buf: &[u8], at: usize) -> u64 {
    u64::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3], buf[at + 4], buf[at + 5], buf[at + 6], buf[at + 7]])
}

fn read_at(f: &mut File, offset: u64, out: &mut [u8]) -> Result<(), String> {
    f.seek(SeekFrom::Start(offset)).map_err(|e| fail("prepare.cartridgeReadFailed").detail(e))?;
    f.read_exact(out).map_err(|e| fail("prepare.cartridgeReadFailed").detail(e).into())
}

/// Validates a `.3ds` / `.cci` file by reading only its headers (never loading the file into RAM).
///
/// Checks, in order:
/// 1. `NCSD` magic at `0x100` (`cartridge.not3ds`)
/// 2. NCCH partition 0 `flags[7]` (`0x18F`) bit 2 (`0x04`, NoCrypto) (`cartridge.encrypted3ds`)
/// 3. Known IE3 Europe program ID and product code (`cartridge.ie3NotSupported`)
/// 4. Complete file covering partition 0, ExeFS, RomFS, and `IVFC` magic at RomFS start
///    (`cartridge.truncated3ds`)
pub fn check_file(path: &Path) -> Result<Checked3ds, String> {
    let mut f = File::open(path).map_err(|e| fail("prepare.cartridgeReadFailed").detail(e))?;
    let file_len = f.metadata().map_err(|e| fail("prepare.cartridgeReadFailed").detail(e))?.len();

    // 1. NCSD header magic at 0x100.
    if file_len < 0x200 {
        return Err(fail("cartridge.not3ds").into());
    }
    let mut ncsd = [0u8; 0x200];
    read_at(&mut f, 0, &mut ncsd)?;
    if &ncsd[0x100..0x104] != b"NCSD" {
        return Err(fail("cartridge.not3ds").into());
    }

    let part0_off = (u32_le(&ncsd, 0x120) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    let part0_size = (u32_le(&ncsd, 0x124) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    if part0_size < 0x200 || part0_off.checked_add(0x200).is_none_or(|end| end > file_len) {
        return Err(fail("cartridge.truncated3ds").into());
    }

    let mut ncch = [0u8; 0x200];
    read_at(&mut f, part0_off, &mut ncch)?;
    if &ncch[0x100..0x104] != b"NCCH" {
        return Err(fail("cartridge.not3ds").into());
    }

    // 2. NCCH partition 0 NoCrypto flag (flags[7] bit 2 at offset 0x18F).
    if ncch[0x18F] & 0x04 == 0 {
        return Err(fail("cartridge.encrypted3ds").into());
    }

    // 3. Known IE3 Europe program ID and product code.
    let program_id = u64_le(&ncch, 0x118);
    let product_code = String::from_utf8_lossy(&ncch[0x150..0x160]).trim_end_matches('\0').trim().to_string();
    let Some(&(_, _, code, region)) = KNOWN_3DS.iter().find(|&&(pid, prod, _, _)| pid == program_id && prod == product_code) else {
        return Err(fail("cartridge.ie3NotSupported").into());
    };

    // 4. Non-truncated: file covers partition 0, ExeFS, RomFS, and RomFS starts with "IVFC".
    let part0_end = part0_off.checked_add(part0_size).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    if part0_end > file_len {
        return Err(fail("cartridge.truncated3ds").into());
    }
    let content_size = (u32_le(&ncch, 0x104) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    if content_size > 0 && part0_off.checked_add(content_size).is_none_or(|end| end > file_len) {
        return Err(fail("cartridge.truncated3ds").into());
    }

    let exefs_off = (u32_le(&ncch, 0x1A0) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    let exefs_size = (u32_le(&ncch, 0x1A4) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    if exefs_size < 0x200
        || exefs_off.checked_add(exefs_size).is_none_or(|end| end > part0_size)
        || part0_off.checked_add(exefs_off).and_then(|o| o.checked_add(exefs_size)).is_none_or(|end| end > file_len)
    {
        return Err(fail("cartridge.truncated3ds").into());
    }

    let romfs_off = (u32_le(&ncch, 0x1B0) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    let romfs_size = (u32_le(&ncch, 0x1B4) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    let romfs_abs = part0_off.checked_add(romfs_off).ok_or_else(|| String::from(fail("cartridge.truncated3ds")))?;
    if romfs_size < 0x60
        || romfs_off.checked_add(romfs_size).is_none_or(|end| end > part0_size)
        || romfs_abs.checked_add(romfs_size).is_none_or(|end| end > file_len)
    {
        return Err(fail("cartridge.truncated3ds").into());
    }

    let mut ivfc = [0u8; 4];
    read_at(&mut f, romfs_abs, &mut ivfc)?;
    if &ivfc != b"IVFC" {
        return Err(fail("cartridge.truncated3ds").into());
    }

    Ok(Checked3ds { code: code.into(), product_code, program_id, region: region.into() })
}

/// Streaming 3DS identification metadata (reads headers only, never loads 1.6 GiB dumps).
pub fn inspect_meta(path: &Path) -> Result<crate::cartridge::CartridgeMeta, String> {
    let checked = check_file(path)?;
    if let Some(v) = crate::cartridge::version_of(&checked.code) {
        return Ok(crate::cartridge::CartridgeMeta::from_version(v));
    }
    Ok(crate::cartridge::CartridgeMeta {
        code: checked.code,
        title: checked.product_code,
        region: checked.region,
        languages: Vec::new(),
        format: "3ds".into(),
    })
}

/// Identifies a 3DS dump using the lightweight `meta.json` disk cache when unchanged.
pub fn check_file_cached(cache_path: &Path, path: &Path) -> Result<crate::cartridge::CartridgeMeta, String> {
    crate::cartridge::identify_cached_with(cache_path, path, inspect_meta)
}

/// Path pointer file stored in `<data>/cartridge/<stem>.3ds.path`.
pub fn dump_path_file(data: &Path, v: &Version) -> PathBuf {
    data.join("cartridge").join(format!("{}.3ds.path", v.stem))
}

/// Optional copied dump in `<data>/cartridge/<stem>.3ds`.
pub fn copied_dump_file(data: &Path, v: &Version) -> PathBuf {
    data.join("cartridge").join(format!("{}.3ds", v.stem))
}

/// Persists the player's dump path in `<data>/cartridge/<stem>.3ds.path`.
pub fn save_dump_path(data: &Path, v: &Version, dump: &Path) -> Result<PathBuf, String> {
    let dir = data.join("cartridge");
    std::fs::create_dir_all(&dir).map_err(|e| fail("fs.createFailed").with("path", dir.display()).detail(e))?;
    let resolved = std::fs::canonicalize(dump).or_else(|_| std::path::absolute(dump)).unwrap_or_else(|_| dump.to_path_buf());
    let text = resolved.to_str().ok_or_else(|| fail("fs.writeFailed").with("path", resolved.display()).detail("non-UTF-8 path"))?;
    let path_file = dump_path_file(data, v);
    let tmp = path_file.with_extension("path.tmp");
    std::fs::write(&tmp, format!("{text}\n")).map_err(|e| fail("fs.writeFailed").with("path", path_file.display()).detail(e))?;
    std::fs::rename(&tmp, &path_file).map_err(|e| fail("fs.writeFailed").with("path", path_file.display()).detail(e))?;
    Ok(path_file)
}

fn resolve_in(base: &Path, v: &Version) -> Option<PathBuf> {
    let copied = copied_dump_file(base, v);
    if copied.is_file() {
        return Some(copied);
    }
    let raw = std::fs::read_to_string(dump_path_file(base, v)).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    p.is_file().then_some(p)
}

/// Resolves the 3DS dump path for `v`: prefers a copied `<data>/cartridge/<stem>.3ds`, then
/// `<data>/cartridge/<stem>.3ds.path`, falling back to `<local>/cartridge/` when separate.
pub fn resolve_dump(paths: &Paths, v: &Version) -> Option<PathBuf> {
    resolve_in(&paths.data, v).or_else(|| (paths.local != paths.data).then(|| resolve_in(&paths.local, v)).flatten())
}

/// Whether a readable 3DS dump exists for `v`.
pub fn has_dump(paths: &Paths, v: &Version) -> bool {
    resolve_dump(paths, v).is_some()
}

/// Removes the stored `.3ds.path` pointer (used when cancelling a first-time add).
pub fn forget_dump(paths: &Paths, v: &Version) {
    let _ = std::fs::remove_file(dump_path_file(&paths.data, v));
    let _ = std::fs::remove_file(dump_path_file(&paths.data, v).with_extension("path.tmp"));
    if paths.local != paths.data {
        let _ = std::fs::remove_file(dump_path_file(&paths.local, v));
    }
}

fn read_exact_or_eof<R: Read + Seek>(r: &mut R, offset: u64, out: &mut [u8]) -> std::io::Result<bool> {
    r.seek(SeekFrom::Start(offset))?;
    match r.read_exact(out) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// Streams the 14,016-byte ExeFS `icon` (SMDH) section from any seekable `.3ds` / `.cci` reader.
/// Returns `Ok(None)` when headers are non-NCSD/NCCH, encrypted, truncated, lack an `icon` entry,
/// or carry invalid SMDH magic.
pub fn read_smdh_from<R: Read + Seek>(r: &mut R, file_len: u64) -> std::io::Result<Option<Vec<u8>>> {
    if file_len < 0x200 {
        return Ok(None);
    }
    let mut ncsd = [0u8; 0x200];
    if !read_exact_or_eof(r, 0, &mut ncsd)? || &ncsd[0x100..0x104] != b"NCSD" {
        return Ok(None);
    }

    let Some(part0_off) = (u32_le(&ncsd, 0x120) as u64).checked_mul(MEDIA_UNIT) else { return Ok(None) };
    let Some(part0_size) = (u32_le(&ncsd, 0x124) as u64).checked_mul(MEDIA_UNIT) else { return Ok(None) };
    if part0_size < 0x200 || part0_off.checked_add(0x200).is_none_or(|end| end > file_len) {
        return Ok(None);
    }

    let mut ncch = [0u8; 0x200];
    if !read_exact_or_eof(r, part0_off, &mut ncch)? || &ncch[0x100..0x104] != b"NCCH" {
        return Ok(None);
    }
    // Require decrypted NCCH partition 0 (NoCrypto flag: flags[7] bit 2 at offset 0x18F).
    if ncch[0x18F] & 0x04 == 0 {
        return Ok(None);
    }

    let Some(exefs_off) = (u32_le(&ncch, 0x1A0) as u64).checked_mul(MEDIA_UNIT) else { return Ok(None) };
    let Some(exefs_size) = (u32_le(&ncch, 0x1A4) as u64).checked_mul(MEDIA_UNIT) else { return Ok(None) };
    let Some(exefs_abs) = part0_off.checked_add(exefs_off) else { return Ok(None) };
    if exefs_off < 0x200
        || exefs_size < 0x200
        || exefs_off.checked_add(exefs_size).is_none_or(|end| end > part0_size)
        || exefs_abs.checked_add(exefs_size).is_none_or(|end| end > file_len)
    {
        return Ok(None);
    }

    let mut exefs_hdr = [0u8; 0x200];
    if !read_exact_or_eof(r, exefs_abs, &mut exefs_hdr)? {
        return Ok(None);
    }

    for i in 0..EXEFS_MAX_ENTRIES {
        let entry = &exefs_hdr[i * 16..(i + 1) * 16];
        if &entry[0..8] != b"icon\0\0\0\0" {
            continue;
        }
        let entry_off = u32_le(entry, 8) as u64;
        let entry_size = u32_le(entry, 12) as u64;
        if entry_size < SMDH_SIZE as u64 {
            return Ok(None);
        }
        let Some(rel_end) = 0x200u64.checked_add(entry_off).and_then(|o| o.checked_add(entry_size)) else {
            return Ok(None);
        };
        if rel_end > exefs_size {
            return Ok(None);
        }
        let Some(icon_abs) = exefs_abs.checked_add(0x200).and_then(|o| o.checked_add(entry_off)) else {
            return Ok(None);
        };
        if icon_abs.checked_add(SMDH_SIZE as u64).is_none_or(|end| end > file_len) {
            return Ok(None);
        }
        let mut smdh = vec![0u8; SMDH_SIZE];
        if !read_exact_or_eof(r, icon_abs, &mut smdh)? || &smdh[0..4] != b"SMDH" {
            return Ok(None);
        }
        return Ok(Some(smdh));
    }

    Ok(None)
}

/// Streams the 14,016-byte SMDH `icon` entry from a decrypted `.3ds` / `.cci` dump without
/// loading the cartridge into RAM.
pub fn read_smdh(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut f = File::open(path).map_err(|e| fail("fs.readFailed").with("path", path.display()).detail(e))?;
    let file_len = f.metadata().map_err(|e| fail("fs.readFailed").with("path", path.display()).detail(e))?.len();
    read_smdh_from(&mut f, file_len).map_err(|e| fail("fs.readFailed").with("path", path.display()).detail(e).into())
}

/// Decodes the 48 × 48 RGB565 PICA200 Morton-tiled large icon of an SMDH payload into RGBA8888
/// pixels (`48 * 48 * 4` bytes, row-major top-to-bottom).
pub fn decode_smdh_icon(smdh: &[u8]) -> Option<Vec<u8>> {
    if smdh.len() < SMDH_SIZE || &smdh[0..4] != b"SMDH" {
        return None;
    }
    let tiles = &smdh[SMDH_LARGE_ICON_OFFSET..SMDH_LARGE_ICON_OFFSET + SMDH_LARGE_ICON_SIZE];
    let mut rgba = vec![0u8; SMDH_LARGE_ICON_DIM * SMDH_LARGE_ICON_DIM * 4];
    for ty in 0..6 {
        for tx in 0..6 {
            let tile_base = (ty * 6 + tx) * 64;
            for y in 0..8 {
                for x in 0..8 {
                    let m = (x & 1)
                        | ((y & 1) << 1)
                        | ((x & 2) << 1)
                        | ((y & 2) << 2)
                        | ((x & 4) << 2)
                        | ((y & 4) << 3);
                    let src = (tile_base + m) * 2;
                    let px = u16::from_le_bytes([tiles[src], tiles[src + 1]]);
                    let r5 = ((px >> 11) & 0x1F) as u8;
                    let g6 = ((px >> 5) & 0x3F) as u8;
                    let b5 = (px & 0x1F) as u8;
                    let r = (r5 << 3) | (r5 >> 2);
                    let g = (g6 << 2) | (g6 >> 4);
                    let b = (b5 << 3) | (b5 >> 2);
                    let dst = ((ty * 8 + y) * SMDH_LARGE_ICON_DIM + (tx * 8 + x)) * 4;
                    rgba[dst] = r;
                    rgba[dst + 1] = g;
                    rgba[dst + 2] = b;
                    rgba[dst + 3] = 255;
                }
            }
        }
    }
    Some(rgba)
}

/// Streams and decodes the 48 × 48 RGBA8888 SMDH icon from a decrypted `.3ds` / `.cci` dump.
pub fn read_icon_rgba(path: &Path) -> Result<Option<Vec<u8>>, String> {
    Ok(read_smdh(path)?.and_then(|smdh| decode_smdh_icon(&smdh)))
}

fn u32_opt(buf: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    let b = buf.get(at..end)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_opt(buf: &[u8], at: usize) -> Option<u64> {
    let end = at.checked_add(8)?;
    let b = buf.get(at..end)?;
    Some(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn romfs_name_matches_ascii_ci(meta: &[u8], at: usize, byte_len: usize, want: &str) -> bool {
    if byte_len == 0 || (byte_len & 1) != 0 {
        return false;
    }
    let Some(end) = at.checked_add(byte_len) else { return false };
    let Some(raw) = meta.get(at..end) else { return false };
    if want.is_ascii() {
        let want_bytes = want.as_bytes();
        if raw.len() != want_bytes.len() * 2 {
            return false;
        }
        return raw.chunks_exact(2).zip(want_bytes.iter()).all(|(u, &wb)| {
            let unit = u16::from_le_bytes([u[0], u[1]]);
            unit <= 0x7F && (unit as u8).eq_ignore_ascii_case(&wb)
        });
    }
    let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16(&units).is_ok_and(|s| s.eq_ignore_ascii_case(want))
}

fn invalid_data(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Streaming reader for decrypted Nintendo 3DS NCCH partition 0 RomFS (IVFC Level 3).
///
/// Only the NCSD/NCCH/IVFC/Level 3 headers and the bounded directory/file metadata tables (~96 KiB
/// on real IE3 dumps) are kept in memory; requested files are read strictly by seeking.
pub struct RomFs3ds<R = File> {
    reader: R,
    product_code: String,
    romfs_end: u64,
    data_abs: u64,
    dir_meta: Vec<u8>,
    file_meta: Vec<u8>,
}

impl RomFs3ds<File> {
    /// Opens a decrypted `.3ds` / `.cci` dump on disk and parses only its RomFS metadata tables.
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::from_reader(File::open(path)?)
    }
}

impl<'a> RomFs3ds<Cursor<&'a [u8]>> {
    /// Wraps an in-memory `.3ds` buffer (for small synthetic images and unit tests).
    pub fn from_bytes(bytes: &'a [u8]) -> io::Result<Self> {
        Self::from_reader(Cursor::new(bytes))
    }
}

impl<R: Read + Seek> RomFs3ds<R> {
    /// Parses NCSD -> NCCH partition 0 -> IVFC Level 3 RomFS tables from any seekable reader.
    pub fn from_reader(mut reader: R) -> io::Result<Self> {
        let file_len = reader.seek(SeekFrom::End(0))?;
        if file_len < 0x200 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated 3DS NCSD header"));
        }
        let mut ncsd = [0u8; 0x200];
        if !read_exact_or_eof(&mut reader, 0, &mut ncsd)? || &ncsd[0x100..0x104] != b"NCSD" {
            return Err(invalid_data("invalid 3DS NCSD magic"));
        }

        let part0_off = (u32_le(&ncsd, 0x120) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| invalid_data("NCSD partition 0 offset overflow"))?;
        let part0_size = (u32_le(&ncsd, 0x124) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| invalid_data("NCSD partition 0 size overflow"))?;
        let part0_end = part0_off.checked_add(part0_size).ok_or_else(|| invalid_data("NCSD partition 0 range overflow"))?;
        if part0_size < 0x200 || part0_end > file_len {
            return Err(invalid_data("truncated 3DS NCCH partition 0"));
        }

        let mut ncch = [0u8; 0x200];
        if !read_exact_or_eof(&mut reader, part0_off, &mut ncch)? || &ncch[0x100..0x104] != b"NCCH" {
            return Err(invalid_data("invalid 3DS NCCH magic"));
        }
        if ncch[0x18F] & 0x04 == 0 {
            return Err(invalid_data("encrypted 3DS NCCH partition"));
        }
        let product_code = String::from_utf8_lossy(&ncch[0x150..0x160]).trim_end_matches('\0').trim().to_string();

        let romfs_off = (u32_le(&ncch, 0x1B0) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| invalid_data("NCCH RomFS offset overflow"))?;
        let romfs_size = (u32_le(&ncch, 0x1B4) as u64).checked_mul(MEDIA_UNIT).ok_or_else(|| invalid_data("NCCH RomFS size overflow"))?;
        let romfs_abs = part0_off.checked_add(romfs_off).ok_or_else(|| invalid_data("NCCH RomFS absolute offset overflow"))?;
        let romfs_end = romfs_abs.checked_add(romfs_size).ok_or_else(|| invalid_data("NCCH RomFS end overflow"))?;
        if romfs_size < 0x60 || romfs_off.checked_add(romfs_size).is_none_or(|end| end > part0_size) || romfs_end > file_len {
            return Err(invalid_data("truncated 3DS RomFS region"));
        }

        let mut ivfc = [0u8; 0x60];
        if !read_exact_or_eof(&mut reader, romfs_abs, &mut ivfc)? || &ivfc[0..4] != b"IVFC" {
            return Err(invalid_data("invalid 3DS RomFS IVFC magic"));
        }
        let master_hash_size = u32_le(&ivfc, 0x08) as u64;
        let block_shift = u32_le(&ivfc, 0x4C);
        if block_shift > 30 {
            return Err(invalid_data("3DS RomFS IVFC block shift out of range"));
        }
        let block_size = 1u64.checked_shl(block_shift).ok_or_else(|| invalid_data("3DS RomFS IVFC block size overflow"))?;
        let l3_rel = 0x60u64
            .checked_add(master_hash_size)
            .and_then(|v| v.checked_next_multiple_of(block_size))
            .ok_or_else(|| invalid_data("3DS RomFS level 3 offset overflow"))?;
        let l3_abs = romfs_abs.checked_add(l3_rel).ok_or_else(|| invalid_data("3DS RomFS level 3 absolute offset overflow"))?;
        if l3_abs.checked_add(0x28).is_none_or(|end| end > romfs_end) {
            return Err(invalid_data("truncated 3DS RomFS level 3 header"));
        }

        let mut l3 = [0u8; 0x28];
        if !read_exact_or_eof(&mut reader, l3_abs, &mut l3)? {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated 3DS RomFS level 3 header"));
        }
        let dir_off = u32_le(&l3, 0x0C) as u64;
        let dir_len = u32_le(&l3, 0x10) as u64;
        let file_off = u32_le(&l3, 0x1C) as u64;
        let file_meta_len = u32_le(&l3, 0x20) as u64;
        let file_data_off = u32_le(&l3, 0x24) as u64;

        let data_abs = l3_abs.checked_add(file_data_off).ok_or_else(|| invalid_data("3DS RomFS file data offset overflow"))?;
        if data_abs > romfs_end {
            return Err(invalid_data("3DS RomFS file data offset out of range"));
        }

        let dir_meta = Self::read_meta_table(&mut reader, l3_abs, dir_off, dir_len, romfs_end)?;
        let file_meta = Self::read_meta_table(&mut reader, l3_abs, file_off, file_meta_len, romfs_end)?;
        if dir_meta.len() < 0x18 {
            return Err(invalid_data("3DS RomFS root directory table truncated"));
        }

        Ok(Self { reader, product_code, romfs_end, data_abs, dir_meta, file_meta })
    }

    fn read_meta_table(reader: &mut R, l3_abs: u64, rel_off: u64, size: u64, romfs_end: u64) -> io::Result<Vec<u8>> {
        if size > MAX_ROMFS_META_SIZE {
            return Err(invalid_data("3DS RomFS metadata table exceeds safety limit"));
        }
        let abs = l3_abs.checked_add(rel_off).ok_or_else(|| invalid_data("3DS RomFS metadata offset overflow"))?;
        let end = abs.checked_add(size).ok_or_else(|| invalid_data("3DS RomFS metadata end overflow"))?;
        if end > romfs_end {
            return Err(invalid_data("3DS RomFS metadata table out of range"));
        }
        let mut buf = vec![0u8; size as usize];
        if !buf.is_empty() && !read_exact_or_eof(reader, abs, &mut buf)? {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated 3DS RomFS metadata table"));
        }
        Ok(buf)
    }

    /// CTR product code from NCCH partition 0 header (`CTR-P-AXGP`, ...).
    pub fn product_code(&self) -> &str {
        &self.product_code
    }

    /// Underlying reader reference (used in streaming I/O unit tests).
    #[cfg(test)]
    pub fn inner(&self) -> &R {
        &self.reader
    }

    /// Locates a RomFS file by slash-separated path (`en/inazuma3_ogre/data_iz/sound/TITLE.SAD`),
    /// matching segments ASCII case-insensitively and returning `(abs_file_offset, byte_len)`.
    pub fn locate(&self, path: &str) -> Option<(u64, u64)> {
        if path.is_empty() {
            return None;
        }
        let mut dir_off: u32 = 0;
        let mut parts = path.split('/').peekable();
        let mut visited_dirs = HashSet::new();
        visited_dirs.insert(0u32);

        while let Some(part) = parts.next() {
            if part.is_empty() || part == "." || part == ".." {
                return None;
            }
            let d = dir_off as usize;
            if d.checked_add(0x18).is_none_or(|e| e > self.dir_meta.len()) {
                return None;
            }
            if parts.peek().is_none() {
                // Final segment: walk this directory's file linked list.
                let mut cur = u32_opt(&self.dir_meta, d + 0x0C)?;
                let mut seen = HashSet::new();
                for _ in 0..MAX_ROMFS_STEPS {
                    if cur == ROMFS_NONE {
                        return None;
                    }
                    if !seen.insert(cur) {
                        return None;
                    }
                    let f = cur as usize;
                    if f.checked_add(0x20).is_none_or(|e| e > self.file_meta.len()) {
                        return None;
                    }
                    let name_len = u32_opt(&self.file_meta, f + 0x1C)? as usize;
                    if romfs_name_matches_ascii_ci(&self.file_meta, f + 0x20, name_len, part) {
                        let rel_off = u64_opt(&self.file_meta, f + 0x08)?;
                        let size = u64_opt(&self.file_meta, f + 0x10)?;
                        let abs_off = self.data_abs.checked_add(rel_off)?;
                        let abs_end = abs_off.checked_add(size)?;
                        if abs_end > self.romfs_end {
                            return None;
                        }
                        return Some((abs_off, size));
                    }
                    cur = u32_opt(&self.file_meta, f + 0x04)?;
                }
                return None;
            } else {
                // Intermediate segment: walk child directory sibling list.
                let mut cur = u32_opt(&self.dir_meta, d + 0x08)?;
                let mut seen_siblings = HashSet::new();
                let mut next_dir = None;
                for _ in 0..MAX_ROMFS_STEPS {
                    if cur == ROMFS_NONE {
                        break;
                    }
                    if !seen_siblings.insert(cur) {
                        return None;
                    }
                    let c = cur as usize;
                    if c.checked_add(0x18).is_none_or(|e| e > self.dir_meta.len()) {
                        return None;
                    }
                    let name_len = u32_opt(&self.dir_meta, c + 0x14)? as usize;
                    if romfs_name_matches_ascii_ci(&self.dir_meta, c + 0x18, name_len, part) {
                        next_dir = Some(cur);
                        break;
                    }
                    cur = u32_opt(&self.dir_meta, c + 0x04)?;
                }
                let child = next_dir?;
                if !visited_dirs.insert(child) {
                    return None;
                }
                dir_off = child;
            }
        }
        None
    }

    /// Seeks to `offset` and reads `len` bytes, strictly bounded by [`MAX_ROMFS_ENTRY_SIZE`] and
    /// `romfs_end`.
    pub fn read_range(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let len_u64 = len as u64;
        if len_u64 > MAX_ROMFS_ENTRY_SIZE {
            return Err(invalid_data("3DS RomFS read exceeds safety limit"));
        }
        let end = offset.checked_add(len_u64).ok_or_else(|| invalid_data("3DS RomFS read offset overflow"))?;
        if end > self.romfs_end {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "3DS RomFS read exceeds partition bounds"));
        }
        let mut buf = vec![0u8; len];
        if !buf.is_empty() {
            self.reader.seek(SeekFrom::Start(offset))?;
            self.reader.read_exact(&mut buf)?;
        }
        Ok(buf)
    }

    /// Reads an entire RomFS file (`Ok(None)` when absent or out of bounds).
    pub fn read_file(&mut self, path: &str) -> io::Result<Option<Vec<u8>>> {
        let Some((offset, size)) = self.locate(path) else {
            return Ok(None);
        };
        if size > MAX_ROMFS_ENTRY_SIZE {
            return Err(invalid_data("3DS RomFS entry exceeds safety limit"));
        }
        self.read_range(offset, size as usize).map(Some)
    }

    /// Reads up to `max_len` leading bytes of a RomFS file and returns `(prefix, total_size)`.
    pub fn read_file_prefix(&mut self, path: &str, max_len: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
        let Some((offset, size)) = self.locate(path) else {
            return Ok(None);
        };
        let take = size.min(max_len as u64) as usize;
        let prefix = self.read_range(offset, take)?;
        Ok(Some((prefix, size)))
    }

    /// Locates the root Level-5 `.fa` archive (`archive_op.fa`, `archive_oz.fa`, `archive_bp.fa`,
    /// `archive_bz.fa`, `archive_sp.fa`, `archive_sz.fa`, or the first root `*.fa` entry) without
    /// loading the ~1 GiB payload into memory.
    pub fn locate_archive_fa(&self) -> Option<(u64, u64)> {
        let expected = match self.product_code.as_str() {
            c if c.ends_with("AXGP") => Some("archive_op.fa"),
            c if c.ends_with("AXGZ") => Some("archive_oz.fa"),
            c if c.ends_with("AXBP") => Some("archive_bp.fa"),
            c if c.ends_with("AXBZ") => Some("archive_bz.fa"),
            c if c.ends_with("AXSP") => Some("archive_sp.fa"),
            c if c.ends_with("AXSZ") => Some("archive_sz.fa"),
            _ => None,
        };
        if let Some(name) = expected {
            if let Some(found) = self.locate(name) {
                return Some(found);
            }
        }
        // Fallback: walk root directory's file linked list for any `*.fa` entry.
        let mut cur = u32_opt(&self.dir_meta, 0x0C)?;
        let mut seen = HashSet::new();
        for _ in 0..MAX_ROMFS_STEPS {
            if cur == ROMFS_NONE || !seen.insert(cur) {
                return None;
            }
            let f = cur as usize;
            if f.checked_add(0x20).is_none_or(|e| e > self.file_meta.len()) {
                return None;
            }
            let name_len = u32_opt(&self.file_meta, f + 0x1C)? as usize;
            if name_len >= 6 && (name_len & 1) == 0 {
                if let Some(end) = (f + 0x20).checked_add(name_len) {
                    if let Some(raw) = self.file_meta.get(f + 0x20..end) {
                        let tail = &raw[raw.len() - 6..];
                        let is_fa = b".fa".iter().enumerate().all(|(k, &wb)| {
                            let unit = u16::from_le_bytes([tail[k * 2], tail[k * 2 + 1]]);
                            unit <= 0x7F && (unit as u8).eq_ignore_ascii_case(&wb)
                        });
                        if is_fa {
                            let rel_off = u64_opt(&self.file_meta, f + 0x08)?;
                            let size = u64_opt(&self.file_meta, f + 0x10)?;
                            let abs_off = self.data_abs.checked_add(rel_off)?;
                            let abs_end = abs_off.checked_add(size)?;
                            if abs_end <= self.romfs_end {
                                return Some((abs_off, size));
                            }
                        }
                    }
                }
            }
            cur = u32_opt(&self.file_meta, f + 0x04)?;
        }
        None
    }
}

fn cstr_bytes(buf: &[u8], off: usize) -> Option<&[u8]> {
    let rest = buf.get(off..)?;
    rest.split(|&b| b == 0).next()
}

/// Streaming index for Level-5 `B123` `.fa` archives inside a 3DS RomFS (`archive_*.fa`).
///
/// Only the 0x48-byte header and directory/file/name tables (~831 KiB on IE3 3DS dumps) are read
/// into memory; individual entries are fetched strictly by seeking inside the `.3ds` dump.
pub struct B123Index {
    data_abs: u64,
    archive_end: u64,
    dir_count: usize,
    file_count: usize,
    dirs: Vec<u8>,
    files: Vec<u8>,
    names: Vec<u8>,
}

impl B123Index {
    /// Locates and parses the `B123` metadata tables of `archive_*.fa` inside `romfs`.
    /// Returns `Ok(None)` when no `.fa` archive exists or the archive is not `B123`.
    pub fn open<R: Read + Seek>(romfs: &mut RomFs3ds<R>) -> io::Result<Option<Self>> {
        let Some((fa_abs, fa_size)) = romfs.locate_archive_fa() else {
            return Ok(None);
        };
        Self::from_romfs_range(romfs, fa_abs, fa_size)
    }

    /// Parses a `B123` archive located at `[fa_abs, fa_abs + fa_size)` inside `romfs`.
    pub fn from_romfs_range<R: Read + Seek>(romfs: &mut RomFs3ds<R>, fa_abs: u64, fa_size: u64) -> io::Result<Option<Self>> {
        let Some(archive_end) = fa_abs.checked_add(fa_size) else {
            return Err(invalid_data("3DS B123 archive range overflow"));
        };
        if fa_size < 0x48 || archive_end > romfs.romfs_end {
            return Ok(None);
        }
        let hdr = romfs.read_range(fa_abs, 0x48)?;
        if &hdr[0..4] != b"B123" {
            return Ok(None);
        }
        let dirs_off = u32_le(&hdr, 0x04) as u64;
        let dhash_off = u32_le(&hdr, 0x08) as u64;
        let files_off = u32_le(&hdr, 0x0C) as u64;
        let names_off = u32_le(&hdr, 0x10) as u64;
        let data_off = u32_le(&hdr, 0x14) as u64;
        let dir_count = u16::from_le_bytes([hdr[0x18], hdr[0x19]]) as usize;
        let file_count = u32_le(&hdr, 0x1C) as usize;

        if dirs_off < 0x48
            || dirs_off > dhash_off
            || dhash_off > files_off
            || files_off > names_off
            || names_off > data_off
            || data_off > fa_size
        {
            return Err(invalid_data("3DS B123 archive table offsets invalid"));
        }
        if dir_count > MAX_B123_DIRS || file_count > MAX_B123_FILES {
            return Err(invalid_data("3DS B123 archive entry count exceeds safety limit"));
        }
        let dirs_len = dhash_off - dirs_off;
        let files_len = names_off - files_off;
        let names_len = data_off - names_off;
        let Some(min_dirs) = (dir_count as u64).checked_mul(24) else {
            return Err(invalid_data("3DS B123 directory table overflow"));
        };
        let Some(min_files) = (file_count as u64).checked_mul(16) else {
            return Err(invalid_data("3DS B123 file table overflow"));
        };
        if dirs_len < min_dirs || files_len < min_files {
            return Err(invalid_data("3DS B123 tables truncated"));
        }
        let total_meta = dirs_len
            .checked_add(files_len)
            .and_then(|s| s.checked_add(names_len))
            .ok_or_else(|| invalid_data("3DS B123 metadata size overflow"))?;
        if total_meta > MAX_B123_META_SIZE {
            return Err(invalid_data("3DS B123 metadata exceeds safety limit"));
        }

        let dirs = romfs.read_range(fa_abs + dirs_off, dirs_len as usize)?;
        let files = romfs.read_range(fa_abs + files_off, files_len as usize)?;
        let names = romfs.read_range(fa_abs + names_off, names_len as usize)?;
        let data_abs = fa_abs.checked_add(data_off).ok_or_else(|| invalid_data("3DS B123 data offset overflow"))?;

        Ok(Some(Self { data_abs, archive_end, dir_count, file_count, dirs, files, names }))
    }

    /// Locates a file inside the `B123` archive by slash-separated path (ASCII case-insensitive),
    /// returning `(abs_offset_in_dump, byte_size)`.
    pub fn locate(&self, path: &str) -> Option<(u64, u32)> {
        if path.is_empty() || path.contains("//") || path.split('/').any(|s| s == "." || s == "..") {
            return None;
        }
        let (want_dir, want_file) = match path.rfind('/') {
            Some(slash) => (&path[..=slash], &path[slash + 1..]),
            None => ("", path),
        };
        if want_file.is_empty() {
            return None;
        }
        let want_dir_bytes = want_dir.as_bytes();
        let want_file_bytes = want_file.as_bytes();

        for d in 0..self.dir_count {
            let base = d * 24;
            let dname_off = u32_opt(&self.dirs, base + 20)? as usize;
            let dname = cstr_bytes(&self.names, dname_off)?;
            if !dname.eq_ignore_ascii_case(want_dir_bytes) {
                continue;
            }
            let fcnt = u16::from_le_bytes([*self.dirs.get(base + 4)?, *self.dirs.get(base + 5)?]) as usize;
            let fnames_off = u32_opt(&self.dirs, base + 8)? as usize;
            let first_file = u32_opt(&self.dirs, base + 12)? as usize;
            let end_file = first_file.saturating_add(fcnt).min(self.file_count);
            for fi in first_file..end_file {
                let fb = fi * 16;
                let name_off = u32_opt(&self.files, fb + 4)? as usize;
                let fname = cstr_bytes(&self.names, fnames_off.checked_add(name_off)?)?;
                if !fname.eq_ignore_ascii_case(want_file_bytes) {
                    continue;
                }
                let rel_off = u32_opt(&self.files, fb + 8)? as u64;
                let size = u32_opt(&self.files, fb + 12)?;
                let abs_off = self.data_abs.checked_add(rel_off)?;
                let abs_end = abs_off.checked_add(size as u64)?;
                if abs_end > self.archive_end {
                    return None;
                }
                return Some((abs_off, size));
            }
        }
        None
    }

    /// Reads an entry from this `B123` archive by seeking inside `romfs`, bounded by
    /// [`MAX_B123_ENTRY_SIZE`].
    pub fn read_file<R: Read + Seek>(&self, romfs: &mut RomFs3ds<R>, path: &str) -> io::Result<Option<Vec<u8>>> {
        let Some((abs_off, size)) = self.locate(path) else {
            return Ok(None);
        };
        if size > MAX_B123_ENTRY_SIZE {
            return Err(invalid_data("3DS B123 entry exceeds safety limit"));
        }
        romfs.read_range(abs_off, size as usize).map(Some)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cartridge::version_of;
    use crate::error::code_of;

    /// Builds a minimal synthetic NCSD + NCCH partition 0 image (a few KiB, never 1.6 GiB).
    fn synthetic_3ds(program_id: u64, product_code: &str, no_crypto: bool, with_ivfc: bool) -> Vec<u8> {
        // Layout (in media units of 0x200):
        //   0x0000..0x0200 (MU 0..1): NCSD header
        //   0x4000..0x4200 (MU 0x20..0x21): NCCH partition 0 header
        //   0x4200..0x4600 (MU 0x21..0x23): ExHeader (0x400 bytes)
        //   0x4600..0x4A00 (MU 0x23..0x25): ExeFS (2 media units = 0x400 bytes)
        //   0x4A00..0x4E00 (MU 0x25..0x27): RomFS (2 media units = 0x400 bytes, starts with IVFC)
        let part0_off_mu: u32 = 0x20;
        let part0_size_mu: u32 = 0x07; // 0xE00 bytes
        let exefs_off_mu: u32 = 0x03;  // relative to part0
        let exefs_size_mu: u32 = 0x02;
        let romfs_off_mu: u32 = 0x05;  // relative to part0
        let romfs_size_mu: u32 = 0x02;
        let total = (part0_off_mu + part0_size_mu) as usize * MEDIA_UNIT as usize;
        let mut data = vec![0u8; total];

        // NCSD header
        data[0x100..0x104].copy_from_slice(b"NCSD");
        data[0x120..0x124].copy_from_slice(&part0_off_mu.to_le_bytes());
        data[0x124..0x128].copy_from_slice(&part0_size_mu.to_le_bytes());

        // NCCH partition 0 header
        let ncch = part0_off_mu as usize * MEDIA_UNIT as usize;
        data[ncch + 0x100..ncch + 0x104].copy_from_slice(b"NCCH");
        data[ncch + 0x104..ncch + 0x108].copy_from_slice(&part0_size_mu.to_le_bytes());
        data[ncch + 0x118..ncch + 0x120].copy_from_slice(&program_id.to_le_bytes());
        let prod = product_code.as_bytes();
        data[ncch + 0x150..ncch + 0x150 + prod.len().min(16)].copy_from_slice(&prod[..prod.len().min(16)]);
        data[ncch + 0x18D] = 0x02; // executable
        data[ncch + 0x18F] = if no_crypto { 0x04 } else { 0x00 };
        data[ncch + 0x1A0..ncch + 0x1A4].copy_from_slice(&exefs_off_mu.to_le_bytes());
        data[ncch + 0x1A4..ncch + 0x1A8].copy_from_slice(&exefs_size_mu.to_le_bytes());
        data[ncch + 0x1B0..ncch + 0x1B4].copy_from_slice(&romfs_off_mu.to_le_bytes());
        data[ncch + 0x1B4..ncch + 0x1B8].copy_from_slice(&romfs_size_mu.to_le_bytes());

        if with_ivfc {
            let romfs = ncch + romfs_off_mu as usize * MEDIA_UNIT as usize;
            data[romfs..romfs + 4].copy_from_slice(b"IVFC");
        }
        data
    }

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ie-3ds-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn valid_ie3_europe_dumps() {
        for &(pid, prod, code, region) in KNOWN_3DS {
            let p = temp_file(&format!("{code}.3ds"), &synthetic_3ds(pid, prod, true, true));
            let c = check_file(&p).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert_eq!(c, Checked3ds { code: code.into(), product_code: prod.into(), program_id: pid, region: region.into() });
            let _ = std::fs::remove_file(&p);
        }
    }

    #[test]
    fn rejects_non_ncsd_and_short_files() {
        let short = temp_file("short.3ds", &[0u8; 64]);
        assert_eq!(code_of(&check_file(&short).unwrap_err()).as_deref(), Some("cartridge.not3ds"));

        let mut bad_magic = synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, true);
        bad_magic[0x100..0x104].copy_from_slice(b"NOPE");
        let bad = temp_file("badmagic.3ds", &bad_magic);
        assert_eq!(code_of(&check_file(&bad).unwrap_err()).as_deref(), Some("cartridge.not3ds"));

        let mut bad_ncch = synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, true);
        bad_ncch[0x4000 + 0x100..0x4000 + 0x104].copy_from_slice(b"XXXX");
        let bad2 = temp_file("badncch.3ds", &bad_ncch);
        assert_eq!(code_of(&check_file(&bad2).unwrap_err()).as_deref(), Some("cartridge.not3ds"));

        for p in [short, bad, bad2] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn rejects_encrypted_dump() {
        let p = temp_file("encrypted.3ds", &synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", false, true));
        assert_eq!(code_of(&check_file(&p).unwrap_err()).as_deref(), Some("cartridge.encrypted3ds"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn rejects_unsupported_editions_and_other_games() {
        // Japanese IE3 3DS collection (not supported)
        let jp = temp_file("ie123jp.3ds", &synthetic_3ds(0x0004_0000_000B_8B00, "CTR-P-AENJ", true, true));
        assert_eq!(code_of(&check_file(&jp).unwrap_err()).as_deref(), Some("cartridge.ie3NotSupported"));
        // Another 3DS game (Yo-kai Watch)
        let yw = temp_file("yw1.3ds", &synthetic_3ds(0x0004_0000_0016_7800, "CTR-P-AYWP", true, true));
        assert_eq!(code_of(&check_file(&yw).unwrap_err()).as_deref(), Some("cartridge.ie3NotSupported"));
        // Mismatched program ID for AXGP and AXGZ
        let mismatch = temp_file("mismatch.3ds", &synthetic_3ds(0x0004_0000_000F_7B00, "CTR-P-AXGP", true, true));
        assert_eq!(code_of(&check_file(&mismatch).unwrap_err()).as_deref(), Some("cartridge.ie3NotSupported"));
        let mismatch_z = temp_file("mismatch_z.3ds", &synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGZ", true, true));
        assert_eq!(code_of(&check_file(&mismatch_z).unwrap_err()).as_deref(), Some("cartridge.ie3NotSupported"));
        for p in [jp, yw, mismatch, mismatch_z] {
            let _ = std::fs::remove_file(&p);
        }
    }

    #[test]
    fn rejects_truncated_or_missing_ivfc() {
        let full = synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, true);
        // Truncated before NCCH header
        let cut_ncch = temp_file("cut_ncch.3ds", &full[..0x2000]);
        assert_eq!(code_of(&check_file(&cut_ncch).unwrap_err()).as_deref(), Some("cartridge.truncated3ds"));
        // Truncated inside RomFS
        let cut_romfs = temp_file("cut_romfs.3ds", &full[..full.len() - 0x100]);
        assert_eq!(code_of(&check_file(&cut_romfs).unwrap_err()).as_deref(), Some("cartridge.truncated3ds"));
        // Complete size but missing IVFC magic at RomFS start
        let no_ivfc = temp_file("no_ivfc.3ds", &synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, false));
        assert_eq!(code_of(&check_file(&no_ivfc).unwrap_err()).as_deref(), Some("cartridge.truncated3ds"));
        for p in [cut_ncch, cut_romfs, no_ivfc] {
            let _ = std::fs::remove_file(p);
        }
    }

    #[test]
    fn dump_path_persistence_and_copied_fallback() {
        let root = std::env::temp_dir().join(format!("ie-3ds-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths { data: root.join("data"), shots: root.join("shots"), local: root.join("local"), single: false };
        let ogre = version_of("AXGP").unwrap();
        assert!(!has_dump(&paths, ogre));

        // External dump persisted via <data>/cartridge/ie3ogre.3ds.path
        let external = root.join("my_ogre.3ds");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&external, synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, true)).unwrap();
        let saved = save_dump_path(&paths.data, ogre, &external).unwrap();
        assert_eq!(saved, paths.data.join("cartridge/ie3ogre.3ds.path"));
        assert!(has_dump(&paths, ogre));
        assert_eq!(resolve_dump(&paths, ogre).unwrap(), std::fs::canonicalize(&external).unwrap());

        // Forgetting removes the pointer without touching the player's dump.
        forget_dump(&paths, ogre);
        assert!(!has_dump(&paths, ogre));
        assert!(external.is_file());

        // Also accepts a copied <data>/cartridge/ie3ogre.3ds directly.
        let copied = copied_dump_file(&paths.data, ogre);
        std::fs::create_dir_all(copied.parent().unwrap()).unwrap();
        std::fs::copy(&external, &copied).unwrap();
        assert!(has_dump(&paths, ogre));
        assert_eq!(resolve_dump(&paths, ogre).unwrap(), copied);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn check_file_cached_populates_and_reuses_meta_json() {
        let root = std::env::temp_dir().join(format!("ie-3ds-meta-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let cache = root.join("meta.json");
        let dump = root.join("ogre.3ds");
        std::fs::write(&dump, synthetic_3ds(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, true)).unwrap();

        let first = check_file_cached(&cache, &dump).unwrap();
        assert_eq!(first.code, "AXGP");
        assert_eq!(first.region, "EU");
        assert_eq!(first.format, "3ds");
        assert_eq!(first.languages, vec!["en", "fr", "de"]);
        assert!(cache.is_file());

        // Second lookup hits meta.json cleanly with identical metadata.
        let second = check_file_cached(&cache, &dump).unwrap();
        assert_eq!(second, first);

        // En,Es,It edition (AXGZ) caches its distinct code and language pack.
        let dump_z = root.join("ogre-esit.3ds");
        std::fs::write(&dump_z, synthetic_3ds(0x0004_0000_000F_8000, "CTR-P-AXGZ", true, true)).unwrap();
        let esit = check_file_cached(&cache, &dump_z).unwrap();
        assert_eq!(esit.code, "AXGZ");
        assert_eq!(esit.region, "EU");
        assert_eq!(esit.format, "3ds");
        assert_eq!(esit.languages, vec!["en", "es", "it"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Builds a valid synthetic `.3ds` image with an optional ExeFS `icon` payload placed in
    /// ExeFS slot 2 (after `.code` and `banner` at non-zero offset `0x600`).
    pub(crate) fn synthetic_3ds_with_icon(program_id: u64, product_code: &str, no_crypto: bool, smdh: Option<&[u8]>) -> Vec<u8> {
        let part0_off_mu: u32 = 0x20;
        let exefs_off_mu: u32 = 0x03;
        let icon_off: u32 = 0x600;
        let exefs_bytes = match smdh {
            Some(s) => 0x200 + icon_off as usize + s.len(),
            None => 0x200 + icon_off as usize,
        };
        let exefs_size_mu: u32 = exefs_bytes.div_ceil(MEDIA_UNIT as usize) as u32;
        let romfs_off_mu: u32 = exefs_off_mu + exefs_size_mu;
        let romfs_size_mu: u32 = 0x02;
        let part0_size_mu: u32 = romfs_off_mu + romfs_size_mu;
        let total = (part0_off_mu + part0_size_mu) as usize * MEDIA_UNIT as usize;
        let mut data = vec![0u8; total];

        data[0x100..0x104].copy_from_slice(b"NCSD");
        data[0x120..0x124].copy_from_slice(&part0_off_mu.to_le_bytes());
        data[0x124..0x128].copy_from_slice(&part0_size_mu.to_le_bytes());

        let ncch = part0_off_mu as usize * MEDIA_UNIT as usize;
        data[ncch + 0x100..ncch + 0x104].copy_from_slice(b"NCCH");
        data[ncch + 0x104..ncch + 0x108].copy_from_slice(&part0_size_mu.to_le_bytes());
        data[ncch + 0x118..ncch + 0x120].copy_from_slice(&program_id.to_le_bytes());
        let prod = product_code.as_bytes();
        data[ncch + 0x150..ncch + 0x150 + prod.len().min(16)].copy_from_slice(&prod[..prod.len().min(16)]);
        data[ncch + 0x18D] = 0x02;
        data[ncch + 0x18F] = if no_crypto { 0x04 } else { 0x00 };
        data[ncch + 0x1A0..ncch + 0x1A4].copy_from_slice(&exefs_off_mu.to_le_bytes());
        data[ncch + 0x1A4..ncch + 0x1A8].copy_from_slice(&exefs_size_mu.to_le_bytes());
        data[ncch + 0x1B0..ncch + 0x1B4].copy_from_slice(&romfs_off_mu.to_le_bytes());
        data[ncch + 0x1B4..ncch + 0x1B8].copy_from_slice(&romfs_size_mu.to_le_bytes());

        let exefs = ncch + exefs_off_mu as usize * MEDIA_UNIT as usize;
        // Slot 0: .code (0x000..0x400), Slot 1: banner (0x400..0x600)
        data[exefs..exefs + 8].copy_from_slice(b".code\0\0\0");
        data[exefs + 8..exefs + 12].copy_from_slice(&0u32.to_le_bytes());
        data[exefs + 12..exefs + 16].copy_from_slice(&0x400u32.to_le_bytes());
        data[exefs + 16..exefs + 24].copy_from_slice(b"banner\0\0");
        data[exefs + 24..exefs + 28].copy_from_slice(&0x400u32.to_le_bytes());
        data[exefs + 28..exefs + 32].copy_from_slice(&0x200u32.to_le_bytes());

        if let Some(s) = smdh {
            // Slot 2: icon at offset 0x600
            data[exefs + 32..exefs + 40].copy_from_slice(b"icon\0\0\0\0");
            data[exefs + 40..exefs + 44].copy_from_slice(&icon_off.to_le_bytes());
            data[exefs + 44..exefs + 48].copy_from_slice(&(s.len() as u32).to_le_bytes());
            let dst = exefs + 0x200 + icon_off as usize;
            data[dst..dst + s.len()].copy_from_slice(s);
        }

        let romfs = ncch + romfs_off_mu as usize * MEDIA_UNIT as usize;
        data[romfs..romfs + 4].copy_from_slice(b"IVFC");
        data
    }

    /// Builds a valid SMDH payload with distinct RGB565 pixels placed at explicit Morton tile
    /// offsets corresponding to `(0,0)`, `(1,0)`, `(0,1)`, `(2,0)`, `(0,2)`, `(4,0)`, `(0,4)`,
    /// `(3,5)`, `(7,7)`, `(8,0)`, `(0,8)`, and `(47,47)`.
    pub(crate) fn synthetic_smdh_landmarks() -> Vec<u8> {
        let mut smdh = vec![0u8; SMDH_SIZE];
        smdh[0..4].copy_from_slice(b"SMDH");
        let put_raw = |buf: &mut [u8], tile_idx: usize, morton_idx: usize, rgb565: u16| {
            let off = SMDH_LARGE_ICON_OFFSET + (tile_idx * 64 + morton_idx) * 2;
            buf[off..off + 2].copy_from_slice(&rgb565.to_le_bytes());
        };
        put_raw(&mut smdh, 0, 0, 0xF800);  // (0, 0) -> red
        put_raw(&mut smdh, 0, 1, 0x07E0);  // (1, 0) -> green
        put_raw(&mut smdh, 0, 2, 0x001F);  // (0, 1) -> blue
        put_raw(&mut smdh, 0, 4, 0xF81F);  // (2, 0) -> magenta
        put_raw(&mut smdh, 0, 8, 0x07FF);  // (0, 2) -> cyan
        put_raw(&mut smdh, 0, 16, 0xFFFF); // (4, 0) -> white
        put_raw(&mut smdh, 0, 32, 0x8000); // (0, 4) -> r5=16,g6=0,b5=0 -> [132, 0, 0, 255]
        put_raw(&mut smdh, 0, 39, 0x0400); // (3, 5) -> r5=0,g6=32,b5=0 -> [0, 130, 0, 255]
        put_raw(&mut smdh, 0, 63, 0xFFE0); // (7, 7) -> yellow
        put_raw(&mut smdh, 1, 0, 0x07FF);  // (8, 0) -> cyan (macroblock tx=1, ty=0)
        put_raw(&mut smdh, 6, 0, 0xF81F);  // (0, 8) -> magenta (macroblock tx=0, ty=1)
        let mid: u16 = (17 << 11) | (34 << 5) | 9;
        put_raw(&mut smdh, 35, 63, mid);   // (47, 47) -> [140, 138, 74, 255] (macroblock tx=5, ty=5)
        smdh
    }

    #[test]
    fn smdh_morton_unswizzle_and_rgb565_expansion() {
        let smdh = synthetic_smdh_landmarks();
        let raw = synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&smdh));
        let p = temp_file("smdh_valid.3ds", &raw);
        assert_eq!(check_file(&p).unwrap().code, "AXGP");

        let rgba = read_icon_rgba(&p).unwrap().expect("expected decoded 48x48 RGBA icon");
        assert_eq!(rgba.len(), 48 * 48 * 4);
        let at = |x: usize, y: usize| &rgba[(y * 48 + x) * 4..(y * 48 + x) * 4 + 4];

        assert_eq!(at(0, 0), &[255, 0, 0, 255]);
        assert_eq!(at(1, 0), &[0, 255, 0, 255]);
        assert_eq!(at(0, 1), &[0, 0, 255, 255]);
        assert_eq!(at(2, 0), &[255, 0, 255, 255]);
        assert_eq!(at(0, 2), &[0, 255, 255, 255]);
        assert_eq!(at(4, 0), &[255, 255, 255, 255]);
        assert_eq!(at(0, 4), &[132, 0, 0, 255]);
        assert_eq!(at(3, 5), &[0, 130, 0, 255]);
        assert_eq!(at(7, 7), &[255, 255, 0, 255]);
        assert_eq!(at(8, 0), &[0, 255, 255, 255]);
        assert_eq!(at(0, 8), &[255, 0, 255, 255]);
        assert_eq!(at(47, 47), &[140, 138, 74, 255]);
        // Unwritten pixels remain opaque black.
        assert_eq!(at(1, 1), &[0, 0, 0, 255]);
        assert_eq!(at(24, 24), &[0, 0, 0, 255]);

        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn smdh_handles_missing_bad_magic_encrypted_and_truncated_gracefully() {
        let smdh = synthetic_smdh_landmarks();

        // 1. Missing "icon" entry in ExeFS -> Ok(None)
        let no_icon = temp_file("smdh_no_icon.3ds", &synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, None));
        assert!(read_icon_rgba(&no_icon).unwrap().is_none());

        // 2. Bad SMDH magic -> Ok(None)
        let mut bad_magic = smdh.clone();
        bad_magic[0..4].copy_from_slice(b"NOPE");
        let bad_magic_p = temp_file("smdh_bad_magic.3ds", &synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&bad_magic)));
        assert!(read_icon_rgba(&bad_magic_p).unwrap().is_none());
        assert!(decode_smdh_icon(&bad_magic).is_none());
        assert!(decode_smdh_icon(&smdh[..SMDH_SIZE - 1]).is_none());

        // 3. Encrypted NCCH (NoCrypto bit cleared) -> Ok(None)
        let enc_p = temp_file("smdh_encrypted.3ds", &synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", false, Some(&smdh)));
        assert!(read_icon_rgba(&enc_p).unwrap().is_none());

        // 4. Truncated inside ExeFS / SMDH -> Ok(None)
        let full = synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&smdh));
        let cut_exefs = temp_file("smdh_cut_exefs.3ds", &full[..0x4700]);
        assert!(read_icon_rgba(&cut_exefs).unwrap().is_none());
        let cut_smdh = temp_file("smdh_cut_smdh.3ds", &full[..0x5000]);
        assert!(read_icon_rgba(&cut_smdh).unwrap().is_none());

        // 5. Undersized "icon" entry (< 0x36C0) -> Ok(None)
        let small_icon = temp_file(
            "smdh_small_entry.3ds",
            &synthetic_3ds_with_icon(0x0004_0000_000F_7F00, "CTR-P-AXGP", true, Some(&smdh[..0x1000])),
        );
        assert!(read_icon_rgba(&small_icon).unwrap().is_none());

        // 6. Short / non-NCSD file -> Ok(None)
        let short = temp_file("smdh_short.3ds", &[0u8; 16]);
        assert!(read_icon_rgba(&short).unwrap().is_none());

        for p in [no_icon, bad_magic_p, enc_p, cut_exefs, cut_smdh, small_icon, short] {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Live verification across local decrypted EU IE3 `.3ds` dumps (strictly outside git).
    /// Pass paths via `IE3_TEST_ROMS` (PATH-separated list) or a single dump via `IE3_ROM`.
    /// Usage:
    ///   IE3_TEST_ROMS="/path/a.3ds:/path/b.3ds" [IE3_ICON_OUT=/tmp/out] \
    ///   cargo test --manifest-path src-tauri/Cargo.toml --lib real_ie3_3ds_smdh_icons -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie3_3ds_smdh_icons() {
        let roms: Vec<PathBuf> = if let Some(list) = std::env::var_os("IE3_TEST_ROMS").filter(|v| !v.is_empty()) {
            std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()).collect()
        } else {
            vec![PathBuf::from(std::env::var("IE3_ROM").expect("set IE3_TEST_ROMS or IE3_ROM"))]
        };
        assert!(!roms.is_empty(), "provide at least one .3ds dump in IE3_TEST_ROMS or IE3_ROM");

        let out_root = std::env::var_os("IE3_ICON_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join(format!("ie3-smdh-verify-{}", std::process::id())));
        std::fs::create_dir_all(&out_root).unwrap();

        for rom_path in &roms {
            assert!(rom_path.is_file(), "ROM not present: {}", rom_path.display());
            let checked = check_file(rom_path).unwrap_or_else(|e| panic!("{}: {e}", rom_path.display()));
            let code = checked.code;

            let dir = out_root.join(&code);
            let wrote = crate::art::extract_icon_3ds(rom_path, &dir).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert!(wrote, "{code}: extract_icon_3ds returned false");

            let png_path = crate::art::icon(&dir).expect("icon.png must exist");
            let png_bytes = std::fs::read(&png_path).unwrap();
            let mut dec = png::Decoder::new(std::io::Cursor::new(&png_bytes)).read_info().unwrap();
            assert_eq!((dec.info().width, dec.info().height), (48, 48));
            assert_eq!(dec.info().color_type, png::ColorType::Rgba);
            let mut buf = vec![0u8; dec.output_buffer_size()];
            let info = dec.next_frame(&mut buf).unwrap();
            let pixels = &buf[..info.buffer_size()];
            let unique_colors: std::collections::HashSet<[u8; 3]> =
                pixels.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
            assert!(unique_colors.len() > 64, "{code}: icon has too few distinct colors ({})", unique_colors.len());
            assert!(pixels.chunks_exact(4).all(|p| p[3] == 255), "{code}: RGB565 icon must be opaque");
            println!("[smdh] {code}: 48x48 RGBA PNG ({} bytes, {} unique colors) -> {}", png_bytes.len(), unique_colors.len(), png_path.display());
        }

        if std::env::var_os("IE3_ICON_OUT").is_none() {
            let _ = std::fs::remove_dir_all(&out_root);
        }
    }

    fn utf16le_bytes(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    /// Builds a valid minimal synthetic NCSD + NCCH partition 0 `.3ds` image containing an IVFC
    /// Level 3 RomFS with the exact nested files provided in `files` (`("a/b/c.SAD", bytes)`).
    pub(crate) fn synthetic_3ds_with_romfs(program_id: u64, product_code: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        synthetic_3ds_with_icon_and_romfs(program_id, product_code, None, files)
    }

    /// Builds a valid minimal synthetic `.3ds` image containing both an optional ExeFS `icon`
    /// (SMDH) and an IVFC Level 3 RomFS with the provided files.
    pub(crate) fn synthetic_3ds_with_icon_and_romfs(
        program_id: u64,
        product_code: &str,
        smdh: Option<&[u8]>,
        files: &[(&str, &[u8])],
    ) -> Vec<u8> {
        use std::collections::BTreeMap;

        struct DirNode {
            children: BTreeMap<String, DirNode>,
            files: Vec<(String, Vec<u8>)>,
        }
        impl DirNode {
            fn new() -> Self {
                Self { children: BTreeMap::new(), files: Vec::new() }
            }
            fn insert(&mut self, parts: &[&str], payload: &[u8]) {
                if parts.len() == 1 {
                    self.files.push((parts[0].to_string(), payload.to_vec()));
                } else {
                    self.children.entry(parts[0].to_string()).or_insert_with(DirNode::new).insert(&parts[1..], payload);
                }
            }
        }

        let mut root = DirNode::new();
        for &(path, payload) in files {
            let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
            if !parts.is_empty() {
                root.insert(&parts, payload);
            }
        }

        let mut dir_meta = Vec::<u8>::new();
        let mut file_meta = Vec::<u8>::new();
        let mut file_data = Vec::<u8>::new();

        fn emit_dir(
            node: &DirNode,
            name: &str,
            parent_off: u32,
            dir_meta: &mut Vec<u8>,
            file_meta: &mut Vec<u8>,
            file_data: &mut Vec<u8>,
        ) -> u32 {
            let my_off = dir_meta.len() as u32;
            let nb = utf16le_bytes(name);
            dir_meta.extend_from_slice(&parent_off.to_le_bytes()); // 0x00 parent
            dir_meta.extend_from_slice(&ROMFS_NONE.to_le_bytes()); // 0x04 sibling (patched by parent)
            dir_meta.extend_from_slice(&ROMFS_NONE.to_le_bytes()); // 0x08 first child (patched below)
            dir_meta.extend_from_slice(&ROMFS_NONE.to_le_bytes()); // 0x0C first file (patched below)
            dir_meta.extend_from_slice(&ROMFS_NONE.to_le_bytes()); // 0x10 hash next
            dir_meta.extend_from_slice(&(nb.len() as u32).to_le_bytes()); // 0x14 name_len
            dir_meta.extend_from_slice(&nb);
            while (dir_meta.len() & 3) != 0 {
                dir_meta.push(0);
            }

            // Emit files in this directory and chain sibling links.
            let mut prev_file: Option<u32> = None;
            for (fname, payload) in &node.files {
                let f_off = file_meta.len() as u32;
                if prev_file.is_none() {
                    dir_meta[my_off as usize + 0x0C..my_off as usize + 0x10].copy_from_slice(&f_off.to_le_bytes());
                } else if let Some(prev) = prev_file {
                    file_meta[prev as usize + 0x04..prev as usize + 0x08].copy_from_slice(&f_off.to_le_bytes());
                }
                while (file_data.len() & 15) != 0 {
                    file_data.push(0);
                }
                let data_off = file_data.len() as u64;
                file_data.extend_from_slice(payload);
                let fnb = utf16le_bytes(fname);
                file_meta.extend_from_slice(&my_off.to_le_bytes()); // 0x00 parent
                file_meta.extend_from_slice(&ROMFS_NONE.to_le_bytes()); // 0x04 sibling
                file_meta.extend_from_slice(&data_off.to_le_bytes()); // 0x08 data_off
                file_meta.extend_from_slice(&(payload.len() as u64).to_le_bytes()); // 0x10 size
                file_meta.extend_from_slice(&ROMFS_NONE.to_le_bytes()); // 0x18 hash next
                file_meta.extend_from_slice(&(fnb.len() as u32).to_le_bytes()); // 0x1C name_len
                file_meta.extend_from_slice(&fnb);
                while (file_meta.len() & 3) != 0 {
                    file_meta.push(0);
                }
                prev_file = Some(f_off);
            }

            // Emit child directories and chain sibling links.
            let mut prev_child: Option<u32> = None;
            for (cname, child) in &node.children {
                let c_off = emit_dir(child, cname, my_off, dir_meta, file_meta, file_data);
                if prev_child.is_none() {
                    dir_meta[my_off as usize + 0x08..my_off as usize + 0x0C].copy_from_slice(&c_off.to_le_bytes());
                } else if let Some(prev) = prev_child {
                    dir_meta[prev as usize + 0x04..prev as usize + 0x08].copy_from_slice(&c_off.to_le_bytes());
                }
                prev_child = Some(c_off);
            }

            my_off
        }

        emit_dir(&root, "", 0, &mut dir_meta, &mut file_meta, &mut file_data);

        // Assemble IVFC + Level 3 RomFS payload.
        let block_shift = 12u32; // 0x1000
        let l3_off = 0x1000usize;
        let dir_off = 0x40usize;
        let file_off = (dir_off + dir_meta.len()).next_multiple_of(4);
        let data_off = (file_off + file_meta.len()).next_multiple_of(16);
        let romfs_raw_len = (l3_off + data_off + file_data.len()).next_multiple_of(MEDIA_UNIT as usize);
        let mut romfs = vec![0u8; romfs_raw_len];
        romfs[0..4].copy_from_slice(b"IVFC");
        romfs[0x08..0x0C].copy_from_slice(&0x20u32.to_le_bytes());
        romfs[0x4C..0x50].copy_from_slice(&block_shift.to_le_bytes());
        romfs[l3_off + 0x0C..l3_off + 0x10].copy_from_slice(&(dir_off as u32).to_le_bytes());
        romfs[l3_off + 0x10..l3_off + 0x14].copy_from_slice(&(dir_meta.len() as u32).to_le_bytes());
        romfs[l3_off + 0x1C..l3_off + 0x20].copy_from_slice(&(file_off as u32).to_le_bytes());
        romfs[l3_off + 0x20..l3_off + 0x24].copy_from_slice(&(file_meta.len() as u32).to_le_bytes());
        romfs[l3_off + 0x24..l3_off + 0x28].copy_from_slice(&(data_off as u32).to_le_bytes());
        romfs[l3_off + dir_off..l3_off + dir_off + dir_meta.len()].copy_from_slice(&dir_meta);
        romfs[l3_off + file_off..l3_off + file_off + file_meta.len()].copy_from_slice(&file_meta);
        romfs[l3_off + data_off..l3_off + data_off + file_data.len()].copy_from_slice(&file_data);

        // Wrap in NCSD + NCCH partition 0.
        let part0_off_mu: u32 = 0x20;
        let exefs_off_mu: u32 = 0x03;
        let icon_off: u32 = 0x200;
        let exefs_size_mu: u32 = match smdh {
            Some(s) => (0x200 + icon_off as usize + s.len()).div_ceil(MEDIA_UNIT as usize) as u32,
            None => 0x02,
        };
        let romfs_off_mu: u32 = exefs_off_mu + exefs_size_mu;
        let romfs_size_mu: u32 = (romfs.len() / MEDIA_UNIT as usize) as u32;
        let part0_size_mu: u32 = romfs_off_mu + romfs_size_mu;
        let total = (part0_off_mu + part0_size_mu) as usize * MEDIA_UNIT as usize;
        let mut img = vec![0u8; total];

        img[0x100..0x104].copy_from_slice(b"NCSD");
        img[0x120..0x124].copy_from_slice(&part0_off_mu.to_le_bytes());
        img[0x124..0x128].copy_from_slice(&part0_size_mu.to_le_bytes());

        let ncch = part0_off_mu as usize * MEDIA_UNIT as usize;
        img[ncch + 0x100..ncch + 0x104].copy_from_slice(b"NCCH");
        img[ncch + 0x104..ncch + 0x108].copy_from_slice(&part0_size_mu.to_le_bytes());
        img[ncch + 0x118..ncch + 0x120].copy_from_slice(&program_id.to_le_bytes());
        let prod = product_code.as_bytes();
        img[ncch + 0x150..ncch + 0x150 + prod.len().min(16)].copy_from_slice(&prod[..prod.len().min(16)]);
        img[ncch + 0x18D] = 0x02;
        img[ncch + 0x18F] = 0x04; // NoCrypto
        img[ncch + 0x1A0..ncch + 0x1A4].copy_from_slice(&exefs_off_mu.to_le_bytes());
        img[ncch + 0x1A4..ncch + 0x1A8].copy_from_slice(&exefs_size_mu.to_le_bytes());
        img[ncch + 0x1B0..ncch + 0x1B4].copy_from_slice(&romfs_off_mu.to_le_bytes());
        img[ncch + 0x1B4..ncch + 0x1B8].copy_from_slice(&romfs_size_mu.to_le_bytes());

        if let Some(s) = smdh {
            let exefs = ncch + exefs_off_mu as usize * MEDIA_UNIT as usize;
            img[exefs..exefs + 8].copy_from_slice(b"icon\0\0\0\0");
            img[exefs + 8..exefs + 12].copy_from_slice(&icon_off.to_le_bytes());
            img[exefs + 12..exefs + 16].copy_from_slice(&(s.len() as u32).to_le_bytes());
            let dst = exefs + 0x200 + icon_off as usize;
            img[dst..dst + s.len()].copy_from_slice(s);
        }

        let romfs_dst = ncch + romfs_off_mu as usize * MEDIA_UNIT as usize;
        img[romfs_dst..romfs_dst + romfs.len()].copy_from_slice(&romfs);
        img
    }

    struct CountingReader<R> {
        inner: R,
        bytes_read: u64,
    }

    impl<R: Read> Read for CountingReader<R> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.bytes_read += n as u64;
            Ok(n)
        }
    }

    impl<R: Seek> Seek for CountingReader<R> {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.inner.seek(pos)
        }
    }

    #[test]
    fn romfs3ds_streams_nested_files_without_reading_unrelated_payloads() {
        let big_dummy = vec![0xA5u8; 256 * 1024]; // 256 KiB unrelated file
        let img = synthetic_3ds_with_romfs(
            0x0004_0000_000F_7F00,
            "CTR-P-AXGP",
            &[
                ("archive_op.fa", &big_dummy),
                ("en/inazuma3_ogre/data_iz/sound/TITLE.SAD", b"sadl-title-en"),
                ("fr/inazuma3_ogre/data_iz/sound/op00f.SAD", b"sadl-op-fr-payload"),
            ],
        );

        let reader = CountingReader { inner: Cursor::new(img.as_slice()), bytes_read: 0 };
        let mut romfs = RomFs3ds::from_reader(reader).expect("valid synthetic 3DS RomFS");
        assert_eq!(romfs.product_code(), "CTR-P-AXGP");

        // Case-insensitive lookup and prefix read.
        let (prefix, total) = romfs
            .read_file_prefix("FR/Inazuma3_Ogre/Data_IZ/Sound/OP00F.sad", 8)
            .unwrap()
            .expect("expected op00f.SAD");
        assert_eq!(prefix, b"sadl-op-");
        assert_eq!(total, 18);

        let full = romfs.read_file("en/inazuma3_ogre/data_iz/sound/TITLE.SAD").unwrap().expect("expected TITLE.SAD");
        assert_eq!(full, b"sadl-title-en");

        // Missing files and unsafe paths return None cleanly.
        assert!(romfs.read_file("en/inazuma3_ogre/data_iz/sound/NOPE.SAD").unwrap().is_none());
        assert!(romfs.locate("").is_none());
        assert!(romfs.locate("../TITLE.SAD").is_none());
        assert!(romfs.locate("en//TITLE.SAD").is_none());

        // Proves the 256 KiB archive_op.fa was never read into memory.
        assert!(
            romfs.inner().bytes_read < 8 * 1024,
            "streaming RomFS read too much data ({} bytes)",
            romfs.inner().bytes_read
        );
    }

    #[test]
    fn romfs3ds_rejects_malformed_encrypted_overflow_and_cyclic_tables() {
        let valid = synthetic_3ds_with_romfs(
            0x0004_0000_000F_7F00,
            "CTR-P-AXGP",
            &[("en/inazuma3_ogre/data_iz/sound/TITLE.SAD", b"hello")],
        );

        // 1. Short / bad NCSD magic
        assert!(RomFs3ds::from_bytes(&[0u8; 64]).is_err());
        let mut bad_ncsd = valid.clone();
        bad_ncsd[0x100..0x104].copy_from_slice(b"NOPE");
        assert!(RomFs3ds::from_bytes(&bad_ncsd).is_err());

        // 2. Encrypted NCCH (NoCrypto cleared)
        let mut enc = valid.clone();
        enc[0x4000 + 0x18F] = 0x00;
        assert!(RomFs3ds::from_bytes(&enc).is_err());

        // 3. Truncated image / RomFS
        assert!(RomFs3ds::from_bytes(&valid[..0x4A00]).is_err());
        assert!(RomFs3ds::from_bytes(&valid[..valid.len() - 0x200]).is_err());

        // 4. IVFC block_shift overflow (> 30)
        let romfs_off = 0x4000 + 0x05 * MEDIA_UNIT as usize;
        let mut bad_shift = valid.clone();
        bad_shift[romfs_off + 0x4C..romfs_off + 0x50].copy_from_slice(&40u32.to_le_bytes());
        assert!(RomFs3ds::from_bytes(&bad_shift).is_err());

        // 5. Oversized directory metadata length (exceeds MAX_ROMFS_META_SIZE)
        let l3 = romfs_off + 0x1000;
        let mut huge_meta = valid.clone();
        huge_meta[l3 + 0x10..l3 + 0x14].copy_from_slice(&(u32::MAX).to_le_bytes());
        assert!(RomFs3ds::from_bytes(&huge_meta).is_err());

        // 6. Directory sibling cycle must terminate cleanly with None (no hang)
        let mut cyclic_dir = valid.clone();
        let dir_table = l3 + 0x40;
        let first_child = u32_le(&cyclic_dir, dir_table + 0x08) as usize;
        // Point child's sibling back to itself.
        cyclic_dir[dir_table + first_child + 0x04..dir_table + first_child + 0x08]
            .copy_from_slice(&(first_child as u32).to_le_bytes());
        let r_dir = RomFs3ds::from_bytes(&cyclic_dir).unwrap();
        assert!(r_dir.locate("missing/foo.SAD").is_none());

        // 7. File sibling cycle must terminate cleanly with None (no hang)
        let mut cyclic_file = valid.clone();
        let file_table_off = u32_le(&cyclic_file, l3 + 0x1C) as usize;
        let file_table = l3 + file_table_off;
        // Point file entry 0's sibling back to 0.
        cyclic_file[file_table + 0x04..file_table + 0x08].copy_from_slice(&0u32.to_le_bytes());
        let r_file = RomFs3ds::from_bytes(&cyclic_file).unwrap();
        assert!(r_file.locate("en/inazuma3_ogre/data_iz/sound/NOPE.SAD").is_none());

        // 8. File data range extending past romfs_end must be rejected as None
        let mut oob_file = valid.clone();
        oob_file[file_table + 0x10..file_table + 0x18].copy_from_slice(&(u64::MAX / 2).to_le_bytes());
        let r_oob = RomFs3ds::from_bytes(&oob_file).unwrap();
        assert!(r_oob.locate("en/inazuma3_ogre/data_iz/sound/TITLE.SAD").is_none());
    }

    /// Builds a valid minimal synthetic Level-5 `B123` archive containing `entries`
    /// (`("dir/sub/file.arc", bytes)`).
    pub(crate) fn synthetic_b123(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::collections::BTreeMap;

        let mut by_dir: BTreeMap<String, Vec<(String, Vec<u8>)>> = BTreeMap::new();
        for &(path, payload) in entries {
            let (dir, file) = match path.rfind('/') {
                Some(slash) => (path[..=slash].to_string(), path[slash + 1..].to_string()),
                None => (String::new(), path.to_string()),
            };
            by_dir.entry(dir).or_default().push((file, payload.to_vec()));
        }

        let mut dirs_table = Vec::<u8>::new();
        let mut files_table = Vec::<u8>::new();
        let mut names_table = Vec::<u8>::new();
        let mut data_blob = Vec::<u8>::new();
        let mut file_idx: u32 = 0;

        for (dir_name, files) in &by_dir {
            let dname_off = names_table.len() as u32;
            names_table.extend_from_slice(dir_name.as_bytes());
            names_table.push(0);
            let fnames_base = names_table.len() as u32;
            let first_file = file_idx;

            for (fname, payload) in files {
                let rel_name_off = (names_table.len() as u32) - fnames_base;
                names_table.extend_from_slice(fname.as_bytes());
                names_table.push(0);
                while (data_blob.len() & 3) != 0 {
                    data_blob.push(0);
                }
                let rel_off = data_blob.len() as u32;
                data_blob.extend_from_slice(payload);

                files_table.extend_from_slice(&0u32.to_le_bytes()); // name hash
                files_table.extend_from_slice(&rel_name_off.to_le_bytes());
                files_table.extend_from_slice(&rel_off.to_le_bytes());
                files_table.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                file_idx += 1;
            }

            dirs_table.extend_from_slice(&0u32.to_le_bytes()); // dir hash
            dirs_table.extend_from_slice(&(files.len() as u16).to_le_bytes());
            dirs_table.extend_from_slice(&0u16.to_le_bytes()); // child dir count
            dirs_table.extend_from_slice(&fnames_base.to_le_bytes());
            dirs_table.extend_from_slice(&first_file.to_le_bytes());
            dirs_table.extend_from_slice(&0u32.to_le_bytes()); // first child dir
            dirs_table.extend_from_slice(&dname_off.to_le_bytes());
        }

        let dir_count = by_dir.len() as u16;
        let file_count = file_idx;
        let dirs_off: u32 = 0x48;
        let dhash_off: u32 = dirs_off + dirs_table.len() as u32;
        let files_off: u32 = dhash_off;
        let names_off: u32 = files_off + files_table.len() as u32;
        let data_off: u32 = (names_off + names_table.len() as u32).next_multiple_of(4);

        let mut out = vec![0u8; data_off as usize + data_blob.len()];
        out[0..4].copy_from_slice(b"B123");
        out[0x04..0x08].copy_from_slice(&dirs_off.to_le_bytes());
        out[0x08..0x0C].copy_from_slice(&dhash_off.to_le_bytes());
        out[0x0C..0x10].copy_from_slice(&files_off.to_le_bytes());
        out[0x10..0x14].copy_from_slice(&names_off.to_le_bytes());
        out[0x14..0x18].copy_from_slice(&data_off.to_le_bytes());
        out[0x18..0x1A].copy_from_slice(&dir_count.to_le_bytes());
        out[0x1C..0x20].copy_from_slice(&file_count.to_le_bytes());
        out[dirs_off as usize..dhash_off as usize].copy_from_slice(&dirs_table);
        out[files_off as usize..names_off as usize].copy_from_slice(&files_table);
        out[names_off as usize..names_off as usize + names_table.len()].copy_from_slice(&names_table);
        out[data_off as usize..].copy_from_slice(&data_blob);
        out
    }

    #[test]
    fn b123_streams_entries_without_reading_unrelated_blobs() {
        let unrelated = vec![0x5Au8; 256 * 1024]; // 256 KiB unrelated file inside B123
        let fa = synthetic_b123(&[
            ("en/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu00f.arc", b"ctpk-ogre-00"),
            ("inazuma3_ogre/data_iz/pic2d/ending/edu05.pac_", b"pac-ogre-05"),
            ("unused/giant.bin", &unrelated),
        ]);
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &fa)]);

        let reader = CountingReader { inner: Cursor::new(img.as_slice()), bytes_read: 0 };
        let mut romfs = RomFs3ds::from_reader(reader).unwrap();
        let b123 = B123Index::open(&mut romfs).unwrap().expect("expected B123 index");

        // Case-insensitive lookup and streaming read.
        assert_eq!(
            b123.read_file(&mut romfs, "EN/INAZUMA3_OGRE/DATA_IZ/A_DATA_REPLACE/ENDING/DATA/IE03O_END_EDU00F.ARC")
                .unwrap()
                .as_deref(),
            Some(b"ctpk-ogre-00".as_slice())
        );
        assert_eq!(
            b123.read_file(&mut romfs, "inazuma3_ogre/data_iz/pic2d/ending/edu05.pac_").unwrap().as_deref(),
            Some(b"pac-ogre-05".as_slice())
        );
        // Missing or unsafe paths return None cleanly.
        assert!(b123.read_file(&mut romfs, "inazuma3_ogre/data_iz/pic2d/ending/missing.pac_").unwrap().is_none());
        assert!(b123.locate("").is_none());
        assert!(b123.locate("a//b").is_none());
        assert!(b123.locate("../secret").is_none());
        // Proves the 256 KiB unrelated entry inside archive_op.fa was never read.
        assert!(
            romfs.inner().bytes_read < 8 * 1024,
            "streaming B123 read too much data ({} bytes)",
            romfs.inner().bytes_read
        );
    }

    #[test]
    fn b123_rejects_malformed_and_oversized_archives() {
        // Missing .fa -> Ok(None).
        let no_fa = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("sound/logo.SAD", b"sadl")]);
        let mut romfs = RomFs3ds::from_bytes(&no_fa).unwrap();
        assert!(B123Index::open(&mut romfs).unwrap().is_none());

        // Non-B123 .fa -> Ok(None).
        let wrong_magic = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &[0u8; 0x80])]);
        let mut romfs = RomFs3ds::from_bytes(&wrong_magic).unwrap();
        assert!(B123Index::open(&mut romfs).unwrap().is_none());

        // Invalid table ordering (names_off > data_off) -> Err.
        let mut bad_order = synthetic_b123(&[("a/b.bin", b"ok")]);
        bad_order[0x10..0x14].copy_from_slice(&0xFFFFu32.to_le_bytes());
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &bad_order)]);
        let mut romfs = RomFs3ds::from_bytes(&img).unwrap();
        assert!(B123Index::open(&mut romfs).is_err());

        // Oversized file count -> Err.
        let mut huge_cnt = synthetic_b123(&[("a/b.bin", b"ok")]);
        huge_cnt[0x1C..0x20].copy_from_slice(&(u32::MAX).to_le_bytes());
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &huge_cnt)]);
        let mut romfs = RomFs3ds::from_bytes(&img).unwrap();
        assert!(B123Index::open(&mut romfs).is_err());

        // Entry extending past archive_end -> locate returns None cleanly.
        let mut oob_entry = synthetic_b123(&[("a/b.bin", b"ok")]);
        let files_off = u32_le(&oob_entry, 0x0C) as usize;
        oob_entry[files_off + 12..files_off + 16].copy_from_slice(&0x10_0000u32.to_le_bytes());
        let img = synthetic_3ds_with_romfs(0x0004_0000_000F_7F00, "CTR-P-AXGP", &[("archive_op.fa", &oob_entry)]);
        let mut romfs = RomFs3ds::from_bytes(&img).unwrap();
        let b123 = B123Index::open(&mut romfs).unwrap().unwrap();
        assert!(b123.locate("a/b.bin").is_none());

        // Fallback root *.fa scan when filename differs from edition map (e.g. custom archive name).
        let valid_fa = synthetic_b123(&[("a/b.bin", b"hi")]);
        let custom_img = synthetic_3ds_with_romfs(0x0004_0000_000F_7B00, "CTR-P-AXBP", &[("custom.fa", &valid_fa)]);
        let mut romfs = RomFs3ds::from_bytes(&custom_img).unwrap();
        let b123 = B123Index::open(&mut romfs).unwrap().expect("fallback *.fa lookup");
        assert_eq!(b123.read_file(&mut romfs, "a/b.bin").unwrap().as_deref(), Some(b"hi".as_slice()));
    }
}
