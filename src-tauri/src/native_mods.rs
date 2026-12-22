//! Native mods (code mods, the engine's `docs/mods/NATIVE-MODS.md`): a mod folder with a
//! `mod.json` and a shared library per platform that the game loads. The launcher reads the
//! manifest to show what the mod touches (its declared hooks and dependencies), checks that it
//! can run here (a library for this OS, an `api_version` the kit knows, a folder rather than a
//! `.zip`) and refuses to enable one that cannot. The game makes the same checks when it loads.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

/// Largest `mod.json` read (it is a short manifest).
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;

/// What the launcher knows of a native mod.
#[derive(Debug, Default, Serialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NativeMod {
    /// `id` of `mod.json` (what dependencies name).
    pub id: String,
    pub version: String,
    /// `IE_MOD_API_VERSION` the mod was built with.
    pub api_version: u32,
    /// The kit's `IE_MOD_API_VERSION` (0: the kit predates native mods); absent: no kit found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kit_api_version: Option<u32>,
    /// The library of this OS, a path inside the mod's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// The cartridges it is made for (`games`, codes); empty: every one the native mods run on.
    #[serde(skip)]
    pub games: Vec<String>,
    /// The platforms it ships a library for (`windows`, `linux`, `macos`).
    pub platforms: Vec<String>,
    /// The functions it may hook, by cartridge (`*`: every one).
    pub hooks: Vec<NativeHooks>,
    pub dependencies: Vec<NativeDep>,
    /// Why it cannot run here: `zip`, `manifest`, `noLibrary`, `libraryMissing`, `apiNewer`,
    /// `kitTooOld`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// A short fingerprint of `mod.json` and the library: the trust warning is shown again when
    /// either changes.
    pub hash: String,
}

#[derive(Debug, Default, Serialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NativeHooks {
    /// A cartridge code, or `*` for every one.
    pub game: String,
    /// Function names or addresses (`FS_OpenFileEx`, `0x0209b438`, `ov066:0x02167230`).
    pub targets: Vec<String>,
}

#[derive(Debug, Default, Serialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NativeDep {
    pub id: String,
    /// The minimum version ("" for any).
    pub version: String,
    /// `ok`, `missing` (not installed), `disabled` (installed, turned off) or `old` (an older
    /// version is installed).
    pub state: String,
}

/// The platform key of `library` for the OS the launcher runs on.
pub fn platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "linux"
    }
}

/// A mod's `id`: 1-64 letters, digits, `-`, `_`, `.` (the engine's rule).
fn valid_mod_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// A library path inside the mod's folder (relative, no `..`).
fn safe_rel(p: &str) -> bool {
    let n = p.replace('\\', "/");
    !n.is_empty() && !n.starts_with('/') && !n.contains(':') && !n.split('/').any(|c| c == "..")
}

