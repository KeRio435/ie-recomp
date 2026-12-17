//! Streaming reader for Nintendo DS cartridges (`.nds`) and NitroFS entries.
//!
//! Instead of loading an entire 256 MiB cartridge into RAM (`std::fs::read`), [`NdsFile`] reads
//! the 0x200-byte header plus the FNT (File Name Table, header offset `0x40`) and FAT (File
//! Allocation Table, header offset `0x48`) once with bounded allocations, then seeks and reads
//! only the exact requested byte ranges on demand.

use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

/// Minimum Nintendo DS ROM header length read by [`NdsFile`].
pub const HEADER_SIZE: usize = 0x200;
/// Upper bound on FNT table size allocated in memory (16 MiB; real IE cartridges use ~24 KiB).
pub const MAX_FNT_SIZE: u64 = 16 * 1024 * 1024;
/// Upper bound on FAT table size allocated in memory (16 MiB; real IE cartridges use ~15 KiB).
pub const MAX_FAT_SIZE: u64 = 16 * 1024 * 1024;
/// Upper bound on a single NitroFS file read into memory (64 MiB).
pub const MAX_ENTRY_SIZE: u64 = 64 * 1024 * 1024;

const BANNER_BITMAP_OFFSET: u64 = 0x20;
pub const BANNER_BITMAP_LEN: usize = 0x200;
pub const BANNER_PALETTE_LEN: usize = 0x20;
const BANNER_ICON_END: u64 = BANNER_BITMAP_OFFSET + BANNER_BITMAP_LEN as u64 + BANNER_PALETTE_LEN as u64;

fn u16_opt(d: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    let b = d.get(at..end)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_opt(d: &[u8], at: usize) -> Option<usize> {
    let end = at.checked_add(4)?;
    let b = d.get(at..end)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn u32_header(header: &[u8; HEADER_SIZE], at: usize) -> u32 {
    u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
}

fn read_table<R: Read + Seek>(
    reader: &mut R,
    rom_len: u64,
    offset: u64,
    size: u64,
    max_size: u64,
    name: &str,
) -> io::Result<Vec<u8>> {
    if offset == 0 && size == 0 {
        return Ok(Vec::new());
    }
    if offset < HEADER_SIZE as u64 || size == 0 || size > max_size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid NDS {name} header range (offset={offset:#x}, size={size:#x})"),
        ));
    }
    let Some(end) = offset.checked_add(size) else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("NDS {name} offset overflow")));
    };
    if end > rom_len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("NDS {name} range {offset:#x}..{end:#x} exceeds ROM size {rom_len:#x}"),
        ));
    }
    reader.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; size as usize];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}

/// Locates `path` (`a/b/c.ext`, ASCII case-insensitive) inside pre-parsed NitroFS `fnt` and `fat`
/// tables, returning `(offset, len)` validated against `rom_len`.
pub(crate) fn locate_entry(fnt: &[u8], fat: &[u8], rom_len: u64, path: &str) -> Option<(u64, u64)> {
    if path.is_empty() || fnt.len() < 8 || fat.is_empty() {
        return None;
    }
    let mut dir = 0usize; // directory id - 0xF000
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        if part.is_empty() {
            return None;
        }
        let last = parts.peek().is_none();
        let dir_off = dir.checked_mul(8)?;
        let sub = u32_opt(fnt, dir_off)?;
        let mut id = u16_opt(fnt, dir_off.checked_add(4)?)? as usize;
        let mut at = sub;
        let mut found = None;
        loop {
            let len = *fnt.get(at)? as usize;
            if len == 0 {
                break;
            }
            let (n, is_dir) = (len & 0x7F, len & 0x80 != 0);
            if n == 0 {
                return None;
            }
            let name_start = at.checked_add(1)?;
            let name_end = name_start.checked_add(n)?;
            let name = fnt.get(name_start..name_end)?;
            at = name_end;
            if is_dir {
                let child = u16_opt(fnt, at)? as usize;
                at = at.checked_add(2)?;
                if !last && name.eq_ignore_ascii_case(part.as_bytes()) {
                    found = Some(child.checked_sub(0xF000)?);
                    break;
                }
            } else {
                if last && name.eq_ignore_ascii_case(part.as_bytes()) {
                    let fat_off = id.checked_mul(8)?;
                    let start = u32_opt(fat, fat_off)? as u64;
                    let end = u32_opt(fat, fat_off.checked_add(4)?)? as u64;
                    if start > end || end > rom_len {
                        return None;
                    }
                    return Some((start, end - start));
                }
                id = id.checked_add(1)?;
            }
        }
        dir = found?;
    }
    None
}

