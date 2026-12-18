//! The launcher's music, read from the player's own cartridges: nothing of the game ships with the
//! launcher. The tracks are the games' streamed music (the title theme, the opening and the ending
//! credits): `data_iz/sound/<lang>/*.SAD` on Nintendo DS (Inazuma Eleven 2 and Inazuma Eleven 1),
//! and `<lang>/inazuma3_ogre/data_iz/sound/*.SAD` or `<lang>/inazuma3/data_iz/sound/*.SAD` in
//! RomFS on Nintendo 3DS (Inazuma Eleven 3 Europe, all 6 editions), which uses the exact same
//! Procyon ADPCM `.SAD` format. One track at a time is decoded to a WAV file in the local folder
//! (`music/`), which the interface plays; the previous one is removed. The interface groups the
//! tracks by game and chooses the order (its queue, src/lib/music.ts).
//!
//! A track's id is its file name for IE2 (`TITLE`, as before IE1 was there: the player's queue
//! and choices stay) and `<game>:<name>` for the others (`ie1:TITLE`, `ie3:TITLE`).
//!
//! The SAD format ("sadl", Procyon Studio): a 0x100-byte header (0x31 loop flag, 0x32 channels,
//! 0x33 codec in the high nibble (0xB0 = Procyon ADPCM) and rate in bits 1-2 (4 = 32728 Hz,
//! 2 = 16364 Hz), 0x48 data start, 0x54 loop start, 0x58 loop end), then frames of 16 bytes per
//! channel, interleaved: 15 bytes of 4-bit samples (30 samples, low nibble first) and a last byte
//! with the predictor (high nibble) and the shift (low nibble), all XORed with 0x80.
//!
//! The field and match music is sequenced (IE2/IE3's `sound.pkb`, IE1's `sound.pb`: SMD files
//! played by the game's own synthesizer) and is not here yet.

use crate::art::rom_lang_file;
use crate::cartridge_3ds::RomFs3ds;
use crate::error::fail;
use crate::nds::NdsFile;
use serde::Serialize;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

const DIR: &str = "data_iz/sound";
const IE3_FALLBACK_LANGS: &[&str] = &["en", "fr", "de", "es", "it"];

/// The tracks, in the order the launcher plays them: the main theme, the opening, the ending
/// credits. The `a2m*` (IE2), `am*` (IE1), and `a3m*`/`V*` (IE3) files are video-scene audio and
/// voice clips: not music, left out.
pub const TRACKS: &[&str] = &["TITLE", "op00", "bg_end"];

/// A game whose music the launcher plays: its id (`cartridge::Version::game`) and its tracks.
pub struct Game {
    pub id: &'static str,
    pub tracks: &'static [&'static str],
}

/// The games, in the order the list shows them: IE2 first (the launcher's own), then IE1, then IE3.
pub const GAMES: &[Game] = &[
    Game { id: "ie2", tracks: TRACKS },
    Game { id: "ie1", tracks: TRACKS },
    Game { id: "ie3", tracks: TRACKS },
];

/// The interface's id of a game's track: the bare name for IE2, `<game>:<name>` otherwise.
pub fn track_id(game: &str, name: &str) -> String {
    if game == GAMES[0].id { name.to_string() } else { format!("{game}:{name}") }
}

/// The game and the track name of an id (`None`: unknown).
pub fn parse_id(id: &str) -> Option<(&'static Game, &'static str)> {
    let (game, name) = id.split_once(':').unwrap_or((GAMES[0].id, id));
    let g = GAMES.iter().find(|g| g.id == game)?;
    let name = g.tracks.iter().find(|t| **t == name)?;
    Some((g, name))
}

/// The WAV file's name of an id (no `:`, which Windows refuses in file names).
fn wav_name(id: &str) -> String {
    format!("{}.wav", id.replace(':', "-"))
}

/// The WAV file's name of a 3DS track, tagged by edition code and RomFS language so switching
/// between Ogre / Bomb Blast / Lightning Bolt or changing launcher language never serves a stale
/// cached track.
fn wav_name_3ds(id: &str, product_code: &str, lang: &str) -> String {
    let stem = id.replace(':', "-");
    let edition: String = product_code
        .rsplit('-')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if edition.is_empty() {
        format!("{stem}-{lang}.wav")
    } else {
        format!("{stem}-{edition}-{lang}.wav")
    }
}

const COEF: [(i32, i32); 5] = [(0, 0), (0x3C, 0), (0x73, -0x34), (0x62, -0x37), (0x7A, -0x3C)];

/// A decoded track: interleaved 16-bit samples.
pub struct Pcm {
    pub channels: usize,
    pub rate: u32,
    pub samples: Vec<i16>,
}

fn u32_at(d: &[u8], at: usize) -> Option<usize> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Decodes a SAD file (Procyon ADPCM only).
pub fn decode(sad: &[u8]) -> Option<Pcm> {
    if sad.get(0..4)? != b"sadl" {
        return None;
    }
    let channels = *sad.get(0x32)? as usize;
    let format = *sad.get(0x33)?;
    if format & 0xF0 != 0xB0 || channels == 0 || channels > 2 {
        return None;
    }
    let rate = if format & 6 == 4 { 32728 } else { 16364 };
    let start = u32_at(sad, 0x48).filter(|s| *s >= 0x100).unwrap_or(0x100);
    let end = u32_at(sad, 0x58).filter(|e| *e > start && *e <= sad.len()).unwrap_or(sad.len());
    let data = sad.get(start..end)?;
    let frames = data.len() / (16 * channels);
    let mut out = vec![0i16; frames * 30 * channels];
    for c in 0..channels {
        let (mut h1, mut h2) = (0i32, 0i32);
        for f in 0..frames {
            let fr = &data[(f * channels + c) * 16..(f * channels + c + 1) * 16];
            let head = fr[15] ^ 0x80;
            let scale = 12 - (head & 15) as i32;
            let (c1, c2) = COEF.get((head >> 4) as usize).copied().unwrap_or((0, 0));
            for i in 0..30 {
                let b = fr[i / 2] ^ 0x80;
                let nib = if i & 1 == 1 { b >> 4 } else { b & 15 } as i32;
                let mut s = (if nib >= 8 { nib - 16 } else { nib }) * 64 * 64;
                s = if scale < 0 { s << -scale } else { s >> scale };
                s = (h1 * c1 + h2 * c2 + 32).div_euclid(64) + s * 64;
                h2 = h1;
                h1 = s;
                let o = ((s + 32).div_euclid(64)).clamp(-32768, 32767) as i16;
                out[(f * 30 + i) * channels + c] = o;
            }
        }
    }
    Some(Pcm { channels, rate, samples: out })
}

