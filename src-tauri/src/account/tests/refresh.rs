//! Parallel calls and refused tokens never sign the player out.

use super::*;

#[test]
fn token_refresh_rotation_and_logout_and_delete() {
    let dir = tmp_dir("refresh");
    let revoked = Arc::new(StdMutex::new(Vec::<String>::new()));
    let rev_clone = revoked.clone();
    let (base_url, server_join) = spawn_mock(4, move |req| match (req.method.as_str(), req.target.as_str()) {
        ("POST", "/oauth/token") => {
            let form = parse_query(&String::from_utf8_lossy(&req.body));
            assert_eq!(form.get("grant_type").map(String::as_str), Some("refresh_token"));
            assert_eq!(form.get("refresh_token").map(String::as_str), Some("ier_old"));
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "access_token": "iea_rotated",
                    "token_type": "Bearer",
                    "expires_in": 900,
                    "refresh_token": "ier_rotated",
                    "device_id": "dev-1"
                }),
            )
        }
        ("GET", "/v1/me") => {
            assert_eq!(req.headers.get("authorization").map(String::as_str), Some("Bearer iea_rotated"));
            MockResp::json(
                "200 OK",
                serde_json::json!({
                    "id": "acc-1", "email": "a@example.org", "email_verified": true,
                    "sign_in_methods": ["password"], "totp_enabled": false,
                    "age_declared": true, "locale": "en", "created_at": "2026-12-11T00:00:00Z",
                    "device_id": "dev-1"
                }),
            )
        }
        ("DELETE", "/v1/account") => {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            assert_eq!(body["password"], "secret-pass-123");
            MockResp::json("200 OK", serde_json::json!({ "deletion_scheduled_for": "2027-01-15T00:00:00Z" }))
        }
        ("POST", "/oauth/revoke") => {
            let form = parse_query(&String::from_utf8_lossy(&req.body));
            rev_clone.lock().unwrap().push(form.get("token").cloned().unwrap_or_default());
            MockResp::empty("200 OK")
        }
        _ => MockResp::empty("404 Not Found"),
    });

    // Expired access token triggers automatic refresh rotation.
    save_session(
        &dir,
        &StoredSession {
            server_url: base_url.clone(),
            access_token: "iea_expired".into(),
            refresh_token: "ier_old".into(),
            expires_at: 1,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();

    let me = fetch_me(&dir, &base_url).unwrap();
    assert_eq!(me.id, "acc-1");
    let rotated = load_session(&dir, &base_url).unwrap();
    assert_eq!(rotated.access_token, "iea_rotated");
    assert_eq!(rotated.refresh_token, "ier_rotated");

    // Discreet account deletion clears local tokens and returns grace-period date.
    let del = delete_account(&dir, &base_url, Some("secret-pass-123"), None).unwrap();
    assert_eq!(del.deletion_scheduled_for, "2027-01-15T00:00:00Z");
    assert!(load_session(&dir, &base_url).is_none());

    // Re-save a session and test logout revoking refresh token.
    save_session(&dir, &rotated).unwrap();
    logout(&dir, &base_url).unwrap();
    assert!(!session_path(&dir).exists());

    server_join.join().unwrap();
    assert_eq!(*revoked.lock().unwrap(), vec!["ier_rotated".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reauth_401_preserves_session_and_maps_error() {
    let dir = tmp_dir("reauth-401");
    let (base_url, server_join) = spawn_mock(1, move |req| {
        assert_eq!(req.method, "DELETE");
        assert_eq!(req.target, "/v1/account");
        MockResp::json("401 Unauthorized", serde_json::json!({ "error": "password_required" }))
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

    let err = delete_account(&dir, &base_url, None, None).unwrap_err();
    server_join.join().unwrap();
    assert!(err.contains("account.errors.passwordRequired"));
    // Session MUST stay intact because 401 password_required is not an expired token.
    assert!(load_session(&dir, &base_url).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- concurrent refresh (sign-outs reported on 2026-12-21) ----------

/// Multi-threaded local mock (one thread per connection) so requests really overlap.
fn spawn_mock_mt(
    handler: Arc<dyn Fn(MockReq) -> MockResp + Send + Sync>,
) -> (String, Arc<std::sync::atomic::AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_c = stop.clone();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            if stop_c.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let Ok(mut stream) = conn else { continue };
            let h = handler.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let req = read_http_req(&mut stream);
                let resp = h(req);
                let head = format!(
                    "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp.status,
                    resp.content_type,
                    resp.body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&resp.body);
                let _ = stream.flush();
            });
        }
    });
    (url, stop)
}

fn profile_json() -> serde_json::Value {
    serde_json::json!({
        "id": "acc-1", "email": "a@example.org", "email_verified": true,
        "sign_in_methods": ["discord"], "totp_enabled": true,
        "age_declared": true, "locale": "fr", "created_at": "2026-12-11T00:00:00Z",
        "device_id": "dev-1"
    })
}

/// A server with the real rotation rule: a refresh token works once; presenting a spent one
/// revokes the whole device (every later refresh is `invalid_grant`).
struct RotatingServer {
    generation: StdMutex<u32>,
    refresh_calls: std::sync::atomic::AtomicU32,
    revoked: std::sync::atomic::AtomicBool,
    /// When set, the server already considers access token N expired (`401`) although the
    /// launcher's clock still says it is valid.
    reject_current_access: bool,
}

impl RotatingServer {
    fn handle(&self, req: MockReq) -> MockResp {
        use std::sync::atomic::Ordering;
        match (req.method.as_str(), req.target.split('?').next().unwrap_or("")) {
            ("POST", "/oauth/token") => {
                self.refresh_calls.fetch_add(1, Ordering::SeqCst);
                let form = parse_query(&String::from_utf8_lossy(&req.body));
                let sent = form.get("refresh_token").cloned().unwrap_or_default();
                // Slow enough for the other requests to pile up behind the refresh.
                std::thread::sleep(Duration::from_millis(150));
                let mut gen = self.generation.lock().unwrap();
                if self.revoked.load(Ordering::SeqCst) || sent != format!("ier_{}", *gen) {
                    self.revoked.store(true, Ordering::SeqCst);
                    return MockResp::json("400 Bad Request", serde_json::json!({ "error": "invalid_grant" }));
                }
                *gen += 1;
                MockResp::json(
                    "200 OK",
                    serde_json::json!({
                        "access_token": format!("iea_{}", *gen),
                        "token_type": "Bearer",
                        "expires_in": 900,
                        "refresh_token": format!("ier_{}", *gen),
                        "device_id": "dev-1"
                    }),
                )
            }
            (_, path) => {
                let gen = *self.generation.lock().unwrap();
                let auth = req.headers.get("authorization").cloned().unwrap_or_default();
                let current = format!("Bearer iea_{gen}");
                if self.revoked.load(Ordering::SeqCst) || auth != current || (self.reject_current_access && gen == 1) {
                    return MockResp::json("401 Unauthorized", serde_json::json!({ "error": "invalid_token" }));
                }
                match path {
                    "/v1/me" => MockResp::json("200 OK", profile_json()),
                    "/v1/account/devices" => MockResp::json("200 OK", serde_json::json!({ "devices": [] })),
                    _ => MockResp::json("200 OK", serde_json::json!({})),
                }
            }
        }
    }
}

fn run_parallel_calls(dir: &Path, base_url: &str, threads: usize) -> Vec<Result<(), String>> {
    let barrier = Arc::new(std::sync::Barrier::new(threads));
    let handles: Vec<_> = (0..threads)
        .map(|i| {
            let (dir, base_url, barrier) = (dir.to_path_buf(), base_url.to_string(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                // Mix of the calls the account page fires at once (loadExtra) and the
                // badge's and the cloud bar's account status.
                if i % 2 == 0 {
                    fetch_me(&dir, &base_url).map(|_| ())
                } else {
                    let url = format!("{base_url}/v1/account/devices");
                    authed_send(&dir, &base_url, |c| c.get(&url)).and_then(|(st, _, _)| {
                        if st.is_success() { Ok(()) } else { Err(format!("status {st}")) }
                    })
                }
            })
        })
        .collect();
    handles.into_iter().map(|h| h.join().unwrap()).collect()
}

#[test]
fn concurrent_calls_with_expired_access_token_share_one_refresh() {
    let dir = tmp_dir("concurrent-expired");
    let server = Arc::new(RotatingServer {
        generation: StdMutex::new(1),
        refresh_calls: Default::default(),
        revoked: Default::default(),
        reject_current_access: false,
    });
    let s2 = server.clone();
    let (base_url, stop) = spawn_mock_mt(Arc::new(move |req| s2.handle(req)));
    seed_session(&dir, &base_url, 1);

    let results = run_parallel_calls(&dir, &base_url, 10);
    assert!(results.iter().all(|r| r.is_ok()), "{results:?}");
    assert_eq!(server.refresh_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(!server.revoked.load(std::sync::atomic::Ordering::SeqCst));
    let s = load_session(&dir, &base_url).expect("still signed in");
    assert_eq!(s.refresh_token, "ier_2");
    assert_eq!(s.cached_profile.map(|p| p.id).as_deref(), Some("acc-1"));
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn concurrent_401s_from_the_server_share_one_refresh_and_keep_the_session() {
    // The launcher's clock says the access token is still valid, the server says 401: every
    // request gets a 401 at once; only the first one may rotate the refresh token.
    let dir = tmp_dir("concurrent-401");
    let server = Arc::new(RotatingServer {
        generation: StdMutex::new(1),
        refresh_calls: Default::default(),
        revoked: Default::default(),
        reject_current_access: true,
    });
    let s2 = server.clone();
    let (base_url, stop) = spawn_mock_mt(Arc::new(move |req| s2.handle(req)));
    seed_session(&dir, &base_url, now_secs() + 600);

    let results = run_parallel_calls(&dir, &base_url, 10);
    assert!(results.iter().all(|r| r.is_ok()), "{results:?}");
    assert_eq!(server.refresh_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(!server.revoked.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(load_session(&dir, &base_url).expect("still signed in").refresh_token, "ier_2");
    assert!(account_status(&dir, Some(&base_url)).signed_in);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn repeated_rounds_of_parallel_calls_never_sign_out() {
    // Several 15-minute expiries in a row, each met by a burst of parallel calls.
    let dir = tmp_dir("concurrent-rounds");
    let server = Arc::new(RotatingServer {
        generation: StdMutex::new(1),
        refresh_calls: Default::default(),
        revoked: Default::default(),
        reject_current_access: false,
    });
    let s2 = server.clone();
    let (base_url, stop) = spawn_mock_mt(Arc::new(move |req| s2.handle(req)));
    seed_session(&dir, &base_url, 1);
    for round in 0..4u32 {
        let results = run_parallel_calls(&dir, &base_url, 6);
        assert!(results.iter().all(|r| r.is_ok()), "round {round}: {results:?}");
        update_session(&dir, &base_url, |s| s.expires_at = 1); // the next expiry
    }
    assert_eq!(server.refresh_calls.load(std::sync::atomic::Ordering::SeqCst), 4);
    assert!(!server.revoked.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(load_session(&dir, &base_url).unwrap().refresh_token, "ier_5");
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn transient_refresh_failures_keep_the_session_and_invalid_grant_clears_it() {
    let dir = tmp_dir("refresh-transient");
    // Server unreachable: a network error never signs out.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://127.0.0.1:{}", closed.local_addr().unwrap().port());
    drop(closed);
    seed_session(&dir, &dead_url, 1);
    let err = ensure_access_token(&dir, &dead_url).unwrap_err();
    assert!(err.contains("account.errors.network"), "{err}");
    assert!(load_session(&dir, &dead_url).is_some());

    // 503, then a 400 without an error code (a proxy page), then invalid_grant.
    let (base_url, join) = spawn_mock(3, {
        let n = Arc::new(StdMutex::new(0u32));
        move |_req| {
            let mut n = n.lock().unwrap();
            *n += 1;
            match *n {
                1 => MockResp::text("503 Service Unavailable", "busy"),
                2 => MockResp::text("400 Bad Request", "<html>bad gateway</html>"),
                _ => MockResp::json("400 Bad Request", serde_json::json!({ "error": "invalid_grant" })),
            }
        }
    });
    seed_session(&dir, &base_url, 1);
    assert!(ensure_access_token(&dir, &base_url).is_err());
    assert!(load_session(&dir, &base_url).is_some(), "503 must keep the session");
    assert!(ensure_access_token(&dir, &base_url).is_err());
    assert!(load_session(&dir, &base_url).is_some(), "a 400 without code must keep the session");
    let err = ensure_access_token(&dir, &base_url).unwrap_err();
    assert!(err.contains("account.errors.sessionExpired"), "{err}");
    assert!(load_session(&dir, &base_url).is_none());
    join.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_refused_old_refresh_token_never_clears_a_newer_sign_in() {
    let dir = tmp_dir("refresh-newer");
    let base = "http://127.0.0.1:9";
    seed_session(&dir, base, 1);
    let mut newer = load_session(&dir, base).unwrap();
    newer.refresh_token = "ier_newer".into();
    save_session(&dir, &newer).unwrap();
    assert!(!clear_session_if_refresh(&dir, base, "ier_1"));
    assert!(load_session(&dir, base).is_some());
    assert!(clear_session_if_refresh(&dir, base, "ier_newer"));
    assert!(load_session(&dir, base).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