/// Streaming Nintendo DS cartridge reader backed by a [`Read`] + [`Seek`] source (by default
/// [`std::fs::File`]).
pub struct NdsFile<R = File> {
    reader: R,
    len: u64,
    code: [u8; 4],
    fnt: Vec<u8>,
    fat: Vec<u8>,
    banner_offset: u64,
}

impl NdsFile<File> {
    /// Opens an `.nds` file on disk and reads only its header, FNT, and FAT tables.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        Self::from_reader(file)
    }
}

impl<'a> NdsFile<Cursor<&'a [u8]>> {
    /// Wraps an in-memory `.nds` buffer (for small synthetic buffers and unit tests).
    pub fn from_bytes(bytes: &'a [u8]) -> io::Result<Self> {
        Self::from_reader(Cursor::new(bytes))
    }
}

impl<R: Read + Seek> NdsFile<R> {
    /// Parses the NDS header, FNT, and FAT tables from any seekable reader with bounded memory.
    pub fn from_reader(mut reader: R) -> io::Result<Self> {
        let len = reader.seek(SeekFrom::End(0))?;
        if len < HEADER_SIZE as u64 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated NDS ROM header"));
        }
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; HEADER_SIZE];
        reader.read_exact(&mut header)?;
        let code = [header[0x0C], header[0x0D], header[0x0E], header[0x0F]];
        let fnt_offset = u32_header(&header, 0x40) as u64;
        let fnt_size = u32_header(&header, 0x44) as u64;
        let fat_offset = u32_header(&header, 0x48) as u64;
        let fat_size = u32_header(&header, 0x4C) as u64;
        let banner_offset = u32_header(&header, 0x68) as u64;
        let fnt = read_table(&mut reader, len, fnt_offset, fnt_size, MAX_FNT_SIZE, "FNT")?;
        let fat = read_table(&mut reader, len, fat_offset, fat_size, MAX_FAT_SIZE, "FAT")?;
        Ok(Self { reader, len, code, fnt, fat, banner_offset })
    }

    /// Total length of the ROM image in bytes.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Always `false` for a validly opened ROM (header is at least `HEADER_SIZE` bytes).
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The 4-byte game code from header offset `0x0C..0x10`.
    pub fn code(&self) -> [u8; 4] {
        self.code
    }

    /// Language folders to try inside this cartridge's NitroFS, cartridge language(s) first.
    pub fn langs(&self) -> Vec<&'static str> {
        crate::art::rom_langs_of_code(Some(&self.code))
    }

    /// Underlying reader reference (useful for diagnostics and I/O tests).
    #[cfg(test)]
    pub fn inner(&self) -> &R {
        &self.reader
    }

    /// Locates a NitroFS file by path (`a/b/c.ext`) and returns `(file_offset, byte_len)`.
    pub fn locate(&self, path: &str) -> Option<(u64, u64)> {
        locate_entry(&self.fnt, &self.fat, self.len, path)
    }

    /// Seeks to `offset` and reads exactly `len` bytes, bounded by [`MAX_ENTRY_SIZE`] and ROM size.
    pub fn read_range(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let len_u64 = len as u64;
        if len_u64 > MAX_ENTRY_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("requested range size {len} exceeds maximum {MAX_ENTRY_SIZE}"),
            ));
        }
        let Some(end) = offset.checked_add(len_u64) else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "range offset overflow"));
        };
        if end > self.len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("range {offset:#x}..{end:#x} exceeds ROM size {:#x}", self.len),
            ));
        }
        self.reader.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; len];
        self.reader.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Reads the exact bytes of a NitroFS file (`Ok(None)` when absent or invalid FAT range).
    pub fn read_file(&mut self, path: &str) -> io::Result<Option<Vec<u8>>> {
        let Some((offset, size)) = self.locate(path) else {
            return Ok(None);
        };
        if size > MAX_ENTRY_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("NitroFS entry {path} ({size} bytes) exceeds maximum {MAX_ENTRY_SIZE}"),
            ));
        }
        self.read_range(offset, size as usize).map(Some)
    }

    /// Reads at most `max_len` leading bytes of a NitroFS file and returns `(prefix, total_size)`.
    pub fn read_file_prefix(&mut self, path: &str, max_len: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
        let Some((offset, size)) = self.locate(path) else {
            return Ok(None);
        };
        let take = size.min(max_len as u64) as usize;
        let prefix = self.read_range(offset, take)?;
        Ok(Some((prefix, size)))
    }

    /// Reads `<prefix>/<lang>/<file>` (or `<prefix>/<file>` when `lang` is empty), trying the
    /// cartridge's own language(s) first.
    pub fn read_lang_file(&mut self, prefix: &str, file: &str) -> io::Result<Option<Vec<u8>>> {
        for lang in self.langs() {
            if let Some(bytes) = self.read_file(&crate::art::join_lang_path(prefix, lang, file))? {
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }

    /// Reads up to `max_len` bytes of `<prefix>/<lang>/<file>` (or `<prefix>/<file>`) plus its
    /// full size, trying the cartridge's own language(s) first.
    pub fn read_lang_file_prefix(&mut self, prefix: &str, file: &str, max_len: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
        for lang in self.langs() {
            if let Some(found) = self.read_file_prefix(&crate::art::join_lang_path(prefix, lang, file), max_len)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// Reads the cartridge's 4bpp banner bitmap (`0x200` bytes) and 16-colour BGR555 palette
    /// (`0x20` bytes) from `banner_offset + 0x20..+0x240`.
    pub fn read_banner_icon(&mut self) -> io::Result<Option<([u8; BANNER_BITMAP_LEN], [u8; BANNER_PALETTE_LEN])>> {
        if self.banner_offset == 0 {
            return Ok(None);
        }
        let Some(end) = self.banner_offset.checked_add(BANNER_ICON_END) else {
            return Ok(None);
        };
        if end > self.len {
            return Ok(None);
        }
        self.reader.seek(SeekFrom::Start(self.banner_offset + BANNER_BITMAP_OFFSET))?;
        let mut bitmap = [0u8; BANNER_BITMAP_LEN];
        let mut palette = [0u8; BANNER_PALETTE_LEN];
        self.reader.read_exact(&mut bitmap)?;
        self.reader.read_exact(&mut palette)?;
        Ok(Some((bitmap, palette)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A seekable reader wrapper that counts total bytes read to prove streaming reads never scan
    /// the whole cartridge.
    struct CountingReader<R> {
        inner: R,
        bytes_read: u64,
    }

    impl<R> CountingReader<R> {
        fn new(inner: R) -> Self {
            Self { inner, bytes_read: 0 }
        }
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

    /// Builds a valid minimal NDS image with `dir/name` stored at `payload_offset`.
    fn synthetic_nds(code: &[u8; 4], dir_name: &str, file_name: &str, payload_offset: usize, payload: &[u8]) -> Vec<u8> {
        let mut root_sub = vec![0x80 | dir_name.len() as u8];
        root_sub.extend_from_slice(dir_name.as_bytes());
        root_sub.extend_from_slice(&0xF001u16.to_le_bytes());
        root_sub.push(0);

        let mut dir_sub = vec![file_name.len() as u8];
        dir_sub.extend_from_slice(file_name.as_bytes());
        dir_sub.push(0);

        let mut fnt = Vec::new();
        let root_off = 16u32;
        let dir_off = root_off + root_sub.len() as u32;
        // Root entry (0xF000): subtable offset, first file id 0, total dir count 2.
        fnt.extend_from_slice(&root_off.to_le_bytes());
        fnt.extend_from_slice(&0u16.to_le_bytes());
        fnt.extend_from_slice(&2u16.to_le_bytes());
        // Child entry (0xF001): subtable offset, first file id 0, parent 0xF000.
        fnt.extend_from_slice(&dir_off.to_le_bytes());
        fnt.extend_from_slice(&0u16.to_le_bytes());
        fnt.extend_from_slice(&0xF000u16.to_le_bytes());
        fnt.extend_from_slice(&root_sub);
        fnt.extend_from_slice(&dir_sub);

        let fnt_at = HEADER_SIZE;
        let fat_at = fnt_at + fnt.len().next_multiple_of(4);
        let fat_size = 8usize;
        let total = (payload_offset + payload.len()).max(fat_at + fat_size);
        let mut rom = vec![0u8; total];
        rom[0x0C..0x10].copy_from_slice(code);
        rom[0x40..0x44].copy_from_slice(&(fnt_at as u32).to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&(fnt.len() as u32).to_le_bytes());
        rom[0x48..0x4C].copy_from_slice(&(fat_at as u32).to_le_bytes());
        rom[0x4C..0x50].copy_from_slice(&(fat_size as u32).to_le_bytes());
        rom[fnt_at..fnt_at + fnt.len()].copy_from_slice(&fnt);
        rom[fat_at..fat_at + 4].copy_from_slice(&(payload_offset as u32).to_le_bytes());
        rom[fat_at + 4..fat_at + 8].copy_from_slice(&((payload_offset + payload.len()) as u32).to_le_bytes());
        rom[payload_offset..payload_offset + payload.len()].copy_from_slice(payload);
        rom
    }

    #[test]
    fn truncated_rom_is_rejected() {
        let err = NdsFile::from_bytes(&[0u8; HEADER_SIZE - 1]).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
        let err = NdsFile::from_bytes(&[]).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn bad_fnt_and_fat_bounds_are_rejected() {
        // FNT size exceeds ROM length.
        let mut rom = vec![0u8; HEADER_SIZE + 0x40];
        rom[0x40..0x44].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&0x100u32.to_le_bytes());
        assert_eq!(NdsFile::from_bytes(&rom).err().unwrap().kind(), io::ErrorKind::InvalidData);

        // FNT size exceeds MAX_FNT_SIZE (prevents unbounded allocation even on a huge file).
        let mut rom = vec![0u8; HEADER_SIZE + 0x40];
        rom[0x40..0x44].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&((MAX_FNT_SIZE as u32) + 1).to_le_bytes());
        assert_eq!(NdsFile::from_bytes(&rom).err().unwrap().kind(), io::ErrorKind::InvalidData);

        // FNT offset inside header (< 0x200) or non-zero offset with zero size.
        let mut rom = vec![0u8; HEADER_SIZE + 0x40];
        rom[0x40..0x44].copy_from_slice(&0x40u32.to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&0x10u32.to_le_bytes());
        assert_eq!(NdsFile::from_bytes(&rom).err().unwrap().kind(), io::ErrorKind::InvalidData);
        rom[0x40..0x44].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(NdsFile::from_bytes(&rom).err().unwrap().kind(), io::ErrorKind::InvalidData);

        // FAT out of bounds / offset + size overflow.
        let mut rom = vec![0u8; HEADER_SIZE + 0x40];
        rom[0x48..0x4C].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        rom[0x4C..0x50].copy_from_slice(&0x40u32.to_le_bytes());
        assert_eq!(NdsFile::from_bytes(&rom).err().unwrap().kind(), io::ErrorKind::InvalidData);

        // FAT entry pointing past EOF returns None cleanly on locate/read_file.
        let mut rom = synthetic_nds(b"BEEF", "data", "hello.bin", 0x1000, b"hi");
        let fat_at = u32::from_le_bytes(rom[0x48..0x4C].try_into().unwrap()) as usize;
        rom[fat_at + 4..fat_at + 8].copy_from_slice(&0x9999_0000u32.to_le_bytes());
        let mut nds = NdsFile::from_bytes(&rom).unwrap();
        assert_eq!(nds.locate("data/hello.bin"), None);
        assert_eq!(nds.read_file("data/hello.bin").unwrap(), None);
    }

    #[test]
    fn streams_exact_entry_without_reading_full_rom() {
        // Place a 19-byte entry near the end of a 4 MiB ROM image and assert only header + FNT +
        // FAT + entry bytes are ever read (never the 4 MiB gap in between).
        let payload = b"streaming-nds-check";
        let payload_offset = 4 * 1024 * 1024 - 64;
        let rom = synthetic_nds(b"YEEF", "data_iz", "probe.dat", payload_offset, payload);

        let counting = CountingReader::new(Cursor::new(rom.as_slice()));
        let mut nds = NdsFile::from_reader(counting).unwrap();
        assert_eq!(nds.code(), *b"YEEF");
        assert_eq!(nds.len(), rom.len() as u64);
        assert_eq!(nds.locate("DATA_IZ/PROBE.DAT"), Some((payload_offset as u64, payload.len() as u64)));

        let got = nds.read_file("data_iz/probe.dat").unwrap().unwrap();
        assert_eq!(got, payload);
        let (prefix, total) = nds.read_file_prefix("data_iz/probe.dat", 9).unwrap().unwrap();
        assert_eq!((prefix.as_slice(), total), (&b"streaming"[..], payload.len() as u64));

        // Total I/O across open + full entry read + 9-byte prefix read must stay well under 2 KiB
        // (out of a 4 MiB ROM).
        assert!(nds.inner().bytes_read < 2048, "read {} bytes from a {} byte ROM", nds.inner().bytes_read, rom.len());

        // Also exercise real std::fs::File streaming on disk.
        let path = std::env::temp_dir().join(format!("ie-nds-stream-{}.nds", std::process::id()));
        std::fs::write(&path, &rom).unwrap();
        let mut on_disk = NdsFile::open(&path).unwrap();
        assert_eq!(on_disk.read_file("data_iz/probe.dat").unwrap().as_deref(), Some(payload.as_slice()));
        assert_eq!(on_disk.read_file("data_iz/absent.dat").unwrap(), None);
        let _ = std::fs::remove_file(&path);
    }
}
