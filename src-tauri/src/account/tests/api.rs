//! Addresses, sign-in, policy, consents, sanctions, reports.

use super::*;

#[test]
fn server_url_validation() {
    assert_eq!(validate_server_url("").unwrap(), None);
    assert_eq!(validate_server_url("   ").unwrap(), None);
    assert_eq!(
        validate_server_url("https://api.example.org/").unwrap().as_deref(),
        Some("https://api.example.org")
    );
    assert_eq!(
        validate_server_url("http://127.0.0.1:8080/").unwrap().as_deref(),
        Some("http://127.0.0.1:8080")
    );
    assert_eq!(
        validate_server_url("http://localhost:3000").unwrap().as_deref(),
        Some("http://localhost:3000")
    );
    assert_eq!(
        validate_server_url("http://[::1]:8080").unwrap().as_deref(),
        Some("http://[::1]:8080")
    );
    // Reject insecure non-loopback HTTP and sneaky host prefixes.
    assert!(validate_server_url("http://api.example.org").is_err());
    assert!(validate_server_url("http://localhost.evil.example").is_err());
    assert!(validate_server_url("http://127.0.0.1.evil.example").is_err());
    assert!(validate_server_url("https://user@api.example.org").is_err());
    assert!(validate_server_url("https://api.example.org?x=1").is_err());
    assert!(validate_server_url("ftp://api.example.org").is_err());
}