fn str_list(v: &serde_json::Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn fingerprint(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Reads a mod folder's `mod.json` for the OS `os` (`platform()`); None when there is none.
pub fn read_folder(dir: &Path, os: &str) -> Option<NativeMod> {
    let path = dir.join("mod.json");
    let file = std::fs::File::open(&path).ok()?;
    let mut bytes = Vec::new();
    if file.take(MAX_MANIFEST_BYTES).read_to_end(&mut bytes).is_err() {
        return Some(NativeMod { problem: Some("manifest".into()), hash: fingerprint(&[]), ..Default::default() });
    }
    Some(parse(&bytes, os, |rel| std::fs::read(dir.join(rel)).ok()))
}

/// A `.zip` mod with a `mod.json`: a library is never loaded from a `.zip`.
pub fn zipped(id: &str) -> NativeMod {
    NativeMod { id: id.to_string(), problem: Some("zip".into()), hash: fingerprint(&[id.as_bytes()]), ..Default::default() }
}

/// Parses `mod.json`; `read` gives the bytes of a file of the folder (the library).
pub fn parse(bytes: &[u8], os: &str, read: impl Fn(&str) -> Option<Vec<u8>>) -> NativeMod {
    let bad = || NativeMod { problem: Some("manifest".into()), hash: fingerprint(&[bytes]), ..Default::default() };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(bytes) else { return bad() };
    let id = json.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let Some(api_version) = json.get("api_version").and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok()) else { return bad() };
    if !valid_mod_id(&id) {
        return bad();
    }
    let version = json.get("version").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let libs = json.get("library").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    let mut platforms: Vec<String> = libs.iter().filter(|(_, v)| v.as_str().is_some_and(|s| !s.is_empty())).map(|(k, _)| k.clone()).collect();
    platforms.sort();
    let library = libs.get(os).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
    let hooks = match json.get("hooks") {
        Some(serde_json::Value::Array(_)) => {
            let targets = str_list(&json["hooks"]);
            if targets.is_empty() { Vec::new() } else { vec![NativeHooks { game: "*".into(), targets }] }
        }
        Some(serde_json::Value::Object(map)) => {
            let mut out: Vec<NativeHooks> = map.iter().map(|(g, v)| NativeHooks { game: g.clone(), targets: str_list(v) }).filter(|h| !h.targets.is_empty()).collect();
            out.sort_by_key(|h| (h.game != "*", h.game.clone()));
            out
        }
        _ => Vec::new(),
    };
    let dependencies = json
        .get("dependencies")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|d| match d {
                    serde_json::Value::String(s) => Some(NativeDep { id: s.clone(), ..Default::default() }),
                    serde_json::Value::Object(o) => Some(NativeDep {
                        id: o.get("id")?.as_str()?.to_string(),
                        version: o.get("version").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                        state: String::new(),
                    }),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let lib_bytes = library.as_deref().filter(|l| safe_rel(l)).and_then(&read);
    let problem = match (&library, &lib_bytes) {
        (None, _) => Some("noLibrary"),
        (Some(_), None) => Some("libraryMissing"),
        _ => None,
    };
    let hash = fingerprint(&[bytes, lib_bytes.as_deref().unwrap_or_default()]);
    let games = str_list(&json["games"]);
    NativeMod { id, version, api_version, kit_api_version: None, games, library, platforms, hooks, dependencies, problem: problem.map(String::from), hash }
}

/// The kit's `IE_MOD_API_VERSION` (its `include/ntr/ie_mod_api.h`): 0 for a kit made before
/// native mods, None when there is no kit (`game.txt`) to read.
pub fn kit_api_version(sdk: &Path) -> Option<u32> {
    if !sdk.join("game.txt").is_file() {
        return None;
    }
    let text = std::fs::read_to_string(sdk.join("include/ntr/ie_mod_api.h")).unwrap_or_default();
    Some(
        text.lines()
            .find_map(|l| l.trim().strip_prefix("#define IE_MOD_API_VERSION"))
            .and_then(|v| v.trim().trim_end_matches(['u', 'U']).parse().ok())
            .unwrap_or(0),
    )
}

/// Applies the kit's API version (`kit_api_version`) to a native mod: a mod built for a newer
/// game, or a kit without native mods, is refused. A problem already found stays.
pub fn check_kit(m: &mut NativeMod, kit: Option<u32>) {
    m.kit_api_version = kit;
    if m.problem.is_some() {
        return;
    }
    match kit {
        Some(0) => m.problem = Some("kitTooOld".into()),
        Some(k) if m.api_version > k => m.problem = Some("apiNewer".into()),
        _ => {}
    }
}

/// Fills the `state` of each dependency from the other mods: `(mod.json id, version, enabled)`.
pub fn check_dependencies(m: &mut NativeMod, others: &[(String, String, bool)], newer: impl Fn(&str, &str) -> bool) {
    for d in &mut m.dependencies {
        let found = others.iter().find(|(id, _, _)| *id == d.id);
        d.state = match found {
            None => "missing",
            Some((_, v, _)) if !d.version.is_empty() && newer(&d.version, v) => "old",
            Some((_, _, false)) => "disabled",
            Some(_) => "ok",
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"{
      "id": "sans-tactile", "version": "1.0.0", "api_version": 1, "games": ["YEEF"],
      "library": {"windows": "native/a.dll", "linux": "native/a.so", "macos": "native/a.dylib"},
      "hooks": {"*": ["FieldMenu_OnTouch"], "YEEF": ["ov066:0x02167230"]},
      "dependencies": [{"id": "other-mod", "version": "1.2"}, "plain"]
    }"#;

    #[test]
    fn parses_hooks_dependencies_and_library() {
        let m = parse(MANIFEST.as_bytes(), "linux", |rel| (rel == "native/a.so").then(|| b"ELF".to_vec()));
        assert_eq!(m.id, "sans-tactile");
        assert_eq!(m.api_version, 1);
        assert_eq!(m.games, vec!["YEEF"]);
        assert_eq!(m.library.as_deref(), Some("native/a.so"));
        assert_eq!(m.platforms, vec!["linux", "macos", "windows"]);
        assert_eq!(m.hooks[0], NativeHooks { game: "*".into(), targets: vec!["FieldMenu_OnTouch".into()] });
        assert_eq!(m.hooks[1].game, "YEEF");
        assert_eq!(m.dependencies.len(), 2);
        assert_eq!(m.dependencies[0].version, "1.2");
        assert_eq!(m.problem, None);
        assert_eq!(m.hash.len(), 16);
        // A new build of the library changes the fingerprint (the warning comes back).
        let other = parse(MANIFEST.as_bytes(), "linux", |_| Some(b"ELF2".to_vec()));
        assert_ne!(m.hash, other.hash);
        // A plain list of hooks is for every cartridge.
        let flat = parse(br#"{"id":"x","api_version":1,"library":{"linux":"x.so"},"hooks":["FS_OpenFileEx"]}"#, "linux", |_| Some(vec![1]));
        assert_eq!(flat.hooks, vec![NativeHooks { game: "*".into(), targets: vec!["FS_OpenFileEx".into()] }]);
    }

    #[test]
    fn refuses_what_cannot_run() {
        let no_lib = parse(MANIFEST.as_bytes(), "android", |_| Some(vec![1]));
        assert_eq!(no_lib.problem.as_deref(), Some("noLibrary"));
        let missing = parse(MANIFEST.as_bytes(), "windows", |_| None);
        assert_eq!(missing.problem.as_deref(), Some("libraryMissing"));
        let escape = parse(br#"{"id":"x","api_version":1,"library":{"linux":"../x.so"}}"#, "linux", |_| Some(vec![1]));
        assert_eq!(escape.problem.as_deref(), Some("libraryMissing"));
        for bad in [&b"not json"[..], br#"{"id":"x"}"#, br#"{"id":"bad id!","api_version":1}"#] {
            assert_eq!(parse(bad, "linux", |_| None).problem.as_deref(), Some("manifest"));
        }
        let mut m = parse(MANIFEST.as_bytes(), "linux", |_| Some(vec![1]));
        check_kit(&mut m, Some(1));
        assert_eq!(m.problem, None);
        m.api_version = 2;
        check_kit(&mut m, Some(1));
        assert_eq!(m.problem.as_deref(), Some("apiNewer"));
        let mut m = parse(MANIFEST.as_bytes(), "linux", |_| Some(vec![1]));
        check_kit(&mut m, Some(0));
        assert_eq!(m.problem.as_deref(), Some("kitTooOld"));
        let mut m = parse(MANIFEST.as_bytes(), "linux", |_| Some(vec![1]));
        check_kit(&mut m, None);
        assert_eq!(m.problem, None);
        assert_eq!(zipped("a.zip").problem.as_deref(), Some("zip"));
    }

    #[test]
    fn dependency_states() {
        let mut m = parse(MANIFEST.as_bytes(), "linux", |_| Some(vec![1]));
        let newer = |a: &str, b: &str| a > b;
        check_dependencies(&mut m, &[("other-mod".into(), "1.1".into(), true), ("plain".into(), "1".into(), false)], newer);
        assert_eq!(m.dependencies[0].state, "old");
        assert_eq!(m.dependencies[1].state, "disabled");
        check_dependencies(&mut m, &[("other-mod".into(), "1.3".into(), true)], newer);
        assert_eq!(m.dependencies[0].state, "ok");
        assert_eq!(m.dependencies[1].state, "missing");
    }

    #[test]
    fn reads_the_kit_api_version() {
        let d = std::env::temp_dir().join(format!("ie-native-kit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("include/ntr")).unwrap();
        assert_eq!(kit_api_version(&d), None);
        std::fs::write(d.join("game.txt"), "game=ie1\n").unwrap();
        assert_eq!(kit_api_version(&d), Some(0));
        std::fs::write(d.join("include/ntr/ie_mod_api.h"), "#pragma once\n#define IE_MOD_API_VERSION 3u\n").unwrap();
        assert_eq!(kit_api_version(&d), Some(3));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
