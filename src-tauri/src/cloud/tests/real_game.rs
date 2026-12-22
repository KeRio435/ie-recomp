//! What the launcher does to a save, then the real game: which save it gets, and what it writes back.
//! The engine keeps its own file (`.iesave`) beside the `.sav`; whatever the launcher or the player
//! did to the `.sav`, the game must never go back to an older save.
//!
//! Skipped without a data folder prepared by the launcher (`--prepare`), the player's own cartridge
//! and a save of theirs; nothing of these is in the repository. Only copies are changed.
//!
//! ```text
//! IE_REAL_GAME=<data folder> IE_REAL_SAVE=<a .sav> IE_REAL_CODE=YEEF|BEEF \
//!   [IE_REAL_OLD=<data folder of an older kit> IE_REAL_OLD_INPUT=<buttons: continue, save, frames>] \
//!   cargo test --lib real_game -- --ignored --nocapture
//! ```

use super::*;
use crate::save_edit::Edit;

struct Real {
    root: PathBuf,
    exe: PathBuf,
    pak: PathBuf,
    rom: PathBuf,
    stem: &'static str,
}

fn real(var: &str, code: &str) -> Option<Real> {
    let from = PathBuf::from(std::env::var_os(var)?);
    let v = crate::cartridge::version_of(code)?;
    let paths = crate::paths::Paths::catalog(from.clone());
    let sdk = crate::prepare::Sdk::open(from.join("sdk"));
    let exe = crate::prepare::exe_of(&paths, sdk.as_ref(), v);
    let pak = crate::prepare::pak(&paths, v);
    let rom = crate::prepare::cartridge_copy(&paths, v);
    assert!(exe.is_file() && pak.is_file() && rom.is_file(), "{}: not prepared", from.display());
    Some(Real { root: from, exe, pak, rom, stem: v.stem })
}

/// The game without a window, on `data/saves/<id>`; its log.
fn run(game: &Real, data: &Path, id: &str, exit: u32, extra: &[(&str, &str)]) -> String {
    let mut cmd = std::process::Command::new(&game.exe);
    cmd.arg(&game.pak)
        .current_dir(game.exe.parent().unwrap())
        .env("NTR_HEADLESS", "1")
        .env("NTR_FAST", "1")
        .env("NTR_MUTE", "1")
        .env("NTR_RTC", "2026-12-08 01:00:00")
        .env("NTR_EXIT_FRAME", exit.to_string())
        .env("NTR_DATA_DIR", data)
        .env("NTR_CONFIG", data.join("test.ini"))
        .env("NTR_SAVE", data.join("saves").join(id));
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{log}");
    log
}

fn at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}

struct Desk<'a> {
    game: &'a Real,
    data: PathBuf,
}

impl Desk<'_> {
    fn sav(&self, id: &str) -> PathBuf {
        self.data.join("saves").join(id)
    }
    fn bytes(&self, id: &str) -> Vec<u8> {
        std::fs::read(self.sav(id)).unwrap()
    }
    fn edit(&self, id: &str, money: u32) {
        let e = Edit { money: Some(money), ..Default::default() };
        crate::save_edit::write(&self.data.join("saves"), &self.data.join("backups"), id, &self.game.rom, &e).unwrap();
    }
    /// Continues the save as the player would, lets the game save, quits. The game must have started
    /// from the `.sav` as it was (its money, more play time), and the two files must say the same.
    fn play(&self, action: &str, id: &str, money: u32, source: &str) {
        let before = self.bytes(id);
        assert_eq!(at(&before, 0x4D4), money, "{action}: the .sav before the game");
        let log = run(
            self.game,
            &self.data,
            id,
            1000,
            &[("NTR_ONLINE_BOOT_TEST", "1"), ("NTR_ONLINE_IE2", "1"), ("NTR_ONLINE_AUTOSAVE_SECS", "10")],
        );
        let said = log.lines().find(|l| l.contains(&format!("{id}: "))).unwrap_or_default().to_string();
        assert!(said.ends_with(source), "{action}: {said}");
        assert!(log.contains("game save complete"), "{action}: {log}");
        self.check(action, id, money, &before);
        println!("{:8} {action}: {}", self.game.stem, said.rsplit(": ").next().unwrap());
    }
    fn check(&self, action: &str, id: &str, money: u32, before: &[u8]) {
        let after = self.bytes(id);
        assert_eq!(at(&after, 0x4D4), money, "{action}: money in the .sav after the game");
        assert!(at(&after, 0x50) > at(before, 0x50), "{action}: the play time goes on from that save");
        let ours = std::fs::read_to_string(self.sav(id).with_extension("iesave")).unwrap();
        assert!(ours.contains(&format!("\"money\": {money},")), "{action}: money in our file");
        let sum = format!("{:08X}", crc32fast::hash(&after));
        assert!(ours.to_uppercase().contains(&sum), "{action}: our file is not that .sav");
        assert!(!self.sav(id).with_extension("iesave.part").exists(), "{action}");
    }
}

