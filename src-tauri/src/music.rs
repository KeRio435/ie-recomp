//! The launcher's music, read from the player's own cartridges: nothing of the game ships with the
//! launcher. The tracks are the games' streamed music (`data_iz/sound/fr/*.SAD`: the title theme,
//! the opening and the ending credits), of Inazuma Eleven 2 and, when its cartridge was given, of
//! Inazuma Eleven 1, which keeps the same three streams under the same names and in the same
//! format (the engine's `tools/ie2_music.py list` on both cartridges). One track at a time is
//! decoded to a WAV file in the local folder (`music/`), which the interface plays; the previous
//! one is removed. The interface groups the tracks by game and chooses the order (its queue,
//! src/lib/music.ts).
//!
//! A track's id is its file name for IE2 (`TITLE`, as before IE1 was there: the player's queue
//! and choices stay) and `<game>:<name>` for the others (`ie1:TITLE`).
//!
//! The SAD format ("sadl", Procyon Studio): a 0x100-byte header (0x31 loop flag, 0x32 channels,
//! 0x33 codec in the high nibble (0xB0 = Procyon ADPCM) and rate in bits 1-2 (4 = 32728 Hz,
//! 2 = 16364 Hz), 0x48 data start, 0x54 loop start, 0x58 loop end), then frames of 16 bytes per
//! channel, interleaved: 15 bytes of 4-bit samples (30 samples, low nibble first) and a last byte
//! with the predictor (high nibble) and the shift (low nibble), all XORed with 0x80.
//!
//! The field and match music is sequenced (IE2's `sound.pkb`, IE1's `sound.pb`: SMD files played
//! by the game's own synthesizer) and is not here yet.

use crate::art::rom_lang_file;
use crate::error::fail;
use crate::nds::NdsFile;
use serde::Serialize;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

const DIR: &str = "data_iz/sound";

/// The tracks, in the order the launcher plays them: the main theme, the opening, the ending
/// credits. The `a2m*` (IE2) and `am*` (IE1) files are the sound of the story's video scenes, the
/// short `01_1`… of IE1 voices: not music, left out.
pub const TRACKS: &[&str] = &["TITLE", "op00", "bg_end"];

/// A game whose music the launcher plays: its id (`cartridge::Version::game`) and its tracks.
pub struct Game {
    pub id: &'static str,
    pub tracks: &'static [&'static str],
}

/// The games, in the order the list shows them: IE2 first (the launcher's own), then IE1.
pub const GAMES: &[Game] = &[Game { id: "ie2", tracks: TRACKS }, Game { id: "ie1", tracks: TRACKS }];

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
    let channels = *sad_head.get(0x32)? as usize;
    let rate = if sad_head.get(0x33)? & 6 == 4 { 32728.0 } else { 16364.0 };
    let start = u32_at(sad_head, 0x48).filter(|s| *s >= 0x100).unwrap_or(0x100);
    let end = u32_at(sad_head, 0x58).filter(|e| *e > start && *e <= total_len).unwrap_or(total_len);
    (channels > 0 && end >= start).then(|| ((end - start) / (16 * channels) * 30) as f64 / rate)
}

/// The length of a SAD file, from its header and size.
fn seconds(sad: &[u8]) -> Option<f64> {
    seconds_with_len(sad, sad.len())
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

/// The tracks of every game whose cartridge is there (`cartridge`: a game's cartridge copy, if
/// any), grouped by game in GAMES order; empty without a cartridge.
pub fn list(cartridge: &dyn Fn(&str) -> Option<PathBuf>) -> Vec<Entry> {
    GAMES
        .iter()
        .flat_map(|g| {
            let mut nds = cartridge(g.id).and_then(|p| NdsFile::open(&p).ok());
            nds.as_mut().map(|n| list_nds(g, n)).unwrap_or_default()
        })
        .collect()
}

/// Decodes the track `id` from its game's cartridge into `dir` (once; the other tracks there are
/// removed) and returns the WAV file's path. `None` without that cartridge or for an unknown id.
pub fn track(cartridge: &dyn Fn(&str) -> Option<PathBuf>, dir: &Path, id: &str) -> Result<Option<String>, String> {
    let Some((game, name)) = parse_id(id) else { return Ok(None) };
    let Some(cartridge) = cartridge(game.id).filter(|p| p.is_file()) else { return Ok(None) };
    let cartridge = cartridge.as_path();
    let path = dir.join(wav_name(id));
    if !path.is_file() {
        let mut nds = NdsFile::open(cartridge).map_err(|e| String::from(fail("fs.readFailed").with("path", cartridge.display()).detail(e)))?;
        let sad = nds
            .read_lang_file(DIR, &format!("{name}.SAD"))
            .map_err(|e| String::from(fail("fs.readFailed").with("path", cartridge.display()).detail(e)))?;
        let Some(pcm) = sad.as_deref().and_then(decode) else { return Ok(None) };
        std::fs::create_dir_all(dir).map_err(|e| String::from(fail("fs.createFailed").with("path", dir.display()).detail(e)))?;
        let tmp = path.with_extension("new");
        if let Err(e) = std::fs::write(&tmp, wav(&pcm)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(fail("fs.writeFailed").with("path", tmp.display()).detail(e).into());
        }
        if let Err(e) = std::fs::rename(&tmp, &path) {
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
    Ok(Some(path.display().to_string()))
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

    /// IE2's ids stay the bare names (the queue saved before IE1 was there still works); IE1's
    /// carry their game, and their WAV file has no `:`.
    #[test]
    fn ids() {
        assert_eq!(track_id("ie2", "TITLE"), "TITLE");
        assert_eq!(track_id("ie1", "TITLE"), "ie1:TITLE");
        assert_eq!(parse_id("TITLE").map(|(g, n)| (g.id, n)), Some(("ie2", "TITLE")));
        assert_eq!(parse_id("ie1:bg_end").map(|(g, n)| (g.id, n)), Some(("ie1", "bg_end")));
        assert!(parse_id("ie1:nope").is_none() && parse_id("ie3:TITLE").is_none() && parse_id("nope").is_none());
        assert_eq!(wav_name("ie1:op00"), "ie1-op00.wav");
        assert_eq!(wav_name("op00"), "op00.wav");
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

    /// With real cartridges: IE_TEST_ROM=…/ie2.nds [IE_TEST_ROM_IE1=…/ie1.nds]
    /// cargo test --lib music -- --ignored
    #[test]
    #[ignore]
    fn real_cartridge() {
        let ie2 = std::env::var("IE_TEST_ROM").ok().map(PathBuf::from);
        let ie1 = std::env::var("IE_TEST_ROM_IE1").ok().map(PathBuf::from);
        let roms = |g: &str| if g == "ie1" { ie1.clone() } else { ie2.clone() };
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
}
