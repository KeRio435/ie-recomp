//! Streaming `.3ds` / `.cci` header validation and dump path storage for Nintendo 3DS titles
//! (Inazuma Eleven 3 Europe).
//!
//! 3DS cartridge dumps are ~1.6 GiB (untrimmed up to 4 GiB), so validation reads only the 512-byte
//! NCSD header, the 512-byte NCCH partition 0 header and the 4-byte RomFS IVFC magic by seeking;
//! the full file is never loaded into RAM.

use crate::cartridge::Version;
use crate::error::fail;
use crate::paths::Paths;
use serde::Serialize;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// One 3DS cartridge media unit (512 bytes).
pub const MEDIA_UNIT: u64 = 0x200;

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

#[cfg(test)]
mod tests {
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
}