fn print_of(d: &[u8]) -> String {
    let hash = d.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}-{}", d.len())
}

#[test]
#[ignore = "needs a prepared game (IE_REAL_GAME), a save (IE_REAL_SAVE) and its code (IE_REAL_CODE)"]
fn the_game_gets_the_save_the_player_chose() {
    let code = std::env::var("IE_REAL_CODE").expect("IE_REAL_CODE");
    let game = real("IE_REAL_GAME", &code).expect("IE_REAL_GAME");
    let first = std::env::var_os("IE_REAL_SAVE").map(PathBuf::from).expect("IE_REAL_SAVE");
    let v = crate::cartridge::version_of(&code).unwrap();
    let desk = Desk { game: &game, data: tmp_dir("real") };
    let (data, saves_dir) = (desk.data.clone(), desk.data.join("saves"));
    let id = saves::import_for(&saves_dir, &first, Some(&code)).unwrap();
    let id = id.as_str();
    let own = at(&desk.bytes(id), 0x4D4);
    desk.play("import", id, own, "taken from the .sav");
    desk.play("nothing done", id, own, "our file");

    desk.edit(id, 111_101);
    desk.play("editor", id, 111_101, "taken from the .sav");

    // Another save copied by hand over it, dated years before our file.
    let other = {
        desk.edit(id, 111_102);
        let bytes = desk.bytes(id);
        desk.edit(id, 111_103);
        desk.play("editor, again", id, 111_103, "taken from the .sav");
        bytes
    };
    std::fs::write(desk.sav(id), &other).unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    std::fs::File::options().write(true).open(desk.sav(id)).unwrap().set_modified(old).unwrap();
    desk.play("copy by hand, dated 2001", id, 111_102, "taken from the .sav");

    // A safety copy put back: the save as it was before the last edit.
    let copy = crate::backups::list(&data.join("backups"), id)
        .into_iter()
        .find(|c| at(&std::fs::read(data.join("backups").join(&c.id)).unwrap(), 0x4D4) == 111_101)
        .expect("the editor's safety copy");
    crate::backups::restore(&data.join("backups"), &saves_dir, &copy.id).unwrap();
    desk.play("safety copy put back", id, 111_101, "taken from the .sav");

    let twin = saves::duplicate(&saves_dir, id).unwrap();
    desk.edit(&twin, 111_104);
    desk.play("duplicate (edited)", &twin, 111_104, "taken from the .sav");
    desk.play("the original after the duplicate", id, 111_101, "our file");

    saves::rename(&saves_dir, id, "Ma partie").unwrap();
    desk.play("rename", id, 111_101, "our file");

    let out = data.join("out.sav");
    saves::export(&saves_dir, id, &out).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), desk.bytes(id));
    desk.play("export", id, 111_101, "our file");

    // Imported beside it: a save of its own, whatever an older one of that name left.
    let next = saves::free_name(&saves_dir, saves::list(&saves_dir)[0].id.rsplit_once('-').unwrap().0);
    std::fs::copy(desk.sav(id).with_extension("iesave"), desk.sav(&next).with_extension("iesave")).unwrap();
    std::fs::write(&out, &other).unwrap();
    let imported = saves::import_for(&saves_dir, &out, Some(&code)).unwrap();
    assert_eq!(imported, next);
    desk.play("import where an older save left its file", &imported, 111_102, "taken from the .sav");

    // Deleted, a new game under the same name, then put back.
    saves::remove(&saves_dir, id).unwrap();
    let log = run(&game, &data, id, 120, &[]);
    assert!(log.contains(&format!("{id}: new game")), "{log}");
    println!("{:8} delete: new game", game.stem);
    let back = saves::restore(&saves_dir, id).unwrap();
    assert_eq!(back, id);
    desk.play("put back", id, 111_101, "our file");
    // The .sav alone removed (the launcher 0.1.33 leaves our file behind).
    let kept = desk.bytes(id);
    std::fs::remove_file(desk.sav(id)).unwrap();
    let log = run(&game, &data, id, 120, &[]);
    assert!(log.contains(&format!("{id}: new game")), "{log}");
    println!("{:8} delete by hand or by the launcher 0.1.33: new game", game.stem);
    std::fs::write(desk.sav(id), kept).unwrap();
    desk.play("put back by hand", id, 111_101, "taken from the .sav");

    // The cloud: another computer sends a newer save, this one downloads it over its own.
    let group = v.saves.to_string() + if v.saves.ends_with("-eu") { "" } else { "-eu" };
    let (srv, pc2) = (MockCloudServer::start(), tmp_dir("real-pc2"));
    seed_session(&data, &srv.url);
    seed_session(&pc2, &srv.url);
    let sent = push_save(&data, &srv.url, &group, id).unwrap();
    let there = pull_save(&pc2, &srv.url, &group, &sent.save_id).unwrap().local_id;
    let e = Edit { money: Some(111_105), ..Default::default() };
    crate::save_edit::write(&pc2.join("saves"), &pc2.join("backups"), &there, &game.rom, &e).unwrap();
    assert_eq!(push_save(&pc2, &srv.url, &group, &there).unwrap().status, "uploaded");
    assert_eq!(pull_save_for(&data, &srv.url, &group, &sent.save_id, Some(id)).unwrap().status, "downloaded");
    desk.play("cloud download", id, 111_105, "taken from the .sav");

    // A save cut between our file and the .sav (crash, power cut)...
    let (sav, ours, note) = (desk.sav(id), desk.sav(id).with_extension("iesave"), desk.sav(id).with_extension("iesave.part"));
    let before = desk.bytes(id);
    desk.play("(one more save)", id, 111_105, "our file");
    let after = desk.bytes(id);
    let ours_after = std::fs::read(&ours).unwrap();
    let cut = || {
        std::fs::write(&sav, &before).unwrap();
        std::fs::write(&ours, &ours_after).unwrap();
        std::fs::write(&note, format!("{} {}", crc32fast::hash(&after), print_of(&before))).unwrap();
    };
    cut();
    desk.play("save cut by a crash", id, 111_105, "our file, the .sav written again");
    assert!(at(&desk.bytes(id), 0x50) > at(&after, 0x50), "from the newer save");
    // ... then the editor, or the player, before the next start.
    cut();
    desk.edit(id, 111_106);
    desk.play("save cut by a crash, then the editor", id, 111_106, "taken from the .sav");
    cut();
    std::fs::write(&sav, &other).unwrap();
    desk.play("save cut by a crash, then a copy by hand", id, 111_102, "taken from the .sav");

    // An older kit plays on, on the same files; then the new one again, twice.
    if let (Some(older), Ok(input)) = (real("IE_REAL_OLD", &code), std::env::var("IE_REAL_OLD_INPUT")) {
        for stale_note in [false, true] {
            let before = desk.bytes(id);
            let stale = std::fs::read(&ours).unwrap();
            let (frames, keys) = input.split_once('|').unwrap();
            let log = run(&older, &data, id, frames.parse().unwrap(), &[("NTR_INPUT", keys)]);
            assert!(!log.contains(".iesave"), "the older kit does not know our file");
            let played = desk.bytes(id);
            assert!(at(&played, 0x50) > at(&before, 0x50), "the older kit saved: {log}");
            assert_eq!(std::fs::read(&ours).unwrap(), stale, "our file is now behind");
            let mut what = "older kit played, back to the new one";
            if stale_note {
                std::fs::write(&note, format!("{} {}", crc32fast::hash(&before), print_of(&other))).unwrap();
                what = "the same, after a save the new kit could not finish";
            }
            desk.play(what, id, 111_102, "taken from the .sav");
        }
    }
    let _ = std::fs::remove_dir_all(&data);
    let _ = std::fs::remove_dir_all(&pc2);
    let _ = game.root;
}
