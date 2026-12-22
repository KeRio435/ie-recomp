//! The editors of IE1, IE2 and IE3.

use super::*;

/// The editors read and write only the versions whose layout was checked (`Version::editor`).
pub(crate) fn editor_checked() -> Result<(), String> {
    let v = game::version();
    if v.editor {
        Ok(())
    } else {
        Err(fail("editor.regionNotChecked").with("version", v.id).with("region", v.region).into())
    }
}

/// The editor's players and special techniques (editor.rs): the game's, with the editor mod's changes.
#[tauri::command]
pub(crate) async fn editor_data() -> Result<editor::Data, String> {
    blocking(|| {
        editor_checked()?;
        editor::data(&cartridge_file(&dirs()), &root())
    })
    .await
}

/// The editor's Inazuma Eleven 3 page (editor_3ds.rs): the 3DS cartridge's players (with the editor
/// mod's changes), techniques, items and experience curves. `lang`: the language the players'
/// names are shown in (the interface's at first), when the cartridge has it.
#[tauri::command]
pub(crate) async fn editor_3ds_data(lang: Option<String>) -> Result<editor_3ds::Data, String> {
    blocking(move || {
        let v = game::version();
        let mut romfs = open_3ds_dump(v)?;
        let edits = editor_3ds::read_edits(&root().join("mods").join(editor_3ds::mod_id(v)));
        editor_3ds::read(&mut romfs, lang.as_deref(), &edits)?.ok_or_else(|| fail("editor.ie3Tables").into())
    })
    .await
}

/// The IE3 cartridge of the version played, opened (editor_3ds.rs).
pub(crate) fn open_3ds_dump(v: &cartridge::Version) -> Result<cartridge_3ds::RomFs3ds<std::fs::File>, String> {
    if !v.is_3ds() {
        return Err(fail("editor.ie3Tables").into());
    }
    let dump = cartridge_3ds::resolve_dump(&dirs(), v).ok_or_else(|| fail("editor.noCartridge"))?;
    cartridge_3ds::RomFs3ds::open(&dump).map_err(|e| fail("fs.readFailed").with("path", dump.display()).detail(e).into())
}

/// Saves the IE3 editor's changes in its mod (`mods/editor-<stem>/`) and enables it, or turns it
/// off when nothing is changed any more; returns how many records it changes. `lang`: the
/// language of the players' names sent, `text_lang` that of the techniques' and teams' names (the
/// other languages' names are kept); `players`, `techniques`, `teams`: every record of its kind
/// the mod changes or that was changed (a list not sent keeps the mod's changes of its kind).
#[tauri::command]
pub(crate) async fn editor_3ds_save(lang: String, players: Vec<editor_3ds::Player>, techniques: Option<Vec<editor_3ds::Technique>>, teams: Option<Vec<editor_3ds::Team>>, text_lang: Option<String>) -> Result<usize, String> {
    blocking(move || {
        let v = game::version();
        let mut romfs = open_3ds_dump(v)?;
        let b123 = cartridge_3ds::B123Index::open(&mut romfs).ok().flatten().ok_or_else(|| fail("editor.ie3Tables"))?;
        let units = editor_3ds::Units::read(&b123, &mut romfs).ok_or_else(|| fail("editor.ie3Tables"))?;
        let id = editor_3ds::mod_id(v);
        let r = root();
        let dir = r.join("mods").join(&id);
        let text_lang = text_lang.unwrap_or_else(|| lang.clone());
        let edits = units.edits_from_all(&editor_3ds::read_edits(&dir), &lang, &text_lang, &players, techniques.as_deref(), teams.as_deref())?;
        let count = editor_3ds::write_mod(&units, v.code, &dir, &edits)?;
        // the names some screens show as pictures are drawn into them too (name_pictures.rs)
        editor_3ds::write_name_pictures(&units, &b123, &mut romfs, &dir, &editor_3ds::read_edits(&dir))?;
        mods::set_enabled_for(&r, v, &id, count > 0)?;
        Ok(count)
    })
    .await
}

/// Saves the edited players and techniques in the editor mod; returns how many it changes.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn editor_save(players: Vec<editor::Player>, techniques: Vec<editor::Technique>, teams: Vec<editor::Team>, matches: Option<Vec<editor::Match>>, items: Option<Vec<editor::Item>>, shops: Option<Vec<editor::Shop>>, rules: Option<Vec<editor::Rule>>, formations: Option<Vec<editor::Formation>>) -> Result<usize, String> {
    blocking(move || {
        editor_checked()?;
        let (matches, items, shops) = (matches.unwrap_or_default(), items.unwrap_or_default(), shops.unwrap_or_default());
        let (rules, formations) = (rules.unwrap_or_default(), formations.unwrap_or_default());
        editor::save(&cartridge_file(&dirs()), &root(), editor::Edits { players, techniques, teams, matches, items, shops, rules, formations })
    })
    .await
}
