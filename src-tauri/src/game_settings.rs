//! The game's settings that the launcher keeps (roadmap 2.3.e): a fixed list of keys of
//! `ie2firestorm.ini`, each with the values the game accepts and its default (the game's own,
//! `runtime/src/config.cpp` of the engine). A missing or unknown value reads as the default; a
//! value outside the list is refused. The game reads them when it starts.
//!
//! The settings here: the language (of the launcher and of the pause menu), the button icons
//! (the launcher's hints and the pause menu's), the controls (`[keyboard]` and `[gamepad]`) and the display (`[video]`, Settings >
//! Display). The pause menu also sets the controls and the display: both read and write the
//! same file, the pause menu applying them at once, the launcher at the next start. Sound and
//! the port's features are set in the pause menu only; the volume, the fast-forward speed and
//! the rewind's length are listed too, for the game catalogs' page (catalog.rs). The Discord presence is not a setting:
//! the launcher and the game always show it (an older file's `ui.discord_presence` is not read).
//!
//! Which files a setting goes to (owner's rule of 2026-12-21): the player's preferences are
//! common to every game (`for_all_games`: controls, button icons, the pause menu's language,
//! volume, full screen, vsync, widescreen, screen filter, window size, rewind length); what
//! depends on the PC's power or on the game (3D resolution, anti-aliasing, FSR, texture
//! smoothing, frames in between, renderer, frame cap, screen layout, IE3's own options) is common
//! to the versions of one game only (`ie2firestorm.ini` and `ie2blizzard.ini`, every region), so
//! a heavier game can keep a lower 3D resolution. The launcher writes a change to the current
//! version's file and to the existing files it concerns (`propagate`); the game itself writes only
//! the file of the version it plays, so when it closes the launcher copies what that file holds
//! the same way (`sync_shared`), and a version chosen for the first time starts with its game's
//! settings, or the common ones of another game (`seed_shared`). A setting another game does not
//! take (a DS-only key on IE3) is left out there.

use crate::error::fail;
use crate::cartridge::versions;
use crate::game::{ini, ini_get, ini_of, ini_set, version};
use std::collections::BTreeMap;
use std::path::Path;

/// What a setting accepts.
enum Kind {
    /// One of these words.
    Choice(&'static [&'static str]),
    /// A whole number in this range.
    Range(i64, i64),
    /// A whole number in this range, or this word (`resolution_3d = auto`).
    RangeOr(i64, i64, &'static str),
    /// A language's code (`fr`, `pt-BR`), whatever the languages of the game: the pause menu shows in
    /// English in one it does not have, in every kit, so a new language needs nothing here.
    Language,
}

struct Setting {
    section: &'static str,
    key: &'static str,
    kind: Kind,
    default: &'static str,
}

const BOOL: Kind = Kind::Choice(&["true", "false"]);

const SETTINGS: &[Setting] = &[
    Setting { section: "ui", key: "language", kind: Kind::Language, default: "en" },
    Setting { section: "ui", key: "button_icons", kind: Kind::Choice(&["auto", "xbox", "playstation", "nintendo", "keyboard"]), default: "auto" },
    // Display (the engine's runtime/src/config.cpp, [video]).
    Setting { section: "video", key: "fullscreen", kind: BOOL, default: "true" },
    Setting { section: "video", key: "layout", kind: Kind::Choice(&["stacked", "side-by-side", "single", "hybrid"]), default: "hybrid" },
    Setting { section: "video", key: "swap_screens", kind: BOOL, default: "false" },
    Setting { section: "video", key: "wide_side", kind: Kind::Choice(&["left", "right"]), default: "left" },
    // One setting widens the window's layout and the 3D at once; layout is used when it is off.
    // Auto picks 16:9, 16:10, 21:9 or off from the screen's shape (the game's rule).
    Setting { section: "video", key: "widescreen", kind: Kind::Choice(&["auto", "16:9", "16:10", "21:9", "off"]), default: "auto" },
    Setting { section: "video", key: "second_window", kind: BOOL, default: "false" },
    Setting { section: "video", key: "window_scale", kind: Kind::Range(1, 4), default: "2" },
    Setting { section: "video", key: "integer_scale", kind: BOOL, default: "false" },
    Setting { section: "video", key: "vsync", kind: Kind::Choice(&["auto", "on", "off"]), default: "auto" },
    // Presentation frame rate cap: 60 (default) or 30 (for external frame generation tools).
    Setting { section: "video", key: "fps_cap", kind: Kind::Choice(&["60", "30"]), default: "60" },
    // Auto: the game picks, while it runs, the highest scale the processor keeps at full speed
    // (up to 8); the default stays 2.
    Setting { section: "video", key: "resolution_3d", kind: Kind::RangeOr(1, 10, "auto"), default: "2" },
    Setting { section: "video", key: "filter", kind: Kind::Choice(&["nearest", "linear", "sharp", "lcd"]), default: "nearest" },
    Setting { section: "video", key: "interpolate_3d", kind: BOOL, default: "false" },
    Setting { section: "video", key: "smooth_textures", kind: BOOL, default: "false" },
    Setting { section: "video", key: "api", kind: Kind::Choice(&["auto", "d3d11", "d3d12", "vulkan", "metal", "opengl"]), default: "auto" },
    Setting { section: "video", key: "post_aa", kind: Kind::Choice(&["off", "fxaa", "smaa"]), default: "off" },
    Setting { section: "video", key: "upscaler", kind: Kind::Choice(&["off", "fsr1"]), default: "off" },
    // Sound and speed ([audio] and [game]): set in the pause menu, and on a game catalog's page
    // (catalog.rs, the catalog's settings).
    Setting { section: "audio", key: "volume", kind: Kind::Range(0, 100), default: "35" },
    Setting { section: "game", key: "fast_forward_speed", kind: Kind::Range(2, 10), default: "4" },
    Setting { section: "game", key: "rewind_seconds", kind: Kind::Range(5, 120), default: "30" },
    // The controller's stylus cursor ([gamepad] of runtime/src/config.cpp): the stick that moves
    // it over the bottom screen, its speed and its acceleration.
    Setting { section: "gamepad", key: "cursor_stick", kind: Kind::Choice(&["right", "left", "off"]), default: "right" },
    Setting { section: "gamepad", key: "cursor_speed", kind: Kind::Range(1, 10), default: "4" },
    Setting { section: "gamepad", key: "cursor_acceleration", kind: BOOL, default: "true" },
    // Inazuma Eleven 3 (3DS engine, ie_config.cpp): console language, HUD/camera/PiP, mono/latency.
    Setting { section: "game", key: "language", kind: Kind::Choice(&["auto", "en", "fr", "de", "it", "es"]), default: "auto" },
    Setting { section: "video", key: "hud_size", kind: Kind::Range(50, 120), default: "80" },
    Setting { section: "video", key: "camera_zoom", kind: Kind::Range(60, 120), default: "90" },
    Setting { section: "video", key: "pip", kind: BOOL, default: "true" },
    Setting { section: "audio", key: "mono", kind: BOOL, default: "false" },
    Setting { section: "audio", key: "latency", kind: Kind::Range(0, 2), default: "1" },
    // Accessibility (the pause menu's General page, [accessibility] of the engine's config.cpp):
    // colour-vision filter and its strength, the pause menu's size, high contrast, softer
    // flashes, a press instead of a held key. A player's preference: common to every game.
    Setting { section: "accessibility", key: "color_filter", kind: Kind::Choice(&["off", "protanopia", "deuteranopia", "tritanopia"]), default: "off" },
    Setting { section: "accessibility", key: "color_strength", kind: Kind::Range(0, 100), default: "100" },
    Setting { section: "accessibility", key: "ui_scale", kind: Kind::Range(75, 200), default: "100" },
    Setting { section: "accessibility", key: "high_contrast", kind: BOOL, default: "false" },
    Setting { section: "accessibility", key: "reduce_flashes", kind: BOOL, default: "false" },
    Setting { section: "accessibility", key: "hold_toggles", kind: BOOL, default: "false" },
    // Photo mode and goal replays (the pause menu's Photo page, [photo]; Solo only).
    Setting { section: "photo", key: "size", kind: Kind::Range(1, 4), default: "4" },
    Setting { section: "photo", key: "replay_offer", kind: BOOL, default: "true" },
    Setting { section: "photo", key: "replay_seconds", kind: Kind::Range(4, 15), default: "10" },
    Setting { section: "photo", key: "replay_speed", kind: Kind::Choice(&["100", "50", "25"]), default: "50" },
    // Speedrun timer and match statistics (the pause menu's Speedrun and Match pages, [ui]).
    Setting { section: "ui", key: "match_stats", kind: BOOL, default: "true" },
    Setting { section: "ui", key: "speedrun_timer", kind: BOOL, default: "false" },
    Setting { section: "ui", key: "speedrun_corner", kind: Kind::Choice(&["top_left", "top_right", "bottom_left", "bottom_right"]), default: "top_left" },
    // Match difficulty (IE1 and IE2, never online): the rival team presses, marks and makes runs.
    Setting { section: "game", key: "match_difficulty", kind: Kind::Choice(&["normal", "hard", "expert"]), default: "normal" },
];

/// The features a game's engine may not have yet. `has.<feature>` tells the Settings page which
/// ones this game has: the DS engine has them all; the 3DS engine has those marked `true` in every
/// kit the launcher prepares, and the others only once its file holds the key the engine writes.
/// A feature every kit has never waits for the file: IE3's file does not exist before its first
/// start, which must already have the player's accessibility settings (`seed_shared`).
const FEATURES: &[(&str, &str, &str, bool)] = &[
    ("accessibility", "accessibility", "color_filter", true),
    ("photo", "photo", "size", true),
    ("speedrun", "ui", "speedrun_timer", true),
    ("match_stats", "ui", "match_stats", true),
    ("match_difficulty", "game", "match_difficulty", false),
];

