//! What the commands answer, without a window.

use super::*;

/// The randomizer's seed goes after the version in the launcher's Discord presence, within Discord's 128 bytes.
#[test]
fn discord_shows_the_randomizer_seed() {
    assert_eq!(discord_with_seed("Inazuma Eleven 2 - Tempête de Feu", "hello"), "Inazuma Eleven 2 - Tempête de Feu · Randomizer hello");
    let long = discord_with_seed(&"é".repeat(70), "seed");
    assert!(long.len() <= 128 && long.starts_with('é'));
}

/// The "Dev kit" badge (Settings › Updates and › About) shows in a portable copy (the
/// AppImage, the tarball) and a catalog's copy too, without any request to GitHub.
#[test]
fn dev_kit_shows_everywhere() {
    let asked = |_: &str| -> Result<Vec<updates::Release>, String> { panic!("no request expected") };
    for (managed, portable) in [(None, true), (Some("RecompLauncher"), false)] {
        let st = status_of(Some("0.1.61".into()), managed, portable, true, None, || asked(""));
        assert!(st.kit.dev && st.kit.current.as_deref() == Some("0.1.61"));
    }
    let st = status_of(Some("0.1.61".into()), None, true, false, None, || asked(""));
    assert!(!st.kit.dev && st.portable);
    // Installed normally: the published kit is not offered over the development kit.
    let st = status_of(Some("0.1.61".into()), None, false, true, Some("updates.devKitMissing".into()), || Ok(Vec::new()));
    assert!(st.kit.dev && st.kit.latest.is_none());
    assert_eq!(st.error.as_deref(), Some("updates.devKitMissing"));
}

