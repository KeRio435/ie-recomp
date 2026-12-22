//! Matches and rankings.

use super::*;

#[test]
fn online_live_matches_fetches_public_summary_and_maps_errors() {
    let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
    let langs_ref = seen_langs.clone();
    let calls = Arc::new(StdMutex::new(0usize));
    let calls_ref = calls.clone();
    let (base_url, server_join) = spawn_mock(3, move |req| {
        assert_eq!(req.method, "GET");
        assert_eq!(req.target, "/v1/online/matches/live");
        langs_ref
            .lock()
            .unwrap()
            .push(req.headers.get("accept-language").cloned().unwrap_or_default());
        let mut n = calls_ref.lock().unwrap();
        *n += 1;
        match *n {
            1 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "active_count": 1,
                    "total_spectators": 3,
                    "matches": [
                        {
                            "match_id": "match-1",
                            "mode": "ranked",
                            "rated": true,
                            "phase": "first_half",
                            "home": {
                                "character_id": "char-fr",
                                "name": "Mark",
                                "cartridge": "YEEF"
                            },
                            "away": {
                                "character_id": "char-es",
                                "name": "Axel",
                                "cartridge": "YEES"
                            },
                            "score_home": 2,
                            "score_away": 1,
                            "tick": 240,
                            "spectator_count": 3,
                            "max_spectators": 20,
                            "spectatable": true,
                            "started_at_ms": 1765929600000_i64
                        }
                    ]
                }),
            ),
            2 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "active_count": 0,
                    "total_spectators": 0,
                    "matches": []
                }),
            ),
            _ => MockResp::json(
                "503 Service Unavailable",
                serde_json::json!({ "error": "online_disabled" }),
            ),
        }
    });

    let live = online_live_matches_with_lang(&base_url, "es-ES").unwrap();
    assert_eq!(live.active_count, 1);
    assert_eq!(live.total_spectators, 3);
    assert_eq!(live.matches.len(), 1);
    let m = &live.matches[0];
    assert_eq!(m.match_id, "match-1");
    assert_eq!(m.mode, "ranked");
    assert!(m.rated);
    assert_eq!(m.phase, "first_half");
    assert_eq!(m.home.name, "Mark");
    assert_eq!(m.home.cartridge, "YEEF");
    assert_eq!(m.away.name, "Axel");
    assert_eq!(m.away.cartridge, "YEES");
    assert_eq!((m.score_home, m.score_away, m.tick), (2, 1, 240));
    assert_eq!((m.spectator_count, m.max_spectators, m.spectatable), (3, 20, true));
    assert_eq!(m.started_at_ms, 1765929600000);

    let empty = online_live_matches(&base_url).unwrap();
    assert_eq!(empty.active_count, 0);
    assert_eq!(empty.total_spectators, 0);
    assert!(empty.matches.is_empty());

    let err = online_live_matches(&base_url).unwrap_err();
    assert!(err.contains("online.errors.disabled"));

    server_join.join().unwrap();
    assert_eq!(*seen_langs.lock().unwrap(), vec!["es", "en", "en"]);
}