#[test]
fn offline_when_unconfigured_zero_io() {
    let dir = tmp_dir("offline");
    let st = account_status(&dir, None);
    assert!(!st.configured && !st.signed_in && !st.offline);
    assert!(st.profile.is_none() && st.policy.is_none());
    assert!(!session_path(&dir).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pkce_challenge_and_authorize_url_match_server_contract() {
    // RFC 7636 Appendix B test vector.
    let challenge = PkceChallenge::challenge_for("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
    assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");

    let pkce = PkceChallenge::generate();
    assert_eq!(pkce.verifier.len(), 43);
    assert_eq!(pkce.challenge.len(), 43);
    assert_eq!(pkce.state.len(), 32);
    assert_eq!(PkceChallenge::challenge_for(&pkce.verifier), pkce.challenge);

    let url = authorize_url("https://api.example.org", "http://127.0.0.1:49152/callback", &pkce, "discord").unwrap();
    assert!(url.starts_with("https://api.example.org/oauth/authorize?"));
    assert!(url.contains("client_id=ie-recomp-launcher"));
    assert!(url.contains("code_challenge_method=S256"));
    assert!(url.contains("provider=discord"));
    assert!(authorize_url("https://api.example.org", "http://127.0.0.1:49152/callback", &pkce, "other").is_err());
}

#[test]
fn pkce_loopback_sign_in_and_state_mismatch_rejection() {
    // 1. State mismatch must be rejected cleanly.
    let listener = LoopbackListener::bind().unwrap();
    let redirect = listener.redirect_uri();
    let client_thread = std::thread::spawn(move || {
        let client = http_client().unwrap();
        let resp = client.get(format!("{redirect}?code=abc&state=wrong-state")).send().unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    });
    let err = listener.wait_for_code("expected-state", Duration::from_secs(2)).unwrap_err();
    client_thread.join().unwrap();
    assert!(err.contains("account.errors.stateMismatch"));

    // 2. Full PKCE sign-in -> token exchange -> /v1/me -> 0o600 session persistence.
    let dir = tmp_dir("pkce-ok");
    let captured_challenge = Arc::new(StdMutex::new(String::new()));
    let cc = captured_challenge.clone();
    let (base_url, server_join) = spawn_mock(2, move |req| {
        if req.method == "POST" && req.target == "/oauth/token" {
            let form = parse_query(&String::from_utf8_lossy(&req.body));
            assert_eq!(form.get("grant_type").map(String::as_str), Some("authorization_code"));
            assert_eq!(form.get("client_id").map(String::as_str), Some(LAUNCHER_CLIENT_ID));
            assert_eq!(form.get("code").map(String::as_str), Some("auth-code-42"));
            let verifier = form.get("code_verifier").unwrap();
            assert_eq!(PkceChallenge::challenge_for(verifier), *cc.lock().unwrap());
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "access_token": "iea_initial",
                    "token_type": "Bearer",
                    "expires_in": 900,
                    "refresh_token": "ier_initial",
                    "device_id": "11111111-1111-1111-1111-111111111111"
                }),
            )
        } else if req.method == "GET" && req.target == "/v1/me" {
            assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_initial"));
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "id": "22222222-2222-2222-2222-222222222222",
                    "email": "player@example.org",
                    "email_verified": true,
                    "sign_in_methods": ["password", "discord"],
                    "totp_enabled": false,
                    "recovery_codes_remaining": null,
                    "age_declared": true,
                    "locale": "en",
                    "created_at": "2026-12-11T10:00:00Z",
                    "deletion_scheduled_for": null,
                    "device_id": "11111111-1111-1111-1111-111111111111"
                }),
            )
        } else {
            MockResp::empty("404 Not Found")
        }
    });

    let cc_open = captured_challenge.clone();
    let profile = sign_in_with(&dir, &base_url, "password", Duration::from_secs(3), move |url| {
        let (_, query) = url.split_once('?').unwrap();
        let params = parse_query(query);
        *cc_open.lock().unwrap() = params.get("code_challenge").unwrap().clone();
        let redirect_uri = params.get("redirect_uri").unwrap().clone();
        let state = params.get("state").unwrap().clone();
        std::thread::spawn(move || {
            let c = http_client().unwrap();
            // Verify favicon probe is ignored gracefully before callback arrives.
            let base_cb = redirect_uri.strip_suffix("/callback").unwrap();
            let _ = c.get(format!("{base_cb}/favicon.ico")).send();
            let resp = c.get(format!("{redirect_uri}?code=auth-code-42&state={state}")).send().unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            assert!(resp.text().unwrap().contains("Signed in to IE Recomp"));
        });
        Ok(())
    })
    .unwrap();

    server_join.join().unwrap();
    assert_eq!(profile.email.as_deref(), Some("player@example.org"));
    assert!(profile.email_verified && profile.age_declared);

    // Verify restrictive Unix 0o600 permissions on account.json.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(session_path(&dir)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let saved = load_session(&dir, &base_url).unwrap();
    assert_eq!(saved.access_token, "iea_initial");
    assert_eq!(saved.refresh_token, "ier_initial");
    // Session bound to another server URL is never loaded.
    assert!(load_session(&dir, "https://other.example.org").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn loopback_timeout_and_access_denied() {
    let listener = LoopbackListener::bind().unwrap();
    let err = listener.wait_for_code("state-1", Duration::from_millis(60)).unwrap_err();
    assert!(err.contains("account.errors.signInTimeout"));

    let listener2 = LoopbackListener::bind().unwrap();
    let redirect = listener2.redirect_uri();
    let handle = std::thread::spawn(move || {
        let c = http_client().unwrap();
        let _ = c.get(format!("{redirect}?error=access_denied&state=state-2")).send();
    });
    let err2 = listener2.wait_for_code("state-2", Duration::from_secs(2)).unwrap_err();
    handle.join().unwrap();
    assert!(err2.contains("account.errors.accessDenied"));
}

#[test]
fn accept_language_normalization_and_http_header() {
    assert_eq!(normalize_accept_language(None), "en");
    assert_eq!(normalize_accept_language(Some("")), "en");
    assert_eq!(normalize_accept_language(Some("   ")), "en");
    assert_eq!(normalize_accept_language(Some("pt-BR")), "en");
    assert_eq!(normalize_accept_language(Some("en")), "en");
    assert_eq!(normalize_accept_language(Some("fr-FR")), "fr");
    assert_eq!(normalize_accept_language(Some("IT")), "it");
    assert_eq!(normalize_accept_language(Some("ja_JP")), "ja");
    assert_eq!(normalize_accept_language(Some("es-ES")), "es");
    assert_eq!(normalize_accept_language(Some("de-DE")), "de");

    let dir = tmp_dir("accept-lang");
    assert_eq!(launcher_language(&dir), "en");
    std::fs::write(dir.join("ie2firestorm.ini"), "[ui]\nlanguage = es\n").unwrap();
    assert_eq!(launcher_language(&dir), "es");

    let seen_langs = Arc::new(StdMutex::new(Vec::<String>::new()));
    let langs_ref = seen_langs.clone();
    let (base_url, server_join) = spawn_mock(3, move |req| {
        langs_ref
            .lock()
            .unwrap()
            .push(req.headers.get("accept-language").cloned().unwrap_or_default());
        match req.target.as_str() {
            "/v1/policy" => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "paused": false,
                    "min_launcher_version": "0.1.32",
                    "version": "0.1.0",
                    "online_enabled": true,
                    "legal_versions": { "terms": "2026-12-16", "privacy": "2026-12-16" }
                }),
            ),
            "/v1/me" => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "id": "acc-1", "email": "u@example.org", "email_verified": true,
                    "sign_in_methods": ["password"], "totp_enabled": false,
                    "age_declared": true, "locale": "es", "created_at": "2026-12-16T00:00:00Z",
                    "device_id": "dev-1"
                }),
            ),
            "/v1/online/status" => MockResp::json(
                "200 OK",
                serde_json::json!({
                    "enabled": true, "protocol_version": 1, "games": ["ie1"],
                    "cartridges": ["YEEF", "YEEP", "YEEI", "YEES"],
                    "online_players": 1, "max_players": 50, "queue_len": 0, "reserved_slots": 0
                }),
            ),
            _ => MockResp::empty("404 Not Found"),
        }
    });

    save_valid_session(&dir, &base_url);
    let status = account_status(&dir, Some(&base_url));
    assert!(status.configured && status.signed_in);
    assert_eq!(status.server_url.as_deref(), Some(base_url.as_str()));
    let _ = online_status_with_lang(&base_url, "de-AT").unwrap();
    server_join.join().unwrap();

    assert_eq!(*seen_langs.lock().unwrap(), vec!["es", "es", "de"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn policy_parses_optional_legal_versions() {
    let (base_url, server_join) = spawn_mock(2, move |req| {
        assert_eq!(req.target, "/v1/policy");
        if req.headers.get("accept-language").map(String::as_str) == Some("fr") {
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "paused": false,
                    "min_launcher_version": "0.1.32",
                    "version": "0.1.0",
                    "online_enabled": true,
                    "legal_versions": { "terms": "2026-12-16", "privacy": "2026-12-17" }
                }),
            )
        } else {
            // Legacy server without legal_versions field.
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "paused": false,
                    "min_launcher_version": "0.1.32",
                    "version": "0.1.0",
                    "online_enabled": false
                }),
            )
        }
    });

    let modern = fetch_policy_with_lang(&base_url, "fr").unwrap();
    assert_eq!(
        modern.legal_versions,
        Some(LegalVersions {
            terms: "2026-12-16".into(),
            privacy: "2026-12-17".into(),
        })
    );
    let legacy = fetch_policy(&base_url).unwrap();
    assert_eq!(legacy.legal_versions, None);
    server_join.join().unwrap();
}