/// Whether the 3DS engine has a feature: in every kit, or because it wrote its key in this file.
fn has_3ds(text: &str, name: &str) -> bool {
    FEATURES.iter().any(|(n, section, key, every_kit)| *n == name && (*every_kit || ini_get(text, section, key).is_some()))
}

/// Whether the game of this file takes the setting (a 3DS engine without the feature does not).
fn takes(text: &str, id: &str, is_3ds: bool) -> bool {
    !is_3ds || id != "game.match_difficulty" || has_3ds(text, "match_difficulty")
}

fn find(id: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|s| format!("{}.{}", s.section, s.key) == id)
}

/// Whether a setting is common to every game (owner's rule of 2026-12-21): the player's
/// preferences — the controls, the button icons, the pause menu's language, the sound's volume,
/// full screen, vsync, widescreen, the screen filter, the window's size and the rewind's length.
/// Every other setting depends on the PC's power or on the game (3D resolution, anti-aliasing,
/// FSR, texture smoothing, frames in between, the renderer, the frame cap, the screens' layout,
/// IE3's own options): it is common to the versions of one game (`ie2firestorm.ini` and
/// `ie2blizzard.ini`, every region), not to the other games.
pub fn for_all_games(id: &str) -> bool {
    id.starts_with("keyboard.")
        || id.starts_with("gamepad.")
        || matches!(
            id,
            "ui.language"
                | "ui.button_icons"
                | "audio.volume"
                | "video.fullscreen"
                | "video.vsync"
                | "video.widescreen"
                | "video.filter"
                | "video.window_scale"
                | "video.integer_scale"
                | "game.rewind_seconds"
        )
        || id.starts_with("accessibility.")
}

/// The settings written to the other versions of the game: all of them (each is common to a
/// game's versions at least).
pub fn shared(id: &str) -> bool {
    find(id).is_some() || id.starts_with("keyboard.") || id.starts_with("gamepad.")
}

/// An action of `[keyboard]` and `[gamepad]`, with the game's defaults (`runtime/src/config.cpp`
/// of the engine; keys by their place on a US keyboard, SDL scancode names).
struct Action {
    key: &'static str,
    keyboard: &'static str,
    gamepad: &'static str,
    /// The keyboard's default before `by_position` (engine 0.1.60 and older), SDL key names.
    old_keyboard: &'static str,
}

const ACTIONS: &[Action] = &[
    Action { key: "A", keyboard: "V", gamepad: "east", old_keyboard: "X" },
    Action { key: "B", keyboard: "C", gamepad: "south", old_keyboard: "Z" },
    Action { key: "X", keyboard: "X", gamepad: "north", old_keyboard: "S" },
    Action { key: "Y", keyboard: "Z", gamepad: "west", old_keyboard: "A" },
    Action { key: "L", keyboard: "Q", gamepad: "leftshoulder", old_keyboard: "Q" },
    Action { key: "R", keyboard: "E", gamepad: "rightshoulder", old_keyboard: "W" },
    Action { key: "START", keyboard: "Return", gamepad: "start", old_keyboard: "Return" },
    Action { key: "SELECT", keyboard: "Left Shift, Right Shift, Backspace", gamepad: "back", old_keyboard: "Right Shift, Backspace" },
    Action { key: "UP", keyboard: "W, Up", gamepad: "dpup, lefty-", old_keyboard: "Up" },
    Action { key: "DOWN", keyboard: "S, Down", gamepad: "dpdown, lefty+", old_keyboard: "Down" },
    Action { key: "LEFT", keyboard: "A, Left", gamepad: "dpleft, leftx-", old_keyboard: "Left" },
    Action { key: "RIGHT", keyboard: "D, Right", gamepad: "dpright, leftx+", old_keyboard: "Right" },
    Action { key: "menu", keyboard: "Escape", gamepad: "guide", old_keyboard: "Escape" },
    Action { key: "fast_forward", keyboard: "Tab", gamepad: "righttrigger", old_keyboard: "Tab" },
    Action { key: "fast_forward_toggle", keyboard: "F2", gamepad: "", old_keyboard: "F2" },
    Action { key: "turbo", keyboard: "F", gamepad: "", old_keyboard: "C" },
    Action { key: "turbo_toggle", keyboard: "F3", gamepad: "", old_keyboard: "F3" },
    Action { key: "screenshot", keyboard: "F12", gamepad: "", old_keyboard: "F12" },
    Action { key: "debug_dump", keyboard: "F8", gamepad: "", old_keyboard: "F8" },
    Action { key: "fullscreen", keyboard: "F11", gamepad: "", old_keyboard: "F11" },
    Action { key: "save_state", keyboard: "F5", gamepad: "", old_keyboard: "F5" },
    Action { key: "load_state", keyboard: "F9", gamepad: "", old_keyboard: "F9" },
    Action { key: "state_slot_prev", keyboard: "F6", gamepad: "", old_keyboard: "F6" },
    Action { key: "state_slot_next", keyboard: "F7", gamepad: "", old_keyboard: "F7" },
    Action { key: "rewind", keyboard: "R", gamepad: "lefttrigger", old_keyboard: "R" },
    Action { key: "pause", keyboard: "P", gamepad: "", old_keyboard: "P" },
    Action { key: "swap_screens", keyboard: "F4", gamepad: "", old_keyboard: "F4" },
    // Solo only: photo mode and the last goal again (the pause menu's Photo page).
    Action { key: "photo_mode", keyboard: "F10", gamepad: "", old_keyboard: "F10" },
    Action { key: "goal_replay", keyboard: "G", gamepad: "", old_keyboard: "G" },
    // The stylus at the controller's cursor: held down, or a short tap.
    Action { key: "touch", keyboard: "", gamepad: "leftstick", old_keyboard: "" },
    Action { key: "touch_tap", keyboard: "", gamepad: "rightstick", old_keyboard: "" },
    // Nintendo 3DS extra triggers and Circle Pad (ie_config.cpp).
    Action { key: "ZL", keyboard: "1", gamepad: "lefttrigger", old_keyboard: "1" },
    Action { key: "ZR", keyboard: "3", gamepad: "righttrigger", old_keyboard: "3" },
    Action { key: "CIRCLE_UP", keyboard: "W", gamepad: "", old_keyboard: "W" },
    Action { key: "CIRCLE_DOWN", keyboard: "S", gamepad: "", old_keyboard: "S" },
    Action { key: "CIRCLE_LEFT", keyboard: "A", gamepad: "", old_keyboard: "A" },
    Action { key: "CIRCLE_RIGHT", keyboard: "D", gamepad: "", old_keyboard: "D" },
];

/// Actions supported by the Nintendo 3DS engine (`ie_config.cpp`, `kDefaultBindings`).
pub const ACTIONS_3DS: &[&str] = &[
    "A", "B", "X", "Y", "L", "R", "ZL", "ZR", "START", "SELECT",
    "UP", "DOWN", "LEFT", "RIGHT",
    "CIRCLE_UP", "CIRCLE_DOWN", "CIRCLE_LEFT", "CIRCLE_RIGHT",
    "menu", "fullscreen", "screenshot", "swap_screens",
    "fast_forward", "fast_forward_toggle", "rewind", "turbo", "turbo_toggle", "pause", "debug_dump",
    "save_state", "load_state", "state_slot_prev", "state_slot_next", "photo_mode", "goal_replay",
    "touch", "touch_tap",
];

/// Buttons a Nintendo DS does not have: never written in a DS game's file.
const ONLY_3DS: &[&str] = &["ZL", "ZR", "CIRCLE_UP", "CIRCLE_DOWN", "CIRCLE_LEFT", "CIRCLE_RIGHT"];

fn action(key: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.key == key)
}

fn action_for(key: &str, is_3ds: bool) -> Option<&'static Action> {
    action(key).filter(|a| if is_3ds { ACTIONS_3DS.contains(&a.key) } else { !ONLY_3DS.contains(&a.key) })
}

/// The SDL scancode names a key may have (`SDL_GetScancodeName`): the keys of a PC keyboard.
const KEY_NAMES: &[&str] = &[
    "Return", "Escape", "Backspace", "Tab", "Space", "-", "=", "[", "]", "\\", "#", ";", "'", "`", ",", ".", "/", "CapsLock",
    "PrintScreen", "ScrollLock", "Pause", "Insert", "Home", "PageUp", "Delete", "End", "PageDown", "Right", "Left", "Down", "Up",
    "Numlock", "Keypad /", "Keypad *", "Keypad -", "Keypad +", "Keypad Enter", "Keypad 1", "Keypad 2", "Keypad 3", "Keypad 4",
    "Keypad 5", "Keypad 6", "Keypad 7", "Keypad 8", "Keypad 9", "Keypad 0", "Keypad .", "NonUSBackslash", "Application",
    "Left Ctrl", "Left Shift", "Left Alt", "Left GUI", "Right Ctrl", "Right Shift", "Right Alt", "Right GUI",
];

fn key_name_ok(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let single = n.len() == 1 && n.chars().all(|c| c.is_ascii_alphanumeric());
    let function = n.strip_prefix('f').and_then(|d| d.parse::<u8>().ok()).is_some_and(|d| (1..=24).contains(&d));
    single || function || KEY_NAMES.iter().any(|k| k.eq_ignore_ascii_case(name))
}

/// The gamepad inputs the game reads (`runtime/src/host.cpp`): buttons by position or SDL name,
/// a stick's axis with + or -, a trigger.
const PAD_BUTTONS: &[&str] = &[
    "south", "east", "west", "north", "a", "b", "x", "y", "back", "guide", "start", "leftstick", "rightstick", "leftshoulder",
    "rightshoulder", "dpup", "dpdown", "dpleft", "dpright", "misc1", "paddle1", "paddle2", "paddle3", "paddle4", "touchpad",
];