/// A 16-bit PCM WAV file.
pub fn wav(pcm: &Pcm) -> Vec<u8> {
    let data = pcm.samples.len() * 2;
    let ch = pcm.channels as u32;
    let mut w = Vec::with_capacity(44 + data);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&(ch as u16).to_le_bytes());
    w.extend_from_slice(&pcm.rate.to_le_bytes());
    w.extend_from_slice(&(pcm.rate * ch * 2).to_le_bytes());
    w.extend_from_slice(&((ch * 2) as u16).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data as u32).to_le_bytes());
    for s in &pcm.samples {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

/// A track of the list: its id (`track_id`), its game, its name (the file's) and its length in
/// seconds.
#[derive(Serialize, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub game: &'static str,
    pub name: &'static str,
    pub seconds: f64,
}

/// The length of a SAD file from its leading header bytes (`0x100`) and total byte length.
fn seconds_with_len(sad_head: &[u8], total_len: usize) -> Option<f64> {
    if sad_head.get(0..4)? != b"sadl" {
        return None;
    }
    let channels = *sad_head.get(0x32)? as usize;
    let format = *sad_head.get(0x33)?;
    if format & 0xF0 != 0xB0 || channels == 0 || channels > 2 {
        return None;
    }
    let rate = if format & 6 == 4 { 32728.0 } else { 16364.0 };
    let start = u32_at(sad_head, 0x48).filter(|s| *s >= 0x100).unwrap_or(0x100);
    let end = u32_at(sad_head, 0x58).filter(|e| *e > start && *e <= total_len).unwrap_or(total_len);
    (end >= start).then(|| ((end - start) / (16 * channels) * 30) as f64 / rate)
}

/// The length of a SAD file, from its header and size.
fn seconds(sad: &[u8]) -> Option<f64> {
    seconds_with_len(sad, sad.len())
}

/// Candidate RomFS top-level language directories for European IE3 3DS dumps, trying the player's
/// preferred launcher language first before falling back to `en`, `fr`, `de`, `es`, `it`.
fn ie3_langs(preferred: Option<&str>) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(IE3_FALLBACK_LANGS.len());
    if let Some(pref) = preferred.and_then(|raw| {
        let low = raw.trim().to_ascii_lowercase();
        IE3_FALLBACK_LANGS.iter().copied().find(|&l| low == l || low.starts_with(&format!("{l}-")) || low.starts_with(&format!("{l}_")))
    }) {
        out.push(pref);
    }
    for &lang in IE3_FALLBACK_LANGS {
        if !out.contains(&lang) {
            out.push(lang);
        }
    }
    out
}

/// Resolves a logical IE3 track name (`TITLE`, `op00`, `bg_end`) to its RomFS path and matched
/// language directory across all 6 EU 3DS editions:
/// - Team Ogre Attacks! (`AXGP`, `AXGZ`): `<lang>/inazuma3_ogre/data_iz/sound/{TITLE,op00f,end00f}.SAD`
/// - Lightning Bolt (`AXSP`, `AXSZ`): `<lang>/inazuma3/data_iz/sound/{TITLE,op00f,end00f}.SAD`
/// - Bomb Blast (`AXBP`, `AXBZ`): `<lang>/inazuma3/data_iz/sound/{TITLE,op00b,end00b}.SAD`
pub(crate) fn resolve_ie3_track<R: Read + Seek>(romfs: &RomFs3ds<R>, name: &str, preferred_lang: Option<&str>) -> Option<(String, &'static str)> {
    let code = romfs.product_code();
    let code_is_ogre = code.ends_with("AXGP") || code.ends_with("AXGZ");
    for lang in ie3_langs(preferred_lang) {
        let is_ogre = code_is_ogre
            || romfs.locate(&format!("{lang}/inazuma3_ogre/data_iz/sound/op00f.SAD")).is_some()
            || romfs.locate(&format!("{lang}/inazuma3_ogre/data_iz/sound/end00f.SAD")).is_some();
        let candidates: &[&str] = match (is_ogre, name) {
            (true, "TITLE") => &["inazuma3_ogre/data_iz/sound/TITLE.SAD", "inazuma3/data_iz/sound/TITLE.SAD"],
            (true, "op00") => &["inazuma3_ogre/data_iz/sound/op00f.SAD", "inazuma3_ogre/data_iz/sound/op00.SAD"],
            (true, "bg_end") => &["inazuma3_ogre/data_iz/sound/end00f.SAD", "inazuma3_ogre/data_iz/sound/bg_end.SAD"],
            (false, "TITLE") => &["inazuma3/data_iz/sound/TITLE.SAD", "inazuma3_ogre/data_iz/sound/TITLE.SAD"],
            (false, "op00") => &[
                "inazuma3/data_iz/sound/op00f.SAD",
                "inazuma3/data_iz/sound/op00b.SAD",
                "inazuma3_ogre/data_iz/sound/op00f.SAD",
                "inazuma3/data_iz/sound/op00.SAD",
            ],
            (false, "bg_end") => &[
                "inazuma3/data_iz/sound/end00f.SAD",
                "inazuma3/data_iz/sound/end00b.SAD",
                "inazuma3_ogre/data_iz/sound/end00f.SAD",
                "inazuma3/data_iz/sound/bg_end.SAD",
            ],
            _ => return None,
        };
        for rel in candidates {
            let full = format!("{lang}/{rel}");
            if romfs.locate(&full).is_some() {
                return Some((full, lang));
            }
        }
    }
    None
}