#[test]
fn save_checked_rejects_traversal() {
    let dir = std::env::temp_dir().join(format!("ie-lib-sec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let p = paths::Paths::single(dir.clone());
    std::fs::create_dir_all(p.saves()).unwrap();
    // Put valid save bytes at ../launcher.json outside saves/ to prove traversal is blocked.
    std::fs::write(p.data.join("launcher.json"), saves::tests_save()).unwrap();
    std::fs::write(p.saves().join("mark-1.sav"), saves::tests_save()).unwrap();
    assert!(!save_checked(&p, "../launcher.json"));
    assert!(!save_checked(&p, "."));
    assert!(!save_checked(&p, ""));
    assert!(save_checked(&p, "mark-1.sav"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tauri_csp_is_strict_and_non_null() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().expect("app.security.csp must be a non-null string");
    for required in [
        "default-src 'self'",
        "script-src 'self'",
        "object-src 'none'",
        "frame-src 'none'",
        "frame-ancestors 'none'",
        "asset:",
        "http://asset.localhost",
        "https://asset.localhost",
        "ipc:",
        "http://ipc.localhost",
        "https://ipc.localhost",
    ] {
        assert!(csp.contains(required), "CSP missing {required:?}: {csp}");
    }
    for forbidden in ["unsafe-eval", " *;", " * ", "http://*", "https://*"] {
        assert!(!csp.contains(forbidden), "CSP must not contain {forbidden:?}: {csp}");
    }
}

#[test]
fn picture_roots_includes_launcher_dirs_and_excludes_home_and_root() {
    let dir = std::env::temp_dir().join(format!("ie-pic-roots-{}", std::process::id()));
    let p = paths::Paths::single(dir.clone());
    let roots = picture_roots(&p);
    assert!(roots.contains(&p.shots));
    assert!(roots.contains(&p.data));
    let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok());
    for r in &roots {
        assert!(r.parent().is_some(), "filesystem root must never be allowed: {}", r.display());
        if let (Some(h), Ok(c)) = (&home, std::fs::canonicalize(r)) {
            assert_ne!(&c, h, "home directory root must never be allowed directly");
        }
    }
}

#[test]
fn restart_env_only_passed_when_launcher_stays_open() {
    for mode in [settings::OnPlay::Stay, settings::OnPlay::Minimize] {
        let mut cmd = std::process::Command::new("true");
        configure_restart_env(&mut cmd, mode);
        let env = cmd.get_envs().find(|(k, _)| *k == process::RESTART_ENV);
        assert_eq!(env.and_then(|(_, v)| v.and_then(|s| s.to_str())), Some("75"), "{mode:?}");
    }
    let mut cmd = std::process::Command::new("true");
    cmd.env(process::RESTART_ENV, "75");
    configure_restart_env(&mut cmd, settings::OnPlay::Close);
    let env = cmd.get_envs().find(|(k, _)| *k == process::RESTART_ENV);
    assert_eq!(env, Some((std::ffi::OsStr::new(process::RESTART_ENV), None)), "OnPlay::Close must remove RESTART_ENV");
}

#[test]
fn local_only_update_status_skips_github() {
    let st = status_of_mode(Some("0.1.63".into()), None, false, false, None, true, || {
        panic!("local_only must never contact GitHub")
    });
    assert_eq!(st.launcher.current.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(st.kit.current.as_deref(), Some("0.1.63"));
    assert!(st.launcher.latest.is_none() && st.kit.latest.is_none());
}

#[test]
fn blocking_helpers_offload_and_preserve_errors() {
    let caller = std::thread::current().id();
    let worker = tauri::async_runtime::block_on(blocking(|| Ok(std::thread::current().id()))).unwrap();
    assert_ne!(worker, caller, "blocking() must execute on a background worker thread");
    let err: Result<(), String> = tauri::async_runtime::block_on(blocking(|| Err(fail("saves.notASave").with("id", "bad").into())));
    assert_eq!(err.unwrap_err(), String::from(fail("saves.notASave").with("id", "bad")));
    let items: Vec<u32> = tauri::async_runtime::block_on(blocking_or_default(|| vec![1, 2, 3]));
    assert_eq!(items, vec![1, 2, 3]);
}

#[test]
fn play_reuses_single_loaded_settings() {
    let dir = std::env::temp_dir().join(format!("ie-lib-settings-reuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let p = paths::Paths::single(dir.clone());
    let ice = cartridge::version_of("BEBF").unwrap();
    std::fs::create_dir_all(p.cartridge()).unwrap();
    std::fs::write(prepare::cartridge_copy(&p, ice), b"stub").unwrap();
    let mut conf = settings::load(&p.data);
    assert_eq!(prepare::pick_version_with(&p, conf.version.as_deref()).code, "BEBF");
    prepare::choose_version_with(&p, ice, &mut conf).unwrap();
    assert_eq!(conf.version.as_deref(), Some("BEBF"));
    // Second call with the same version must not rewrite settings.
    let mtime = std::fs::metadata(p.data.join("launcher.json")).unwrap().modified().unwrap();
    prepare::choose_version_with(&p, ice, &mut conf).unwrap();
    assert_eq!(std::fs::metadata(p.data.join("launcher.json")).unwrap().modified().unwrap(), mtime);
    assert_eq!(settings::load(&p.data).version.as_deref(), Some("BEBF"));
    // Guard against regressions introducing duplicate settings::load calls in play() or play_3ds().
    let src = include_str!("playing.rs");
    let play_body = src.split("async fn play(").nth(1).unwrap().split("fn play_3ds(").next().unwrap();
    assert_eq!(play_body.matches("settings::load(").count(), 1, "playing.rs: play() must call settings::load once");
    let play_3ds_body = src.split("fn play_3ds(").nth(1).unwrap().split("fn finish_play(").next().unwrap();
    assert_eq!(play_3ds_body.matches("settings::load(").count(), 1, "playing.rs: play_3ds() must call settings::load once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn version_icon_backfills_all_six_3ds_editions() {
    let dir = std::env::temp_dir().join(format!("ie-lib-3ds-icons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let p = paths::Paths::single(dir.clone());
    let smdh = cartridge_3ds::tests::synthetic_smdh_landmarks();
    let mut icon_paths = std::collections::HashSet::new();

    for &(pid, prod, code, _) in cartridge_3ds::KNOWN_3DS {
        let v = cartridge::version_of(code).unwrap_or_else(|| panic!("unknown 3DS code {code}"));
        assert!(v.is_3ds());
        assert!(version_icon(&p, v).is_none(), "{code}: no dump yet -> None");

        let dump = dir.join(format!("{code}.3ds"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&dump, cartridge_3ds::tests::synthetic_3ds_with_icon(pid, prod, true, Some(&smdh))).unwrap();
        cartridge_3ds::save_dump_path(&p.data, v, &dump).unwrap();

        // Lazy backfill extracts <local>/art-<stem>/icon.png on first lookup.
        let got = version_icon(&p, v).unwrap_or_else(|| panic!("{code}: expected backfilled icon"));
        let expected = p.art_of(v).join(art::ICON);
        assert_eq!(PathBuf::from(&got), expected);
        assert!(expected.is_file());
        assert!(icon_paths.insert(expected), "{code}: duplicate art_of icon path");
    }
    assert_eq!(icon_paths.len(), 6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backfill_version_art_populates_3ds_stills_and_icon_for_existing_dumps() {
    let dir = std::env::temp_dir().join(format!("ie-lib-3ds-art-backfill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = paths::Paths::single(dir.clone());
    let smdh = cartridge_3ds::tests::synthetic_smdh_landmarks();
    let still = art::tests::synthetic_sszl_ctpk_rgba5551(16, 16, 12, 8, (31u16 << 11) | 1);
    let fa = cartridge_3ds::tests::synthetic_b123(&[
        ("en/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu00f.arc", &still),
        ("en/inazuma3_ogre/data_iz/a_data_replace/ending/data/ie03o_end_edu05.arc", &still),
    ]);
    let ogre = cartridge::version_of("AXGP").unwrap();
    let dump = dir.join("ogre.3ds");
    std::fs::write(
        &dump,
        cartridge_3ds::tests::synthetic_3ds_with_icon_and_romfs(
            0x0004_0000_000F_7F00,
            "CTR-P-AXGP",
            Some(&smdh),
            &[("archive_op.fa", &fa)],
        ),
    )
    .unwrap();
    cartridge_3ds::save_dump_path(&p.data, ogre, &dump).unwrap();

    // 1. Non-active edition (want_stills = false): backfills only icon.png.
    assert!(backfill_version_art(&p, ogre, false));
    assert!(art::icon(&p.art_of(ogre)).is_some());
    assert!(art::ready(&p.art_of(ogre)).is_none());
    assert!(!backfill_version_art(&p, ogre, false), "icon already present -> no-op");

    // 2. Active edition (want_stills = true): upgrades icon-only dir with a00/a05 while keeping icon.png.
    assert!(backfill_version_art(&p, ogre, true));
    assert!(art::ready(&p.art_of(ogre)).is_some());
    assert!(p.art_of(ogre).join("a05.png").is_file());
    assert!(art::icon(&p.art_of(ogre)).is_some());
    assert!(!backfill_version_art(&p, ogre, true), "stills and icon already present -> no-op");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn game_cartridge_for_resolves_3ds_dumps_and_prefers_active_edition() {
    let dir = std::env::temp_dir().join(format!("ie-lib-3ds-music-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = paths::Paths::single(dir.clone());
    let ie2 = cartridge::version_of("BEEF").unwrap();
    let ogre = cartridge::version_of("AXGP").unwrap();
    let bomb = cartridge::version_of("AXBP").unwrap();

    assert!(game_cartridge_for(&p, ie2, "ie3").is_none());

    let ogre_dump = dir.join("ogre.3ds");
    let bomb_dump = dir.join("bomb.3ds");
    std::fs::write(&ogre_dump, b"ogre").unwrap();
    std::fs::write(&bomb_dump, b"bomb").unwrap();
    cartridge_3ds::save_dump_path(&p.data, ogre, &ogre_dump).unwrap();
    cartridge_3ds::save_dump_path(&p.data, bomb, &bomb_dump).unwrap();

    // Active DS game falls back to the first installed IE3 edition (AXGP).
    assert_eq!(game_cartridge_for(&p, ie2, "ie3").unwrap(), std::fs::canonicalize(&ogre_dump).unwrap());
    // Active Bomb Blast (AXBP) prefers its own dump over Ogre.
    assert_eq!(game_cartridge_for(&p, bomb, "ie3").unwrap(), std::fs::canonicalize(&bomb_dump).unwrap());

    let _ = std::fs::remove_dir_all(&dir);
}
