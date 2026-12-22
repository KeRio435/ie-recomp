//! The online character, its preferences, its ticket and its save.

use super::*;

#[test]
fn ie2_online_game_query_ticket_and_errors() {
    // `?game=` only for IE2, so IE1 calls stay what older servers know.
    assert_eq!(online_url_in("https://api.x/", "/v1/online/friends", "ie1"), "https://api.x/v1/online/friends");
    assert_eq!(online_url_in("https://api.x", "/v1/online/friends", "ie2"), "https://api.x/v1/online/friends?game=ie2");
    assert_eq!(online_url_in("https://api.x", "/v1/online/a?b=1", "ie2"), "https://api.x/v1/online/a?b=1&game=ie2");
    assert_eq!(online_game_of("yeef"), Some(ONLINE_GAME_IE1));
    assert_eq!(online_game_of("BEBF"), Some(ONLINE_GAME_IE2));
    assert_eq!(online_game_of("BEEP"), None);
    assert_eq!(online_game_of("YEEJ"), None);
    assert!(parse_online_game("ie3").is_err());
    assert_eq!(online_looks_of(ONLINE_GAME_IE2), &[ONLINE_DEFAULT_LOOK]);
    // The ticket names the cartridge played for IE2 only (Feu and Glace share one character).
    assert_eq!(ticket_body("ie2", Some("bebf")), Some(serde_json::json!({ "cartridge": "BEBF" })));
    assert_eq!(ticket_body("ie1", Some("YEEF")), None);
    assert_eq!(ticket_body("ie2", None), None);
    let code = |status, body: &str| crate::error::code_of(&map_http_error(status, None, body));
    for (status, body, want) in [
        (StatusCode::FORBIDDEN, r#"{"error":"game_not_enabled","game":"ie2"}"#, "online.errors.gameNotEnabled"),
        (StatusCode::BAD_REQUEST, r#"{"error":"unsupported_cartridge","reason":"game_not_enabled"}"#, "online.errors.gameNotEnabled"),
        (StatusCode::BAD_REQUEST, r#"{"error":"unsupported_cartridge"}"#, "online.errors.unsupportedCartridge"),
        (StatusCode::BAD_REQUEST, r#"{"error":"unsupported_game"}"#, "online.errors.unsupportedGame"),
        (StatusCode::BAD_REQUEST, r#"{"error":"wrong_game"}"#, "online.errors.wrongGame"),
        (StatusCode::BAD_REQUEST, r#"{"error":"pvp_unavailable"}"#, "online.errors.pvpUnavailable"),
        (StatusCode::UNPROCESSABLE_ENTITY, r#"{"error":"ie2_online_only"}"#, "online.errors.ie2OnlineOnly"),
        (StatusCode::BAD_REQUEST, r#"{"error":"cartridge_mismatch"}"#, "online.errors.cartridgeMismatch"),
        (StatusCode::BAD_REQUEST, r#"{"error":"avatar_unsupported"}"#, "online.errors.avatarUnsupported"),
    ] {
        assert_eq!(code(status, body).as_deref(), Some(want), "{body}");
    }
    // Status: game details read, an older server's missing `avatar` read as IE1-only.
    let w: WireOnlineStatus = serde_json::from_str(
        r#"{"enabled":true,"games":["ie1","ie2"],"game_details":[{"game":"ie1","cartridges":["YEEF"],"looks":[1,2],"pvp":true,"min_protocol_version":1},{"game":"ie2","cartridges":["BEEF","BEBF"],"looks":[1],"pvp":false,"avatar":false,"min_protocol_version":2}]}"#,
    )
    .unwrap();
    let details: Vec<OnlineGameDetails> = w.game_details.into_iter().map(Into::into).collect();
    assert!(details[0].avatar && details[0].pvp);
    assert!(!details[1].avatar && !details[1].pvp);
    assert_eq!(details[1].cartridges, vec!["BEEF", "BEBF"]);
}

#[test]
fn chat_moderation_codes_map_to_translated_errors() {
    let code = |status, body: &str| crate::error::code_of(&map_http_error(status, None, body));
    assert_eq!(
        code(StatusCode::FORBIDDEN, r#"{"error":"muted"}"#).as_deref(),
        Some("online.errors.muted")
    );
    assert_eq!(
        code(StatusCode::UNPROCESSABLE_ENTITY, r#"{"error":"profanity_blocked"}"#).as_deref(),
        Some("online.errors.profanityBlocked")
    );
    assert_eq!(
        code(StatusCode::BAD_REQUEST, r#"{"error":"links_not_allowed"}"#).as_deref(),
        Some("online.errors.linksNotAllowed")
    );
}

#[test]
fn online_ie1_status_character_queue_and_ticket_flow() {
    let dir = tmp_dir("online-ie1");
    let (base_url, server_join) = spawn_mock(8, move |req| match (req.method.as_str(), req.target.as_str()) {
        ("GET", "/v1/online/status") => MockResp::json(
            "200 OK",
            serde_json::json!({
                "enabled": true,
                "protocol_version": 1,
                "games": ["ie1"],
                "cartridges": ["YEEF", "YEEP", "YEEI", "YEES"],
                "online_players": 12,
                "max_players": 100,
                "queue_len": 0,
                "reserved_slots": 1
            }),
        ),
        ("GET", "/v1/online/characters/me") => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
        ("POST", "/v1/online/characters") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            let cart = b["cartridge"].as_str().unwrap();
            assert!(matches!(cart, "YEEF" | "YEEP" | "YEEI" | "YEES"));
            MockResp::json(
                "201 Created",
                serde_json::json!({
                    "id": if cart == "YEES" { "char-es" } else { "char-1" },
                    "game": "ie1",
                    "cartridge": cart,
                    "name": b["name"],
                    "team_name": b["team_name"],
                    "map_id": 0,
                    "save_version": 0
                }),
            )
        }
        ("POST", "/v1/online/queue/join") => MockResp::json(
            "200 OK",
            serde_json::json!({
                "status": "queued",
                "position": 3,
                "queue_len": 5,
                "online_players": 100,
                "max_players": 100,
                "estimated_wait_secs": 45
            }),
        ),
        ("GET", "/v1/online/queue/status") => MockResp::json(
            "200 OK",
            serde_json::json!({
                "status": "ready",
                "position": 0,
                "queue_len": 2,
                "online_players": 99,
                "max_players": 100
            }),
        ),
        ("POST", "/v1/online/ticket") => MockResp::json(
            "200 OK",
            serde_json::json!({
                "status": "admitted",
                "ticket": "iet_onetime_secret",
                "expires_in": 60,
                "protocol_version": 1,
                "ws_path": "/v1/online/ws"
            }),
        ),
        ("DELETE", "/v1/online/queue") => MockResp::empty("204 No Content"),
        _ => MockResp::empty("404 Not Found"),
    });

    save_session(
        &dir,
        &StoredSession {
            server_url: base_url.clone(),
            access_token: "iea_valid".into(),
            refresh_token: "ier_valid".into(),
            expires_at: now_secs() + 600,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();

    let st = online_status(&base_url).unwrap();
    assert!(st.enabled && st.online_players == 12 && st.max_players == 100);
    assert_eq!(st.cartridges, vec!["YEEF", "YEEP", "YEEI", "YEES"]);

    // Unsupported cartridges (JP IE1, IE2 other than French, 3DS) are rejected client-side
    // before any HTTP call; IE2 looks other than the default too.
    assert!(online_create_character(&dir, &base_url, "YEEJ", "Endou", "Raimon", None, None).is_err());
    assert!(online_create_character(&dir, &base_url, "BEEP", "Mark", "Raimon", None, None).is_err());
    assert!(online_create_character(&dir, &base_url, "BEEF", "Mark", "Raimon", Some(10), None).is_err());
    assert!(online_create_character(&dir, &base_url, "BEES", "Mark", "Raimon", None, None).is_err());

    assert!(online_character_me(&dir, &base_url).unwrap().is_none());
    let ch = online_create_character(&dir, &base_url, "YEEF", "Mark", "Raimon", None, None).unwrap();
    assert_eq!(ch.id, "char-1");
    assert_eq!(ch.cartridge, "YEEF");

    // Spanish IE1 cartridge (YEES) is accepted and normalized to uppercase.
    let ch_es = online_create_character(&dir, &base_url, "yees", "Mark", "Raimon", None, None).unwrap();
    assert_eq!(ch_es.id, "char-es");
    assert_eq!(ch_es.cartridge, "YEES");

    let q1 = online_queue_join(&dir, &base_url).unwrap();
    assert_eq!(q1.status, "queued");
    assert_eq!(q1.position, Some(3));

    let q2 = online_queue_status(&dir, &base_url).unwrap();
    assert_eq!(q2.status, "ready");

    let ticket = online_request_ticket(&dir, &base_url).unwrap();
    assert_eq!(ticket.status, "admitted");
    assert_eq!(ticket.ticket.as_deref(), Some("iet_onetime_secret"));
    assert_eq!(ticket.ws_path.as_deref(), Some("/v1/online/ws"));

    online_queue_leave(&dir, &base_url).unwrap();
    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_character_look_is_sent_read_and_changed() {
    let dir = tmp_dir("online-look");
    let (base_url, server_join) = spawn_mock(4, move |req| match (req.method.as_str(), req.target.as_str()) {
        ("POST", "/v1/online/characters") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            assert_eq!(b["look"], 13);
            MockResp::json("201 Created", serde_json::json!({
                "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Nelly", "team_name": "Raimon", "look": 13
            }))
        }
        ("GET", "/v1/online/characters/me") => MockResp::json("200 OK", serde_json::json!({
            // An older server without looks: Mark, and the launcher's own list.
            "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Nelly", "team_name": "Raimon"
        })),
        ("PATCH", "/v1/online/characters/me") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            if b["look"] == 30 {
                MockResp::json("200 OK", serde_json::json!({ "id": "c1", "look": 30 }))
            } else {
                MockResp::json("400 Bad Request", serde_json::json!({ "error": "bad_look", "looks": [1, 30] }))
            }
        }
        _ => MockResp::empty("404 Not Found"),
    });
    save_session(&dir, &StoredSession {
        server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
        expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
    }).unwrap();
    // A look outside the list is refused before any request.
    assert!(online_create_character(&dir, &base_url, "YEEF", "Nelly", "Raimon", Some(16), None).unwrap_err().contains("online.errors.badLook"));
    assert!(online_set_look(&dir, &base_url, 0).unwrap_err().contains("online.errors.badLook"));
    let ch = online_create_character(&dir, &base_url, "YEEF", "Nelly", "Raimon", Some(13), None).unwrap();
    assert_eq!(ch.look, 13);
    assert_eq!(ch.looks, ONLINE_IE1_LOOKS.to_vec());
    let me = online_character_me(&dir, &base_url).unwrap().unwrap();
    assert_eq!(me.look, ONLINE_DEFAULT_LOOK);
    assert_eq!(me.looks.len(), 16);
    assert_eq!(online_set_look(&dir, &base_url, 30).unwrap(), 30);
    // The server's own refusal is shown kindly too.
    assert!(online_set_look(&dir, &base_url, 2).unwrap_err().contains("online.errors.badLook"));
    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_character_avatar_is_sent_read_and_changed() {
    use crate::avatar::Avatar;
    let dir = tmp_dir("online-avatar");
    let jude = Avatar { head: 30, head_palette: 30, outfit: 431, kit1: Some(31), ..Default::default() };
    let (base_url, server_join) = spawn_mock(5, move |req| match (req.method.as_str(), req.target.as_str()) {
        ("POST", "/v1/online/characters") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            // Compact: unset colours are left out.
            assert_eq!(b["avatar"], serde_json::json!({ "head": 30, "head_palette": 30, "body_type": 0, "outfit": 431, "body_palette": 0, "kit1": 31 }));
            MockResp::json("201 Created", serde_json::json!({
                "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Jude", "team_name": "Raimon", "look": 30, "avatar": b["avatar"]
            }))
        }
        ("GET", "/v1/online/characters/me") => MockResp::json("200 OK", serde_json::json!({
            // A value the launcher cannot read counts as none.
            "id": "c1", "game": "ie1", "cartridge": "YEEF", "name": "Jude", "team_name": "Raimon", "avatar": { "head": 0 }
        })),
        ("PATCH", "/v1/online/characters/me") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            match &b["avatar"] {
                serde_json::Value::Null => MockResp::json("200 OK", serde_json::json!({ "id": "c1", "look": 30, "avatar": null })),
                a if a["outfit"] == 401 => MockResp::json("400 Bad Request", serde_json::json!({ "error": "bad_avatar", "part": "outfit" })),
                a => MockResp::json("200 OK", serde_json::json!({ "id": "c1", "look": 30, "avatar": a })),
            }
        }
        _ => MockResp::empty("404 Not Found"),
    });
    save_session(&dir, &StoredSession {
        server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
        expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
    }).unwrap();
    // Out of range: refused before any request.
    let bad = Avatar { head: 0, ..jude };
    assert!(online_create_character(&dir, &base_url, "YEEF", "Jude", "Raimon", Some(30), Some(bad)).unwrap_err().contains("online.errors.badAvatar"));
    assert!(online_set_avatar(&dir, &base_url, Some(bad)).unwrap_err().contains("online.errors.badAvatar"));
    let ch = online_create_character(&dir, &base_url, "YEEF", "Jude", "Raimon", Some(30), Some(jude)).unwrap();
    assert_eq!(ch.avatar, Some(jude));
    assert_eq!(online_character_me(&dir, &base_url).unwrap().unwrap().avatar, None);
    let red = Avatar { kit1: Some(0x1F), hair: Some(0), ..jude };
    assert_eq!(online_set_avatar(&dir, &base_url, Some(red)).unwrap(), Some(red));
    assert!(online_set_avatar(&dir, &base_url, Some(Avatar { outfit: 401, ..jude })).unwrap_err().contains("online.errors.badAvatar"));
    assert_eq!(online_set_avatar(&dir, &base_url, None).unwrap(), None);
    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_preferences_are_read_changed_and_passed_to_the_game() {
    let dir = tmp_dir("online-prefs");
    let (base_url, server_join) = spawn_mock(3, move |req| match (req.method.as_str(), req.target.as_str()) {
        // An older or partial answer: the defaults fill the gaps, unknown values are ignored.
        ("GET", "/v1/online/preferences") => MockResp::json("200 OK", serde_json::json!({
            "appear_offline": true, "friend_requests": "strangers", "chat_filter": "strict", "chat_restricted_by_age": true
        })),
        ("PATCH", "/v1/online/preferences") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            if b.get("default_chat_channel").is_some() {
                return MockResp::json("403 Forbidden", serde_json::json!({ "error": "chat_restricted_by_age" }));
            }
            // Only the fields changed are sent, in the server's names.
            assert_eq!(b, serde_json::json!({ "show_names": false, "friend_requests": "nobody" }));
            MockResp::json("200 OK", serde_json::json!({
                "appear_offline": false, "friend_requests": "nobody", "friend_online_notify": true,
                "default_chat_channel": "lang", "show_names": false, "chat_bubbles": true, "chat_filter": "strict"
            }))
        }
        _ => MockResp::empty("404 Not Found"),
    });
    save_session(&dir, &StoredSession {
        server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
        expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
    }).unwrap();
    let p = online_preferences(&dir, &base_url).unwrap();
    assert!(p.appear_offline && p.chat_restricted_by_age);
    assert_eq!(p.friend_requests, "everyone");
    assert_eq!(p.default_chat_channel, "local");
    assert!(p.show_names && p.chat_bubbles && p.friend_online_notify);

    let bad = OnlinePreferencesPatch { friend_requests: Some("anyone".into()), ..Default::default() };
    assert!(online_set_preferences(&dir, &base_url, &bad).unwrap_err().contains("online.errors.badPreference"));
    let patch = OnlinePreferencesPatch { show_names: Some(false), friend_requests: Some("nobody".into()), ..Default::default() };
    let saved = online_set_preferences(&dir, &base_url, &patch).unwrap();
    assert_eq!(saved.friend_requests, "nobody");
    assert!(!saved.show_names);
    let env = saved.engine_env();
    assert_eq!(env[0], ("NTR_ONLINE_SHOW_NAMES", "0".to_string()));
    assert_eq!(env[1], ("NTR_ONLINE_CHAT_BUBBLES", "1".to_string()));
    assert_eq!(env[2], ("NTR_ONLINE_FRIEND_NOTIFY", "1".to_string()));
    assert_eq!(env[3], ("NTR_ONLINE_CHAT_CHANNEL", "lang".to_string()));
    let global = OnlinePreferencesPatch { default_chat_channel: Some("global".into()), ..Default::default() };
    assert!(online_set_preferences(&dir, &base_url, &global).unwrap_err().contains("online.errors.globalChatAge"));
    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_preferences_env_never_asks_global_chat_under_16() {
    let mut p = OnlinePreferences { default_chat_channel: "global".into(), ..Default::default() };
    assert_eq!(p.engine_env()[3].1, "global");
    p.chat_restricted_by_age = true;
    assert_eq!(p.engine_env()[3].1, "local");
    let d = OnlinePreferences::default().engine_env();
    assert_eq!(d.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["1", "1", "1", "local"]);
}

#[test]
fn a_ticket_refused_for_the_terms_says_so() {
    let e = map_http_error(StatusCode::FORBIDDEN, None, r#"{"error":"terms_not_accepted","doc_version":"2026-12-22"}"#);
    assert!(e.contains("online.errors.termsNotAccepted"), "{e}");
}

#[test]
fn online_ticket_refresh_returns_the_server_answer_or_signed_out() {
    let dir = tmp_dir("online-ticket-refresh");
    let (base_url, server_join) = spawn_mock(2, move |req| {
        assert_eq!((req.method.as_str(), req.target.as_str()), ("POST", "/v1/online/ticket"));
        assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_valid"));
        assert_eq!(req.headers.get("x-legal-notices").map(String::as_str), Some("1"));
        MockResp::json("202 Accepted", serde_json::json!({ "status": "queued", "position": 4 }))
    });
    assert_eq!(online_ticket_refresh(&dir, &base_url), TicketRefresh::SignedOut);
    save_session(&dir, &StoredSession {
        server_url: base_url.clone(), access_token: "iea_valid".into(), refresh_token: "ier_valid".into(),
        expires_at: now_secs() + 600, device_id: "dev-1".into(), cached_profile: None,
    }).unwrap();
    match online_ticket_refresh(&dir, &base_url) {
        TicketRefresh::Server { status, body } => {
            assert_eq!(status, 202);
            let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(v["position"], 4);
        }
        other => panic!("{other:?}"),
    }
    // The mock serves one more request then stops: the next call cannot reach a server.
    let _ = online_ticket_refresh(&dir, &base_url);
    server_join.join().unwrap();
    assert_eq!(online_ticket_refresh(&dir, &base_url), TicketRefresh::Unavailable);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_save_download_and_upload_follow_the_server_contract() {
    let dir = tmp_dir("online-save");
    let (base_url, join) = spawn_mock(5, |req| match (req.method.as_str(), req.target.as_str()) {
        ("GET", "/v1/online/saves/current") if req.headers.get("authorization").map(String::as_str) == Some("Bearer iea_1") => {
            let mut r = MockResp::text("404 Not Found", r#"{"error":"not_found"}"#);
            r.content_type = "application/json";
            r
        }
        ("GET", "/v1/online/saves/current") => MockResp {
            status: "200 OK",
            content_type: "application/octet-stream",
            body: b"SAVE".to_vec(),
            retry_after: None,
        },
        ("PUT", "/v1/online/saves/current") => {
            assert_eq!(req.headers.get("content-type").map(String::as_str), Some("application/octet-stream"));
            assert_eq!(req.headers.get("x-online-sha256").map(String::as_str), Some(sha256_hex(&req.body).as_str()));
            match req.headers.get("x-online-base-version").map(String::as_str) {
                Some("0") => MockResp::json("201 Created", serde_json::json!({ "version": 1, "sha256": "x" })),
                Some("1") => MockResp::json("409 Conflict", serde_json::json!({ "error": "version_mismatch" })),
                _ => MockResp::json("422 Unprocessable Entity", serde_json::json!({ "error": "initial_chapter_too_high" })),
            }
        }
        _ => MockResp::empty("404 Not Found"),
    });
    seed_session(&dir, &base_url, now_secs() + 600);
    assert_eq!(online_save_download(&dir, &base_url).unwrap(), None);
    assert_eq!(online_save_upload(&dir, &base_url, 0, b"new game").unwrap(), 1);
    let err = online_save_upload(&dir, &base_url, 1, b"again").unwrap_err();
    assert!(err.contains("online.errors.saveConflict"), "{err}");
    let err = online_save_upload(&dir, &base_url, 7, b"solo").unwrap_err();
    assert!(err.contains("online.errors.saveRefused") && err.contains("initial_chapter_too_high"), "{err}");
    // A save without its version header is not taken.
    update_session(&dir, &base_url, |s| s.access_token = "iea_other".into());
    assert!(online_save_download(&dir, &base_url).is_err());
    join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