/// A game's tracks found in its cartridge's bytes, in its order.
pub fn list_rom(game: &Game, rom: &[u8]) -> Vec<Entry> {
    game.tracks
        .iter()
        .filter_map(|name| {
            let sad = rom_lang_file(rom, DIR, &format!("{name}.SAD"))?;
            Some(Entry { id: track_id(game.id, name), game: game.id, name, seconds: seconds(sad)? })
        })
        .collect()
}

/// Streaming variant of [`list_rom`] reading only each track's 0x100-byte SAD header.
pub fn list_nds<R: Read + Seek>(game: &Game, nds: &mut NdsFile<R>) -> Vec<Entry> {
    game.tracks
        .iter()
        .filter_map(|name| {
            let (head, total) = nds.read_lang_file_prefix(DIR, &format!("{name}.SAD"), 0x100).ok()??;
            let total = usize::try_from(total).ok()?;
            Some(Entry { id: track_id(game.id, name), game: game.id, name, seconds: seconds_with_len(&head, total)? })
        })
        .collect()
}

/// Streaming track listing for a Nintendo 3DS `.3ds` cartridge reading only each track's 0x100-byte
/// SAD header from RomFS.
pub fn list_3ds<R: Read + Seek>(game: &Game, romfs: &mut RomFs3ds<R>, preferred_lang: Option<&str>) -> Vec<Entry> {
    game.tracks
        .iter()
        .filter_map(|name| {
            let (path, _) = resolve_ie3_track(romfs, name, preferred_lang)?;
            let (head, total) = romfs.read_file_prefix(&path, 0x100).ok()??;
            let total = usize::try_from(total).ok()?;
            Some(Entry { id: track_id(game.id, name), game: game.id, name, seconds: seconds_with_len(&head, total)? })
        })
        .collect()
}

/// The tracks of every game whose cartridge is there (`cartridge`: a game's cartridge copy, if
/// any), grouped by game in GAMES order, preferring `preferred_lang` for multi-language 3DS dumps.
pub fn list_with_lang(cartridge: &dyn Fn(&str) -> Option<PathBuf>, preferred_lang: Option<&str>) -> Vec<Entry> {
    GAMES
        .iter()
        .flat_map(|g| {
            let Some(path) = cartridge(g.id) else { return Vec::new() };
            if g.id == "ie3" {
                let mut romfs = RomFs3ds::open(&path).ok();
                romfs.as_mut().map(|r| list_3ds(g, r, preferred_lang)).unwrap_or_default()
            } else {
                let mut nds = NdsFile::open(&path).ok();
                nds.as_mut().map(|n| list_nds(g, n)).unwrap_or_default()
            }
        })
        .collect()
}

/// The tracks of every game whose cartridge is there (`cartridge`: a game's cartridge copy, if
/// any), grouped by game in GAMES order; empty without a cartridge.
pub fn list(cartridge: &dyn Fn(&str) -> Option<PathBuf>) -> Vec<Entry> {
    list_with_lang(cartridge, None)
}

