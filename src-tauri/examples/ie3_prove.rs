//! Makes, from your own IE3 cartridge, the two mods used to check the IE3 editor and randomizer in
//! the game (roadmap 7.6): the editor's mod through the same calls as the editor page
//! (`editor_3ds::read`, `Units::edits_from_all`, `editor_3ds::write_mod`) and the randomizer's
//! (`randomizer_3ds::randomize`, `write_mod`). Nothing of the game is kept in the repository: the
//! mods go to the folder you name, outside it.
//!
//! ```sh
//! cargo run --example ie3_prove -- <your dump.3ds> <out folder> [seed]
//! ```
//!
//! Editor mod (`<out>/editor-ie3ogre`): Mark Evans' FP, TP and seven stats set to the same value at
//! level 1 and 99 (150, 160, 91…97), his second special technique made Mugen The Hand learnt at
//! level 1; Fist of Justice renamed "Fist of Proof", TP 12, power 99; Big Waves renamed "Proof
//! Waves" with its number 10 replaced by Byron Love. Randomizer mod: `<out>/randomizer-ie3ogre-<seed>`.

use ie2_launcher_lib::cartridge_3ds::{B123Index, RomFs3ds};
use ie2_launcher_lib::{editor_3ds, randomizer_3ds};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        return Err("usage: ie3_prove <dump.3ds> <out folder> [seed]".into());
    }
    let (dump, out) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let seed = args.get(3).cloned().unwrap_or_else(|| "42".into());
    let mut romfs = RomFs3ds::open(&dump).map_err(|e| e.to_string())?;
    let code = romfs.product_code().trim_start_matches("CTR-P-").to_string();
    let b123 = B123Index::open(&mut romfs).map_err(|e| e.to_string())?.ok_or("no B123 archive")?;
    let units = editor_3ds::Units::read(&b123, &mut romfs).ok_or("no IE3 tables")?;
    let data = editor_3ds::read(&mut romfs, Some("en"), &editor_3ds::Edits::default())?.ok_or("no data")?;
    println!("cartridge {code}, players in {}, texts in {}", data.lang, data.text_lang);

    // Players: Mark Evans (record 1).
    let mut mark = data.players.iter().find(|p| p.id == 1).cloned().ok_or("no record 1")?;
    println!("before: {} uid {} {:?}", mark.name, mark.uid, mark.stats);
    let s = mark.stats.as_mut().ok_or("no stats")?;
    for (k, v) in [150u8, 160, 91, 92, 93, 94, 95, 96, 97].into_iter().enumerate() {
        s.values[k] = [v, v];
    }
    s.techniques[1] = editor_3ds::Learn { id: 401, level: 1 };
    println!("after:  {:?}", mark.stats);

    // Technique 422 (Fist of Justice).
    let mut fist = data.techniques.iter().find(|t| t.id == 422).cloned().ok_or("no technique 422")?;
    println!("before: {fist:?}");
    (fist.name, fist.tp, fist.power) = ("Fist of Proof".into(), 12, 99);
    println!("after:  {fist:?}");

    // Team Big Waves: name, and its number 10 replaced by Byron Love.
    let name_of = |uid: u16| data.players.iter().find(|p| p.uid == uid).map(|p| p.name.clone()).unwrap_or_default();
    let mut team = data.teams.iter().find(|t| t.name == "Big Waves").cloned().ok_or("no Big Waves")?;
    for (k, [uid, shirt]) in team.places.iter().enumerate().filter(|(_, p)| p[0] != 0) {
        println!("  {} place {k}: #{shirt} {} (uid {uid})", team.name, name_of(*uid));
    }
    let byron = data.players.iter().find(|p| p.name == "Byron Love").ok_or("no Byron Love")?.uid;
    let place = team.places.iter_mut().find(|p| p[1] == 10).ok_or("no number 10")?;
    println!("team {}: #10 {} -> Byron Love (uid {byron})", team.id, name_of(place[0]));
    place[0] = byron;
    team.name = "Proof Waves".into();

    let dir = out.join("editor-ie3ogre");
    let edits = units.edits_from_all(&editor_3ds::Edits::default(), &data.lang, &data.text_lang, &[mark], Some(&[fist]), Some(&[team]))?;
    let count = editor_3ds::write_mod(&units, &code, &dir, &edits)?;
    println!("editor mod: {count} records -> {}", dir.display());

    let opt = randomizer_3ds::Options::default();
    let run = randomizer_3ds::randomize(&units, &seed, &opt)?;
    let rdir = out.join(format!("randomizer-ie3ogre-{seed}"));
    let changed = randomizer_3ds::write_mod(&units, &run, &rdir, &code, &seed, &opt)?;
    std::fs::write(out.join(format!("randomizer-ie3ogre-{seed}.spoiler.txt")), run.spoiler.join("\n")).map_err(|e| e.to_string())?;
    println!("randomizer mod: {changed:?} -> {}", rdir.display());
    Ok(())
}
