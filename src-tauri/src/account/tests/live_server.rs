//! Against a real `ie-recomp-server` (ignored unless its address is given).

use super::*;

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn build_live_eu_save(ie1: bool, code: &[u8; 4], chapter: u8) -> Vec<u8> {
    const IE1_VERSION: u32 = 0x1915_0A04;
    const IE1_SUMMARY_OFFSET: u32 = 0x40;
    const IE1_DATA_SIZE: u32 = 0x7DC4;
    const IE2_DATA_SIZE: u32 = 0x7F0C;

    let data_size = if ie1 { IE1_DATA_SIZE } else { IE2_DATA_SIZE };
    let end = 0x40 + data_size as usize;
    let mut d = vec![0xFFu8; crate::saves::SAVE_SIZE];
    d[0..end].fill(0);
    if ie1 {
        d[4..0x14].copy_from_slice(b"INAZUMA_11_EU\0\0\0");
    } else {
        d[4..0x14].copy_from_slice(b"INAZUMA2_12_EU\0\0");
    }
    d[0x14..0x18].copy_from_slice(code);
    d[0x18..0x1C].copy_from_slice(&IE1_VERSION.to_le_bytes());
    d[0x1C..0x20].copy_from_slice(&IE1_SUMMARY_OFFSET.to_le_bytes());
    d[0x24] = 1;

    d[0x48..0x4C].copy_from_slice(&IE1_VERSION.to_le_bytes());
    d[0x4C..0x50].copy_from_slice(&data_size.to_le_bytes());
    d[0x50..0x54].copy_from_slice(&266_922u32.to_le_bytes());
    d[0x54..0x58].copy_from_slice(&[chapter, 7, 1, 9]);
    d[0x58..0x5C].copy_from_slice(&1200u32.to_le_bytes());
    d[0x5C..0x64].copy_from_slice(&[0x82, 0x6C, 0x82, 0x60, 0x82, 0x71, 0x82, 0x6A]);
    d[0x74..0x7A].copy_from_slice(b"Raimon");

    d[0x4D4..0x4D8].copy_from_slice(&1200u32.to_le_bytes());
    d[0x4D8..0x4DC].copy_from_slice(&300u32.to_le_bytes());

    let body_crc = crc32fast::hash(&d[0xC0..end]);
    d[0x44..0x48].copy_from_slice(&body_crc.to_le_bytes());
    let summary_crc = crc32fast::hash(&d[0x44..0xC0]);
    d[0x40..0x44].copy_from_slice(&summary_crc.to_le_bytes());
    let header_crc = crc32fast::hash(&d[4..0x40]);
    d[0..4].copy_from_slice(&header_crc.to_le_bytes());
    d
}

fn random_hex(n_bytes: usize) -> String {
    let mut buf = vec![0u8; n_bytes];
    OsRng.fill_bytes(&mut buf);
    hex_lower(&buf)
}