fn write_wav_and_prune(dir: &Path, path: &Path, pcm: Option<&Pcm>) -> Result<String, String> {
    if let Some(pcm) = pcm {
        std::fs::create_dir_all(dir).map_err(|e| String::from(fail("fs.createFailed").with("path", dir.display()).detail(e)))?;
        let tmp = path.with_extension("new");
        if let Err(e) = std::fs::write(&tmp, wav(pcm)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(fail("fs.writeFailed").with("path", tmp.display()).detail(e).into());
        }
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(fail("fs.writeFailed").with("path", path.display()).detail(e).into());
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.path() != path {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(path.display().to_string())
}

/// Decodes the track `id` from its game's cartridge into `dir` (once; the other tracks there are
/// removed) and returns the WAV file's path, preferring `preferred_lang` on multi-language 3DS dumps.
pub fn track_with_lang(
    cartridge: &dyn Fn(&str) -> Option<PathBuf>,
    dir: &Path,
    id: &str,
    preferred_lang: Option<&str>,
) -> Result<Option<String>, String> {
    let Some((game, name)) = parse_id(id) else { return Ok(None) };
    let Some(cartridge) = cartridge(game.id).filter(|p| p.is_file()) else { return Ok(None) };
    let cartridge = cartridge.as_path();

    if game.id == "ie3" {
        let mut romfs = RomFs3ds::open(cartridge).map_err(|e| String::from(fail("fs.readFailed").with("path", cartridge.display()).detail(e)))?;
        let Some((romfs_path, lang)) = resolve_ie3_track(&romfs, name, preferred_lang) else {
            return Ok(None);
        };
        let path = dir.join(wav_name_3ds(id, romfs.product_code(), lang));
        let pcm = if path.is_file() {
            None
        } else {
            let sad = romfs
                .read_file(&romfs_path)
                .map_err(|e| String::from(fail("fs.readFailed").with("path", cartridge.display()).detail(e)))?;
            let Some(decoded) = sad.as_deref().and_then(decode) else { return Ok(None) };
            Some(decoded)
        };
        return write_wav_and_prune(dir, &path, pcm.as_ref()).map(Some);
    }

    let path = dir.join(wav_name(id));
    let pcm = if path.is_file() {
        None
    } else {
        let mut nds = NdsFile::open(cartridge).map_err(|e| String::from(fail("fs.readFailed").with("path", cartridge.display()).detail(e)))?;
        let sad = nds
            .read_lang_file(DIR, &format!("{name}.SAD"))
            .map_err(|e| String::from(fail("fs.readFailed").with("path", cartridge.display()).detail(e)))?;
        let Some(decoded) = sad.as_deref().and_then(decode) else { return Ok(None) };
        Some(decoded)
    };
    write_wav_and_prune(dir, &path, pcm.as_ref()).map(Some)
}

/// Decodes the track `id` from its game's cartridge into `dir` (once; the other tracks there are
/// removed) and returns the WAV file's path. `None` without that cartridge or for an unknown id.
pub fn track(cartridge: &dyn Fn(&str) -> Option<PathBuf>, dir: &Path, id: &str) -> Result<Option<String>, String> {
    track_with_lang(cartridge, dir, id, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_frame() {
        // One stereo frame of zero samples (every byte XORed with 0x80), predictor 0, shift 0.
        let mut sad = vec![0u8; 0x100];
        sad[0..4].copy_from_slice(b"sadl");
        sad[0x32] = 2;
        sad[0x33] = 0xB4;
        sad.extend(std::iter::repeat(0x80u8).take(32));
        let pcm = decode(&sad).unwrap();
        assert_eq!((pcm.channels, pcm.rate, pcm.samples.len()), (2, 32728, 60));
        assert!(pcm.samples.iter().all(|s| *s == 0));
        let w = wav(&pcm);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(w.len(), 44 + 120);
    }

    #[test]
    fn rejects_other_files() {
        assert!(decode(b"swdl").is_none());
    }

    /// IE2's ids stay the bare names (the queue saved before IE1/IE3 were there still works);
    /// IE1's and IE3's carry their game, and their WAV files have no `:`.
    #[test]
    fn ids() {
        assert_eq!(track_id("ie2", "TITLE"), "TITLE");
        assert_eq!(track_id("ie1", "TITLE"), "ie1:TITLE");
        assert_eq!(track_id("ie3", "TITLE"), "ie3:TITLE");
        assert_eq!(track_id("ie3", "op00"), "ie3:op00");
        assert_eq!(track_id("ie3", "bg_end"), "ie3:bg_end");
        assert_eq!(parse_id("TITLE").map(|(g, n)| (g.id, n)), Some(("ie2", "TITLE")));
        assert_eq!(parse_id("ie1:bg_end").map(|(g, n)| (g.id, n)), Some(("ie1", "bg_end")));
        assert_eq!(parse_id("ie3:TITLE").map(|(g, n)| (g.id, n)), Some(("ie3", "TITLE")));
        assert_eq!(parse_id("ie3:op00").map(|(g, n)| (g.id, n)), Some(("ie3", "op00")));
        assert_eq!(parse_id("ie3:bg_end").map(|(g, n)| (g.id, n)), Some(("ie3", "bg_end")));
        assert!(parse_id("ie1:nope").is_none() && parse_id("ie3:nope").is_none() && parse_id("ie4:TITLE").is_none() && parse_id("nope").is_none());
        assert_eq!(wav_name("ie1:op00"), "ie1-op00.wav");
        assert_eq!(wav_name("op00"), "op00.wav");
        assert_eq!(wav_name_3ds("ie3:op00", "CTR-P-AXGP", "fr"), "ie3-op00-axgp-fr.wav");
        assert_eq!(wav_name_3ds("ie3:TITLE", "", "en"), "ie3-TITLE-en.wav");
    }

    /// A tiny cartridge image with a file system (FNT at 0x40, FAT at 0x48) holding
    /// `data_iz/sound/<lang>/<name>.SAD` for each of `tracks`: one silent stereo frame per second.
    fn fake_rom_lang(code: &[u8; 4], lang: &str, tracks: &[(&str, usize)]) -> Vec<u8> {
        let sad = |secs: usize| {
            let mut s = vec![0u8; 0x100];
            s[0..4].copy_from_slice(b"sadl");
            s[0x32] = 2;
            s[0x33] = 0xB4;
            // 32728 Hz, 30 samples a frame: 1091 frames of 32 bytes (two channels) a second.
            s.extend(std::iter::repeat(0x80u8).take(secs * 1091 * 32));
            s
        };
        // Directories: root (F000) > data_iz (F001) > sound (F002) > <lang> (F003) > files 0..n.
        let mut fnt = Vec::new();
        let dirs = 4usize;
        let mut subs: Vec<Vec<u8>> = Vec::new();
        for (name, child) in [("data_iz", 0xF001u16), ("sound", 0xF002), (lang, 0xF003)] {
            let mut t = vec![0x80 | name.len() as u8];
            t.extend_from_slice(name.as_bytes());
            t.extend_from_slice(&child.to_le_bytes());
            t.push(0);
            subs.push(t);
        }
        let mut files = Vec::new();
        for (name, _) in tracks {
            let n = format!("{name}.SAD");
            files.push(n.len() as u8);
            files.extend_from_slice(n.as_bytes());
        }
        files.push(0);
        subs.push(files);
        let mut at = dirs * 8;
        for (i, t) in subs.iter().enumerate() {
            fnt.extend_from_slice(&(at as u32).to_le_bytes());
            fnt.extend_from_slice(&0u16.to_le_bytes()); // first file id: 0, in "fr"
            fnt.extend_from_slice(&(if i == 0 { dirs as u16 } else { 0xF000 + i as u16 - 1 }).to_le_bytes());
            at += t.len();
        }
        for t in &subs {
            fnt.extend_from_slice(t);
        }
        let fnt_at = 0x200usize;
        let fat_at = fnt_at + fnt.len().next_multiple_of(4);
        let mut data_at = fat_at + tracks.len() * 8;
        let mut rom = vec![0u8; data_at];
        rom[0x0C..0x10].copy_from_slice(code);
        rom[0x40..0x44].copy_from_slice(&(fnt_at as u32).to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&(fnt.len() as u32).to_le_bytes());
        rom[0x48..0x4C].copy_from_slice(&(fat_at as u32).to_le_bytes());
        rom[0x4C..0x50].copy_from_slice(&((tracks.len() * 8) as u32).to_le_bytes());
        rom[fnt_at..fnt_at + fnt.len()].copy_from_slice(&fnt);
        for (i, (_, secs)) in tracks.iter().enumerate() {
            let s = sad(*secs);
            rom[fat_at + i * 8..fat_at + i * 8 + 4].copy_from_slice(&(data_at as u32).to_le_bytes());
            rom[fat_at + i * 8 + 4..fat_at + i * 8 + 8].copy_from_slice(&((data_at + s.len()) as u32).to_le_bytes());
            rom.extend_from_slice(&s);
            data_at += s.len();
        }
        rom
    }

    fn fake_rom(tracks: &[(&str, usize)]) -> Vec<u8> {
        fake_rom_lang(b"BEEF", "fr", tracks)
    }

    /// Both games' cartridges: IE2's tracks first under their bare ids, then IE1's; a track is
    /// decoded from its own game's cartridge; without IE1's cartridge, only IE2's.
    #[test]
    fn games_grouped() {
        let d = std::env::temp_dir().join(format!("ie-music-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("ie2.nds"), fake_rom(&[("TITLE", 3), ("op00", 5), ("bg_end", 7), ("a2m01", 1)])).unwrap();
        std::fs::write(d.join("ie1.nds"), fake_rom(&[("TITLE", 2), ("am0101", 4), ("op00", 6)])).unwrap();
        let both = |g: &str| Some(d.join(format!("{g}.nds")));
        let got = list(&both);
        let ids: Vec<(&str, &str)> = got.iter().map(|e| (e.game, e.id.as_str())).collect();
        assert_eq!(ids, [("ie2", "TITLE"), ("ie2", "op00"), ("ie2", "bg_end"), ("ie1", "ie1:TITLE"), ("ie1", "ie1:op00")]);
        assert!((got[0].seconds - 3.0).abs() < 0.01 && (got[3].seconds - 2.0).abs() < 0.01, "{got:?}");
        assert_eq!(got[4].name, "op00");
        // Each track comes from its own game's cartridge.
        let music = d.join("music");
        let p = track(&both, &music, "ie1:op00").unwrap().unwrap();
        assert!(p.ends_with("ie1-op00.wav"));
        assert_eq!(std::fs::metadata(&p).unwrap().len(), 44 + 6 * 1091 * 30 * 2 * 2);
        let p = track(&both, &music, "op00").unwrap().unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().len(), 44 + 5 * 1091 * 30 * 2 * 2);
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 1);
        // Not on the cartridge, or not a track: nothing.
        assert!(track(&both, &music, "ie1:bg_end").unwrap().is_none());
        assert!(track(&both, &music, "ie1:am0101").unwrap().is_none());
        // Only IE2 prepared: IE2's list unchanged, IE1's tracks unknown.
        let ie2_only = |g: &str| (g == "ie2").then(|| d.join("ie2.nds"));
        assert_eq!(list(&ie2_only).len(), 3);
        assert!(track(&ie2_only, &music, "ie1:TITLE").unwrap().is_none());
        // Only IE1 prepared: its tracks alone.
        let ie1_only = |g: &str| (g == "ie1").then(|| d.join("ie1.nds"));
        assert_eq!(list(&ie1_only).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie1:TITLE", "ie1:op00"]);
        assert!(list(&|_: &str| None).is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn non_french_cartridges_find_music() {
        let en_rom = fake_rom_lang(b"BEEP", "en", &[("TITLE", 3), ("op00", 5)]);
        let it_rom = fake_rom_lang(b"YEEI", "it", &[("TITLE", 2)]);
        let es_rom = fake_rom_lang(b"BEES", "sp", &[("TITLE", 4), ("bg_end", 6)]);
        let es_ie1 = fake_rom_lang(b"YEES", "sp", &[("TITLE", 2)]);
        assert_eq!(list_rom(&GAMES[0], &en_rom).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["TITLE", "op00"]);
        assert_eq!(list_rom(&GAMES[1], &it_rom).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie1:TITLE"]);
        assert_eq!(list_rom(&GAMES[0], &es_rom).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["TITLE", "bg_end"]);
        assert_eq!(list_rom(&GAMES[1], &es_ie1).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie1:TITLE"]);

        // Japanese IE1 (YEEJ): SAD files live directly under data_iz/sound/ (no language subfolder).
        let mut sad = vec![0u8; 0x100];
        sad[0..4].copy_from_slice(b"sadl");
        sad[0x32] = 2;
        sad[0x33] = 0xB4;
        sad.extend(std::iter::repeat(0x80u8).take(2 * 1091 * 32));
        let mut fnt = Vec::new();
        let dirs = 3usize; // root (F000) > data_iz (F001) > sound (F002) > TITLE.SAD
        let mut subs: Vec<Vec<u8>> = Vec::new();
        for (name, child) in [("data_iz", 0xF001u16), ("sound", 0xF002)] {
            let mut t = vec![0x80 | name.len() as u8];
            t.extend_from_slice(name.as_bytes());
            t.extend_from_slice(&child.to_le_bytes());
            t.push(0);
            subs.push(t);
        }
        let mut files = vec![9u8];
        files.extend_from_slice(b"TITLE.SAD");
        files.push(0);
        subs.push(files);
        let mut at = dirs * 8;
        for (i, t) in subs.iter().enumerate() {
            fnt.extend_from_slice(&(at as u32).to_le_bytes());
            fnt.extend_from_slice(&0u16.to_le_bytes());
            fnt.extend_from_slice(&(if i == 0 { dirs as u16 } else { 0xF000 + i as u16 - 1 }).to_le_bytes());
            at += t.len();
        }
        for t in &subs {
            fnt.extend_from_slice(t);
        }
        let fnt_at = 0x200usize;
        let fat_at = fnt_at + fnt.len().next_multiple_of(4);
        let data_at = fat_at + 8;
        let mut jp_rom = vec![0u8; data_at];
        jp_rom[0x0C..0x10].copy_from_slice(b"YEEJ");
        jp_rom[0x40..0x44].copy_from_slice(&(fnt_at as u32).to_le_bytes());
        jp_rom[0x44..0x48].copy_from_slice(&(fnt.len() as u32).to_le_bytes());
        jp_rom[0x48..0x4C].copy_from_slice(&(fat_at as u32).to_le_bytes());
        jp_rom[0x4C..0x50].copy_from_slice(&8u32.to_le_bytes());
        jp_rom[fnt_at..fnt_at + fnt.len()].copy_from_slice(&fnt);
        jp_rom[fat_at..fat_at + 4].copy_from_slice(&(data_at as u32).to_le_bytes());
        jp_rom[fat_at + 4..fat_at + 8].copy_from_slice(&((data_at + sad.len()) as u32).to_le_bytes());
        jp_rom.extend_from_slice(&sad);
        assert_eq!(list_rom(&GAMES[1], &jp_rom).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie1:TITLE"]);
        let mut nds = NdsFile::from_bytes(&jp_rom).unwrap();
        assert_eq!(list_nds(&GAMES[1], &mut nds).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie1:TITLE"]);
    }

    fn fake_sad_with_signal(secs: usize, fill_byte: u8) -> Vec<u8> {
        let mut s = vec![0u8; 0x100];
        s[0..4].copy_from_slice(b"sadl");
        s[0x32] = 2;
        s[0x33] = 0xB4;
        // 32728 Hz, 30 samples per frame: 1091 frames of 32 bytes (2 channels) per second.
        let data_bytes = secs * 1091 * 32;
        let end = (0x100 + data_bytes) as u32;
        s[0x48..0x4C].copy_from_slice(&0x100u32.to_le_bytes());
        s[0x58..0x5C].copy_from_slice(&end.to_le_bytes());
        for _ in 0..(secs * 1091 * 2) {
            s.extend(std::iter::repeat(fill_byte).take(15));
            // Predictor 1, shift 4 (XOR 0x80) for a deterministic non-silent waveform when fill_byte != 0x80.
            s.push(if fill_byte == 0x80 { 0x80 } else { 0x14 ^ 0x80 });
        }
        s
    }

    #[test]
    fn ie3_3ds_all_editions_language_selection_and_mixed_library() {
        use crate::cartridge_3ds::tests::synthetic_3ds_with_romfs;

        let d = std::env::temp_dir().join(format!("ie-music-ie3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();

        // 1. Team Ogre Attacks! (AXGP: en/fr/de) with distinct localized op00f lengths and audio.
        let ogre_title = fake_sad_with_signal(4, 0x80);
        let ogre_op_en = fake_sad_with_signal(6, 0x80 ^ 0x33);
        let ogre_op_fr = fake_sad_with_signal(7, 0x80 ^ 0x55);
        let ogre_end = fake_sad_with_signal(9, 0x80);
        let ogre_img = synthetic_3ds_with_romfs(
            0x0004_0000_000F_7F00,
            "CTR-P-AXGP",
            &[
                ("en/inazuma3/data_iz/sound/TITLE.SAD", &fake_sad_with_signal(2, 0x80)),
                ("en/inazuma3_ogre/data_iz/sound/TITLE.SAD", &ogre_title),
                ("en/inazuma3_ogre/data_iz/sound/op00f.SAD", &ogre_op_en),
                ("en/inazuma3_ogre/data_iz/sound/end00f.SAD", &ogre_end),
                ("fr/inazuma3_ogre/data_iz/sound/TITLE.SAD", &ogre_title),
                ("fr/inazuma3_ogre/data_iz/sound/op00f.SAD", &ogre_op_fr),
                ("fr/inazuma3_ogre/data_iz/sound/end00f.SAD", &ogre_end),
            ],
        );
        let ogre_path = d.join("ie3ogre.3ds");
        std::fs::write(&ogre_path, &ogre_img).unwrap();

        // 2. Bomb Blast (AXBP: inazuma3/op00b + end00b) and Lightning Bolt (AXSZ: es/it + inazuma3/op00f + end00f).
        let bomb_img = synthetic_3ds_with_romfs(
            0x0004_0000_000F_7B00,
            "CTR-P-AXBP",
            &[
                ("en/inazuma3/data_iz/sound/TITLE.SAD", &fake_sad_with_signal(3, 0x80)),
                ("en/inazuma3/data_iz/sound/op00b.SAD", &fake_sad_with_signal(5, 0x80 ^ 0x22)),
                ("en/inazuma3/data_iz/sound/end00b.SAD", &fake_sad_with_signal(8, 0x80)),
                ("en/inazuma3_ogre/data_iz/sound/TITLE.SAD", &fake_sad_with_signal(4, 0x80)),
            ],
        );
        let bolt_esit_img = synthetic_3ds_with_romfs(
            0x0004_0000_000F_7E00,
            "CTR-P-AXSZ",
            &[
                ("es/inazuma3/data_iz/sound/TITLE.SAD", &fake_sad_with_signal(3, 0x80)),
                ("es/inazuma3/data_iz/sound/op00f.SAD", &fake_sad_with_signal(5, 0x80 ^ 0x44)),
                ("es/inazuma3/data_iz/sound/end00f.SAD", &fake_sad_with_signal(8, 0x80)),
                ("it/inazuma3/data_iz/sound/op00f.SAD", &fake_sad_with_signal(6, 0x80 ^ 0x66)),
            ],
        );

        let mut bomb_fs = RomFs3ds::from_bytes(&bomb_img).unwrap();
        let bomb_list = list_3ds(&GAMES[2], &mut bomb_fs, Some("en"));
        assert_eq!(bomb_list.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie3:TITLE", "ie3:op00", "ie3:bg_end"]);
        assert!((bomb_list[0].seconds - 3.0).abs() < 0.02);
        assert!((bomb_list[1].seconds - 5.0).abs() < 0.02);
        assert!((bomb_list[2].seconds - 8.0).abs() < 0.02);

        let mut bolt_fs = RomFs3ds::from_bytes(&bolt_esit_img).unwrap();
        // Italian preferred -> picks it/op00f (6s); Spanish fallback -> picks es/TITLE (3s) & es/end00f (8s).
        let bolt_it = list_3ds(&GAMES[2], &mut bolt_fs, Some("it"));
        assert_eq!(bolt_it.len(), 3);
        assert!((bolt_it[1].seconds - 6.0).abs() < 0.02);
        // Unsupported language (ja) falls back cleanly to es (since en is absent in this synthetic image).
        let bolt_ja = list_3ds(&GAMES[2], &mut bolt_fs, Some("ja"));
        assert_eq!(bolt_ja.len(), 3);
        assert!((bolt_ja[1].seconds - 5.0).abs() < 0.02);

        // Mixed IE2 + IE1 + IE3 library preserves exact GAMES order and bare IE2 IDs.
        std::fs::write(d.join("ie2.nds"), fake_rom(&[("TITLE", 3), ("op00", 5)])).unwrap();
        std::fs::write(d.join("ie1.nds"), fake_rom(&[("TITLE", 2)])).unwrap();
        let all = |g: &str| match g {
            "ie2" => Some(d.join("ie2.nds")),
            "ie1" => Some(d.join("ie1.nds")),
            "ie3" => Some(ogre_path.clone()),
            _ => None,
        };
        let got_en = list_with_lang(&all, Some("en"));
        let ids: Vec<(&str, &str)> = got_en.iter().map(|e| (e.game, e.id.as_str())).collect();
        assert_eq!(
            ids,
            [
                ("ie2", "TITLE"),
                ("ie2", "op00"),
                ("ie1", "ie1:TITLE"),
                ("ie3", "ie3:TITLE"),
                ("ie3", "ie3:op00"),
                ("ie3", "ie3:bg_end"),
            ]
        );
        assert!((got_en[3].seconds - 4.0).abs() < 0.02);
        assert!((got_en[4].seconds - 6.0).abs() < 0.02);

        // French language preference switches ie3:op00 to the 7s French stream and distinct WAV cache name.
        let music_dir = d.join("music");
        let wav_en = track_with_lang(&all, &music_dir, "ie3:op00", Some("en")).unwrap().unwrap();
        assert!(wav_en.ends_with("ie3-op00-axgp-en.wav"), "{wav_en}");
        let en_bytes = std::fs::read(&wav_en).unwrap();
        assert_eq!(&en_bytes[0..4], b"RIFF");
        assert_eq!(&en_bytes[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([en_bytes[22], en_bytes[23]]), 2);
        assert_eq!(u32::from_le_bytes([en_bytes[24], en_bytes[25], en_bytes[26], en_bytes[27]]), 32728);
        assert_eq!(en_bytes.len(), 44 + 6 * 1091 * 30 * 2 * 2);
        // Verify non-silent PCM decoded from non-zero ADPCM frame.
        assert!(en_bytes[44..].chunks_exact(2).any(|c| i16::from_le_bytes([c[0], c[1]]) != 0));

        let wav_fr = track_with_lang(&all, &music_dir, "ie3:op00", Some("fr")).unwrap().unwrap();
        assert!(wav_fr.ends_with("ie3-op00-axgp-fr.wav"), "{wav_fr}");
        assert_eq!(std::fs::metadata(&wav_fr).unwrap().len(), 44 + 7 * 1091 * 30 * 2 * 2);
        // Old EN cache file was pruned automatically so only one WAV remains.
        assert_eq!(std::fs::read_dir(&music_dir).unwrap().count(), 1);

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rejects_corrupt_sad_inside_3ds_romfs() {
        use crate::cartridge_3ds::tests::synthetic_3ds_with_romfs;

        let mut bad_codec = vec![0u8; 0x120];
        bad_codec[0..4].copy_from_slice(b"sadl");
        bad_codec[0x32] = 2;
        bad_codec[0x33] = 0x74; // unsupported codec nibble (not 0xB0)

        let img = synthetic_3ds_with_romfs(
            0x0004_0000_000F_7F00,
            "CTR-P-AXGP",
            &[
                ("en/inazuma3_ogre/data_iz/sound/TITLE.SAD", b"not-a-sad-file"),
                ("en/inazuma3_ogre/data_iz/sound/op00f.SAD", &bad_codec),
                ("en/inazuma3_ogre/data_iz/sound/end00f.SAD", &fake_sad_with_signal(2, 0x80)),
            ],
        );
        let mut romfs = RomFs3ds::from_bytes(&img).unwrap();
        let entries = list_3ds(&GAMES[2], &mut romfs, Some("en"));
        assert_eq!(entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ie3:bg_end"]);
    }

    /// With real cartridges: IE_TEST_ROM=…/ie2.nds [IE_TEST_ROM_IE1=…/ie1.nds]
    /// cargo test --lib music -- --ignored
    #[test]
    #[ignore]
    fn real_cartridge() {
        let ie2 = std::env::var("IE_TEST_ROM").ok().map(PathBuf::from);
        let ie1 = std::env::var("IE_TEST_ROM_IE1").ok().map(PathBuf::from);
        let roms = |g: &str| match g {
            "ie1" => ie1.clone(),
            "ie2" => ie2.clone(),
            _ => None,
        };
        let dir = std::env::temp_dir().join(format!("ie-music-{}", std::process::id()));
        let list = list(&roms);
        let want = ie2.iter().count() * TRACKS.len() + ie1.iter().count() * TRACKS.len();
        assert_eq!(list.len(), want, "{list:?}");
        if ie2.is_some() {
            assert!((list[0].seconds - 49.9).abs() < 0.5, "IE2 title theme: {}", list[0].seconds);
        }
        if ie1.is_some() {
            let title = list.iter().find(|e| e.id == "ie1:TITLE").unwrap();
            assert!((title.seconds - 42.0).abs() < 0.5, "IE1 title theme: {}", title.seconds);
        }
        for e in &list {
            let path = track(&roms, &dir, &e.id).unwrap().expect(&e.id);
            assert!(std::fs::metadata(&path).unwrap().len() > 100_000, "{}", e.id);
            eprintln!("{:10} {:6.1} s  {}", e.id, e.seconds, path);
        }
        assert!(track(&roms, &dir, "nope").unwrap().is_none());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Live verification across local decrypted EU IE3 `.3ds` dumps (strictly outside git).
    /// Pass PATH-separated paths via `IE3_TEST_ROMS` or a single path via `IE3_ROM`.
    /// Usage:
    ///   IE3_TEST_ROMS="/path/a.3ds:/path/b.3ds" \
    ///   cargo test --manifest-path src-tauri/Cargo.toml --lib real_ie3_3ds_soundtracks -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_ie3_3ds_soundtracks() {
        let roms: Vec<PathBuf> = if let Some(list) = std::env::var_os("IE3_TEST_ROMS").filter(|v| !v.is_empty()) {
            std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()).collect()
        } else {
            vec![PathBuf::from(std::env::var("IE3_ROM").expect("set IE3_TEST_ROMS or IE3_ROM"))]
        };
        assert!(!roms.is_empty());
        let dir = std::env::temp_dir().join(format!("ie3-music-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        for rom_path in &roms {
            let checked = crate::cartridge_3ds::check_file(rom_path).unwrap_or_else(|e| panic!("{}: {e}", rom_path.display()));
            let lookup = |g: &str| (g == "ie3").then(|| rom_path.clone());
            let entries = list_with_lang(&lookup, Some("en"));
            assert_eq!(
                entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
                ["ie3:TITLE", "ie3:op00", "ie3:bg_end"],
                "{}: unexpected tracks {entries:?}",
                checked.code
            );
            for e in &entries {
                let wav_path = track_with_lang(&lookup, &dir, &e.id, Some("en"))
                    .unwrap_or_else(|err| panic!("{} {}: {err}", checked.code, e.id))
                    .expect("expected decoded wav");
                let raw = std::fs::read(&wav_path).unwrap();
                assert!(raw.len() > 44 + 100_000, "{} {} too small", checked.code, e.id);
                assert_eq!(&raw[0..4], b"RIFF");
                assert_eq!(&raw[8..12], b"WAVE");
                let channels = u16::from_le_bytes([raw[22], raw[23]]);
                let rate = u32::from_le_bytes([raw[24], raw[25], raw[26], raw[27]]);
                let data_len = u32::from_le_bytes([raw[40], raw[41], raw[42], raw[43]]) as usize;
                assert_eq!(channels, 2);
                assert_eq!(rate, 32728);
                assert_eq!(raw.len(), 44 + data_len);

                let pcm = &raw[44..];
                let count = pcm.len() / 2;
                let mut sq_sum = 0.0f64;
                let mut peak = 0i32;
                for c in pcm.chunks_exact(2) {
                    let s = i16::from_le_bytes([c[0], c[1]]) as i32;
                    peak = peak.max(s.abs());
                    let f = s as f64 / 32768.0;
                    sq_sum += f * f;
                }
                let rms = (sq_sum / count as f64).sqrt();
                assert!(rms.is_finite() && rms > 0.0);
                let rms_db = 20.0 * rms.log10();
                let dur = (count / channels as usize) as f64 / rate as f64;
                assert!(rms_db > -40.0, "{} {}: RMS too quiet ({rms_db:.1} dB)", checked.code, e.id);
                assert!((dur - e.seconds).abs() < 0.2, "{} {}: duration mismatch ({dur:.2} vs {:.2})", checked.code, e.id, e.seconds);
                println!(
                    "[ie3-music] {} {:10} {:6.1}s  {} Hz  {}ch  rms={:6.2} dB  peak={:5}  wav={} B",
                    checked.code, e.id, dur, rate, channels, rms_db, peak, raw.len()
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