fn pad_name_ok(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if PAD_BUTTONS.contains(&n.as_str()) || n == "lefttrigger" || n == "righttrigger" {
        return true;
    }
    n.strip_suffix(['+', '-']).is_some_and(|axis| ["leftx", "lefty", "rightx", "righty", "lefttrigger", "righttrigger"].contains(&axis))
}

/// "A, Left" → its items, trimmed, without empty ones.
fn items(value: &str) -> Vec<&str> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()
}

/// A binding value, as the game writes it, if every item is an input the game knows.
fn binding_value(section: &str, value: &str) -> Option<String> {
    let ok: fn(&str) -> bool = if section == "keyboard" { key_name_ok } else { pad_name_ok };
    let list = items(value);
    list.iter().all(|i| ok(i)).then(|| list.join(", "))
}

fn same_items(a: &str, b: &str) -> bool {
    let (a, b) = (items(a), items(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

fn default_3ds_binding(section: &str, key: &str) -> Option<&'static str> {
    match (section, key) {
        ("keyboard", "UP") => Some("Up"),
        ("keyboard", "DOWN") => Some("Down"),
        ("keyboard", "LEFT") => Some("Left"),
        ("keyboard", "RIGHT") => Some("Right"),
        ("gamepad", "UP") => Some("dpup"),
        ("gamepad", "DOWN") => Some("dpdown"),
        ("gamepad", "LEFT") => Some("dpleft"),
        ("gamepad", "RIGHT") => Some("dpright"),
        // The triggers are rewind and fast forward, as on DS: IE3 never reads ZL and ZR.
        ("gamepad", "ZL" | "ZR") => Some(""),
        _ => None,
    }
}

/// The controls of the file, `"keyboard.A" → "V"` and `"gamepad.A" → "east"`, defaults for the
/// missing ones. `keyboard.by_position` is "false" for a file of an older game whose keys are
/// still the names its layout printed (the game moves them over when it starts): keys at the
/// old defaults read as the new ones, the others as they are, for the window to place them.
fn read_controls(text: &str, out: &mut BTreeMap<String, String>, is_3ds: bool) {
    let by_position = ini_get(text, "keyboard", "by_position").map(|v| v.to_lowercase());
    let old_file = !is_3ds && by_position.is_none() && ACTIONS.iter().any(|a| ini_get(text, "keyboard", a.key).is_some());
    let by_position = match by_position.as_deref() {
        Some("false") | Some("0") | Some("no") => false,
        Some(_) => true,
        None => !old_file,
    };
    // Engine 0.1.61: the left trigger moved from turbo to rewind; a file with the old pair shows
    // the new one (the game rewrites it at its next start).
    let old_pad = !is_3ds
        && ini_get(text, "gamepad", "turbo").is_some_and(|v| v.trim().eq_ignore_ascii_case("lefttrigger"))
        && ini_get(text, "gamepad", "rewind").is_none_or(|v| v.trim().is_empty());
    for a in ACTIONS {
        let kb_default = if is_3ds { default_3ds_binding("keyboard", a.key).unwrap_or(a.keyboard) } else { a.keyboard };
        let mut key = ini_get(text, "keyboard", a.key).and_then(|v| binding_value("keyboard", &v)).unwrap_or_else(|| kb_default.to_string());
        if old_file && same_items(&key, a.old_keyboard) {
            key = a.keyboard.to_string();
        }
        out.insert(format!("keyboard.{}", a.key), key);
        let pad_default = if is_3ds { default_3ds_binding("gamepad", a.key).unwrap_or(a.gamepad) } else { a.gamepad };
        let mut pad = ini_get(text, "gamepad", a.key).and_then(|v| binding_value("gamepad", &v)).unwrap_or_else(|| pad_default.to_string());
        if old_pad && (a.key == "turbo" || a.key == "rewind") {
            pad = a.gamepad.to_string();
        }
        out.insert(format!("gamepad.{}", a.key), pad);
    }
    out.insert("keyboard.by_position".into(), by_position.to_string());
}

fn accepts(s: &Setting, value: &str) -> bool {
    match s.kind {
        Kind::Choice(list) => list.contains(&value),
        Kind::Range(lo, hi) => value.parse::<i64>().is_ok_and(|n| (lo..=hi).contains(&n)),
        Kind::RangeOr(lo, hi, word) => value == word || value.parse::<i64>().is_ok_and(|n| (lo..=hi).contains(&n)),
        Kind::Language => {
            let mut parts = value.split('-');
            parts.next().is_some_and(|p| (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase()))
                && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        }
    }
}

/// Every setting, `"section.key" → value`, from the game's text (`ie2firestorm.ini`).
pub fn read_text(text: &str) -> BTreeMap<String, String> {
    read_text_for(text, false)
}

/// Every setting from the game's text, using Nintendo 3DS defaults when `is_3ds` is true.
pub fn read_text_for(text: &str, is_3ds: bool) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = SETTINGS
        .iter()
        .map(|s| {
            let v = ini_get(text, s.section, s.key).map(|v| v.to_lowercase()).filter(|v| accepts(s, v));
            (format!("{}.{}", s.section, s.key), v.unwrap_or_else(|| s.default.to_string()))
        })
        .collect();
    // An older file's wide_layout, as the game reads it: true is hybrid, false stacked.
    if ini_get(text, "video", "layout").is_none() {
        if let Some(wide) = ini_get(text, "video", "wide_layout") {
            out.insert("video.layout".into(), if wide.eq_ignore_ascii_case("false") { "stacked" } else { "hybrid" }.into());
        }
    }
    // An older file's wide layouts, as the game moves them over: layout = wide is widescreen
    // 16:9, ultrawide 21:9, both with the hybrid layout (an old widescreen = true or false is off).
    if let Some(wide) = old_wide(text) {
        out.insert("video.widescreen".into(), wide.into());
        out.insert("video.layout".into(), "hybrid".into());
    } else if ini_get(text, "video", "widescreen")
        .is_some_and(|v| ["true", "false", "1", "0", "yes", "no"].contains(&v.to_lowercase().as_str()))
    {
        out.insert("video.widescreen".into(), "off".into());
    }
    // The 3DS engine ships SPIR-V and Metal MSL shaders (no DXIL), so legacy `api = d3d12`
    // configs fall back cleanly to `auto` (Vulkan/Metal) just like `sdl.cpp` / `pause_menu.cpp`.
    if is_3ds && out.get("video.api").map(String::as_str) == Some("d3d12") {
        out.insert("video.api".into(), "auto".into());
    }
    for (name, ..) in FEATURES {
        out.insert(format!("has.{name}"), (!is_3ds || has_3ds(text, name)).to_string());
    }
    read_controls(text, &mut out, is_3ds);
    out
}

/// The widescreen of an older file's layout = wide or ultrawide.
fn old_wide(text: &str) -> Option<&'static str> {
    match ini_get(text, "video", "layout")?.to_lowercase().as_str() {
        "wide" => Some("16:9"),
        "ultrawide" => Some("21:9"),
        _ => None,
    }
}

/// The text with these settings changed; refuses an unknown setting or a value it does not accept.
/// DS settings only; the app itself calls `write_text_for`, this short form is kept for the tests.
#[cfg(test)]
pub fn write_text(text: &str, changes: &BTreeMap<String, String>) -> Result<String, String> {
    write_text_for(text, changes, false)
}

/// The text with these settings changed, using Nintendo 3DS rules when `is_3ds` is true.
pub fn write_text_for(text: &str, changes: &BTreeMap<String, String>, is_3ds: bool) -> Result<String, String> {
    let mut out = text.to_string();
    let mut keys_written = false;
    for (id, value) in changes {
        let bad = || String::from(fail("settings.badValue").with("id", id).with("value", value.trim()));
        let setting = find(id);
        if let (None, Some((section @ ("keyboard" | "gamepad"), key))) = (setting, id.split_once('.')) {
            if section == "keyboard" && key == "by_position" {
                // Always true once the launcher writes keys (below); false is refused.
                if value.trim() != "true" {
                    return Err(bad());
                }
                continue;
            }
            action_for(key, is_3ds).ok_or_else(|| String::from(fail("settings.unknown").with("id", id)))?;
            let v = binding_value(section, value).ok_or_else(bad)?;
            out = ini_set(&out, section, key, &v);
            keys_written |= section == "keyboard";
            continue;
        }
        let s = setting.ok_or_else(|| String::from(fail("settings.unknown").with("id", id)))?;
        if !takes(text, id, is_3ds) {
            return Err(fail("settings.unknown").with("id", id).into());
        }
        let value = value.trim().to_lowercase();
        if !accepts(s, &value) || (is_3ds && id == "video.api" && value == "d3d12") {
            return Err(fail("settings.badValue").with("id", id).with("value", &value).into());
        }
        out = ini_set(&out, s.section, s.key, &value);
    }
    // The game would read an older wide layout again as widescreen: the file says it the new way.
    if let Some(wide) = old_wide(&out) {
        if !changes.contains_key("video.widescreen") {
            out = ini_set(&out, "video", "widescreen", wide);
        }
        if !changes.contains_key("video.layout") {
            out = ini_set(&out, "video", "layout", "hybrid");
        }
    }
    let had_old_keys = !is_3ds && ini_get(text, "keyboard", "by_position").is_none() && ACTIONS.iter().any(|a| ini_get(text, "keyboard", a.key).is_some());
    if keys_written {
        // Keys from the launcher are named by their place. An older DS file's other keys are
        // written as read (the old defaults as the new ones), so that the whole section agrees.
        if had_old_keys {
            let now = read_text(&out);
            for a in ACTIONS {
                let id = format!("keyboard.{}", a.key);
                if !changes.contains_key(&id) {
                    out = ini_set(&out, "keyboard", a.key, &now[&id]);
                }
            }
        }
        out = ini_set(&out, "keyboard", "by_position", "true");
    }
    Ok(out)
}