#[test]
fn online_leaderboard_fetches_entries_season_query_and_maps_errors() {
    let seen = Arc::new(StdMutex::new(Vec::<(String, String)>::new()));
    let seen_ref = seen.clone();
    let calls = Arc::new(StdMutex::new(0usize));
    let calls_ref = calls.clone();
    let (base_url, server_join) = spawn_mock(7, move |req| {
        assert_eq!(req.method, "GET");
        seen_ref.lock().unwrap().push((
            req.target.clone(),
            req.headers.get("accept-language").cloned().unwrap_or_default(),
        ));
        let mut n = calls_ref.lock().unwrap();
        *n += 1;
        match *n {
            1 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "season": 1,
                    "entries": [
                        {
                            "rank": 1,
                            "character_id": "char-fr",
                            "name": "Mark",
                            "cartridge": "YEEF",
                            "elo": 1248,
                            "wins": 14,
                            "losses": 3,
                            "draws": 2,
                            "updated_at": "2026-12-17T08:00:00Z"
                        },
                        {
                            "rank": 2,
                            "character_id": "char-es",
                            "name": "Axel",
                            "cartridge": "YEES",
                            "elo": 1190,
                            "wins": 11,
                            "losses": 5,
                            "draws": 1,
                            "updated_at": "2026-12-17T07:45:00Z"
                        }
                    ]
                }),
            ),
            2 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "season": 3,
                    "entries": []
                }),
            ),
            3 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "season": 1,
                    "entries": []
                }),
            ),
            4 => MockResp::json(
                "503 Service Unavailable",
                serde_json::json!({ "error": "online_disabled" }),
            ),
            5 => MockResp::json(
                "429 Too Many Requests",
                serde_json::json!({ "error": "rate_limited" }),
            )
            .with_retry_after("45"),
            6 => MockResp::text("200 OK", "{not-valid-json"),
            _ => MockResp::json("200 OK", serde_json::json!({})),
        }
    });

    let lb = online_leaderboard_with_lang(&base_url, None, "fr-FR").unwrap();
    assert_eq!(lb.season, 1);
    assert_eq!(lb.entries.len(), 2);
    assert_eq!(lb.entries[0].rank, 1);
    assert_eq!(lb.entries[0].character_id, "char-fr");
    assert_eq!(lb.entries[0].name, "Mark");
    assert_eq!(lb.entries[0].cartridge, "YEEF");
    assert_eq!((lb.entries[0].elo, lb.entries[0].wins, lb.entries[0].losses, lb.entries[0].draws), (1248, 14, 3, 2));
    assert_eq!(lb.entries[0].updated_at, "2026-12-17T08:00:00Z");
    // Verify camelCase serialization for frontend IPC.
    let serialized = serde_json::to_value(&lb).unwrap();
    assert_eq!(serialized["entries"][0]["characterId"], "char-fr");
    assert_eq!(serialized["entries"][0]["updatedAt"], "2026-12-17T08:00:00Z");

    let s3 = online_leaderboard_with_lang(&base_url, Some(3), "de-DE").unwrap();
    assert_eq!(s3.season, 3);
    assert!(s3.entries.is_empty());

    // Non-positive season values clamp safely to season=1.
    let clamped = online_leaderboard(&base_url, Some(0)).unwrap();
    assert_eq!(clamped.season, 1);

    let disabled_err = online_leaderboard(&base_url, None).unwrap_err();
    assert!(disabled_err.contains("online.errors.disabled"));

    let rate_err = online_leaderboard(&base_url, None).unwrap_err();
    assert!(rate_err.contains("account.errors.rateLimited"));
    assert!(rate_err.contains("45"));

    let syntax_err = online_leaderboard(&base_url, None).unwrap_err();
    assert!(syntax_err.contains("account.errors.badResponse"));

    let schema_err = online_leaderboard(&base_url, None).unwrap_err();
    assert!(schema_err.contains("account.errors.badResponse"));

    server_join.join().unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            ("/v1/online/leaderboard".to_string(), "fr".to_string()),
            ("/v1/online/leaderboard?season=3".to_string(), "de".to_string()),
            ("/v1/online/leaderboard?season=1".to_string(), "en".to_string()),
            ("/v1/online/leaderboard".to_string(), "en".to_string()),
            ("/v1/online/leaderboard".to_string(), "en".to_string()),
            ("/v1/online/leaderboard".to_string(), "en".to_string()),
            ("/v1/online/leaderboard".to_string(), "en".to_string()),
        ]
    );
}