#[test]
fn consents_list_accept_idempotent_and_validation() {
    let dir = tmp_dir("consents");
    let (base_url, server_join) = spawn_mock(3, move |req| match (req.method.as_str(), req.target.as_str()) {
        ("GET", "/v1/account/consents") => MockResp::json(
            "200 OK",
            serde_json::json!({
                "current_versions": { "terms": "2026-12-16", "privacy": "2026-12-16" },
                "consents": [
                    {
                        "id": "c-1",
                        "doc_kind": "terms",
                        "doc_version": "2026-10-01",
                        "accepted_at": "2026-10-01T12:00:00Z",
                        "ip_truncated": "192.0.2.0/24"
                    }
                ],
                "pending": [{
                    "doc_kind": "terms", "doc_version": "2026-12-16", "action": "accept",
                    "previous_version": "2026-10-01", "summary": ["What changed"], "url": "https://x/terms"
                }]
            }),
        ),
        ("POST", "/v1/account/consents") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            if b["doc_kind"] == "terms" {
                MockResp::json(
                    "201 Created",
                    serde_json::json!({
                        "id": "c-2",
                        "doc_kind": "terms",
                        "doc_version": b["doc_version"],
                        "accepted_at": "2026-12-16T18:00:00Z",
                        "ip_truncated": "192.0.2.0/24"
                    }),
                )
            } else {
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "id": "c-3",
                        "doc_kind": "privacy",
                        "doc_version": b["doc_version"],
                        "accepted_at": "2026-12-16T18:01:00Z",
                        "ip_truncated": "192.0.2.0/24",
                        "already_recorded": true
                    }),
                )
            }
        }
        _ => MockResp::empty("404 Not Found"),
    });

    save_valid_session(&dir, &base_url);

    // Client-side validation rejects invalid doc_kind / doc_version before any network call.
    assert_eq!(
        crate::error::code_of(&accept_consent(&dir, &base_url, "cookies", "2026-12-16").unwrap_err()).as_deref(),
        Some("account.badDocKind")
    );
    assert_eq!(
        crate::error::code_of(&accept_consent(&dir, &base_url, "terms", "").unwrap_err()).as_deref(),
        Some("account.badDocVersion")
    );
    assert_eq!(
        crate::error::code_of(&accept_consent(&dir, &base_url, "privacy", "2026/12/16").unwrap_err()).as_deref(),
        Some("account.badDocVersion")
    );
    assert_eq!(
        legal_doc_url("https://api.ierecomp.com/", "terms", "fr-FR").unwrap(),
        "https://api.ierecomp.com/terms?lang=fr"
    );
    assert_eq!(
        legal_doc_url("https://api.ierecomp.com", "privacy", "unknown").unwrap(),
        "https://api.ierecomp.com/privacy?lang=en"
    );
    assert_eq!(
        crate::error::code_of(&legal_doc_url("https://api.ierecomp.com", "other", "en").unwrap_err()).as_deref(),
        Some("account.badDocKind")
    );

    let listed = list_consents(&dir, &base_url).unwrap();
    assert_eq!(listed.current_versions.terms, "2026-12-16");
    assert_eq!(listed.consents.len(), 1);
    assert_eq!(listed.consents[0].doc_version, "2026-10-01");
    let notice = &listed.pending.as_ref().unwrap()[0];
    assert_eq!((notice.doc_kind.as_str(), notice.previous_version.as_deref()), ("terms", Some("2026-10-01")));
    assert_eq!(notice.summary, ["What changed"]);
    // The window reads camelCase; a server without notices gives none at all, not an empty list.
    assert_eq!(serde_json::to_value(notice).unwrap()["docVersion"], "2026-12-16");
    let old: WireAccountConsents = serde_json::from_str(r#"{"consents":[]}"#).unwrap();
    assert!(old.pending.is_none());

    let rec1 = accept_consent(&dir, &base_url, "terms", "2026-12-16").unwrap();
    assert_eq!(rec1.id, "c-2");
    assert!(!rec1.already_recorded);

    let rec2 = accept_consent(&dir, &base_url, "privacy", "2026-12-16").unwrap();
    assert_eq!(rec2.id, "c-3");
    assert!(rec2.already_recorded);

    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sanctions_list_appeal_validation_and_conflict_mapping() {
    let dir = tmp_dir("sanctions");
    let (base_url, server_join) = spawn_mock(4, move |req| match (req.method.as_str(), req.target.as_str()) {
        ("GET", "/v1/account/sanctions") => MockResp::json(
            "200 OK",
            serde_json::json!({
                "sanctions": [
                    {
                        "id": "sanc-1",
                        "kind": "mute",
                        "scope": "online",
                        "reason_code": "chat_abuse",
                        "reason_text": "Repeated spam in global chat.",
                        "issued_at": "2026-12-15T10:00:00Z",
                        "expires_at": "2026-12-22T10:00:00Z",
                        "revoked_at": null,
                        "active": true,
                        "appeal_status": "none",
                        "appeal_text": null,
                        "appealed_at": null,
                        "decided_at": null,
                        "decided_note": null
                    },
                    {
                        "id": "sanc-2",
                        "kind": "warn",
                        "scope": "online",
                        "reason_code": "name_policy",
                        "reason_text": "Disallowed character name.",
                        "issued_at": "2026-12-01T08:00:00Z",
                        "expires_at": null,
                        "revoked_at": "2026-12-02T09:00:00Z",
                        "active": false,
                        "appeal_status": "overturned",
                        "appeal_text": "False positive.",
                        "appealed_at": "2026-12-01T12:00:00Z",
                        "decided_at": "2026-12-02T09:00:00Z",
                        "decided_note": "Confirmed false positive, warning lifted."
                    }
                ]
            }),
        ),
        ("POST", "/v1/account/sanctions/sanc-1/appeal") => {
            let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            assert_eq!(b["appeal_text"], "My keyboard stuck, sorry.");
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "id": "sanc-1",
                    "appeal_status": "pending",
                    "appeal_text": "My keyboard stuck, sorry.",
                    "appealed_at": "2026-12-16T19:00:00Z"
                }),
            )
        }
        ("POST", "/v1/account/sanctions/sanc-dup/appeal") => MockResp::json(
            "409 Conflict",
            serde_json::json!({ "error": "appeal_already_submitted" }),
        ),
        ("POST", "/v1/account/sanctions/sanc-2/appeal") => MockResp::json(
            "409 Conflict",
            serde_json::json!({ "error": "sanction_revoked" }),
        ),
        _ => MockResp::empty("404 Not Found"),
    });

    save_valid_session(&dir, &base_url);

    // Client-side validation before network.
    assert!(appeal_sanction(&dir, &base_url, "../evil", "reason").unwrap_err().contains("account.errors.badId"));
    assert_eq!(
        crate::error::code_of(&appeal_sanction(&dir, &base_url, "sanc-1", "   ").unwrap_err()).as_deref(),
        Some("account.badAppealText")
    );
    let too_long = "a".repeat(2001);
    assert_eq!(
        crate::error::code_of(&appeal_sanction(&dir, &base_url, "sanc-1", &too_long).unwrap_err()).as_deref(),
        Some("account.badAppealText")
    );
    assert_eq!(
        crate::error::code_of(&appeal_sanction(&dir, &base_url, "sanc-1", "bad\x07bell").unwrap_err()).as_deref(),
        Some("account.badAppealText")
    );

    let list = list_sanctions(&dir, &base_url).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].kind, "mute");
    assert!(list[0].active);
    assert_eq!(list[0].appeal_status, "none");
    assert_eq!(list[1].appeal_status, "overturned");
    assert_eq!(
        list[1].decided_note.as_deref(),
        Some("Confirmed false positive, warning lifted.")
    );

    let appealed = appeal_sanction(&dir, &base_url, "sanc-1", "  My keyboard stuck, sorry.  ").unwrap();
    assert_eq!(appealed.appeal_status, "pending");
    assert_eq!(appealed.appeal_text, "My keyboard stuck, sorry.");

    // 409 appeal_already_submitted and sanction_revoked map cleanly via error.rs.
    let dup_err = appeal_sanction(&dir, &base_url, "sanc-dup", "Second attempt").unwrap_err();
    assert_eq!(crate::error::code_of(&dup_err).as_deref(), Some("account.appealAlreadySubmitted"));
    let rev_err = appeal_sanction(&dir, &base_url, "sanc-2", "Already lifted").unwrap_err();
    assert_eq!(crate::error::code_of(&rev_err).as_deref(), Some("account.sanctionRevoked"));

    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn online_report_submission_and_validation() {
    let dir = tmp_dir("reports");
    let (base_url, server_join) = spawn_mock(2, move |req| {
        assert_eq!(req.method, "POST");
        assert_eq!(req.target, "/v1/reports");
        let b: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
        if b["target_account_id"] == "self-acc" {
            return MockResp::json("400 Bad Request", serde_json::json!({ "error": "cannot_report_self" }));
        }
        assert_eq!(b["category"], "chat");
        assert_eq!(b["reason"], "Abusive message in room");
        assert_eq!(b["context_json"]["channel"], "room");
        MockResp::json(
            "201 Created",
            serde_json::json!({
                "id": "rep-1",
                "target_account_id": b["target_account_id"],
                "category": "chat",
                "status": "open",
                "created_at": "2026-12-16T19:30:00Z"
            }),
        )
    });

    save_valid_session(&dir, &base_url);

    // Client-side validation rejects bad inputs before any HTTP call.
    assert_eq!(
        crate::error::code_of(&submit_report(&dir, &base_url, "invalid", "target-1", "reason", None).unwrap_err()).as_deref(),
        Some("account.badReportCategory")
    );
    assert!(submit_report(&dir, &base_url, "chat", "../bad", "reason", None).unwrap_err().contains("account.errors.badId"));
    assert_eq!(
        crate::error::code_of(&submit_report(&dir, &base_url, "chat", "target-1", "   ", None).unwrap_err()).as_deref(),
        Some("account.badReportReason")
    );
    let long_reason = "x".repeat(501);
    assert_eq!(
        crate::error::code_of(&submit_report(&dir, &base_url, "chat", "target-1", &long_reason, None).unwrap_err()).as_deref(),
        Some("account.badReportReason")
    );
    assert_eq!(
        crate::error::code_of(&submit_report(&dir, &base_url, "chat", "target-1", "line1\nline2", None).unwrap_err()).as_deref(),
        Some("account.badReportReason")
    );
    // Context must be a shallow bounded JSON object (not array, not too deep, <= 2 KiB).
    assert_eq!(
        crate::error::code_of(
            &submit_report(&dir, &base_url, "chat", "target-1", "valid", Some(serde_json::json!([1, 2]))).unwrap_err()
        ).as_deref(),
        Some("account.badReportContext")
    );
    assert_eq!(
        crate::error::code_of(
            &submit_report(
                &dir,
                &base_url,
                "chat",
                "target-1",
                "valid",
                Some(serde_json::json!({ "a": { "b": { "c": { "d": 1 } } } }))
            )
            .unwrap_err()
        )
        .as_deref(),
        Some("account.badReportContext")
    );

    let receipt = submit_report(
        &dir,
        &base_url,
        "chat",
        "target-1",
        "  Abusive message in room  ",
        Some(serde_json::json!({ "channel": "room", "room_code": "ABC123" })),
    )
    .unwrap();
    assert_eq!(receipt.id, "rep-1");
    assert_eq!(receipt.target_account_id, "target-1");
    assert_eq!(receipt.category, "chat");
    assert_eq!(receipt.status, "open");

    let self_err = submit_report(&dir, &base_url, "abuse", "self-acc", "Testing self report", None).unwrap_err();
    assert_eq!(crate::error::code_of(&self_err).as_deref(), Some("account.cannotReportSelf"));

    server_join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