pub fn read(root: &Path) -> BTreeMap<String, String> {
    read_text_for(&std::fs::read_to_string(ini(root)).unwrap_or_default(), version().is_3ds())
}

pub fn write(root: &Path, changes: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    write_for(root, version(), changes)
}

/// Writes `changes` to `current`'s INI file and to the existing files of the game's other
/// versions, and those common to every game to the other games' existing files
/// (`for_all_games`), without depending on global `game::version()` state.
pub fn write_for(root: &Path, current: &crate::cartridge::Version, changes: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let path = ini_of(root, current);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let out = write_text_for(&text, changes, current.is_3ds())?;
    std::fs::create_dir_all(root).map_err(|e| String::from(fail("fs.writeFailed").with("path", root.display()).detail(e)))?;
    std::fs::write(&path, &out).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))?;
    let shared_changes: BTreeMap<String, String> = changes.iter().filter(|(id, _)| shared(id)).map(|(k, v)| (k.clone(), v.clone())).collect();
    propagate(root, current, &shared_changes)?;
    Ok(read_text_for(&out, current.is_3ds()))
}

/// The settings also go to the game's other versions that have a file, and those common to
/// every game (`for_all_games`) to the other games' files too; a setting another game does not
/// take (IE3's ZL and ZR on a DS game) is left out there.
fn propagate(root: &Path, current: &crate::cartridge::Version, changes: &BTreeMap<String, String>) -> Result<(), String> {
    if changes.is_empty() {
        return Ok(());
    }
    let common: BTreeMap<String, String> = changes.iter().filter(|(id, _)| for_all_games(id)).map(|(k, v)| (k.clone(), v.clone())).collect();
    // The same controls as the other console names them, for its games.
    let now = read_text_for(&std::fs::read_to_string(ini_of(root, current)).unwrap_or_default(), current.is_3ds());
    let other_console = for_other_console(&common, &now, current.is_3ds());
    for v in versions().iter().filter(|v| v.code != current.code) {
        let to_apply = if v.is_3ds() != current.is_3ds() {
            &other_console
        } else if v.game == current.game {
            changes
        } else {
            &common
        };
        if to_apply.is_empty() {
            continue;
        }
        let other = ini_of(root, v);
        let Ok(text) = std::fs::read_to_string(&other) else { continue };
        let out = write_accepted(&text, to_apply, v.is_3ds())?;
        if out != text {
            std::fs::write(&other, &out).map_err(|e| String::from(fail("fs.writeFailed").with("path", other.display()).detail(e)))?;
        }
    }
    Ok(())
}

/// Settings common to every game, as a game of the other console takes them. The directions are
/// one control on DS (`UP = W, Up`; `dpup, lefty-`) and two on 3DS: the Circle Pad (`CIRCLE_UP = W`,
/// and the controller's left stick, always) and the +Control Pad (`UP = Up`; `dpup`). Copied as they
/// are, IE3's would take W A S D and the left stick away from the DS games. `now` holds every
/// setting of the file they come from (the half of a direction that did not change).
fn for_other_console(changes: &BTreeMap<String, String>, now: &BTreeMap<String, String>, from_3ds: bool) -> BTreeMap<String, String> {
    const DIRECTIONS: [(&str, &str, &str, &str); 4] =
        [("UP", "CIRCLE_UP", "Up", "lefty-"), ("DOWN", "CIRCLE_DOWN", "Down", "lefty+"), ("LEFT", "CIRCLE_LEFT", "Left", "leftx-"), ("RIGHT", "CIRCLE_RIGHT", "Right", "leftx+")];
    let mut out = changes.clone();
    for (pad, circle, arrow, stick) in DIRECTIONS {
        for device in ["keyboard", "gamepad"] {
            let (pad_id, circle_id) = (format!("{device}.{pad}"), format!("{device}.{circle}"));
            let (pad_new, circle_new) = (out.remove(&pad_id), out.remove(&circle_id));
            if from_3ds {
                if pad_new.is_none() && circle_new.is_none() {
                    continue;
                }
                let value = |new: Option<String>, id: &str| new.or_else(|| now.get(id).cloned()).unwrap_or_default();
                let (pad_value, circle_value) = (value(pad_new, &pad_id), value(circle_new, &circle_id));
                let both = if device == "keyboard" { [items(&circle_value), items(&pad_value)] } else { [items(&pad_value), items(&circle_value)] };
                let mut list: Vec<&str> = Vec::new();
                for i in both.concat().into_iter().chain((device == "gamepad").then_some(stick)) {
                    if !list.iter().any(|l| l.eq_ignore_ascii_case(i)) {
                        list.push(i);
                    }
                }
                out.insert(pad_id, list.join(", "));
            } else if let Some(value) = pad_new {
                // The arrow keys and the controller's buttons are the +Control Pad's, the other keys
                // the Circle Pad's; a half with nothing keeps what the 3DS game has.
                let (on_pad, on_circle): (Vec<&str>, Vec<&str>) =
                    items(&value).into_iter().filter(|i| !i.eq_ignore_ascii_case(stick)).partition(|i| device == "gamepad" || i.eq_ignore_ascii_case(arrow));
                for (id, list) in [(pad_id, on_pad), (circle_id, on_circle)] {
                    if !list.is_empty() {
                        out.insert(id, list.join(", "));
                    }
                }
            }
        }
    }
    out
}

/// `write_text_for` with only the settings this file's game takes: the others are skipped.
fn write_accepted(text: &str, changes: &BTreeMap<String, String>, is_3ds: bool) -> Result<String, String> {
    if let Ok(out) = write_text_for(text, changes, is_3ds) {
        return Ok(out);
    }
    let mut out = text.to_string();
    for (id, value) in changes {
        if let Ok(next) = write_text_for(&out, &BTreeMap::from([(id.clone(), value.clone())]), is_3ds) {
            out = next;
        }
    }
    Ok(out)
}

/// Whether a settings file holds the game's controls (a `[keyboard]` or `[gamepad]` section).
fn has_controls(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim();
        l.eq_ignore_ascii_case("[keyboard]") || l.eq_ignore_ascii_case("[gamepad]")
    })
}

/// The settings a file holds, ready to be written to the game's other versions' files (and,
/// for those common to every game, to the other games'): the ones written in it, never the
/// defaults of the missing ones. An older file's keys (engine 0.1.60 and before: keys by name)
/// are not copied; the language stays the launcher's choice.
fn shared_of(text: &str, is_3ds: bool) -> BTreeMap<String, String> {
    let all = read_text_for(text, is_3ds);
    let old_keys = all.get("keyboard.by_position").map(String::as_str) == Some("false");
    all.into_iter()
        .filter(|(id, _)| shared(id) && id != "keyboard.by_position" && id != "ui.language")
        .filter(|(id, _)| !(old_keys && id.starts_with("keyboard.")))
        .filter(|(id, _)| id.split_once('.').is_some_and(|(section, key)| ini_get(text, section, key).is_some()))
        .collect()
}

/// The settings the game's pause menu changed, after the game closed: the game writes only the
/// file of the version it played, the launcher copies them to the game's other versions' files,
/// and those common to every game to the other games' files, as when they are changed in Settings.
pub fn sync_shared(root: &Path, current: &crate::cartridge::Version) -> Result<(), String> {
    let text = std::fs::read_to_string(ini_of(root, current)).unwrap_or_default();
    propagate(root, current, &shared_of(&text, current.is_3ds()))
}