#[test]
fn online_my_matches_with_lang_sends_bearer_and_maps_errors() {
    let seen = Arc::new(StdMutex::new(Vec::<(String, String)>::new()));
    let seen_ref = seen.clone();
    let calls = Arc::new(StdMutex::new(0usize));
    let calls_ref = calls.clone();
    let (base_url, server_join) = spawn_mock(7, move |req| {
        assert_eq!(req.method, "GET");
        assert_eq!(req.target, "/v1/online/matches/me");
        seen_ref.lock().unwrap().push((
            req.headers.get("authorization").cloned().unwrap_or_default(),
            req.headers.get("accept-language").cloned().unwrap_or_default(),
        ));
        let mut n = calls_ref.lock().unwrap();
        *n += 1;
        match *n {
            1 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "rating": {
                        "season": 1,
                        "elo": 1032,
                        "wins": 4,
                        "losses": 2,
                        "draws": 1
                    },
                    "matches": [
                        {
                            "id": "match-win",
                            "mode": "ranked",
                            "status": "completed",
                            "opponent_character_id": "char-es",
                            "opponent_name": "Axel",
                            "opponent_cartridge": "YEES",
                            "my_score": 3,
                            "opponent_score": 1,
                            "elo_delta": 16,
                            "created_at": "2026-12-17T07:50:00Z",
                            "finished_at": "2026-12-17T07:58:00Z"
                        },
                        {
                            "id": "match-active",
                            "mode": "friendly",
                            "status": "active",
                            "opponent_character_id": "char-it",
                            "opponent_name": "Jude",
                            "opponent_cartridge": "YEEI",
                            "my_score": null,
                            "opponent_score": null,
                            "elo_delta": 0,
                            "created_at": "2026-12-17T08:05:00Z",
                            "finished_at": null
                        }
                    ]
                }),
            ),
            2 => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "rating": {
                        "season": 1,
                        "elo": 1000,
                        "wins": 0,
                        "losses": 0,
                        "draws": 0
                    },
                    "matches": []
                }),
            ),
            3 => MockResp::json("401 Unauthorized", serde_json::json!({ "error": "invalid_token" })),
            4 => MockResp::json("429 Too Many Requests", serde_json::json!({ "error": "rate_limited" }))
                .with_retry_after("30"),
            5 => MockResp::json("503 Service Unavailable", serde_json::json!({ "error": "online_disabled" })),
            6 => MockResp::text("200 OK", "not-json"),
            _ => MockResp::json("200 OK", serde_json::json!({ "matches": [] })),
        }
    });

    // Empty token is rejected client-side without hitting the server.
    let empty_tok_err = online_my_matches_with_lang(&base_url, "   ", "en").unwrap_err();
    assert!(empty_tok_err.contains("account.errors.notSignedIn"));

    let res = online_my_matches_with_lang(&base_url, "iea_secret_1", "ja_JP").unwrap();
    assert_eq!(res.rating, OnlineRating { season: 1, elo: 1032, wins: 4, losses: 2, draws: 1 });
    assert_eq!(res.matches.len(), 2);
    assert_eq!(res.matches[0].id, "match-win");
    assert_eq!(res.matches[0].mode, "ranked");
    assert_eq!(res.matches[0].status, "completed");
    assert_eq!(res.matches[0].opponent_character_id, "char-es");
    assert_eq!(res.matches[0].opponent_name, "Axel");
    assert_eq!(res.matches[0].opponent_cartridge, "YEES");
    assert_eq!(res.matches[0].my_score, Some(3));
    assert_eq!(res.matches[0].opponent_score, Some(1));
    assert_eq!(res.matches[0].elo_delta, 16);
    assert_eq!(res.matches[0].finished_at.as_deref(), Some("2026-12-17T07:58:00Z"));
    assert_eq!(res.matches[1].my_score, None);
    assert_eq!(res.matches[1].opponent_score, None);
    assert_eq!(res.matches[1].finished_at, None);
    // Verify camelCase serialization for frontend IPC.
    let serialized = serde_json::to_value(&res).unwrap();
    assert_eq!(serialized["matches"][0]["opponentCharacterId"], "char-es");
    assert_eq!(serialized["matches"][0]["opponentName"], "Axel");
    assert_eq!(serialized["matches"][0]["opponentCartridge"], "YEES");
    assert_eq!(serialized["matches"][0]["myScore"], 3);
    assert_eq!(serialized["matches"][0]["opponentScore"], 1);
    assert_eq!(serialized["matches"][0]["eloDelta"], 16);
    assert_eq!(serialized["matches"][0]["createdAt"], "2026-12-17T07:50:00Z");

    let empty = online_my_matches_with_lang(&base_url, "iea_secret_2", "es-ES").unwrap();
    assert_eq!(empty.rating.elo, 1000);
    assert!(empty.matches.is_empty());

    let unauth_err = online_my_matches_with_lang(&base_url, "iea_bad", "en").unwrap_err();
    assert!(unauth_err.contains("account.errors.sessionExpired"));

    let rate_err = online_my_matches_with_lang(&base_url, "iea_rate", "en").unwrap_err();
    assert!(rate_err.contains("account.errors.rateLimited"));
    assert!(rate_err.contains("30"));

    let disabled_err = online_my_matches_with_lang(&base_url, "iea_off", "en").unwrap_err();
    assert!(disabled_err.contains("online.errors.disabled"));

    let bad_syntax = online_my_matches_with_lang(&base_url, "iea_badjson", "en").unwrap_err();
    assert!(bad_syntax.contains("account.errors.badResponse"));

    let bad_schema = online_my_matches_with_lang(&base_url, "iea_norating", "en").unwrap_err();
    assert!(bad_schema.contains("account.errors.badResponse"));

    server_join.join().unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            ("Bearer iea_secret_1".to_string(), "ja".to_string()),
            ("Bearer iea_secret_2".to_string(), "es".to_string()),
            ("Bearer iea_bad".to_string(), "en".to_string()),
            ("Bearer iea_rate".to_string(), "en".to_string()),
            ("Bearer iea_off".to_string(), "en".to_string()),
            ("Bearer iea_badjson".to_string(), "en".to_string()),
            ("Bearer iea_norating".to_string(), "en".to_string()),
        ]
    );
}

