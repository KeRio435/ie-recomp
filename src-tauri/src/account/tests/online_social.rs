//! Friends, clubs, trades.

use super::*;

#[test]
fn online_friends_flow_validation_and_error_mapping() {
    let dir = tmp_dir("online-friends");
    std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = es\n").unwrap();
    let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
    let langs_ref = seen_langs.clone();
    let req_calls = Arc::new(StdMutex::new(0usize));
    let req_ref = req_calls.clone();

    let (base_url, server_join) = spawn_mock(12, move |req| {
        assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_valid"));
        langs_ref
            .lock()
            .unwrap()
            .push(req.headers.get("accept-language").cloned().unwrap_or_default());
        match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/v1/online/friends") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "friends": [
                        {
                            "id": "fr-1",
                            "character_id": "char-es",
                            "name": "Axel",
                            "cartridge": "YEES",
                            "online": true,
                            "map_id": 12,
                            "channel_id": 2,
                            "since": "2026-12-16T10:00:00Z"
                        },
                        {
                            "id": "fr-2",
                            "character_id": "char-it",
                            "name": "Jude",
                            "cartridge": "YEEI",
                            "online": false,
                            "map_id": null,
                            "channel_id": null,
                            "since": "2026-12-15T09:00:00Z"
                        }
                    ],
                    "incoming_requests": [
                        {
                            "id": "fr-in-1",
                            "character_id": "char-en",
                            "name": "Nathan",
                            "cartridge": "YEEP",
                            "created_at": "2026-12-17T08:00:00Z"
                        }
                    ],
                    "outgoing_requests": [
                        {
                            "id": "fr-out-1",
                            "character_id": "char-fr",
                            "name": "Kevin",
                            "cartridge": "YEEF",
                            "created_at": "2026-12-17T08:05:00Z"
                        }
                    ]
                }),
            ),
            ("POST", "/v1/online/friends/requests") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                let mut n = req_ref.lock().unwrap();
                *n += 1;
                match *n {
                    1 => {
                        assert_eq!(b["target_name"], "Byron");
                        assert!(b.get("target_character_id").is_none());
                        MockResp::json(
                            "201 Created",
                            serde_json::json!({
                                "id": "fr-new-1",
                                "status": "pending",
                                "target_character_id": "char-byron",
                                "target_name": "Byron"
                            }),
                        )
                    }
                    2 => {
                        assert_eq!(b["target_character_id"], "char-uuid-9");
                        MockResp::json(
                            "201 Created",
                            serde_json::json!({
                                "id": "fr-new-2",
                                "status": "pending",
                                "target_character_id": "char-uuid-9",
                                "target_name": "Shawn"
                            }),
                        )
                    }
                    3 => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
                    4 => MockResp::json("400 Bad Request", serde_json::json!({ "error": "cannot_friend_self" })),
                    5 => MockResp::json("403 Forbidden", serde_json::json!({ "error": "blocked" })),
                    6 => MockResp::json("409 Conflict", serde_json::json!({ "error": "friend_limit" })),
                    _ => MockResp::json("409 Conflict", serde_json::json!({ "error": "friendship_already_exists" })),
                }
            }
            ("POST", "/v1/online/friends/fr-in-1/accept") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "id": "fr-in-1",
                    "status": "accepted",
                    "friend_character_id": "char-en"
                }),
            ),
            ("POST", "/v1/online/friends/fr-missing/accept") => {
                MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" }))
            }
            ("DELETE", "/v1/online/friends/fr-1") => MockResp::empty("204 No Content"),
            ("DELETE", "/v1/online/friends/fr-gone") => {
                MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" }))
            }
            _ => MockResp::empty("404 Not Found"),
        }
    });

    save_valid_session(&dir, &base_url);

    // Client-side validation rejects empty targets and path-traversal IDs before any HTTP call.
    assert!(online_send_friend_request(&dir, &base_url, None, None).unwrap_err().contains("online.errors.missingTarget"));
    assert!(online_send_friend_request(&dir, &base_url, Some("   "), None).unwrap_err().contains("online.errors.missingTarget"));
    assert!(online_send_friend_request(&dir, &base_url, None, Some("../evil")).unwrap_err().contains("online.errors.badId"));
    assert!(online_send_friend_request(&dir, &base_url, Some("bad\x07name"), None).unwrap_err().contains("online.errors.badName"));
    for bad_id in ["", "   ", "../evil", "a/b", "id?x=1", "a..b", "id#frag"] {
        assert!(online_accept_friend_request(&dir, &base_url, bad_id).unwrap_err().contains("online.errors.badId"));
        assert!(online_remove_friend(&dir, &base_url, bad_id).unwrap_err().contains("online.errors.badId"));
    }

    let list = online_friends(&dir, &base_url).unwrap();
    assert_eq!(list.friends.len(), 2);
    assert!(list.friends[0].online);
    assert_eq!((list.friends[0].map_id, list.friends[0].channel_id), (Some(12), Some(2)));
    assert!(!list.friends[1].online);
    assert_eq!((list.friends[1].map_id, list.friends[1].channel_id), (None, None));
    assert_eq!(list.incoming_requests.len(), 1);
    assert_eq!(list.outgoing_requests.len(), 1);
    let ser = serde_json::to_value(&list).unwrap();
    assert_eq!(ser["friends"][0]["characterId"], "char-es");
    assert_eq!(ser["friends"][0]["mapId"], 12);
    assert_eq!(ser["friends"][0]["channelId"], 2);
    assert_eq!(ser["incomingRequests"][0]["createdAt"], "2026-12-17T08:00:00Z");
    assert_eq!(ser["outgoingRequests"][0]["characterId"], "char-fr");

    let sent_name = online_send_friend_request(&dir, &base_url, Some("  Byron  "), None).unwrap();
    assert_eq!(sent_name.id, "fr-new-1");
    assert_eq!(sent_name.target_name, "Byron");
    assert_eq!(serde_json::to_value(&sent_name).unwrap()["targetCharacterId"], "char-byron");

    let sent_id = online_send_friend_request(&dir, &base_url, None, Some("  char-uuid-9  ")).unwrap();
    assert_eq!(sent_id.target_character_id, "char-uuid-9");

    assert!(online_send_friend_request(&dir, &base_url, Some("Ghost"), None).unwrap_err().contains("online.errors.playerNotFound"));
    assert!(online_send_friend_request(&dir, &base_url, Some("Self"), None).unwrap_err().contains("online.errors.cannotFriendSelf"));
    assert!(online_send_friend_request(&dir, &base_url, Some("Blocked"), None).unwrap_err().contains("online.errors.blocked"));
    assert!(online_send_friend_request(&dir, &base_url, Some("Cap"), None).unwrap_err().contains("online.errors.friendLimit"));
    assert!(online_send_friend_request(&dir, &base_url, Some("Dup"), None).unwrap_err().contains("online.errors.friendshipExists"));

    let accepted = online_accept_friend_request(&dir, &base_url, " fr-in-1 ").unwrap();
    assert_eq!(accepted.status, "accepted");
    assert_eq!(accepted.friend_character_id, "char-en");
    assert_eq!(serde_json::to_value(&accepted).unwrap()["friendCharacterId"], "char-en");
    assert!(online_accept_friend_request(&dir, &base_url, "fr-missing").unwrap_err().contains("online.errors.friendNotFound"));

    online_remove_friend(&dir, &base_url, "fr-1").unwrap();
    assert!(online_remove_friend(&dir, &base_url, "fr-gone").unwrap_err().contains("online.errors.friendNotFound"));

    server_join.join().unwrap();
    let langs = seen_langs.lock().unwrap();
    assert_eq!(langs.len(), 12);
    assert!(langs.iter().all(|l| l == "es"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_clubs_flow_validation_and_error_mapping() {
    let dir = tmp_dir("online-clubs");
    std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = de\n").unwrap();
    let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
    let langs_ref = seen_langs.clone();
    let me_calls = Arc::new(StdMutex::new(0usize));
    let me_ref = me_calls.clone();
    let create_calls = Arc::new(StdMutex::new(0usize));
    let create_ref = create_calls.clone();
    let leave_calls = Arc::new(StdMutex::new(0usize));
    let leave_ref = leave_calls.clone();

    let (base_url, server_join) = spawn_mock(14, move |req| {
        assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_valid"));
        langs_ref
            .lock()
            .unwrap()
            .push(req.headers.get("accept-language").cloned().unwrap_or_default());
        match (req.method.as_str(), req.target.as_str()) {
            ("GET", "/v1/online/clubs/me") => {
                let mut n = me_ref.lock().unwrap();
                *n += 1;
                match *n {
                    1 => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
                    2 => MockResp::text("200 OK", "null"),
                    _ => MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "id": "club-1",
                            "name": "Raimon Eleven",
                            "tag": "RMN",
                            "leader_character_id": "char-fr",
                            "my_role": "leader",
                            "created_at": "2026-12-16T12:00:00Z",
                            "members": [
                                {
                                    "character_id": "char-fr",
                                    "name": "Mark",
                                    "cartridge": "YEEF",
                                    "role": "leader",
                                    "online": true,
                                    "joined_at": "2026-12-16T12:00:00Z"
                                },
                                {
                                    "character_id": "char-es",
                                    "name": "Axel",
                                    "cartridge": "YEES",
                                    "role": "officer",
                                    "online": false,
                                    "joined_at": "2026-12-16T13:00:00Z"
                                }
                            ]
                        }),
                    ),
                }
            }
            ("POST", "/v1/online/clubs") => {
                let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                let mut n = create_ref.lock().unwrap();
                *n += 1;
                match *n {
                    1 => {
                        assert_eq!(b["name"], "Raimon Eleven");
                        assert_eq!(b["tag"], "RMN");
                        MockResp::json(
                            "201 Created",
                            serde_json::json!({
                                "id": "club-1",
                                "name": "Raimon Eleven",
                                "tag": "RMN",
                                "leader_character_id": "char-fr",
                                "role": "leader",
                                "members": [
                                    {
                                        "character_id": "char-fr",
                                        "name": "Mark",
                                        "role": "leader"
                                    }
                                ]
                            }),
                        )
                    }
                    2 => MockResp::json("409 Conflict", serde_json::json!({ "error": "already_in_club" })),
                    3 => MockResp::json("409 Conflict", serde_json::json!({ "error": "club_name_taken" })),
                    _ => MockResp::json("409 Conflict", serde_json::json!({ "error": "club_tag_taken" })),
                }
            }
            ("POST", "/v1/online/clubs/join/club-42") => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "club_id": "club-42",
                    "name": "Royal Academy",
                    "tag": "RYL",
                    "role": "member"
                }),
            ),
            ("POST", "/v1/online/clubs/join/club-missing") => {
                MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" }))
            }
            ("POST", "/v1/online/clubs/join/club-full") => {
                MockResp::json("409 Conflict", serde_json::json!({ "error": "club_full" }))
            }
            ("POST", "/v1/online/clubs/join/club-blocked") => {
                MockResp::json("403 Forbidden", serde_json::json!({ "error": "blocked" }))
            }
            ("POST", "/v1/online/clubs/leave") => {
                let mut n = leave_ref.lock().unwrap();
                *n += 1;
                match *n {
                    1 => MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "status": "left",
                            "club_id": "club-1",
                            "new_leader_character_id": "char-es"
                        }),
                    ),
                    2 => MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "status": "disbanded",
                            "club_id": "club-1"
                        }),
                    ),
                    _ => MockResp::json("404 Not Found", serde_json::json!({ "error": "not_found" })),
                }
            }
            _ => MockResp::empty("404 Not Found"),
        }
    });

    save_valid_session(&dir, &base_url);

    // Client-side validation rejects invalid names, tags, and path-traversal club IDs before HTTP.
    assert!(online_create_club(&dir, &base_url, "ab", "RMN").unwrap_err().contains("online.errors.badClubName"));
    assert!(online_create_club(&dir, &base_url, &"x".repeat(21), "RMN").unwrap_err().contains("online.errors.badClubName"));
    assert!(online_create_club(&dir, &base_url, "Raimon", "A").unwrap_err().contains("online.errors.badClubTag"));
    assert!(online_create_club(&dir, &base_url, "Raimon", "ABCDEF").unwrap_err().contains("online.errors.badClubTag"));
    assert!(online_create_club(&dir, &base_url, "Raimon", "RM!").unwrap_err().contains("online.errors.badClubTag"));
    for bad_id in ["", "   ", "../admin", "club/1", "club?x=1", "club..1"] {
        assert!(online_join_club(&dir, &base_url, bad_id).unwrap_err().contains("online.errors.badId"));
    }

    // GET /v1/online/clubs/me -> 404 or null yields Ok(None); 200 yields Some(OnlineClub).
    assert!(online_my_club(&dir, &base_url).unwrap().is_none());
    assert!(online_my_club(&dir, &base_url).unwrap().is_none());
    let club = online_my_club(&dir, &base_url).unwrap().unwrap();
    assert_eq!(club.id, "club-1");
    assert_eq!(club.tag, "RMN");
    assert_eq!(club.my_role, "leader");
    assert_eq!(club.members.len(), 2);
    assert!(club.members[0].online);
    let ser_club = serde_json::to_value(&club).unwrap();
    assert_eq!(ser_club["leaderCharacterId"], "char-fr");
    assert_eq!(ser_club["myRole"], "leader");
    assert_eq!(ser_club["createdAt"], "2026-12-16T12:00:00Z");
    assert_eq!(ser_club["members"][0]["characterId"], "char-fr");

    // POST /v1/online/clubs normalizes tag to uppercase and accepts `role` alias.
    let created = online_create_club(&dir, &base_url, "  Raimon Eleven  ", " rmn ").unwrap();
    assert_eq!(created.id, "club-1");
    assert_eq!(created.my_role, "leader");
    assert_eq!(created.members.len(), 1);
    assert!(online_create_club(&dir, &base_url, "Raimon", "RMN").unwrap_err().contains("online.errors.alreadyInClub"));
    assert!(online_create_club(&dir, &base_url, "Raimon", "RMN").unwrap_err().contains("online.errors.clubNameTaken"));
    assert!(online_create_club(&dir, &base_url, "Raimon", "RMN").unwrap_err().contains("online.errors.clubTagTaken"));

    // POST /v1/online/clubs/join/{club_id}
    let joined = online_join_club(&dir, &base_url, " club-42 ").unwrap();
    assert_eq!(joined.club_id, "club-42");
    assert_eq!(joined.tag, "RYL");
    assert_eq!(serde_json::to_value(&joined).unwrap()["clubId"], "club-42");
    assert!(online_join_club(&dir, &base_url, "club-missing").unwrap_err().contains("online.errors.clubNotFound"));
    assert!(online_join_club(&dir, &base_url, "club-full").unwrap_err().contains("online.errors.clubFull"));
    assert!(online_join_club(&dir, &base_url, "club-blocked").unwrap_err().contains("online.errors.blocked"));

    // POST /v1/online/clubs/leave
    let left = online_leave_club(&dir, &base_url).unwrap();
    assert_eq!(left.status, "left");
    assert_eq!(left.new_leader_character_id.as_deref(), Some("char-es"));
    assert_eq!(serde_json::to_value(&left).unwrap()["newLeaderCharacterId"], "char-es");
    let disbanded = online_leave_club(&dir, &base_url).unwrap();
    assert_eq!(disbanded.status, "disbanded");
    assert_eq!(disbanded.new_leader_character_id, None);
    assert!(online_leave_club(&dir, &base_url).unwrap_err().contains("online.errors.notInClub"));

    server_join.join().unwrap();
    let langs = seen_langs.lock().unwrap();
    assert_eq!(langs.len(), 14);
    assert!(langs.iter().all(|l| l == "de"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_trades_and_coop_milestones_with_refresh_and_errors() {
    let dir = tmp_dir("online-trades-coop");
    std::fs::write(dir.join("ie1.ini"), "[ui]\nlanguage = fr\n").unwrap();
    let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
    let langs_ref = seen_langs.clone();
    let trade_calls = Arc::new(StdMutex::new(0usize));
    let trade_ref = trade_calls.clone();
    let coop_calls = Arc::new(StdMutex::new(0usize));
    let coop_ref = coop_calls.clone();

    let (base_url, server_join) = spawn_mock(10, move |req| {
        langs_ref
            .lock()
            .unwrap()
            .push(req.headers.get("accept-language").cloned().unwrap_or_default());
        match (req.method.as_str(), req.target.as_str()) {
            ("POST", "/oauth/token") => {
                let form = parse_query(&String::from_utf8_lossy(&req.body));
                assert_eq!(form.get("grant_type").map(String::as_str), Some("refresh_token"));
                assert_eq!(form.get("refresh_token").map(String::as_str), Some("ier_stale_social"));
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "access_token": "iea_fresh_social",
                        "token_type": "Bearer",
                        "expires_in": 900,
                        "refresh_token": "ier_fresh_social",
                        "device_id": "dev-1"
                    }),
                )
            }
            ("GET", "/v1/online/trades/me") => {
                assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_fresh_social"));
                let mut n = trade_ref.lock().unwrap();
                *n += 1;
                match *n {
                    1 => MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "trades": [
                                {
                                    "id": "tr-1",
                                    "partner_character_id": "char-es",
                                    "partner_name": "Axel",
                                    "partner_cartridge": "YEES",
                                    "given": [{ "kind": 1, "item_id": 42, "qty": 2 }],
                                    "received": [{ "kind": 2, "item_id": 7, "qty": 1 }],
                                    "completed_at": "2026-12-17T08:10:00Z"
                                }
                            ]
                        }),
                    ),
                    2 => MockResp::json("200 OK", serde_json::json!({ "trades": [] })),
                    3 => MockResp::json("429 Too Many Requests", serde_json::json!({ "error": "rate_limited" }))
                        .with_retry_after("25"),
                    4 => MockResp::json("200 OK", serde_json::json!({})),
                    _ => MockResp::json("503 Service Unavailable", serde_json::json!({ "error": "online_disabled" })),
                }
            }
            ("GET", "/v1/online/coop/milestones/me") => {
                assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_fresh_social"));
                let mut n = coop_ref.lock().unwrap();
                *n += 1;
                match *n {
                    1 => MockResp::json(
                        "200 OK",
                        serde_json::json!({
                            "milestones": [
                                {
                                    "id": "ms-1",
                                    "party_id": "party-9",
                                    "chapter": 3,
                                    "milestone_id": 102,
                                    "leader_character_id": "char-fr",
                                    "participant_count": 3,
                                    "recorded_at": "2026-12-17T08:15:00Z"
                                }
                            ]
                        }),
                    ),
                    2 => MockResp::json("200 OK", serde_json::json!({ "milestones": [] })),
                    3 => MockResp::text("200 OK", "{bad-json"),
                    _ => MockResp::json("503 Service Unavailable", serde_json::json!({ "error": "online_disabled" })),
                }
            }
            _ => MockResp::empty("404 Not Found"),
        }
    });

    // Expired token triggers automatic refresh rotation on the first call.
    save_session(
        &dir,
        &StoredSession {
            server_url: base_url.clone(),
            access_token: "iea_expired_social".into(),
            refresh_token: "ier_stale_social".into(),
            expires_at: 1,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();

    let trades = online_my_trades(&dir, &base_url).unwrap();
    assert_eq!(trades.len(), 1);
    assert_eq!(trades[0].id, "tr-1");
    assert_eq!(trades[0].partner_name, "Axel");
    assert_eq!(trades[0].partner_cartridge, "YEES");
    assert_eq!(trades[0].given[0]["qty"], 2);
    assert_eq!(trades[0].received[0]["item_id"], 7);
    let ser_tr = serde_json::to_value(&trades[0]).unwrap();
    assert_eq!(ser_tr["partnerCharacterId"], "char-es");
    assert_eq!(ser_tr["partnerName"], "Axel");
    assert_eq!(ser_tr["partnerCartridge"], "YEES");
    assert_eq!(ser_tr["completedAt"], "2026-12-17T08:10:00Z");

    let rotated = load_session(&dir, &base_url).unwrap();
    assert_eq!(rotated.access_token, "iea_fresh_social");
    assert_eq!(rotated.refresh_token, "ier_fresh_social");

    assert!(online_my_trades(&dir, &base_url).unwrap().is_empty());
    let rate_err = online_my_trades(&dir, &base_url).unwrap_err();
    assert!(rate_err.contains("account.errors.rateLimited") && rate_err.contains("25"));
    assert!(online_my_trades(&dir, &base_url).unwrap_err().contains("account.errors.badResponse"));
    assert!(online_my_trades(&dir, &base_url).unwrap_err().contains("online.errors.disabled"));

    let coop = online_my_coop_milestones(&dir, &base_url).unwrap();
    assert_eq!(coop.len(), 1);
    assert_eq!(coop[0].id, "ms-1");
    assert_eq!(coop[0].party_id, "party-9");
    assert_eq!(coop[0].chapter, 3);
    assert_eq!(coop[0].milestone_id, 102);
    assert_eq!(coop[0].leader_character_id, "char-fr");
    assert_eq!(coop[0].participant_count, 3);
    assert_eq!(coop[0].recorded_at, "2026-12-17T08:15:00Z");
    let ser_ms = serde_json::to_value(&coop[0]).unwrap();
    assert_eq!(ser_ms["partyId"], "party-9");
    assert_eq!(ser_ms["milestoneId"], 102);
    assert_eq!(ser_ms["leaderCharacterId"], "char-fr");
    assert_eq!(ser_ms["participantCount"], 3);
    assert_eq!(ser_ms["recordedAt"], "2026-12-17T08:15:00Z");

    assert!(online_my_coop_milestones(&dir, &base_url).unwrap().is_empty());
    assert!(online_my_coop_milestones(&dir, &base_url).unwrap_err().contains("account.errors.badResponse"));
    assert!(online_my_coop_milestones(&dir, &base_url).unwrap_err().contains("online.errors.disabled"));

    server_join.join().unwrap();
    let langs = seen_langs.lock().unwrap();
    assert_eq!(langs.len(), 10);
    assert!(langs.iter().all(|l| l == "fr"));
    let _ = std::fs::remove_dir_all(&dir);
}