/// A version chosen for the first time gets the settings already set: its game's (those of the
/// most recent file of another version of the same game), else those common to every game from
/// the most recent file of another game. Without them its file, made by the game at its first
/// start, would hold the defaults. Nothing changes when the version's file already holds
/// controls (it was played), or when no other file holds any setting.
pub fn seed_shared(root: &Path, current: &crate::cartridge::Version) -> Result<(), String> {
    let path = ini_of(root, current);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if has_controls(&text) {
        return Ok(());
    }
    let newest = |same_game: bool| {
        versions()
            .iter()
            .filter(|v| v.code != current.code)
            .filter(|v| (v.game == current.game && v.is_3ds() == current.is_3ds()) == same_game)
            .filter_map(|v| {
                let p = ini_of(root, v);
                let text = std::fs::read_to_string(&p).ok()?;
                let mut changes = shared_of(&text, v.is_3ds());
                if !same_game {
                    changes.retain(|id, _| for_all_games(id));
                }
                if v.is_3ds() != current.is_3ds() {
                    changes = for_other_console(&changes, &read_text_for(&text, v.is_3ds()), v.is_3ds());
                }
                let modified = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                (!changes.is_empty()).then_some((modified, changes))
            })
            .max_by_key(|(modified, _)| *modified)
    };
    let Some((_, changes)) = newest(true).or_else(|| newest(false)) else { return Ok(()) };
    let out = write_accepted(&text, &changes, current.is_3ds())?;
    std::fs::create_dir_all(root).map_err(|e| String::from(fail("fs.writeFailed").with("path", root.display()).detail(e)))?;
    std::fs::write(&path, &out).map_err(|e| String::from(fail("fs.writeFailed").with("path", path.display()).detail(e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(id: &str, v: &str) -> BTreeMap<String, String> {
        BTreeMap::from([(id.to_string(), v.to_string())])
    }

    #[test]
    fn left_trigger_moves_to_rewind() {
        let fresh = read_text("");
        assert_eq!(fresh["gamepad.turbo"], "");
        assert_eq!(fresh["gamepad.rewind"], "lefttrigger");
        assert_eq!(fresh["gamepad.fast_forward"], "righttrigger");
        let old = read_text("[gamepad]\nturbo = lefttrigger\nrewind =\n");
        assert_eq!(old["gamepad.turbo"], "");
        assert_eq!(old["gamepad.rewind"], "lefttrigger");
        let chosen = read_text("[gamepad]\nturbo = lefttrigger\nrewind = rightshoulder\n");
        assert_eq!(chosen["gamepad.turbo"], "lefttrigger");
        assert_eq!(chosen["gamepad.rewind"], "rightshoulder");
    }

    #[test]
    fn defaults_and_bad_values() {
        let got = read_text("[ui]\nlanguage = portuguese!\ndiscord_presence = FALSE\n");
        assert_eq!(got["ui.language"], "en");
        assert!(!got.contains_key("ui.discord_presence"), "no longer a setting");
        assert_eq!(got["ui.button_icons"], "auto");
        assert_eq!(got["video.fullscreen"], "true");
        assert_eq!(got["video.widescreen"], "auto");
        assert_eq!(got["video.fps_cap"], "60");
        assert_eq!(got["video.second_window"], "false");
        assert_eq!(read_text("[ui]\nlanguage = fr\n")["ui.language"], "fr", "a saved value is kept");
        // 2 settings, 17 display ones, 3 audio/game DS ones, 3 of the stylus cursor, 6 IE3/3DS ones,
        // 6 accessibility ones, 4 of the photo mode, 3 of the speedrun timer and match statistics,
        // the match difficulty, 5 `has.` features, 37 keyboard and 37 gamepad actions,
        // keyboard.by_position.
        assert_eq!(got.len(), 2 + 17 + 3 + 3 + 6 + 6 + 4 + 3 + 1 + 5 + 37 * 2 + 1);
    }

    #[test]
    fn new_features_read_and_write() {
        let got = read_text("");
        assert_eq!(got["accessibility.color_filter"], "off");
        assert_eq!(got["accessibility.ui_scale"], "100");
        assert_eq!(got["photo.size"], "4");
        assert_eq!(got["photo.replay_speed"], "50");
        assert_eq!(got["ui.speedrun_corner"], "top_left");
        assert_eq!(got["game.match_difficulty"], "normal");
        assert_eq!(got["keyboard.photo_mode"], "F10");
        assert_eq!(got["keyboard.goal_replay"], "G");
        assert!(FEATURES.iter().all(|(n, ..)| got[&format!("has.{n}")] == "true"), "the DS engine has them all");
        let text = write_text("", &BTreeMap::from([
            ("accessibility.color_filter".to_string(), "Tritanopia".to_string()),
            ("game.match_difficulty".to_string(), "expert".to_string()),
            ("keyboard.goal_replay".to_string(), "H".to_string()),
        ])).unwrap();
        let got = read_text(&text);
        assert_eq!((got["accessibility.color_filter"].as_str(), got["game.match_difficulty"].as_str(), got["keyboard.goal_replay"].as_str()), ("tritanopia", "expert", "H"));
        assert!(write_text("", &one("accessibility.ui_scale", "250")).is_err());
        assert!(write_text("", &one("photo.replay_speed", "75")).is_err());
        assert!(write_text("", &one("has.photo", "true")).is_err(), "not a setting");
        assert!(for_all_games("accessibility.reduce_flashes"));
        assert!(!for_all_games("game.match_difficulty") && !for_all_games("photo.size") && !for_all_games("ui.speedrun_timer"));
    }

    /// Every 3DS kit has the DS games' features but the match difficulty, which waits for the key
    /// its engine writes. They are taken even before IE3's first start, when its file is not there.
    #[test]
    fn features_on_3ds() {
        let bare = read_text_for("", true);
        for (name, .., every_kit) in FEATURES {
            assert_eq!(bare[&format!("has.{name}")], every_kit.to_string(), "{name}");
        }
        for (id, value) in [("accessibility.high_contrast", "true"), ("photo.size", "2"), ("ui.speedrun_timer", "true"), ("ui.match_stats", "false"), ("keyboard.photo_mode", "F10")] {
            let out = write_text_for("", &one(id, value), true).unwrap();
            assert_eq!(read_text_for(&out, true)[id], value);
        }
        assert!(write_text_for("", &one("game.match_difficulty", "hard"), true).is_err());
        let with = "[game]\nmatch_difficulty = normal\n";
        assert_eq!(read_text_for(with, true)["has.match_difficulty"], "true");
        assert!(write_text_for(with, &one("game.match_difficulty", "hard"), true).is_ok());
    }

    /// A player's accessibility settings reach IE3 before its first start, and its controls and
    /// the DS games' keep their own directions whichever is played first.
    #[test]
    fn ie3_and_the_ds_games_share_without_losing_directions() {
        let root = std::env::temp_dir().join(format!("ie-game-settings-consoles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let v = |c| crate::cartridge::version_of(c).unwrap();
        let (ie2, ie1, ogre) = (v("BEEF"), v("YEEF"), v("AXGP"));
        let read = |v: &crate::cartridge::Version| std::fs::read_to_string(ini_of(&root, v)).unwrap_or_default();
        let get = |v: &crate::cartridge::Version, section, key| ini_get(&read(v), section, key);
        // A file as a game writes it: every binding, here the defaults.
        let whole = |is_3ds: bool| {
            let all = read_text_for("", is_3ds);
            let keys: BTreeMap<String, String> = all.into_iter().filter(|(id, _)| id.split_once('.').is_some_and(|(s, k)| ["keyboard", "gamepad"].contains(&s) && action_for(k, is_3ds).is_some())).collect();
            write_text_for("", &keys, is_3ds).unwrap()
        };
        std::fs::write(ini_of(&root, ie2), whole(false)).unwrap();
        write_for(&root, ie2, &one("accessibility.color_filter", "tritanopia")).unwrap();
        write_for(&root, ie2, &one("keyboard.rewind", "B")).unwrap();
        seed_shared(&root, ogre).unwrap();
        assert_eq!(get(ogre, "accessibility", "color_filter").as_deref(), Some("tritanopia"));
        assert_eq!(get(ogre, "keyboard", "rewind").as_deref(), Some("B"));
        let now = read_text_for(&read(ogre), true);
        for (id, value) in [("keyboard.UP", "Up"), ("keyboard.CIRCLE_UP", "W"), ("keyboard.LEFT", "Left"), ("keyboard.CIRCLE_LEFT", "A"), ("gamepad.UP", "dpup"), ("gamepad.CIRCLE_UP", ""), ("gamepad.ZL", ""), ("gamepad.rewind", "lefttrigger")] {
            assert_eq!(now[id], value, "{id}");
        }
        // IE3 played, then closed: the DS games keep W A S D, the arrows and the left stick.
        std::fs::write(ini_of(&root, ogre), whole(true)).unwrap();
        std::fs::write(ini_of(&root, ie1), whole(false)).unwrap();
        sync_shared(&root, ogre).unwrap();
        for v in [ie1, ie2] {
            assert_eq!(get(v, "keyboard", "UP").as_deref(), Some("W, Up"));
            assert_eq!(get(v, "keyboard", "RIGHT").as_deref(), Some("D, Right"));
            assert_eq!(get(v, "gamepad", "UP").as_deref(), Some("dpup, lefty-"));
            assert_eq!(get(v, "gamepad", "LEFT").as_deref(), Some("dpleft, leftx-"));
            assert_eq!(get(v, "keyboard", "CIRCLE_UP"), None);
            assert_eq!(get(v, "gamepad", "ZL"), None);
        }
        // A direction changed on either side follows on the other.
        write_for(&root, ogre, &one("keyboard.CIRCLE_UP", "I")).unwrap();
        assert_eq!(get(ie2, "keyboard", "UP").as_deref(), Some("I, Up"));
        write_for(&root, ie1, &one("keyboard.UP", "O, Up")).unwrap();
        assert_eq!((get(ogre, "keyboard", "CIRCLE_UP").as_deref(), get(ogre, "keyboard", "UP").as_deref()), (Some("O"), Some("Up")));
        write_for(&root, ie1, &one("keyboard.UP", "O")).unwrap();
        assert_eq!(get(ogre, "keyboard", "UP").as_deref(), Some("Up"), "the arrow stays the +Control Pad's");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn controls_defaults_and_values() {
        let got = read_text("");
        assert_eq!(got["keyboard.UP"], "W, Up");
        assert_eq!(got["keyboard.A"], "V");
        assert_eq!(got["gamepad.A"], "east");
        assert_eq!(got["keyboard.by_position"], "true");
        let got = read_text("[keyboard]\nby_position = true\nA = Space\nB =\nX = Nope\n[gamepad]\nA = south, lefty-\nB = elbow\n");
        assert_eq!(got["keyboard.A"], "Space");
        assert_eq!(got["keyboard.B"], "", "empty: turned off");
        assert_eq!(got["keyboard.X"], "X", "an unknown key reads as the default");
        assert_eq!(got["gamepad.A"], "south, lefty-");
        assert_eq!(got["gamepad.B"], "south");
    }

    #[test]
    fn older_files_take_the_new_defaults_but_keep_the_players_keys() {
        // Written by an engine before by_position: the old defaults, and A changed to K.
        let text = "[keyboard]\nA = K\nB = Z\nUP = Up\nturbo = C\nSELECT = Right Shift, Backspace\n";
        let got = read_text(text);
        assert_eq!(got["keyboard.by_position"], "false");
        assert_eq!(got["keyboard.A"], "K");
        assert_eq!(got["keyboard.B"], "C");
        assert_eq!(got["keyboard.UP"], "W, Up");
        assert_eq!(got["keyboard.turbo"], "F");
        assert_eq!(got["keyboard.SELECT"], "Left Shift, Right Shift, Backspace");
        // Writing one key writes the whole section by place.
        let out = write_text(text, &one("keyboard.L", "Tab")).unwrap();
        assert_eq!(ini_get(&out, "keyboard", "by_position").as_deref(), Some("true"));
        assert_eq!(ini_get(&out, "keyboard", "B").as_deref(), Some("C"));
        assert_eq!(ini_get(&out, "keyboard", "L").as_deref(), Some("Tab"));
        assert_eq!(read_text(&out)["keyboard.by_position"], "true");
    }

    #[test]
    fn writing_controls_is_checked() {
        let out = write_text("", &one("keyboard.START", " Return ,Keypad Enter")).unwrap();
        assert_eq!(ini_get(&out, "keyboard", "START").as_deref(), Some("Return, Keypad Enter"));
        assert_eq!(ini_get(&out, "keyboard", "by_position").as_deref(), Some("true"));
        assert!(write_text("", &one("keyboard.START", "Enter")).is_err(), "not an SDL name");
        assert!(write_text("", &one("keyboard.jump", "A")).is_err(), "not an action");
        assert!(write_text("", &one("keyboard.by_position", "false")).is_err());
        let out = write_text("", &one("gamepad.cursor_speed", "7")).unwrap();
        assert_eq!(read_text(&out)["gamepad.cursor_speed"], "7");
        assert_eq!(read_text("")["gamepad.cursor_stick"], "right");
        assert_eq!(read_text("")["gamepad.touch"], "leftstick");
        assert!(write_text("", &one("gamepad.cursor_speed", "11")).is_err(), "speed is 1 to 10");
        let out = write_text("", &one("gamepad.rewind", "leftstick, righty+")).unwrap();
        assert_eq!(read_text(&out)["gamepad.rewind"], "leftstick, righty+");
        assert!(write_text("", &one("gamepad.rewind", "lefty")).is_err(), "a stick needs its direction");
        let out = write_text("", &one("keyboard.pause", "")).unwrap();
        assert_eq!(read_text(&out)["keyboard.pause"], "");
        let out = write_text("", &one("ui.button_icons", "PlayStation")).unwrap();
        assert_eq!(read_text(&out)["ui.button_icons"], "playstation");
        assert!(write_text("", &one("ui.button_icons", "sega")).is_err());
    }

    #[test]
    fn controls_go_to_every_version_of_the_game() {
        let root = std::env::temp_dir().join(format!("ie-game-settings-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (fire, ice, ie1) = (&versions()[0], &versions()[1], crate::cartridge::version_of("YEEF").unwrap());
        crate::game::set_version(fire);
        std::fs::write(ini_of(&root, ice), "[ui]\nlanguage = fr\n").unwrap();
        std::fs::write(ini_of(&root, ie1), "[ui]\nlanguage = fr\n").unwrap();
        write(&root, &one("keyboard.A", "Space")).unwrap();
        let read = |v| std::fs::read_to_string(ini_of(&root, v)).unwrap();
        assert_eq!(ini_get(&read(fire), "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&read(ice), "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&read(ie1), "keyboard", "A").as_deref(), Some("Space"), "controls: every game");
        write(&root, &one("ui.button_icons", "nintendo")).unwrap();
        assert_eq!(ini_get(&read(ie1), "ui", "button_icons").as_deref(), Some("nintendo"));
        // Owner's rule of 2026-12-21: widescreen is a preference of every game, the 3D resolution
        // depends on the PC and the game: every version of this game, not the other games.
        write(&root, &one("video.widescreen", "21:9")).unwrap();
        assert_eq!(ini_get(&read(ice), "video", "widescreen").as_deref(), Some("21:9"));
        assert_eq!(ini_get(&read(ie1), "video", "widescreen").as_deref(), Some("21:9"));
        write(&root, &one("video.resolution_3d", "6")).unwrap();
        assert_eq!(ini_get(&read(ice), "video", "resolution_3d").as_deref(), Some("6"));
        assert_eq!(ini_get(&read(ie1), "video", "resolution_3d"), None, "another game keeps its own");
        // The pause menu's language follows the launcher's, in every game.
        write(&root, &one("ui.language", "en")).unwrap();
        assert_eq!(ini_get(&read(ice), "ui", "language").as_deref(), Some("en"));
        assert_eq!(ini_get(&read(ie1), "ui", "language").as_deref(), Some("en"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn controls_follow_the_pause_menu_and_new_versions() {
        let root = std::env::temp_dir().join(format!("ie-game-settings-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let v = |c| crate::cartridge::version_of(c).unwrap();
        let (fire, ice, fire_es, ie1) = (v("BEEF"), v("BEBF"), v("BEES"), v("YEEF"));
        let read = |v| std::fs::read_to_string(ini_of(&root, v)).unwrap_or_default();
        // The pause menu of Tempête de Feu changed a key, the gamepad icons and its own display.
        let fire_text = write_text_for("[video]\nwidescreen = off\nresolution_3d = 6\n", &BTreeMap::from([
            ("keyboard.A".to_string(), "Space".to_string()),
            ("ui.button_icons".to_string(), "playstation".to_string()),
        ]), false).unwrap();
        std::fs::write(ini_of(&root, fire), &fire_text).unwrap();
        std::fs::write(ini_of(&root, ice), "[video]\nwidescreen = 21:9\n").unwrap();
        std::fs::write(ini_of(&root, ie1), "[ui]\nlanguage = fr\n").unwrap();
        sync_shared(&root, fire).unwrap();
        assert_eq!(ini_get(&read(ice), "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&read(ice), "video", "widescreen").as_deref(), Some("off"), "widescreen: every game");
        assert_eq!(ini_get(&read(ice), "video", "resolution_3d").as_deref(), Some("6"), "3D: every version of the game");
        assert_eq!(ini_get(&read(ie1), "keyboard", "A").as_deref(), Some("Space"), "controls: every game");
        assert_eq!(ini_get(&read(ie1), "video", "widescreen").as_deref(), Some("off"));
        assert_eq!(ini_get(&read(ie1), "video", "resolution_3d"), None, "3D: not another game");
        assert_eq!(ini_get(&read(ie1), "ui", "button_icons").as_deref(), Some("playstation"));
        assert_eq!(ini_get(&read(ice), "video", "vsync"), None, "a setting the file did not hold is not copied");
        assert!(!ini_of(&root, fire_es).exists(), "no file made for a version never chosen");
        // Tormenta de Fuego chosen for the first time: it starts with the game's controls.
        seed_shared(&root, fire_es).unwrap();
        assert_eq!(ini_get(&read(fire_es), "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&read(fire_es), "video", "resolution_3d").as_deref(), Some("6"), "its game's settings");
        // A file that already has controls keeps its own.
        std::fs::write(ini_of(&root, fire_es), "[keyboard]\nA = Enter\nby_position = true\n").unwrap();
        seed_shared(&root, fire_es).unwrap();
        assert_eq!(ini_get(&read(fire_es), "keyboard", "A").as_deref(), Some("Enter"));
        // IE1 has no other version with settings: it takes those common to every game, from IE2.
        seed_shared(&root, v("YEEP")).unwrap();
        assert_eq!(ini_get(&read(v("YEEP")), "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&read(v("YEEP")), "video", "resolution_3d"), None, "not IE2's 3D resolution");
        // An older file (keys by name) is never copied.
        std::fs::write(ini_of(&root, ice), "[keyboard]\nA = X\nby_position = false\n").unwrap();
        assert!(shared_of(&read(ice), false).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn display_settings() {
        let got = read_text("[video]\nresolution_3d = 6\nfilter = blurry\nlayout = WIDE\nwindow_scale = 9\n");
        assert_eq!(got["video.resolution_3d"], "6");
        assert_eq!(got["video.filter"], "nearest", "unknown: the default");
        assert_eq!(got["video.layout"], "hybrid", "an old wide layout is the hybrid one");
        assert_eq!(got["video.widescreen"], "16:9", "with widescreen 16:9");
        assert_eq!(read_text("[video]\nlayout = ultrawide\nwidescreen = true\n")["video.widescreen"], "21:9");
        assert_eq!(read_text("[video]\nwidescreen = true\n")["video.widescreen"], "off", "the old true/false");
        let out = write_text("[video]\nlayout = wide\n", &one("video.widescreen", "off")).unwrap();
        assert_eq!(read_text(&out)["video.widescreen"], "off", "not read as 16:9 again");
        assert_eq!(read_text("[video]\nwidescreen = auto\n")["video.widescreen"], "auto");
        let out = write_text("", &one("video.widescreen", "auto")).unwrap();
        assert_eq!(read_text(&out)["video.widescreen"], "auto");
        assert_eq!(read_text(&out)["video.layout"], "hybrid");
        assert_eq!(got["video.window_scale"], "2", "out of range: the default");
        let out = write_text("", &one("video.resolution_3d", "10")).unwrap();
        assert_eq!(read_text(&out)["video.resolution_3d"], "10");
        assert!(write_text("", &one("video.resolution_3d", "11")).is_err());
        // Auto, besides the numbers; the default stays 2.
        let out = write_text("", &one("video.resolution_3d", "auto")).unwrap();
        assert_eq!(read_text(&out)["video.resolution_3d"], "auto");
        assert!(write_text("", &one("video.resolution_3d", "automatic")).is_err());
        assert_eq!(read_text("")["video.resolution_3d"], "2");
        let out = write_text("", &one("video.api", "Metal")).unwrap();
        assert_eq!(read_text(&out)["video.api"], "metal");
        assert_eq!(read_text("[video]\napi = metal\n")["video.api"], "metal");
        assert!(write_text("", &one("video.api", "mantle")).is_err());
        assert_eq!(read_text("[video]\nwide_layout = false\n")["video.layout"], "stacked");
        assert_eq!(read_text("[video]\nwide_layout = true\n")["video.layout"], "hybrid");
    }

    #[test]
    fn fps_cap_widescreen_16_10_and_second_window() {
        // Defaults when absent.
        let fresh = read_text("");
        assert_eq!(fresh["video.fps_cap"], "60");
        assert_eq!(fresh["video.widescreen"], "auto");
        assert_eq!(fresh["video.second_window"], "false");

        // fps_cap: 60 or 30 only; invalid values fall back to 60 on read and fail on write.
        let out = write_text("", &one("video.fps_cap", "30")).unwrap();
        assert_eq!(read_text(&out)["video.fps_cap"], "30");
        let out = write_text(&out, &one("video.fps_cap", " 60 ")).unwrap();
        assert_eq!(read_text(&out)["video.fps_cap"], "60");
        assert_eq!(read_text("[video]\nfps_cap = 45\n")["video.fps_cap"], "60");
        for bad in ["0", "24", "45", "120", "auto", ""] {
            assert!(write_text("", &one("video.fps_cap", bad)).is_err(), "fps_cap should reject {bad:?}");
        }

        // widescreen: 16:10 accepted alongside auto, 16:9, 21:9, off.
        let out = write_text("", &one("video.widescreen", "16:10")).unwrap();
        assert_eq!(read_text(&out)["video.widescreen"], "16:10");
        assert_eq!(read_text("[video]\nwidescreen = 16:10\n")["video.widescreen"], "16:10");
        for bad in ["4:3", "16:11", "32:9", "true", "on"] {
            assert!(write_text("", &one("video.widescreen", bad)).is_err(), "widescreen should reject {bad:?}");
        }

        // second_window: boolean toggle, case-insensitive on read/write, rejects non-booleans.
        let out = write_text("", &one("video.second_window", "TRUE")).unwrap();
        assert_eq!(read_text(&out)["video.second_window"], "true");
        let out = write_text(&out, &one("video.second_window", "false")).unwrap();
        assert_eq!(read_text(&out)["video.second_window"], "false");
        assert_eq!(read_text("[video]\nsecond_window = maybe\n")["video.second_window"], "false");
        for bad in ["1", "0", "yes", "no", "auto", ""] {
            assert!(write_text("", &one("video.second_window", bad)).is_err(), "second_window should reject {bad:?}");
        }
    }

    #[test]
    fn write_keeps_the_rest() {
        let text = "; mine\n[ui]\n; comment\nlanguage = fr\n\n[mods]\nenabled = a\n";
        let out = write_text(text, &one("ui.language", "EN")).unwrap();
        assert_eq!(out, "; mine\n[ui]\n; comment\nlanguage = en\n\n[mods]\nenabled = a\n");
        for lang in ["en", "fr", "it", "ja", "es", "de"] {
            let w = write_text(text, &one("ui.language", lang)).unwrap();
            assert_eq!(read_text(&w)["ui.language"], lang);
        }
        // Any language of the launcher, the community's too: the game has English for one it lacks.
        for (lang, kept) in [("pt-BR", "pt-br"), ("pl", "pl"), ("pt", "pt"), ("zh-Hans", "zh-hans")] {
            let w = write_text(text, &one("ui.language", lang)).unwrap();
            assert_eq!(read_text(&w)["ui.language"], kept);
        }
        for bad in ["", "p", "english", "pt_BR", "pt-", "12", "pt br"] {
            assert!(write_text(text, &one("ui.language", bad)).is_err(), "{bad:?}");
        }
        assert!(write_text(text, &one("mods.enabled", "x")).is_err());
        // The sound is set in the pause menu, the volume also on a catalog's page (0 to 100).
        assert!(write_text(text, &one("audio.interpolation", "cubic")).is_err());
        assert!(write_text(text, &one("audio.volume", "40")).is_ok());
        assert!(write_text(text, &one("audio.volume", "101")).is_err());
        assert!(write_text("", &one("ui.discord_presence", "false")).is_err(), "no longer a setting");
    }

    #[test]
    fn ie3_settings_and_controls() {
        // Every action of `kDefaultBindings`: the DS games' and the buttons only a 3DS has.
        assert_eq!(ACTIONS_3DS.len(), ACTIONS.len());
        assert!(ACTIONS.iter().all(|a| ACTIONS_3DS.contains(&a.key)));

        let got = read_text_for("", true);
        assert_eq!(got["game.language"], "auto");
        assert_eq!(got["game.fast_forward_speed"], "4");
        assert_eq!(got["video.hud_size"], "80");
        assert_eq!(got["video.camera_zoom"], "90");
        assert_eq!(got["video.pip"], "true");
        assert_eq!(got["video.second_window"], "false");
        assert_eq!(got["video.api"], "auto");
        assert_eq!(got["audio.mono"], "false");
        assert_eq!(got["audio.latency"], "1");
        assert_eq!(got["keyboard.UP"], "Up");
        assert_eq!(got["keyboard.CIRCLE_UP"], "W");
        assert_eq!(got["keyboard.ZL"], "1");
        assert_eq!(got["keyboard.ZR"], "3");
        assert_eq!(got["keyboard.fast_forward"], "Tab");
        assert_eq!(got["keyboard.fast_forward_toggle"], "F2");
        assert_eq!(got["gamepad.ZL"], "");
        assert_eq!(got["gamepad.ZR"], "");
        assert_eq!(got["gamepad.rewind"], "lefttrigger");
        assert_eq!(got["gamepad.fast_forward"], "righttrigger");
        assert_eq!(got["gamepad.fast_forward_toggle"], "");
        assert_eq!(got["gamepad.swap_screens"], "");
        assert_eq!(got["gamepad.touch_tap"], "rightstick");

        let out = write_text_for("", &BTreeMap::from([
            ("game.language".into(), "fr".into()),
            ("game.fast_forward_speed".into(), "6".into()),
            ("video.hud_size".into(), "100".into()),
            ("video.camera_zoom".into(), "75".into()),
            ("video.pip".into(), "false".into()),
            ("video.second_window".into(), "true".into()),
            ("video.api".into(), "metal".into()),
            ("audio.mono".into(), "true".into()),
            ("audio.latency".into(), "2".into()),
            ("keyboard.ZL".into(), "Q".into()),
            ("keyboard.CIRCLE_UP".into(), "I".into()),
            ("keyboard.fast_forward".into(), "G".into()),
            ("keyboard.fast_forward_toggle".into(), "F3".into()),
            ("gamepad.ZR".into(), "rightshoulder".into()),
            ("gamepad.fast_forward".into(), "leftstick".into()),
            ("gamepad.fast_forward_toggle".into(), "back".into()),
        ]), true).unwrap();
        let after = read_text_for(&out, true);
        assert_eq!(after["game.language"], "fr");
        assert_eq!(after["game.fast_forward_speed"], "6");
        assert_eq!(after["video.hud_size"], "100");
        assert_eq!(after["video.camera_zoom"], "75");
        assert_eq!(after["video.pip"], "false");
        assert_eq!(after["video.second_window"], "true");
        assert_eq!(after["video.api"], "metal");
        assert_eq!(after["audio.mono"], "true");
        assert_eq!(after["audio.latency"], "2");
        assert_eq!(after["keyboard.ZL"], "Q");
        assert_eq!(after["keyboard.CIRCLE_UP"], "I");
        assert_eq!(after["keyboard.fast_forward"], "G");
        assert_eq!(after["keyboard.fast_forward_toggle"], "F3");
        assert_eq!(after["gamepad.ZR"], "rightshoulder");
        assert_eq!(after["gamepad.fast_forward"], "leftstick");
        assert_eq!(after["gamepad.fast_forward_toggle"], "back");
        assert!(write_text_for("", &one("game.language", "pt"), true).is_err());
        assert!(write_text_for("", &one("video.hud_size", "49"), true).is_err());
        assert!(write_text_for("", &one("video.camera_zoom", "121"), true).is_err());
        assert!(write_text_for("", &one("audio.latency", "3"), true).is_err());
        assert!(write_text_for("", &one("video.api", "directx"), true).is_err());
        // 3DS engine ships SPIR-V + Metal MSL shaders (no DXIL): legacy d3d12 reads as auto,
        // writing d3d12 on 3DS is rejected, while DS keeps d3d12 intact and 3DS keeps d3d11/vulkan/metal/opengl.
        assert_eq!(read_text_for("[video]\napi = d3d12\n", true)["video.api"], "auto");
        assert_eq!(read_text_for("[video]\napi = D3D12\n", true)["video.api"], "auto");
        assert_eq!(read_text_for("[video]\napi = d3d12\n", false)["video.api"], "d3d12");
        assert!(write_text_for("", &one("video.api", "d3d12"), true).is_err());
        assert!(write_text_for("", &one("video.api", "d3d12"), false).is_ok());
        for ok_api in ["auto", "d3d11", "vulkan", "metal", "opengl"] {
            let written = write_text_for("", &one("video.api", ok_api), true).unwrap();
            assert_eq!(read_text_for(&written, true)["video.api"], ok_api);
        }
        // Editing another setting on a legacy 3DS INI with api = d3d12 succeeds cleanly and reads back auto.
        let edited_legacy = write_text_for("[video]\napi = d3d12\n", &one("video.fullscreen", "false"), true).unwrap();
        let after_legacy = read_text_for(&edited_legacy, true);
        assert_eq!(after_legacy["video.fullscreen"], "false");
        assert_eq!(after_legacy["video.api"], "auto");
        // The rewind and its shortcuts, the quick saves, the stylus: the 3DS engine has them too.
        assert!(write_text_for("", &one("game.rewind_seconds", "60"), true).is_ok());
        for shared in ["keyboard.rewind", "gamepad.rewind", "keyboard.save_state", "keyboard.load_state", "keyboard.turbo", "gamepad.touch"] {
            assert!(write_text_for("", &one(shared, ""), true).is_ok(), "{shared}");
        }
        for only_3ds in ONLY_3DS {
            assert!(write_text_for("", &one(&format!("keyboard.{only_3ds}"), "I"), false).is_err(), "a DS has no {only_3ds}");
        }
    }

    #[test]
    fn ie3_sibling_propagation_and_0_1_33_settings() {
        let root = std::env::temp_dir().join(format!("ie3-game-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let ogre = crate::cartridge::version_of("AXGP").unwrap();
        let ogre_esit = crate::cartridge::version_of("AXGZ").unwrap();
        let bomb = crate::cartridge::version_of("AXBP").unwrap();
        let bomb_esit = crate::cartridge::version_of("AXBZ").unwrap();
        let spark = crate::cartridge::version_of("AXSP").unwrap();
        let spark_esit = crate::cartridge::version_of("AXSZ").unwrap();
        let ie2 = crate::cartridge::version_of("BEEF").unwrap();

        // Partial 3DS siblings without by_position must keep their comments/keys and never be
        // overwritten with DS defaults when controls propagate from ie3ogre.ini.
        std::fs::write(ini_of(&root, bomb), "; Bomb Blast\n[video]\nhud_size = 95\n\n[keyboard]\nB = J\n").unwrap();
        std::fs::write(ini_of(&root, ogre_esit), "; Ogre ES/IT\n[game]\nlanguage = es\n").unwrap();
        std::fs::write(ini_of(&root, bomb_esit), "; Bomb ES/IT\n[game]\nlanguage = it\n").unwrap();
        std::fs::write(ini_of(&root, spark_esit), "; Spark ES/IT\n[game]\nlanguage = es\n").unwrap();
        std::fs::write(ini_of(&root, ie2), "[ui]\nlanguage = fr\n").unwrap();

        let after = write_for(
            &root,
            ogre,
            &BTreeMap::from([
                ("video.widescreen".into(), "16:10".into()),
                ("video.fps_cap".into(), "30".into()),
                ("video.second_window".into(), "true".into()),
                ("video.resolution_3d".into(), "auto".into()),
                ("video.api".into(), "metal".into()),
                ("ui.button_icons".into(), "nintendo".into()),
                ("keyboard.A".into(), "Space".into()),
                ("gamepad.A".into(), "south".into()),
                ("keyboard.fast_forward".into(), "G".into()),
                ("keyboard.fast_forward_toggle".into(), "F3".into()),
                ("gamepad.fast_forward".into(), "leftstick".into()),
            ]),
        )
        .unwrap();
        assert_eq!(after["video.widescreen"], "16:10");
        assert_eq!(after["video.fps_cap"], "30");
        assert_eq!(after["video.second_window"], "true");
        assert_eq!(after["video.resolution_3d"], "auto");
        assert_eq!(after["video.fullscreen"], "true");
        assert_eq!(after["video.vsync"], "auto");
        assert_eq!(after["video.filter"], "nearest");
        assert_eq!(after["video.smooth_textures"], "false");
        assert_eq!(after["video.post_aa"], "off");
        assert_eq!(after["video.upscaler"], "off");
        assert_eq!(after["video.api"], "metal");
        assert_eq!(after["audio.volume"], "35");
        assert_eq!(after["game.fast_forward_speed"], "4");
        assert_eq!(after["game.rewind_seconds"], "30");
        assert_eq!(after["ui.language"], "en");
        assert_eq!(after["ui.button_icons"], "nintendo");
        assert_eq!(after["keyboard.fast_forward"], "G");
        assert_eq!(after["keyboard.fast_forward_toggle"], "F3");
        assert_eq!(after["gamepad.fast_forward"], "leftstick");

        let ogre_raw = std::fs::read_to_string(ini_of(&root, ogre)).unwrap();
        assert_eq!(ini_get(&ogre_raw, "game", "rewind_seconds"), None, "an untouched setting is not written");

        // Existing IE3 siblings receive [keyboard], [gamepad] (including fast_forward and
        // fast_forward_toggle) and button_icons, preserving their own comments and settings
        // without injecting untouched keys or DS-only actions.
        let bomb_raw = std::fs::read_to_string(ini_of(&root, bomb)).unwrap();
        assert!(bomb_raw.starts_with("; Bomb Blast\n"));
        assert_eq!(ini_get(&bomb_raw, "video", "hud_size").as_deref(), Some("95"));
        assert_eq!(ini_get(&bomb_raw, "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&bomb_raw, "keyboard", "B").as_deref(), Some("J"));
        assert_eq!(ini_get(&bomb_raw, "keyboard", "fast_forward").as_deref(), Some("G"));
        assert_eq!(ini_get(&bomb_raw, "keyboard", "fast_forward_toggle").as_deref(), Some("F3"));
        assert_eq!(ini_get(&bomb_raw, "keyboard", "by_position").as_deref(), Some("true"));
        assert_eq!(ini_get(&bomb_raw, "keyboard", "UP"), None, "must not inject DS UP = W, Up");
        assert_eq!(ini_get(&bomb_raw, "keyboard", "rewind"), None, "must not inject untouched keys");
        assert_eq!(ini_get(&bomb_raw, "keyboard", "save_state"), None, "must not inject untouched keys");
        assert_eq!(ini_get(&bomb_raw, "gamepad", "A").as_deref(), Some("south"));
        assert_eq!(ini_get(&bomb_raw, "gamepad", "fast_forward").as_deref(), Some("leftstick"));
        assert_eq!(ini_get(&bomb_raw, "ui", "button_icons").as_deref(), Some("nintendo"));

        for (sibling, expected_lang) in [(ogre_esit, "es"), (bomb_esit, "it"), (spark_esit, "es")] {
            let raw = std::fs::read_to_string(ini_of(&root, sibling)).unwrap();
            assert_eq!(ini_get(&raw, "game", "language").as_deref(), Some(expected_lang));
            assert_eq!(ini_get(&raw, "keyboard", "A").as_deref(), Some("Space"));
            assert_eq!(ini_get(&raw, "keyboard", "fast_forward").as_deref(), Some("G"));
            assert_eq!(ini_get(&raw, "keyboard", "fast_forward_toggle").as_deref(), Some("F3"));
            assert_eq!(ini_get(&raw, "gamepad", "A").as_deref(), Some("south"));
            assert_eq!(ini_get(&raw, "gamepad", "fast_forward").as_deref(), Some("leftstick"));
            assert_eq!(ini_get(&raw, "ui", "button_icons").as_deref(), Some("nintendo"));
            assert_eq!(ini_get(&raw, "keyboard", "rewind"), None);
            assert_eq!(ini_get(&raw, "keyboard", "save_state"), None);
        }

        // A shortcut goes to the siblings like the buttons.
        write_for(&root, ogre, &one("keyboard.rewind", "B")).unwrap();
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, bomb)).unwrap(), "keyboard", "rewind").as_deref(), Some("B"));

        // Non-existent sibling ie3spark.ini is not created.
        assert!(!ini_of(&root, spark).exists());

        // Another game (IE2) gets the settings common to every game (controls, icons, widescreen),
        // never IE3's own or its 3D resolution, renderer or frame cap.
        let ie2_raw = std::fs::read_to_string(ini_of(&root, ie2)).unwrap();
        assert_eq!(ini_get(&ie2_raw, "ui", "button_icons").as_deref(), Some("nintendo"));
        assert_eq!(ini_get(&ie2_raw, "keyboard", "A").as_deref(), Some("Space"));
        assert_eq!(ini_get(&ie2_raw, "gamepad", "A").as_deref(), Some("south"));
        assert_eq!(ini_get(&ie2_raw, "video", "widescreen").as_deref(), Some("16:10"));
        assert_eq!(ini_get(&ie2_raw, "video", "resolution_3d"), None);
        assert_eq!(ini_get(&ie2_raw, "video", "api"), None);
        assert_eq!(ini_get(&ie2_raw, "video", "fps_cap"), None);

        // New DS regional siblings (IE2 ES/IT and IE1 ES/JP) share controls within their own game only.
        let ie2_es = crate::cartridge::version_of("BEES").unwrap();
        let ie2_it = crate::cartridge::version_of("BEBI").unwrap();
        let ie1_es = crate::cartridge::version_of("YEES").unwrap();
        let ie1_jp = crate::cartridge::version_of("YEEJ").unwrap();
        for v in [ie2_es, ie2_it, ie1_es, ie1_jp] {
            std::fs::write(ini_of(&root, v), "[ui]\nlanguage = en\n").unwrap();
        }
        write_for(&root, ie2_es, &one("keyboard.A", "K")).unwrap();
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie2_it)).unwrap(), "keyboard", "A").as_deref(), Some("K"));
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie2)).unwrap(), "keyboard", "A").as_deref(), Some("K"));
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie1_es)).unwrap(), "keyboard", "A").as_deref(), Some("K"), "controls: every game");

        write_for(&root, ie1_es, &one("gamepad.B", "east")).unwrap();
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie1_jp)).unwrap(), "gamepad", "B").as_deref(), Some("east"));
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie2_es)).unwrap(), "gamepad", "B").as_deref(), Some("east"));
        // The 3D resolution stays the game's: IE1 at x6 leaves IE2 and IE3 as they are.
        write_for(&root, ie1_es, &one("video.resolution_3d", "6")).unwrap();
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie1_jp)).unwrap(), "video", "resolution_3d").as_deref(), Some("6"));
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ie2_es)).unwrap(), "video", "resolution_3d"), None);
        assert_eq!(ini_get(&std::fs::read_to_string(ini_of(&root, ogre)).unwrap(), "video", "resolution_3d").as_deref(), Some("auto"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