#[test]
fn online_my_matches_refreshes_expired_token_via_session() {
    let dir = tmp_dir("my-matches-refresh");
    std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = it\n").unwrap();
    let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
    let langs_ref = seen_langs.clone();
    let (base_url, server_join) = spawn_mock(2, move |req| {
        langs_ref
            .lock()
            .unwrap()
            .push(req.headers.get("accept-language").cloned().unwrap_or_default());
        match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/oauth/token") => {
                let form = parse_query(&String::from_utf8_lossy(&req.body));
                assert_eq!(form.get("grant_type").map(String::as_str), Some("refresh_token"));
                assert_eq!(form.get("refresh_token").map(String::as_str), Some("ier_stale"));
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "access_token": "iea_fresh",
                        "token_type": "Bearer",
                        "expires_in": 900,
                        "refresh_token": "ier_fresh",
                        "device_id": "dev-1"
                    }),
                )
            }
            ("GET", "/v1/online/matches/me") => {
                assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_fresh"));
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "rating": { "season": 2, "elo": 1120, "wins": 6, "losses": 1, "draws": 0 },
                        "matches": []
                    }),
                )
            }
            _ => MockResp::empty("404 Not Found"),
        }
    });

    save_session(
        &dir,
        &StoredSession {
            server_url: base_url.clone(),
            access_token: "iea_expired".into(),
            refresh_token: "ier_stale".into(),
            expires_at: 1,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();

    let res = online_my_matches(&dir, &base_url).unwrap();
    assert_eq!(res.rating, OnlineRating { season: 2, elo: 1120, wins: 6, losses: 1, draws: 0 });
    assert!(res.matches.is_empty());
    let rotated = load_session(&dir, &base_url).unwrap();
    assert_eq!(rotated.access_token, "iea_fresh");
    assert_eq!(rotated.refresh_token, "ier_fresh");

    server_join.join().unwrap();
    assert_eq!(*seen_langs.lock().unwrap(), vec!["it", "it"]);
    let _ = std::fs::remove_dir_all(&dir);
}