fn random_uuid() -> String {
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex_lower(&b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

fn run_live_psql(container: &str, db: &str, sql: &str) {
    let out = std::process::Command::new("docker")
        .args([
            "exec",
            "-i",
            container,
            "psql",
            "-U",
            "postgres",
            "-d",
            db,
            "-v",
            "ON_ERROR_STOP=1",
            "-c",
            sql,
        ])
        .output()
        .expect("docker exec psql");
    assert!(
        out.status.success(),
        "psql exited with {:?}: stdout={} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

/// Live cross-repo E2E test against a real running `ie-recomp-server` + PostgreSQL 16.
///
/// Strictly opt-in (`#[ignore]`): skipped in normal `cargo test`.
/// Set `IE_LIVE_SERVER_URL=http://127.0.0.1:<port>` (plus optional `IE_LIVE_PG_CONTAINER`,
/// `IE_LIVE_PG_DB`, and `IE_LIVE_ADMIN_TOKEN`) and run:
/// `cargo test --manifest-path src-tauri/Cargo.toml live_server_cross_repo_e2e -- --ignored --nocapture`
#[test]
#[ignore = "requires live ie-recomp-server configured via IE_LIVE_SERVER_URL"]
fn live_server_cross_repo_e2e() {
    let raw_url = std::env::var("IE_LIVE_SERVER_URL").unwrap_or_default();
    let Some(base_url) = validate_server_url(&raw_url).expect("valid IE_LIVE_SERVER_URL") else {
        return;
    };
    let pg_container = std::env::var("IE_LIVE_PG_CONTAINER")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let pg_db = std::env::var("IE_LIVE_PG_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ie_recomp_e2e".into());
    let admin_token = std::env::var("IE_LIVE_ADMIN_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let dir_a = TempDirGuard(tmp_dir("live-a"));
    let dir_b = TempDirGuard(tmp_dir("live-b"));
    let dir_a_pc2 = TempDirGuard(tmp_dir("live-a-pc2"));
    let dir_b_pc2 = TempDirGuard(tmp_dir("live-b-pc2"));
    std::fs::create_dir_all(dir_a.0.join("saves")).unwrap();
    std::fs::create_dir_all(dir_b.0.join("saves")).unwrap();
    std::fs::create_dir_all(dir_a_pc2.0.join("saves")).unwrap();
    std::fs::create_dir_all(dir_b_pc2.0.join("saves")).unwrap();
    std::fs::write(dir_a.0.join("ie1.ini"), "[ui]\nlanguage = es\n").unwrap();
    std::fs::write(dir_b.0.join("ie1.ini"), "[ui]\nlanguage = fr\n").unwrap();
    std::fs::write(dir_a_pc2.0.join("ie1.ini"), "[ui]\nlanguage = de\n").unwrap();
    std::fs::write(dir_b_pc2.0.join("ie1.ini"), "[ui]\nlanguage = it\n").unwrap();

    // 1. Public endpoints and 6-language negotiation (policy, legal docs, online status, live matches, leaderboard).
    let policy = fetch_policy(&base_url).expect("GET /v1/policy");
    assert!(!policy.paused);
    assert!(policy.online_enabled);
    assert!(!policy.min_launcher_version.is_empty());
    assert!(!policy.version.is_empty());
    let legal_versions = policy.legal_versions.clone().expect("policy must include legal_versions");
    assert!(!legal_versions.terms.is_empty());
    assert!(!legal_versions.privacy.is_empty());

    for lang in ALLOWED_LANGS {
        let pol_l = fetch_policy_with_lang(&base_url, lang).expect("policy with lang");
        assert_eq!(pol_l.legal_versions, Some(legal_versions.clone()));
        let st_l = online_status_with_lang(&base_url, lang).expect("online status with lang");
        assert!(st_l.enabled);
        assert!(st_l.protocol_version >= 1);
        assert!(st_l.games.iter().any(|g| g == "ie1"));
        for code in ["YEEF", "YEEP", "YEEI", "YEES"] {
            assert!(st_l.cartridges.iter().any(|c| c == code), "cartridge {code} advertised");
        }
        let live_l = online_live_matches_with_lang(&base_url, lang).expect("live matches with lang");
        assert_eq!(live_l.active_count, 0);
        assert!(live_l.matches.is_empty());

        let client = http_client_for_lang(lang).unwrap();
        for doc in ["terms", "privacy"] {
            let doc_url = legal_doc_url(&base_url, doc, lang).unwrap();
            let resp = client.get(&doc_url).send().expect("GET legal doc");
            assert_eq!(resp.status(), StatusCode::OK, "GET {doc_url}");
            let html = resp.text().unwrap();
            assert!(html.contains(&format!("lang=\"{lang}\"")), "html lang={lang} for {doc}");
        }
    }

    let lb_default = online_leaderboard_with_lang(&base_url, None, "es").expect("default leaderboard");
    assert_eq!(lb_default.season, 1);
    let lb_empty = online_leaderboard_with_lang(&base_url, Some(99), "de").expect("empty season leaderboard");
    assert_eq!(lb_empty.season, 99);
    assert!(lb_empty.entries.is_empty());

    let pre_status = account_status(&dir_a.0, Some(&base_url));
    assert!(pre_status.configured && !pre_status.signed_in && !pre_status.offline);
    assert!(pre_status.policy.is_some());

    // 2. Register and sign in PlayerA and PlayerB against the real server.
    let run_tag = random_hex(4);
    let email_a = format!("e2e-a-{run_tag}@example.test");
    let email_b = format!("e2e-b-{run_tag}@example.test");
    let pass_a = format!("PassA-{}!9x", random_hex(8));
    let pass_b = format!("PassB-{}!9y", random_hex(8));
    let raw_client = http_client_for_lang("en").unwrap();

    for (email, pass, locale) in [(&email_a, &pass_a, "es"), (&email_b, &pass_b, "fr")] {
        let reg = raw_client
            .post(format!("{base_url}/v1/auth/register"))
            .json(&serde_json::json!({
                "email": email,
                "password": pass,
                "birth_year": 2000,
                "locale": locale,
            }))
            .send()
            .expect("POST /v1/auth/register");
        assert_eq!(reg.status(), StatusCode::ACCEPTED, "register {email}");
    }

    let login_into = |dir: &Path, email: &str, pass: &str, device: &str| -> StoredSession {
        let resp = raw_client
            .post(format!("{base_url}/v1/auth/login"))
            .json(&serde_json::json!({
                "email": email,
                "password": pass,
                "device_name": device,
                "platform": "linux",
            }))
            .send()
            .expect("POST /v1/auth/login");
        assert_eq!(resp.status(), StatusCode::OK, "login {email}");
        let body: serde_json::Value = resp.json().expect("login json");
        let session = StoredSession {
            server_url: base_url.clone(),
            access_token: body["access_token"].as_str().unwrap().to_string(),
            refresh_token: body["refresh_token"].as_str().unwrap().to_string(),
            expires_at: now_secs() + body["expires_in"].as_u64().unwrap_or(900),
            device_id: body["device_id"].as_str().unwrap().to_string(),
            cached_profile: None,
        };
        save_session(dir, &session).unwrap();
        session
    };

    let sess_a = login_into(&dir_a.0, &email_a, &pass_a, "Live-E2E-A");
    let sess_b = login_into(&dir_b.0, &email_b, &pass_b, "Live-E2E-B");
    save_session(&dir_b_pc2.0, &sess_b).unwrap();

    // Unverified account check + email_not_verified error mapping.
    let me_a_unverified = fetch_me(&dir_a.0, &base_url).expect("GET /v1/me PlayerA");
    let me_b_unverified = fetch_me(&dir_b.0, &base_url).expect("GET /v1/me PlayerB");
    assert!(!me_a_unverified.email_verified);
    assert!(me_a_unverified.age_declared);
    assert_eq!(me_a_unverified.locale, "es");
    assert_eq!(me_b_unverified.locale, "fr");
    assert!(online_character_me(&dir_a.0, &base_url)
        .unwrap_err()
        .contains("account.errors.emailNotVerified"));
    assert!(crate::cloud::fetch_manifest(&dir_a.0, &base_url, "ie2-eu")
        .unwrap_err()
        .contains("account.errors.emailNotVerified"));

    let Some(pg_name) = pg_container.as_deref() else {
        let _ = logout(&dir_a.0, &base_url);
        let _ = logout(&dir_b.0, &base_url);
        return;
    };

    // Mark both test accounts verified in PostgreSQL.
    assert!(valid_path_id(&me_a_unverified.id) && valid_path_id(&me_b_unverified.id));
    run_live_psql(
        pg_name,
        &pg_db,
        &format!(
            "UPDATE account.accounts SET email_verified_at = now() WHERE id IN ('{}', '{}');",
            me_a_unverified.id, me_b_unverified.id
        ),
    );

    // Verify signed-in account_status, devices, age_already_declared, and real refresh rotation.
    let signed_status = account_status(&dir_a.0, Some(&base_url));
    assert!(signed_status.signed_in && !signed_status.offline);
    let me_a = signed_status.profile.expect("signed-in profile A");
    assert!(me_a.email_verified);
    let me_b = fetch_me(&dir_b.0, &base_url).expect("verified profile B");
    assert!(me_b.email_verified);

    let devices_a = list_devices(&dir_a.0, &base_url).expect("GET /v1/devices");
    assert_eq!(devices_a.len(), 1);
    assert!(devices_a[0].current);
    assert_eq!(devices_a[0].name, "Live-E2E-A");

    assert!(set_age(&dir_a.0, &base_url, 1998)
        .unwrap_err()
        .contains("account.errors.ageAlreadyDeclared"));

    // Force token expiry locally to exercise real POST /oauth/token refresh rotation.
    let mut stale = load_session(&dir_a.0, &base_url).unwrap();
    stale.expires_at = 1;
    save_session(&dir_a.0, &stale).unwrap();
    let me_a_after_refresh = fetch_me(&dir_a.0, &base_url).expect("me after live refresh");
    assert_eq!(me_a_after_refresh.id, me_a.id);
    let rotated_a = load_session(&dir_a.0, &base_url).unwrap();
    assert_ne!(rotated_a.access_token, sess_a.access_token);
    assert_ne!(rotated_a.refresh_token, sess_a.refresh_token);

    // Share rotated access token with PC2 folder for cloud pull testing later.
    save_session(&dir_a_pc2.0, &rotated_a).unwrap();

    // 3. Legal Jalon B/C: consents + sanctions + appeals.
    let consents0 = list_consents(&dir_a.0, &base_url).expect("GET /v1/account/consents (empty)");
    assert_eq!(consents0.current_versions, legal_versions);
    assert!(consents0.consents.is_empty());

    let c_terms = accept_consent(&dir_a.0, &base_url, "terms", &legal_versions.terms)
        .expect("POST /v1/account/consents terms");
    assert_eq!(c_terms.doc_kind, "terms");
    assert_eq!(c_terms.doc_version, legal_versions.terms);
    assert!(!c_terms.already_recorded);
    assert!(!c_terms.accepted_at.is_empty());
    assert!(!c_terms.ip_truncated.is_empty());

    let c_terms_dup = accept_consent(&dir_a.0, &base_url, "terms", &legal_versions.terms)
        .expect("POST /v1/account/consents terms (idempotent)");
    assert_eq!(c_terms_dup.id, c_terms.id);
    assert!(c_terms_dup.already_recorded);

    let c_priv = accept_consent(&dir_a.0, &base_url, "privacy", &legal_versions.privacy)
        .expect("POST /v1/account/consents privacy");
    assert_eq!(c_priv.doc_kind, "privacy");
    assert!(!c_priv.already_recorded);

    let consents1 = list_consents(&dir_a.0, &base_url).expect("GET /v1/account/consents (populated)");
    assert_eq!(consents1.consents.len(), 2);

    let sanctions0 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (empty)");
    assert!(sanctions0.is_empty());

    let sanction_id = if let Some(ref adm) = admin_token {
        let resp = raw_client
            .post(format!("{base_url}/v1/admin/sanctions"))
            .bearer_auth(adm)
            .json(&serde_json::json!({
                "account_id": me_a.id,
                "kind": "suspend",
                "scope": "online",
                "reason_code": "chat_abuse",
                "reason_text": "Temporary moderation test notice",
                "duration_hours": 24,
            }))
            .send()
            .expect("POST /v1/admin/sanctions");
        assert_eq!(resp.status(), StatusCode::CREATED, "admin create sanction");
        let v: serde_json::Value = resp.json().unwrap();
        v["id"].as_str().unwrap().to_string()
    } else {
        let id = format!(
            "{}-{}-{}-{}-{}",
            random_hex(4),
            random_hex(2),
            random_hex(2),
            random_hex(2),
            random_hex(6)
        );
        run_live_psql(
            pg_name,
            &pg_db,
            &format!(
                "INSERT INTO online.sanctions (id, account_id, kind, scope, reason_code, reason_text, expires_at) \
                 VALUES ('{id}', '{}', 'suspend', 'online', 'chat_abuse', 'Temporary moderation test notice', now() + interval '24 hours');",
                me_a.id
            ),
        );
        id
    };

    // Suspended account is blocked from online routes and can view + appeal the sanction.
    assert!(online_character_me(&dir_a.0, &base_url)
        .unwrap_err()
        .contains("online.errors.banned"));

    let sanctions1 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (populated)");
    assert_eq!(sanctions1.len(), 1);
    assert_eq!(sanctions1[0].id, sanction_id);
    assert_eq!(sanctions1[0].kind, "suspend");
    assert_eq!(sanctions1[0].scope, "online");
    assert_eq!(sanctions1[0].reason_code, "chat_abuse");
    assert_eq!(sanctions1[0].reason_text, "Temporary moderation test notice");
    assert!(sanctions1[0].active);
    assert!(sanctions1[0].expires_at.is_some());
    assert_eq!(sanctions1[0].appeal_status, "none");

    let appeal = appeal_sanction(
        &dir_a.0,
        &base_url,
        &sanction_id,
        "Requesting human review for automated test sanction",
    )
    .expect("POST /v1/account/sanctions/{id}/appeal");
    assert_eq!(appeal.id, sanction_id);
    assert_eq!(appeal.appeal_status, "pending");
    assert_eq!(appeal.appeal_text, "Requesting human review for automated test sanction");
    assert!(!appeal.appealed_at.is_empty());

    assert!(appeal_sanction(&dir_a.0, &base_url, &sanction_id, "Second appeal attempt")
        .unwrap_err()
        .contains("account.appealAlreadySubmitted"));

    let sanctions2 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (appealed)");
    assert_eq!(sanctions2[0].appeal_status, "pending");
    assert_eq!(
        sanctions2[0].appeal_text.as_deref(),
        Some("Requesting human review for automated test sanction")
    );
    assert!(sanctions2[0].appealed_at.is_some());

    // Overturn appeal so PlayerA is unbanned while keeping full DSA Art. 17 decision history.
    if let Some(ref adm) = admin_token {
        let resp = raw_client
            .post(format!("{base_url}/v1/admin/sanctions/{sanction_id}/appeal/decide"))
            .bearer_auth(adm)
            .json(&serde_json::json!({
                "decision": "overturned",
                "decided_note": "Overturned after automated E2E review",
            }))
            .send()
            .expect("POST /v1/admin/sanctions/{id}/appeal/decide");
        assert_eq!(resp.status(), StatusCode::OK);
    } else {
        run_live_psql(
            pg_name,
            &pg_db,
            &format!(
                "UPDATE online.sanctions \
                 SET appeal_status = 'overturned', decided_at = now(), \
                     decided_note = 'Overturned after automated E2E review', revoked_at = now() \
                 WHERE id = '{sanction_id}';"
            ),
        );
    }
    let sanctions3 = list_sanctions(&dir_a.0, &base_url).expect("GET /v1/account/sanctions (overturned)");
    assert_eq!(sanctions3.len(), 1);
    assert!(!sanctions3[0].active);
    assert!(sanctions3[0].revoked_at.is_some());
    assert_eq!(sanctions3[0].appeal_status, "overturned");
    assert!(sanctions3[0].decided_at.is_some());
    assert_eq!(
        sanctions3[0].decided_note.as_deref(),
        Some("Overturned after automated E2E review")
    );
    assert!(appeal_sanction(&dir_a.0, &base_url, &sanction_id, "Appeal after revoke")
        .unwrap_err()
        .contains("account.sanctionRevoked"));

    // 4. Online characters (`YEES` Spanish + `YEEF` French), queue, and WebSocket ticket.
    assert!(online_character_me(&dir_a.0, &base_url).expect("char_me before create").is_none());

    let char_name_a = format!("MarkES{}", &run_tag[..4]);
    let char_name_b = format!("AxelFR{}", &run_tag[..4]);
    let char_a = online_create_character(&dir_a.0, &base_url, "YEES", &char_name_a, "Raimon ES", Some(10), None)
        .expect("create YEES character");
    assert_eq!(char_a.game, "ie1");
    assert_eq!(char_a.cartridge, "YEES");
    assert_eq!(char_a.name, char_name_a);
    assert_eq!(char_a.team_name, "Raimon ES");
    assert_eq!(char_a.look, 10);

    let char_b = online_create_character(&dir_b.0, &base_url, "YEEF", &char_name_b, "Raimon FR", None, None)
        .expect("create YEEF character");
    assert_eq!(char_b.cartridge, "YEEF");

    // PlayerB has not accepted the terms: a server with notices says what changed and refuses the
    // ticket until they are accepted; an older server has no notices and lets the player in.
    let consents_b = list_consents(&dir_b.0, &base_url).expect("consents B");
    if let Some(pending) = consents_b.pending {
        let kinds: Vec<&str> = pending.iter().map(|n| n.doc_kind.as_str()).collect();
        assert_eq!(kinds, ["terms", "privacy"]);
        assert!(pending.iter().all(|n| !n.summary.is_empty() && n.previous_version.is_none()));
        assert_eq!(pending[0].doc_version, legal_versions.terms);
        assert!(online_request_ticket(&dir_b.0, &base_url)
            .unwrap_err()
            .contains("online.errors.termsNotAccepted"));
        // Refusing changes nothing else: the rest of the account still answers.
        assert!(online_character_me(&dir_b.0, &base_url).expect("character B after refusing").is_some());
        accept_consent(&dir_b.0, &base_url, "terms", &legal_versions.terms).expect("accept terms B");
        let left = list_consents(&dir_b.0, &base_url).expect("consents B after accepting").pending.unwrap();
        assert_eq!(left.iter().map(|n| n.doc_kind.as_str()).collect::<Vec<_>>(), ["privacy"]);
    }
    assert_eq!(online_request_ticket(&dir_b.0, &base_url).expect("ticket B").status, "admitted");
    online_queue_leave(&dir_b.0, &base_url).expect("leave queue B");

    assert!(online_create_character(&dir_a.0, &base_url, "YEES", "SecondOne", "Raimon", None, None)
        .unwrap_err()
        .contains("online.errors.characterExists"));

    let loaded_a = online_character_me(&dir_a.0, &base_url)
        .expect("char_me after create")
        .expect("character present");
    assert_eq!(loaded_a.id, char_a.id);
    assert_eq!(loaded_a.cartridge, "YEES");
    assert!(loaded_a.created_at.is_some());
    assert!(loaded_a.save.is_none());

    let q_join = online_queue_join(&dir_a.0, &base_url).expect("POST /v1/online/queue/join");
    assert_eq!(q_join.status, "ready");
    let q_st = online_queue_status(&dir_a.0, &base_url).expect("GET /v1/online/queue/status");
    assert_eq!(q_st.status, "ready");
    let ticket = online_request_ticket(&dir_a.0, &base_url).expect("POST /v1/online/ticket");
    assert_eq!(ticket.status, "admitted");
    assert!(ticket.ticket.as_deref().unwrap_or("").starts_with("iet_"));
    assert_eq!(ticket.ws_path.as_deref(), Some("/v1/online/ws"));
    assert!(ticket.protocol_version.unwrap_or(0) >= 1);
    online_queue_leave(&dir_a.0, &base_url).expect("DELETE /v1/online/queue");

    // 5. Friends (5.2): empty -> send -> incoming/outgoing -> accept -> both see friend -> remove.
    let fr_empty = online_friends(&dir_a.0, &base_url).expect("GET /v1/online/friends (empty)");
    assert!(fr_empty.friends.is_empty());
    assert!(fr_empty.incoming_requests.is_empty());
    assert!(fr_empty.outgoing_requests.is_empty());

    assert!(online_send_friend_request(&dir_a.0, &base_url, Some(&char_name_a), None)
        .unwrap_err()
        .contains("online.errors.cannotFriendSelf"));

    let fr_req = online_send_friend_request(&dir_a.0, &base_url, Some(&char_name_b), None)
        .expect("POST /v1/online/friends/requests");
    assert_eq!(fr_req.status, "pending");
    assert_eq!(fr_req.target_character_id, char_b.id);
    assert_eq!(fr_req.target_name, char_name_b);

    assert!(online_send_friend_request(&dir_a.0, &base_url, None, Some(&char_b.id))
        .unwrap_err()
        .contains("online.errors.friendshipExists"));

    let fr_a_out = online_friends(&dir_a.0, &base_url).expect("friends A outgoing");
    assert_eq!(fr_a_out.outgoing_requests.len(), 1);
    assert_eq!(fr_a_out.outgoing_requests[0].id, fr_req.id);
    assert_eq!(fr_a_out.outgoing_requests[0].cartridge, "YEEF");

    let fr_b_in = online_friends(&dir_b.0, &base_url).expect("friends B incoming");
    assert_eq!(fr_b_in.incoming_requests.len(), 1);
    assert_eq!(fr_b_in.incoming_requests[0].id, fr_req.id);
    assert_eq!(fr_b_in.incoming_requests[0].cartridge, "YEES");

    let fr_acc = online_accept_friend_request(&dir_b.0, &base_url, &fr_req.id)
        .expect("POST /v1/online/friends/{id}/accept");
    assert_eq!(fr_acc.id, fr_req.id);
    assert_eq!(fr_acc.status, "accepted");
    assert_eq!(fr_acc.friend_character_id, char_a.id);

    let fr_a_now = online_friends(&dir_a.0, &base_url).expect("friends A accepted");
    assert_eq!(fr_a_now.friends.len(), 1);
    assert_eq!(fr_a_now.friends[0].character_id, char_b.id);
    assert_eq!(fr_a_now.friends[0].cartridge, "YEEF");
    assert!(!fr_a_now.friends[0].online);
    assert!(!fr_a_now.friends[0].since.is_empty());

    let fr_b_now = online_friends(&dir_b.0, &base_url).expect("friends B accepted");
    assert_eq!(fr_b_now.friends.len(), 1);
    assert_eq!(fr_b_now.friends[0].character_id, char_a.id);
    assert_eq!(fr_b_now.friends[0].cartridge, "YEES");

    online_remove_friend(&dir_a.0, &base_url, &fr_req.id).expect("DELETE /v1/online/friends/{id}");
    assert!(online_friends(&dir_a.0, &base_url).unwrap().friends.is_empty());
    assert!(online_remove_friend(&dir_a.0, &base_url, &fr_req.id)
        .unwrap_err()
        .contains("online.errors.friendNotFound"));

    // 6. Clubs (5.2): None -> create -> join -> 2-member roster -> leave -> leader disband -> None.
    assert!(online_my_club(&dir_a.0, &base_url).expect("my_club before create").is_none());

    let club_name = format!("Raimon Live {}", &run_tag[..4]);
    let club_tag = format!("R{}", run_tag[..3].to_ascii_uppercase());
    let created_club = online_create_club(&dir_a.0, &base_url, &club_name, &club_tag.to_ascii_lowercase())
        .expect("POST /v1/online/clubs");
    assert_eq!(created_club.name, club_name);
    assert_eq!(created_club.tag, club_tag);
    assert_eq!(created_club.leader_character_id, char_a.id);
    assert_eq!(created_club.my_role, "leader");
    assert_eq!(created_club.members.len(), 1);

    let joined_b = online_join_club(&dir_b.0, &base_url, &created_club.id)
        .expect("POST /v1/online/clubs/join/{club_id}");
    assert_eq!(joined_b.club_id, created_club.id);
    assert_eq!(joined_b.tag, club_tag);
    assert_eq!(joined_b.role, "member");

    let club_roster = online_my_club(&dir_a.0, &base_url)
        .expect("GET /v1/online/clubs/me")
        .expect("club present");
    assert_eq!(club_roster.id, created_club.id);
    assert_eq!(club_roster.my_role, "leader");
    assert!(club_roster.created_at.is_some());
    assert_eq!(club_roster.members.len(), 2);
    assert_eq!(club_roster.members[0].character_id, char_a.id);
    assert_eq!(club_roster.members[0].cartridge, "YEES");
    assert_eq!(club_roster.members[0].role, "leader");
    assert!(club_roster.members[0].joined_at.is_some());
    assert_eq!(club_roster.members[1].character_id, char_b.id);
    assert_eq!(club_roster.members[1].cartridge, "YEEF");
    assert_eq!(club_roster.members[1].role, "member");

    let left_b = online_leave_club(&dir_b.0, &base_url).expect("POST /v1/online/clubs/leave (member)");
    assert_eq!(left_b.status, "left");
    assert_eq!(left_b.club_id, created_club.id);
    assert_eq!(left_b.new_leader_character_id, None);

    let disbanded_a = online_leave_club(&dir_a.0, &base_url).expect("POST /v1/online/clubs/leave (disband)");
    assert_eq!(disbanded_a.status, "disbanded");
    assert_eq!(disbanded_a.club_id, created_club.id);
    assert_eq!(disbanded_a.new_leader_character_id, None);

    assert!(online_my_club(&dir_a.0, &base_url).expect("my_club after disband").is_none());
    assert!(online_leave_club(&dir_a.0, &base_url)
        .unwrap_err()
        .contains("online.errors.notInClub"));

    // 7. PvP matches, leaderboard, trades, and 5.4 co-op milestones (empty + real seeded Postgres rows).
    let my_m_empty = online_my_matches(&dir_a.0, &base_url).expect("GET /v1/online/matches/me (empty)");
    assert_eq!(my_m_empty.rating.season, 1);
    assert_eq!(my_m_empty.rating.elo, 1000);
    assert!(my_m_empty.matches.is_empty());
    let my_m_lang = online_my_matches_with_lang(&base_url, &rotated_a.access_token, "de")
        .expect("online_my_matches_with_lang");
    assert_eq!(my_m_lang, my_m_empty);
    assert!(online_my_trades(&dir_a.0, &base_url).expect("empty trades").is_empty());
    assert!(online_my_coop_milestones(&dir_a.0, &base_url).expect("empty coop milestones").is_empty());

    let m_done_id = random_uuid();
    let m_act_id = random_uuid();
    let tr_id = random_uuid();
    let ms_id = random_uuid();
    let party_id = random_uuid();
    let seed_sql = format!(
        "INSERT INTO online.ratings (character_id, season, elo, wins, losses, draws) VALUES \
         ('{ca}', 1, 1042, 1, 0, 0), ('{cb}', 1, 958, 0, 1, 0); \
         INSERT INTO online.matches (id, mode, player_a_id, player_b_id, status, score_a, score_b, elo_delta_a, elo_delta_b, created_at, finished_at) VALUES \
         ('{m_done_id}', 'ranked', '{ca}', '{cb}', 'completed', 3, 1, 42, -42, now() - interval '10 minutes', now() - interval '5 minutes'), \
         ('{m_act_id}', 'friendly', '{ca}', '{cb}', 'active', NULL, NULL, 0, 0, now() - interval '1 minute', NULL); \
         INSERT INTO online.trades (id, char_a_id, char_b_id, offer_a, offer_b) VALUES \
         ('{tr_id}', '{ca}', '{cb}', '[{{\"kind\":1,\"item_id\":42,\"qty\":2}}]'::jsonb, '[{{\"kind\":2,\"item_id\":7,\"qty\":1}}]'::jsonb); \
         INSERT INTO online.party_story_milestones (id, party_id, chapter, milestone_id, leader_character_id, participant_ids) VALUES \
         ('{ms_id}', '{party_id}', 3, 105, '{ca}', ARRAY['{ca}'::uuid, '{cb}'::uuid]);",
        ca = char_a.id,
        cb = char_b.id,
    );
    run_live_psql(pg_name, &pg_db, &seed_sql);

    let lb_full = online_leaderboard_with_lang(&base_url, Some(1), "fr").expect("populated leaderboard");
    assert_eq!(lb_full.season, 1);
    let lb_a = lb_full.entries.iter().find(|e| e.character_id == char_a.id).expect("PlayerA in leaderboard");
    let lb_b = lb_full.entries.iter().find(|e| e.character_id == char_b.id).expect("PlayerB in leaderboard");
    assert!(lb_a.rank < lb_b.rank);
    assert_eq!((lb_a.cartridge.as_str(), lb_a.elo, lb_a.wins), ("YEES", 1042, 1));
    assert_eq!((lb_b.cartridge.as_str(), lb_b.elo, lb_b.losses), ("YEEF", 958, 1));
    assert!(!lb_a.updated_at.is_empty());

    let matches_a = online_my_matches(&dir_a.0, &base_url).expect("populated matches A");
    assert_eq!(matches_a.rating, OnlineRating { season: 1, elo: 1042, wins: 1, losses: 0, draws: 0 });
    assert_eq!(matches_a.matches.len(), 2);
    let active_m = matches_a.matches.iter().find(|m| m.status == "active").expect("active match");
    assert_eq!(active_m.my_score, None);
    assert_eq!(active_m.opponent_score, None);
    assert_eq!(active_m.finished_at, None);
    let done_a = matches_a.matches.iter().find(|m| m.status == "completed").expect("completed match A");
    assert_eq!(done_a.opponent_character_id, char_b.id);
    assert_eq!(done_a.opponent_cartridge, "YEEF");
    assert_eq!((done_a.my_score, done_a.opponent_score, done_a.elo_delta), (Some(3), Some(1), 42));
    assert!(done_a.finished_at.is_some());

    let matches_b = online_my_matches(&dir_b.0, &base_url).expect("populated matches B");
    let done_b = matches_b.matches.iter().find(|m| m.status == "completed").expect("completed match B");
    assert_eq!(done_b.opponent_character_id, char_a.id);
    assert_eq!(done_b.opponent_cartridge, "YEES");
    assert_eq!((done_b.my_score, done_b.opponent_score, done_b.elo_delta), (Some(1), Some(3), -42));

    let trades_a = online_my_trades(&dir_a.0, &base_url).expect("populated trades A");
    assert_eq!(trades_a.len(), 1);
    assert_eq!(trades_a[0].partner_character_id, char_b.id);
    assert_eq!(trades_a[0].partner_cartridge, "YEEF");
    assert_eq!(trades_a[0].given[0]["item_id"], 42);
    assert_eq!(trades_a[0].received[0]["item_id"], 7);
    assert!(!trades_a[0].completed_at.is_empty());

    let trades_b = online_my_trades(&dir_b.0, &base_url).expect("populated trades B");
    assert_eq!(trades_b.len(), 1);
    assert_eq!(trades_b[0].partner_cartridge, "YEES");
    assert_eq!(trades_b[0].given[0]["item_id"], 7);
    assert_eq!(trades_b[0].received[0]["item_id"], 42);

    let coop_a = online_my_coop_milestones(&dir_a.0, &base_url).expect("populated coop A");
    assert_eq!(coop_a.len(), 1);
    assert_eq!(coop_a[0].chapter, 3);
    assert_eq!(coop_a[0].milestone_id, 105);
    assert_eq!(coop_a[0].leader_character_id, char_a.id);
    assert_eq!(coop_a[0].participant_count, 2);
    assert!(!coop_a[0].recorded_at.is_empty());
    let coop_b = online_my_coop_milestones(&dir_b.0, &base_url).expect("populated coop B");
    assert_eq!(coop_b, coop_a);

    // 8. DSA Art. 16 player report (`POST /v1/reports`).
    let report = submit_report(
        &dir_a.0,
        &base_url,
        "chat",
        &me_b.id,
        "Cross-repo live verification report",
        Some(serde_json::json!({ "channel": "global", "map_id": 12 })),
    )
    .expect("POST /v1/reports");
    assert_eq!(report.target_account_id, me_b.id);
    assert_eq!(report.category, "chat");
    assert_eq!(report.status, "open");
    assert!(!report.created_at.is_empty());

    assert!(submit_report(&dir_a.0, &base_url, "abuse", &me_a.id, "Self report check", None)
        .unwrap_err()
        .contains("account.cannotReportSelf"));

    // 9. Cloud saves (5.1):
    //    - PlayerA exercises `ie2-eu` (`BEEF` + achievements + label + sticky modified mark + pull onto PC2 + delete).
    //    - PlayerB exercises `ie1-eu` (`YEES` + sync_all onto PC2 + real 3-way conflict + KeepLocal resolution + delete).
    let ov_empty = crate::cloud::cloud_overview(&dir_a.0, Some(&base_url), Some("ie2-eu"))
        .expect("empty cloud overview");
    assert!(ov_empty.configured && ov_empty.signed_in && !ov_empty.paused);
    assert_eq!(ov_empty.max_saves, 3);
    assert!(ov_empty.saves.is_empty());

    let sav_ie2 = build_live_eu_save(false, b"BEEF", 5);
    let ach_ie2 = br#"{"save":"mark-live.sav","version":1,"achievements":[{"id":"ch1","unlocked":true}]}"#;
    let lbl_ie2 = br#"{"name":"Live IE2"}"#;
    let sav_ie2_path = dir_a.0.join("saves/mark-live.sav");
    std::fs::write(&sav_ie2_path, &sav_ie2).unwrap();
    std::fs::write(sav_ie2_path.with_extension("achievements.json"), ach_ie2).unwrap();
    std::fs::write(sav_ie2_path.with_extension("label.json"), lbl_ie2).unwrap();
    crate::saves::mark_modified(&sav_ie2_path).unwrap();

    let pushed_ie2 = crate::cloud::push_save(&dir_a.0, &base_url, "ie2-eu", "mark-live.sav")
        .expect("push ie2-eu save");
    assert_eq!(pushed_ie2.status, "uploaded");
    assert!(pushed_ie2.version_id.is_some());

    let repushed_ie2 = crate::cloud::push_save(&dir_a.0, &base_url, "ie2-eu", "mark-live.sav")
        .expect("repush unchanged ie2-eu save");
    assert_eq!(repushed_ie2.status, "up_to_date");

    let remote_ie2 = crate::cloud::get_remote_save(&dir_a.0, &base_url, &pushed_ie2.save_id)
        .expect("GET /v1/cloud/saves/{id}");
    assert_eq!(remote_ie2.id, pushed_ie2.save_id);
    assert_eq!(remote_ie2.group, "ie2-eu");
    assert!(remote_ie2.modified && !remote_ie2.imported);

    let ov_ie2 = crate::cloud::cloud_overview(&dir_a.0, Some(&base_url), Some("ie2-eu"))
        .expect("populated cloud overview");
    assert_eq!(ov_ie2.saves.len(), 1);
    assert_eq!(ov_ie2.saves[0].status, "synced");
    assert!(ov_ie2.saves[0].modified && !ov_ie2.saves[0].imported);
    let sum_ie2 = ov_ie2.saves[0].summary.as_ref().expect("remote summary parsed");
    assert_eq!((sum_ie2.code.as_str(), sum_ie2.chapter, sum_ie2.player.as_str()), ("BEEF", 5, "MARK"));
    assert!(ov_ie2.usage.bytes >= crate::saves::SAVE_SIZE as i64);

    let pulled_ie2 = crate::cloud::pull_save(&dir_a_pc2.0, &base_url, "ie2-eu", &pushed_ie2.save_id)
        .expect("pull ie2-eu save onto PC2");
    assert_eq!(pulled_ie2.status, "downloaded");
    let pc2_ie2_path = dir_a_pc2.0.join("saves").join(&pulled_ie2.local_id);
    assert_eq!(std::fs::read(&pc2_ie2_path).unwrap(), sav_ie2);
    assert_eq!(std::fs::read(pc2_ie2_path.with_extension("achievements.json")).unwrap(), ach_ie2);
    assert_eq!(std::fs::read(pc2_ie2_path.with_extension("label.json")).unwrap(), lbl_ie2);
    assert_eq!(
        crate::saves::read_marks(&pc2_ie2_path),
        crate::saves::Marks { modified: true, imported: false }
    );

    crate::cloud::delete_remote_save(&dir_a.0, &base_url, &pushed_ie2.save_id)
        .expect("delete remote ie2 save");
    assert!(crate::cloud::cloud_overview(&dir_a.0, Some(&base_url), Some("ie2-eu"))
        .unwrap()
        .saves
        .is_empty());

    // PlayerB: `ie1-eu` (`YEES`) + sync_all onto PC2 + live 3-way conflict & KeepLocal resolution.
    let sav_ie1_v1 = build_live_eu_save(true, b"YEES", 3);
    std::fs::write(dir_b.0.join("saves/ie1-es-live.sav"), &sav_ie1_v1).unwrap();
    let pushed_ie1 = crate::cloud::push_save(&dir_b.0, &base_url, "ie1-eu", "ie1-es-live.sav")
        .expect("push ie1-eu YEES save");
    assert_eq!(pushed_ie1.status, "uploaded");

    let synced_ie1 = crate::cloud::sync_all(&dir_b_pc2.0, &base_url, "ie1-eu")
        .expect("sync_all ie1-eu on PC2");
    assert_eq!((synced_ie1.pushed, synced_ie1.pulled, synced_ie1.conflicts.len()), (0, 1, 0));
    let pc2_ie1_id = synced_ie1.overview.saves[0].local_id.clone().unwrap();
    assert_eq!(std::fs::read(dir_b_pc2.0.join("saves").join(&pc2_ie1_id)).unwrap(), sav_ie1_v1);

    // Diverge both devices: PC1 advances to chapter 4 and pushes, PC2 advances to chapter 5 locally.
    let sav_ie1_pc1 = build_live_eu_save(true, b"YEES", 4);
    std::fs::write(dir_b.0.join("saves/ie1-es-live.sav"), &sav_ie1_pc1).unwrap();
    assert_eq!(
        crate::cloud::push_save(&dir_b.0, &base_url, "ie1-eu", "ie1-es-live.sav")
            .expect("push diverged pc1 save")
            .status,
        "uploaded"
    );
    let sav_ie1_pc2 = build_live_eu_save(true, b"YEES", 5);
    std::fs::write(dir_b_pc2.0.join("saves").join(&pc2_ie1_id), &sav_ie1_pc2).unwrap();

    let ov_conflict = crate::cloud::cloud_overview(&dir_b_pc2.0, Some(&base_url), Some("ie1-eu"))
        .expect("conflict overview on PC2");
    assert_eq!(ov_conflict.conflicts.len(), 1);
    let resolved = crate::cloud::resolve_conflict(
        &dir_b_pc2.0,
        &base_url,
        &ov_conflict.conflicts[0],
        crate::cloud::ConflictChoice::KeepLocal,
    )
    .expect("resolve live 3-way conflict with KeepLocal");
    assert_eq!(resolved.strategy, crate::cloud::ConflictChoice::KeepLocal);
    assert!(resolved.version_id.is_some());

    crate::cloud::delete_remote_save(&dir_b.0, &base_url, &pushed_ie1.save_id)
        .expect("delete remote ie1 save");

    // 10. Account deletion & cancellation lifecycle (`DELETE /v1/account` + `POST /v1/account/deletion/cancel`) + sign-out.
    assert!(cancel_deletion(&dir_b.0, &base_url)
        .unwrap_err()
        .contains("account.errors.noDeletionPending"));
    assert!(delete_account(&dir_b.0, &base_url, None, None)
        .unwrap_err()
        .contains("account.errors.passwordRequired"));
    assert!(load_session(&dir_b.0, &base_url).is_some(), "reauth 401 must keep local session");

    let scheduled = delete_account(&dir_b.0, &base_url, Some(&pass_b), None)
        .expect("DELETE /v1/account");
    assert!(!scheduled.deletion_scheduled_for.is_empty());
    assert!(load_session(&dir_b.0, &base_url).is_none());

    let _relogin_b = login_into(&dir_b.0, &email_b, &pass_b, "Live-E2E-B-Cancel");
    let me_b_pending = fetch_me(&dir_b.0, &base_url).expect("me while deletion pending");
    assert!(me_b_pending.deletion_scheduled_for.is_some());
    cancel_deletion(&dir_b.0, &base_url).expect("POST /v1/account/deletion/cancel");
    let me_b_restored = fetch_me(&dir_b.0, &base_url).expect("me after deletion cancelled");
    assert!(me_b_restored.deletion_scheduled_for.is_none());

    logout(&dir_a.0, &base_url).expect("logout A");
    logout(&dir_b.0, &base_url).expect("logout B");
    assert!(!account_status(&dir_a.0, Some(&base_url)).signed_in);
}
