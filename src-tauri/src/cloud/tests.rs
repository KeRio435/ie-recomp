//! Two computers and a cloud in memory: uploads, downloads, conflicts, IE3 folders.

use super::*;
use crate::account::{save_session, StoredSession};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ie-cloud-{name}-{}-{}", std::process::id(), now_ms()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("saves")).unwrap();
    d
}

fn make_save(chapter: u8, player_ascii: &str) -> Vec<u8> {
    let mut d = saves::tests_save();
    d[0x54] = chapter;
    d[0x5C..0x5C + 24].fill(0);
    let b = player_ascii.as_bytes();
    let n = b.len().min(24);
    d[0x5C..0x5C + n].copy_from_slice(&b[..n]);
    let crc = crc32fast::hash(&d[0x44..0xC0]);
    d[0x40..0x44].copy_from_slice(&crc.to_le_bytes());
    d
}

fn make_ie3_save(slot_active: u8, has_extra: bool, chapter: u8, player_ascii: &str) -> Vec<u8> {
    let mut d = vec![0u8; saves::SAVE_SIZE];
    d[0x04..0x14].copy_from_slice(b"INAZUMA_ELEVEN3\0");
    d[0x14..0x18].copy_from_slice(&1u32.to_le_bytes()); // save_counter
    d[0x18..0x1C].copy_from_slice(&0x24u32.to_le_bytes()); // schema_version
    d[0x1C..0x20].copy_from_slice(&0x40u32.to_le_bytes()); // record_offset
    d[0x24] = slot_active;
    d[0x25] = u8::from(has_extra);
    let hcrc = crc32fast::hash(&d[0x04..0x40]);
    d[0x00..0x04].copy_from_slice(&hcrc.to_le_bytes());
    if slot_active == 0 {
        return d;
    }
    // Synthetic non-zero body bytes (container test pattern, zero game data).
    d[0x0568..0x056C].copy_from_slice(&2u32.to_le_bytes());
    d[0x0608..0x060A].copy_from_slice(&1u16.to_le_bytes());
    d[0x4D8C..0x4D97].copy_from_slice(b"Raimon Gate");
    if has_extra {
        d[0x98..0x9C].copy_from_slice(&IE3_EXTRA_SIZE.to_le_bytes());
        d[0x5A68] = chapter.wrapping_add(0x41);
        let ecrc = crc32fast::hash(&d[0x5A68..0xFC70]);
        d[0x94..0x98].copy_from_slice(&ecrc.to_le_bytes());
    }
    let bcrc = crc32fast::hash(&d[0xC8..0x5A68]);
    d[0x44..0x48].copy_from_slice(&bcrc.to_le_bytes());
    d[0x48..0x4C].copy_from_slice(&0x1915_0A04u32.to_le_bytes());
    d[0x4C..0x50].copy_from_slice(&0x5A28u32.to_le_bytes());
    d[0x50..0x54].copy_from_slice(&360_000u32.to_le_bytes());
    d[0x54] = chapter;
    d[0x55] = 20 + chapter;
    d[0x56] = 11;
    d[0x57] = 16;
    let b = player_ascii.as_bytes();
    let n = b.len().min(24);
    d[0x5C..0x5C + n].copy_from_slice(&b[..n]);
    d[0x74..0x81].copy_from_slice(b"Inazuma Japan");
    let scrc = crc32fast::hash(&d[0x44..0xC8]);
    d[0x40..0x44].copy_from_slice(&scrc.to_le_bytes());
    d
}

#[derive(Clone)]
struct MockVersion {
    id: String,
    save_id: String,
    group: String,
    seq: i32,
    kind: String,
    sav_sha256: String,
    achievements_sha256: Option<String>,
    label_sha256: Option<String>,
    summary: serde_json::Value,
    modified: bool,
    imported: bool,
    created_at: String,
}

#[derive(Clone)]
struct MockSave {
    id: String,
    group: String,
    label: String,
    modified: bool,
    imported: bool,
    head: Option<MockVersion>,
    versions: Vec<MockVersion>,
}

#[derive(Default)]
struct MockCloudDb {
    saves: Vec<MockSave>,
    blobs: BTreeMap<(String, String), Vec<u8>>, // (kind, sha256) -> raw bytes
    next_save: usize,
    next_ver: usize,
    paused: bool,
}

impl MockCloudDb {
    fn save_json(s: &MockSave) -> serde_json::Value {
        serde_json::json!({
            "id": s.id,
            "group": s.group,
            "label": s.label,
            "created_at": "2026-12-15T10:00:00Z",
            "modified": s.modified,
            "imported": s.imported,
            "head": s.head.as_ref().map(Self::ver_json),
            "pending_conflicts": s.versions.iter().filter(|v| v.kind == "conflict").count(),
            "playing_session": null
        })
    }

    fn ver_json(v: &MockVersion) -> serde_json::Value {
        serde_json::json!({
            "id": v.id,
            "save_id": v.save_id,
            "group": v.group,
            "seq": v.seq,
            "parent_version_id": null,
            "kind": v.kind,
            "sav_sha256": v.sav_sha256,
            "achievements_sha256": v.achievements_sha256,
            "label_sha256": v.label_sha256,
            "summary": v.summary,
            "modified": v.modified,
            "imported": v.imported,
            "pinned": false,
            "created_at": v.created_at
        })
    }
}

struct MockCloudServer {
    url: String,
    db: Arc<Mutex<MockCloudDb>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MockCloudServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let db = Arc::new(Mutex::new(MockCloudDb::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let db_bg = db.clone();
        let stop_bg = stop.clone();
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                        handle_cloud_conn(&mut stream, &db_bg);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://127.0.0.1:{port}"),
            db,
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for MockCloudServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_cloud_conn(stream: &mut TcpStream, db: &Arc<Mutex<MockCloudDb>>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut content_len = 0usize;
    let mut auth = String::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim().to_string();
            if kl == "content-length" {
                content_len = vt.parse().unwrap_or(0);
            } else if kl == "authorization" {
                auth = vt;
            }
        }
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        let _ = reader.read_exact(&mut body);
    }
    if auth != "Bearer iea_test" {
        write_resp(stream, "401 Unauthorized", "application/json", br#"{"error":"invalid_token"}"#);
        return;
    }

    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let mut state = db.lock().unwrap();

    if method == "GET" && path == "/v1/cloud/manifest" {
        let group = query.strip_prefix("group=").unwrap_or("ie2-eu");
        let list: Vec<_> = state
            .saves
            .iter()
            .filter(|s| s.group == group)
            .map(MockCloudDb::save_json)
            .collect();
        let used: usize = state.blobs.values().map(|b| b.len()).sum();
        let resp = serde_json::json!({
            "group": group,
            "saves": list,
            "usage": { "bytes": used, "quota_bytes": 25_000_000 },
            "policy": {
                "paused": state.paused,
                "min_launcher_version": "0.1.32",
                "min_upload_interval_secs": 120,
                "max_upload_bytes": 131072,
                "max_saves_per_group": 3,
                "quota_bytes": 25_000_000
            }
        });
        write_resp(stream, "200 OK", "application/json", resp.to_string().as_bytes());
    } else if method == "POST" && path == "/v1/cloud/saves" {
        let req: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let group = req["group"].as_str().unwrap_or("ie2-eu").to_string();
        let count = state.saves.iter().filter(|s| s.group == group).count();
        if count >= 3 {
            write_resp(stream, "409 Conflict", "application/json", br#"{"error":"save_limit","max":3}"#);
            return;
        }
        state.next_save += 1;
        let id = format!("save-{}", state.next_save);
        let label = req["label"].as_str().unwrap_or("").to_string();
        state.saves.push(MockSave {
            id: id.clone(),
            group: group.clone(),
            label: label.clone(),
            modified: false,
            imported: false,
            head: None,
            versions: Vec::new(),
        });
        let resp = serde_json::json!({ "id": id, "group": group, "label": label });
        write_resp(stream, "201 Created", "application/json", resp.to_string().as_bytes());
    } else if let Some(sha) = path.strip_prefix("/v1/cloud/blobs/") {
        let kind = query.strip_prefix("kind=").unwrap_or("sav").to_string();
        if method == "PUT" {
            if sha256_hex(&body) != sha {
                write_resp(stream, "422 Unprocessable Entity", "application/json", br#"{"error":"sha256_mismatch"}"#);
                return;
            }
            state.blobs.insert((kind, sha.to_string()), body);
            write_resp(stream, "201 Created", "application/json", br#"{"status":"stored"}"#);
        } else if method == "GET" {
            if let Some(raw) = state.blobs.get(&(kind, sha.to_string())) {
                write_resp(stream, "200 OK", "application/octet-stream", raw);
            } else {
                write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
            }
        }
    } else if let Some(rest) = path.strip_prefix("/v1/cloud/saves/") {
        if let Some(save_id) = rest.strip_suffix("/versions") {
            if method == "POST" {
                let req: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let sav_sha = req["sav_sha256"].as_str().unwrap().to_string();
                let Some(raw_sav) = state.blobs.get(&("sav".to_string(), sav_sha.clone())).cloned() else {
                    write_resp(stream, "422 Unprocessable Entity", "application/json", br#"{"error":"missing_blob"}"#);
                    return;
                };
                let parsed_summary = saves::read(&raw_sav);
                let next_ver = state.next_ver + 1;
                let Some(save) = state.saves.iter_mut().find(|s| s.id == save_id) else {
                    write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
                    return;
                };
                if group_for_save_code(&parsed_summary.code) != Some(save.group.as_str()) {
                    write_resp(stream, "422 Unprocessable Entity", "application/json", br#"{"error":"wrong_group"}"#);
                    return;
                }
                let base = req["base_version"].as_str().map(String::from);
                let cur_head_id = save.head.as_ref().map(|h| h.id.clone());
                let is_conflict = base != cur_head_id;
                let allow_conflict = req["conflict"].as_bool().unwrap_or(false);
                if is_conflict && !allow_conflict {
                    let resp = serde_json::json!({
                        "error": "conflict",
                        "head": save.head.as_ref().map(MockCloudDb::ver_json),
                    });
                    write_resp(stream, "409 Conflict", "application/json", resp.to_string().as_bytes());
                    return;
                }
                let modified = req["modified"].as_bool().unwrap_or(false) || save.modified;
                let imported = req["imported"].as_bool().unwrap_or(false) || save.imported;
                save.modified = modified;
                save.imported = imported;
                let seq = save.versions.len() as i32 + 1;
                let ver = MockVersion {
                    id: format!("ver-{next_ver}"),
                    save_id: save.id.clone(),
                    group: save.group.clone(),
                    seq,
                    kind: if is_conflict { "conflict".into() } else { "normal".into() },
                    sav_sha256: sav_sha,
                    achievements_sha256: req["achievements_sha256"].as_str().map(String::from),
                    label_sha256: req["label_sha256"].as_str().map(String::from),
                    summary: serde_json::json!({
                        "group": save.group,
                        "code": parsed_summary.code,
                        "play_frames": parsed_summary.play_frames,
                        "chapter": parsed_summary.chapter,
                        "finished": parsed_summary.finished,
                        "level": parsed_summary.level,
                        "members": parsed_summary.members,
                        "player": parsed_summary.player,
                        "team": parsed_summary.team
                    }),
                    modified,
                    imported,
                    created_at: format!("2026-12-15T10:{seq:02}:00Z"),
                };
                save.versions.push(ver.clone());
                if !is_conflict {
                    save.head = Some(ver.clone());
                }
                state.next_ver = next_ver;
                let resp = serde_json::json!({
                    "version": MockCloudDb::ver_json(&ver),
                    "is_head": !is_conflict
                });
                write_resp(stream, "201 Created", "application/json", resp.to_string().as_bytes());
            }
        } else if method == "GET" {
            if let Some(save) = state.saves.iter().find(|s| s.id == rest) {
                write_resp(stream, "200 OK", "application/json", MockCloudDb::save_json(save).to_string().as_bytes());
            } else {
                write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
            }
        } else if method == "DELETE" {
            state.saves.retain(|s| s.id != rest);
            write_resp(stream, "204 No Content", "text/plain", b"");
        }
    } else {
        write_resp(stream, "404 Not Found", "application/json", br#"{"error":"not_found"}"#);
    }
}

fn write_resp(stream: &mut TcpStream, status: &str, ct: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn seed_session(dir: &Path, url: &str) {
    save_session(
        dir,
        &StoredSession {
            server_url: url.to_string(),
            access_token: "iea_test".into(),
            refresh_token: "ier_test".into(),
            expires_at: crate::account::now_secs() + 3600,
            device_id: "dev-1".into(),
            cached_profile: None,
        },
    )
    .unwrap();
}

#[test]
fn unconfigured_overview_does_zero_network() {
    let dir = tmp_dir("unconfigured");
    let ov = cloud_overview(&dir, None, Some("ie2-eu")).unwrap();
    assert!(!ov.configured && !ov.signed_in && ov.saves.is_empty());
    assert!(!sync_state_path(&dir).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn upload_download_three_save_limit_and_sticky_marks() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("pc1");
    let pc2 = tmp_dir("pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    // Create 4 local saves on PC1; mark save 1 as modified + imported.
    for i in 1..=4u8 {
        let p = pc1.join("saves").join(format!("mark-{i}.sav"));
        std::fs::write(&p, make_save(i + 1, &format!("MARK{i}"))).unwrap();
    }
    std::fs::write(pc1.join("saves/mark-1.achievements.json"), br#"{"ch1":true}"#).unwrap();
    saves::mark_modified(&pc1.join("saves/mark-1.sav")).unwrap();
    saves::mark_imported(&pc1.join("saves/mark-1.sav")).unwrap();

    // First 3 saves upload cleanly; 4th hits the 3-save-per-game cap.
    let r1 = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
    assert_eq!(r1.status, "uploaded");
    // Pushing unchanged save again is a no-op ("up_to_date").
    let r1_again = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
    assert_eq!(r1_again.status, "up_to_date");

    assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-2.sav").unwrap().status, "uploaded");
    assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-3.sav").unwrap().status, "uploaded");
    let err4 = push_save(&pc1, &srv.url, "ie2-eu", "mark-4.sav").unwrap_err();
    assert!(err4.contains("cloud.errors.saveLimit"));

    // Pull save 1 onto PC2: permanent modified + imported marks and achievements MUST arrive!
    let pulled = pull_save(&pc2, &srv.url, "ie2-eu", &r1.save_id).unwrap();
    assert_eq!(pulled.status, "downloaded");
    let pc2_sav = pc2.join("saves").join(&pulled.local_id);
    assert!(pc2_sav.is_file());
    assert_eq!(
        std::fs::read(pc2_sav.with_extension("achievements.json")).unwrap(),
        br#"{"ch1":true}"#
    );
    assert_eq!(
        saves::read_marks(&pc2_sav),
        saves::Marks { modified: true, imported: true }
    );

    // Deleting one remote slot frees a slot without deleting PC1's local file.
    delete_remote_save(&pc1, &srv.url, &r1.save_id).unwrap();
    assert!(pc1.join("saves/mark-1.sav").is_file());
    assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-4.sav").unwrap().status, "uploaded");

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

#[test]
fn three_way_conflict_detection_and_all_three_resolutions_with_backups() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("conf-pc1");
    let pc2 = tmp_dir("conf-pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    // Base save v1 synced across PC1 and PC2.
    let v1 = make_save(3, "MARK");
    std::fs::write(pc1.join("saves/mark-1.sav"), &v1).unwrap();
    let up1 = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
    let pulled = pull_save(&pc2, &srv.url, "ie2-eu", &up1.save_id).unwrap();
    let pc2_id = pulled.local_id;

    // Diverge BOTH PCs: PC1 advances to ch 6 and pushes (with modified mark); PC2 advances to ch 7 locally.
    let v_pc1 = make_save(6, "MARK");
    std::fs::write(pc1.join("saves/mark-1.sav"), &v_pc1).unwrap();
    saves::mark_modified(&pc1.join("saves/mark-1.sav")).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap().status, "uploaded");

    let v_pc2 = make_save(7, "MARK");
    std::fs::write(pc2.join("saves").join(&pc2_id), &v_pc2).unwrap();

    // PC2 detects explicit 3-way conflict on both overview and push/pull — NEVER silently overwrites!
    let ov = cloud_overview(&pc2, Some(&srv.url), Some("ie2-eu")).unwrap();
    assert_eq!(ov.conflicts.len(), 1);
    let conflict = ov.conflicts[0].clone();
    assert_eq!(conflict.local_sha256, sha256_hex(&v_pc2));
    assert_eq!(conflict.remote_sha256, sha256_hex(&v_pc1));
    assert!(conflict.remote_marks.modified);
    assert_eq!(push_save(&pc2, &srv.url, "ie2-eu", &pc2_id).unwrap().status, "conflict");
    assert_eq!(pull_save(&pc2, &srv.url, "ie2-eu", &up1.save_id).unwrap().status, "conflict");
    assert_eq!(std::fs::read(pc2.join("saves").join(&pc2_id)).unwrap(), v_pc2);

    // Resolution A: keep_both -> duplicates local save, backs up local, downloads remote, preserves sticky marks!
    let res_both = resolve_conflict(&pc2, &srv.url, &conflict, ConflictChoice::KeepBoth).unwrap();
    let copy_id = res_both.kept_copy_id.expect("keep_both must keep local copy");
    assert!(res_both.backup_id.is_some(), "keep_both must create safety backup before overwrite");
    assert_eq!(std::fs::read(pc2.join("saves").join(&copy_id)).unwrap(), v_pc2);
    assert_eq!(std::fs::read(pc2.join("saves").join(&pc2_id)).unwrap(), v_pc1);
    assert!(saves::read_marks(&pc2.join("saves").join(&pc2_id)).modified);

    // Diverge again to test Resolution B: keep_local -> pushes local on top of remote head while preserving sticky marks.
    let v_pc1_b = make_save(8, "MARK");
    std::fs::write(pc1.join("saves/mark-1.sav"), &v_pc1_b).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap().status, "uploaded");
    let v_pc2_b = make_save(9, "MARK");
    std::fs::write(pc2.join("saves").join(&pc2_id), &v_pc2_b).unwrap();
    let c2 = cloud_overview(&pc2, Some(&srv.url), Some("ie2-eu")).unwrap().conflicts[0].clone();
    let res_local = resolve_conflict(&pc2, &srv.url, &c2, ConflictChoice::KeepLocal).unwrap();
    assert_eq!(res_local.strategy, ConflictChoice::KeepLocal);
    assert!(cloud_overview(&pc2, Some(&srv.url), Some("ie2-eu")).unwrap().conflicts.is_empty());

    // Diverge again on PC1 to test Resolution C: keep_remote -> backs up local and pulls PC2's v_pc2_b.
    let v_pc1_c = make_save(10, "MARK");
    std::fs::write(pc1.join("saves/mark-1.sav"), &v_pc1_c).unwrap();
    let c3 = cloud_overview(&pc1, Some(&srv.url), Some("ie2-eu")).unwrap().conflicts[0].clone();
    let res_remote = resolve_conflict(&pc1, &srv.url, &c3, ConflictChoice::KeepRemote).unwrap();
    assert_eq!(res_remote.strategy, ConflictChoice::KeepRemote);
    assert!(res_remote.backup_id.is_some(), "keep_remote must create safety backup before overwrite");
    assert_eq!(std::fs::read(pc1.join("saves/mark-1.sav")).unwrap(), v_pc2_b);
    assert!(!backups::list(&pc1.join("backups"), "mark-1.sav").is_empty());
    // Verify conflict snapshot was preserved in cloud history too.
    assert!(srv.db.lock().unwrap().saves[0].versions.iter().any(|v| v.kind == "conflict"));

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

#[test]
fn group_mapping_covers_eu_ds_and_3ds_and_excludes_jp() {
    // All 8 European IE2 DS retail codes map to ie2-eu.
    for code in ["BEEF", "BEBF", "BEEP", "BEBP", "BEES", "BEBS", "BEEI", "BEBI"] {
        assert_eq!(group_for_save_code(code), Some("ie2-eu"), "save code {code}");
        assert_eq!(group_for_version(cartridge::version_of(code).unwrap()), Some("ie2-eu"), "version {code}");
    }
    // All 4 European IE1 DS retail codes map to ie1-eu.
    for code in ["YEEF", "YEEP", "YEEI", "YEES"] {
        assert_eq!(group_for_save_code(code), Some("ie1-eu"), "save code {code}");
        assert_eq!(group_for_version(cartridge::version_of(code).unwrap()), Some("ie1-eu"), "version {code}");
    }
    // Other European DS region codes (e.g. German) match ie-save::group_of fallback.
    assert_eq!(group_for_save_code("BEED"), Some("ie2-eu"));
    assert_eq!(group_for_save_code("BEBD"), Some("ie2-eu"));
    assert_eq!(group_for_save_code("YEED"), Some("ie1-eu"));

    // All 6 European Nintendo 3DS IE3 editions + synthetic "IE3" summary code map to ie3-eu.
    assert_eq!(group_for_save_code("IE3"), Some("ie3-eu"));
    for code in ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"] {
        assert_eq!(group_for_save_code(code), Some("ie3-eu"), "3DS save code {code}");
        assert_eq!(group_for_version(cartridge::version_of(code).unwrap()), Some("ie3-eu"), "3DS version {code}");
    }
    assert!(valid_group("ie1-eu"));
    assert!(valid_group("ie2-eu"));
    assert!(valid_group("ie3-eu"));
    assert!(!valid_group("ie3-jp"));
    assert!(!valid_group("ie1-jp"));

    // Japanese DS (13th DS code YEEJ plus JP IE2/IE3) and malformed codes stay strictly excluded.
    assert_eq!(group_for_save_code("YEEJ"), None);
    assert_eq!(group_for_version(cartridge::version_of("YEEJ").unwrap()), None);
    for bad in [
        "BEEJ", "BEBJ", "AXGJ", "BOEJ", "AXGX", "IE3J", "ie3", "", "BEE", "BEE1", "beef", "BEEFX", "XXXX",
    ] {
        assert_eq!(group_for_save_code(bad), None, "rejected code {bad}");
    }
}

#[test]
fn sync_all_pulls_pushes_and_keeps_conflicts_untouched() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("syncall-pc1");
    let pc2 = tmp_dir("syncall-pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    // Save A on PC1 -> upload -> sync_all on PC2 pulls it cleanly.
    std::fs::write(pc1.join("saves/mark-1.sav"), make_save(2, "MARK")).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap().status, "uploaded");

    let s1 = sync_all(&pc2, &srv.url, "ie2-eu").unwrap();
    assert_eq!((s1.pushed, s1.pulled, s1.conflicts.len()), (0, 1, 0));
    let pc2_id = s1.overview.saves[0].local_id.clone().unwrap();

    // Advance locally on PC2 only -> sync_all pushes it cleanly.
    let v2 = make_save(4, "MARK");
    std::fs::write(pc2.join("saves").join(&pc2_id), &v2).unwrap();
    let s2 = sync_all(&pc2, &srv.url, "ie2-eu").unwrap();
    assert_eq!((s2.pushed, s2.pulled, s2.conflicts.len()), (1, 0, 0));

    // Now modify locally on PC1 too (without pulling v2 first) -> sync_all surfaces conflict without overwriting.
    let v_conflict = make_save(5, "MARK");
    std::fs::write(pc1.join("saves/mark-1.sav"), &v_conflict).unwrap();
    let s3 = sync_all(&pc1, &srv.url, "ie2-eu").unwrap();
    assert_eq!((s3.pushed, s3.pulled, s3.conflicts.len()), (0, 0, 1));
    assert_eq!(std::fs::read(pc1.join("saves/mark-1.sav")).unwrap(), v_conflict);

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

#[test]
fn rejects_bad_checksum_and_traversal() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("sec-pc1");
    let pc2 = tmp_dir("sec-pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    assert!(push_save(&pc1, &srv.url, "ie2-eu", "../account.json").is_err());
    assert!(push_save(&pc1, &srv.url, "ie3-eu", "../account.json").is_err());
    assert!(delete_remote_save(&pc1, &srv.url, "../evil").is_err());

    // Upload valid save, then corrupt the stored blob bytes on the mock server to verify client SHA-256 check.
    let original = make_save(3, "MARK");
    std::fs::write(pc1.join("saves/mark-1.sav"), &original).unwrap();
    let up = push_save(&pc1, &srv.url, "ie2-eu", "mark-1.sav").unwrap();
    let sha = sha256_hex(&original);
    {
        let mut db = srv.db.lock().unwrap();
        let blob = db.blobs.get_mut(&("sav".to_string(), sha)).unwrap();
        blob[0] ^= 0xFF;
    }
    let err = pull_save(&pc2, &srv.url, "ie2-eu", &up.save_id).unwrap_err();
    assert!(err.contains("cloud.errors.checksumMismatch"));
    assert!(saves::list(&pc2.join("saves")).is_empty());

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

#[test]
fn ie3_3ds_upload_download_editions_limit_sticky_marks_and_secure_value_strip() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("ie3-pc1");
    let pc2 = tmp_dir("ie3-pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    // Seed 4 EU IE3 3DS edition folders on PC1 (Ogre, Bomb, Spark, Ogre ES/IT).
    let ogre_sav = make_ie3_save(1, true, 4, "Mark");
    let bomb_sav = make_ie3_save(1, true, 6, "Axel");
    let spark_sav = make_ie3_save(1, true, 8, "Jude");
    let ogre_esit_sav = make_ie3_save(1, true, 2, "Arion");

    for (stem, fname, bytes) in [
        ("ie3ogre", "ina3O_save.dat", &ogre_sav),
        ("ie3bomb", "ina3B_save.dat", &bomb_sav),
        ("ie3spark", "ina3S_save.dat", &spark_sav),
        ("ie3ogre-esit", "ina3O_save.dat", &ogre_esit_sav),
    ] {
        let dir = pc1.join("saves").join(stem).join("save");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(fname), bytes).unwrap();
    }
    let ach_json = br#"{"version":1,"achievements":[{"id":"first_launch","unlocked":true},{"id":"photographer","unlocked":true}]}"#;
    std::fs::write(pc1.join("saves/ie3ogre/achievements.json"), ach_json).unwrap();
    std::fs::write(pc1.join("saves/ie3ogre.label.json"), br#"{"name":"Ogre Main"}"#).unwrap();
    saves::mark_modified(&pc1.join("saves/ie3ogre")).unwrap();
    saves::mark_imported(&pc1.join("saves/ie3ogre")).unwrap();

    // First 3 IE3 3DS editions upload cleanly; 4th hits the 3-save-per-group cap.
    let r_ogre = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap();
    assert_eq!(r_ogre.status, "uploaded");
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "up_to_date");

    let r_bomb = push_save(&pc1, &srv.url, "ie3-eu", "ie3bomb").unwrap();
    assert_eq!(r_bomb.status, "uploaded");
    let r_spark = push_save(&pc1, &srv.url, "ie3-eu", "ie3spark").unwrap();
    assert_eq!(r_spark.status, "uploaded");

    let err4 = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre-esit").unwrap_err();
    assert!(err4.contains("cloud.errors.saveLimit"), "expected saveLimit, got {err4}");

    // On PC2, seed an older unlinked local Ogre save + stale save_secure_value_*.bin files.
    std::fs::create_dir_all(pc2.join("saves/ie3ogre/save")).unwrap();
    let old_pc2_ogre = make_ie3_save(1, true, 1, "Old");
    std::fs::write(pc2.join("saves/ie3ogre/save/ina3O_save.dat"), &old_pc2_ogre).unwrap();
    std::fs::write(pc2.join("saves/ie3ogre/save_secure_value_0.bin"), b"stale-0").unwrap();
    std::fs::write(pc2.join("saves/ie3ogre/save_secure_value_1.bin"), b"stale-1").unwrap();

    // Pull Ogre onto PC2: safety backup taken, .dat updated, secure values stripped, sidecars + sticky marks restored!
    let pulled_ogre = pull_save_for(&pc2, &srv.url, "ie3-eu", &r_ogre.save_id, Some("ie3ogre")).unwrap();
    assert_eq!(pulled_ogre.status, "downloaded");
    assert_eq!(pulled_ogre.local_id, "ie3ogre");
    assert!(pulled_ogre.backup_id.is_some(), "unlinked existing 3DS folder must be backed up before pull");
    assert!(!backups::list(&pc2.join("backups"), "ie3ogre").is_empty());
    assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), ogre_sav);
    assert!(!pc2.join("saves/ie3ogre/save_secure_value_0.bin").exists());
    assert!(!pc2.join("saves/ie3ogre/save_secure_value_1.bin").exists());
    assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/achievements.json")).unwrap(), ach_json);
    assert_eq!(std::fs::read(pc2.join("saves/ie3ogre.label.json")).unwrap(), br#"{"name":"Ogre Main"}"#);
    assert_eq!(
        saves::read_marks(&pc2.join("saves/ie3ogre")),
        saves::Marks { modified: true, imported: true }
    );

    // Launcher save listing reads the pulled 3DS save with real metadata, marks, and achievements.
    let listed = saves::list_for(&pc2.join("saves"), "AXGP");
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].id.as_str(), listed[0].summary.chapter, listed[0].summary.player.as_str()), ("ie3ogre", 4, "Mark"));
    assert_eq!(listed[0].marks, saves::Marks { modified: true, imported: true });
    assert!(listed[0].unlocked_achievements.contains(&"photographer".to_string()));

    // Pull Bomb Blast and Lightning Bolt onto PC2 with their edition-specific filenames.
    let pulled_bomb = pull_save_for(&pc2, &srv.url, "ie3-eu", &r_bomb.save_id, Some("ie3bomb")).unwrap();
    assert_eq!(pulled_bomb.local_id, "ie3bomb");
    assert_eq!(std::fs::read(pc2.join("saves/ie3bomb/save/ina3B_save.dat")).unwrap(), bomb_sav);

    let pulled_spark = pull_save_for(&pc2, &srv.url, "ie3-eu", &r_spark.save_id, Some("ie3spark")).unwrap();
    assert_eq!(pulled_spark.local_id, "ie3spark");
    assert_eq!(std::fs::read(pc2.join("saves/ie3spark/save/ina3S_save.dat")).unwrap(), spark_sav);

    // Overview on PC2 shows all 3 editions synced cleanly.
    let ov = cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap();
    assert_eq!(ov.saves.len(), 3);
    assert!(ov.saves.iter().all(|s| s.status == "synced"));
    assert!(ov.conflicts.is_empty());

    // Deleting one remote slot frees a slot without deleting PC1's local 3DS folder.
    delete_remote_save(&pc1, &srv.url, &r_ogre.save_id).unwrap();
    assert!(pc1.join("saves/ie3ogre/save/ina3O_save.dat").is_file());
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre-esit").unwrap().status, "uploaded");

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

#[test]
fn ie3_3ds_rejects_empty_zeroed_corrupt_and_wrong_group_before_hitting_server() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("ie3-reject");
    seed_session(&pc1, &srv.url);

    let save_dir = pc1.join("saves/ie3ogre/save");
    std::fs::create_dir_all(&save_dir).unwrap();
    let dat = save_dir.join("ina3O_save.dat");

    // 1. Pre-allocated 64 KiB all-zero save file (first boot before saving).
    std::fs::write(&dat, vec![0u8; saves::SAVE_SIZE]).unwrap();
    let err = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err();
    assert!(err.contains("cloud.errors.invalidFile"), "zeroed: {err}");

    // 2. Formatted empty slot (`slot_active == 0` with valid header CRC).
    std::fs::write(&dat, make_ie3_save(0, true, 0, "")).unwrap();
    let err = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err();
    assert!(err.contains("cloud.errors.invalidFile") && err.contains("never_saved"), "empty slot: {err}");

    // 3. Invalid `slot_active == 2`.
    std::fs::write(&dat, make_ie3_save(2, true, 1, "Mark")).unwrap();
    assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

    // 4. Corrupt header, summary, body, and extra CRC32s.
    let valid = make_ie3_save(1, true, 3, "Mark");
    for offset in [0x14usize, 0x55, 0x0568, 0x5A68] {
        let mut bad = valid.clone();
        bad[offset] ^= 0x01;
        std::fs::write(&dat, &bad).unwrap();
        let err = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err();
        assert!(err.contains("cloud.errors.invalidFile"), "corrupt at 0x{offset:x}: {err}");
    }

    // 5. Invalid `has_extra == 2` (re-signed header CRC) & mismatched `extra_size`.
    let mut bad_has_extra = valid.clone();
    bad_has_extra[0x25] = 2;
    let hcrc = crc32fast::hash(&bad_has_extra[0x04..0x40]);
    bad_has_extra[0x00..0x04].copy_from_slice(&hcrc.to_le_bytes());
    std::fs::write(&dat, &bad_has_extra).unwrap();
    assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

    let mut bad_extra_size = valid.clone();
    bad_extra_size[0x98..0x9C].copy_from_slice(&0x1000u32.to_le_bytes());
    let scrc = crc32fast::hash(&bad_extra_size[0x44..0xC8]);
    bad_extra_size[0x40..0x44].copy_from_slice(&scrc.to_le_bytes());
    std::fs::write(&dat, &bad_extra_size).unwrap();
    assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

    // 6. Truncated save file.
    std::fs::write(&dat, &valid[..0x8000]).unwrap();
    assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.invalidFile"));

    // 7. Cross-group misuse: DS IE2 save inside 3DS folder, or IE3 save pushed under ie2-eu.
    std::fs::write(&dat, make_save(3, "MARK")).unwrap();
    assert!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap_err().contains("cloud.errors.wrongGroup"));
    std::fs::write(pc1.join("saves/wrong-ie3.sav"), &valid).unwrap();
    assert!(push_save(&pc1, &srv.url, "ie2-eu", "wrong-ie3.sav").unwrap_err().contains("cloud.errors.wrongGroup"));

    // All invalid saves were rejected locally BEFORE touching the server!
    {
        let db = srv.db.lock().unwrap();
        assert!(db.saves.is_empty(), "server must not have created any save slot");
        assert!(db.blobs.is_empty(), "server must not have stored any blob");
    }

    // Valid 3-CRC32 save (`has_extra == 0` with arbitrary extra region bytes) uploads cleanly!
    let mut no_extra = make_ie3_save(1, false, 2, "Mark");
    no_extra[0x5A68 + 16] ^= 0xA5;
    std::fs::write(&dat, &no_extra).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "uploaded");

    let _ = std::fs::remove_dir_all(&pc1);
}

#[test]
fn ie3_3ds_three_way_conflict_resolutions_backups_and_secure_value_strip() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("ie3-conf-pc1");
    let pc2 = tmp_dir("ie3-conf-pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    // Base v1 synced across PC1 and PC2 (`ie3ogre`).
    let v1 = make_ie3_save(1, true, 3, "Mark");
    std::fs::create_dir_all(pc1.join("saves/ie3ogre/save")).unwrap();
    std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v1).unwrap();
    let up1 = push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap();
    let pulled = pull_save_for(&pc2, &srv.url, "ie3-eu", &up1.save_id, Some("ie3ogre")).unwrap();
    assert_eq!(pulled.local_id, "ie3ogre");

    // Diverge BOTH PCs: PC1 advances to ch 6 (+ modified mark + achievements) and pushes;
    // PC2 advances to ch 7 locally (+ imported mark + achievements + stale secure value).
    let v_pc1 = make_ie3_save(1, true, 6, "Mark");
    std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc1).unwrap();
    std::fs::write(pc1.join("saves/ie3ogre/achievements.json"), br#"{"version":1,"achievements":[{"id":"chapter_06","unlocked":true}]}"#).unwrap();
    saves::mark_modified(&pc1.join("saves/ie3ogre")).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "uploaded");

    let v_pc2 = make_ie3_save(1, true, 7, "Mark");
    std::fs::write(pc2.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc2).unwrap();
    std::fs::write(pc2.join("saves/ie3ogre/achievements.json"), br#"{"version":1,"achievements":[{"id":"chapter_07","unlocked":true}]}"#).unwrap();
    std::fs::write(pc2.join("saves/ie3ogre/save_secure_value_0.bin"), b"pc2-stale").unwrap();
    saves::mark_imported(&pc2.join("saves/ie3ogre")).unwrap();

    // PC2 detects explicit 3-way conflict on overview, push, and pull — never silently overwrites!
    let ov = cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap();
    assert_eq!(ov.conflicts.len(), 1);
    let conflict = ov.conflicts[0].clone();
    assert_eq!(conflict.local_id, "ie3ogre");
    assert_eq!(conflict.local_sha256, sha256_hex(&v_pc2));
    assert_eq!(conflict.remote_sha256, sha256_hex(&v_pc1));
    assert!(conflict.local_marks.imported);
    assert!(conflict.remote_marks.modified);
    assert_eq!(push_save(&pc2, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "conflict");
    assert_eq!(pull_save(&pc2, &srv.url, "ie3-eu", &up1.save_id).unwrap().status, "conflict");
    assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), v_pc2);

    // Resolution A: KeepBoth -> duplicates folder to ie3ogre-1, backs up via backup_dir, strips secure value, keeps marks!
    let res_both = resolve_conflict(&pc2, &srv.url, &conflict, ConflictChoice::KeepBoth).unwrap();
    let copy_id = res_both.kept_copy_id.expect("keep_both must keep local 3DS folder copy");
    assert_eq!(copy_id, "ie3ogre-1");
    assert!(res_both.backup_id.is_some(), "keep_both must create 3DS safety backup");
    assert!(!backups::list(&pc2.join("backups"), "ie3ogre").is_empty());
    assert_eq!(std::fs::read(pc2.join("saves/ie3ogre-1/save/ina3O_save.dat")).unwrap(), v_pc2);
    assert!(saves::read_marks(&pc2.join("saves/ie3ogre-1")).imported);
    assert_eq!(std::fs::read(pc2.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), v_pc1);
    assert!(!pc2.join("saves/ie3ogre/save_secure_value_0.bin").exists());
    assert_eq!(
        saves::read_marks(&pc2.join("saves/ie3ogre")),
        saves::Marks { modified: true, imported: true }
    );

    // Diverge again -> Resolution B: KeepLocal uploads PC2's ch 9 on top of remote head while preserving sticky marks.
    let v_pc1_b = make_ie3_save(1, true, 8, "Mark");
    std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc1_b).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3ogre").unwrap().status, "uploaded");
    let v_pc2_b = make_ie3_save(1, true, 9, "Mark");
    std::fs::write(pc2.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc2_b).unwrap();
    let c2 = cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap().conflicts[0].clone();
    let res_local = resolve_conflict(&pc2, &srv.url, &c2, ConflictChoice::KeepLocal).unwrap();
    assert_eq!(res_local.strategy, ConflictChoice::KeepLocal);
    assert!(cloud_overview(&pc2, Some(&srv.url), Some("ie3-eu")).unwrap().conflicts.is_empty());

    // Diverge again on PC1 -> Resolution C: KeepRemote backs up PC1 via backup_dir, strips secure value, pulls v_pc2_b.
    let v_pc1_c = make_ie3_save(1, true, 10, "Mark");
    std::fs::write(pc1.join("saves/ie3ogre/save/ina3O_save.dat"), &v_pc1_c).unwrap();
    std::fs::write(pc1.join("saves/ie3ogre/save_secure_value_0.bin"), b"pc1-stale").unwrap();
    let c3 = cloud_overview(&pc1, Some(&srv.url), Some("ie3-eu")).unwrap().conflicts[0].clone();
    let res_remote = resolve_conflict(&pc1, &srv.url, &c3, ConflictChoice::KeepRemote).unwrap();
    assert_eq!(res_remote.strategy, ConflictChoice::KeepRemote);
    assert!(res_remote.backup_id.is_some(), "keep_remote must create 3DS safety backup");
    assert_eq!(std::fs::read(pc1.join("saves/ie3ogre/save/ina3O_save.dat")).unwrap(), v_pc2_b);
    assert!(!pc1.join("saves/ie3ogre/save_secure_value_0.bin").exists());
    assert!(!backups::list(&pc1.join("backups"), "ie3ogre").is_empty());
    assert_eq!(
        saves::read_marks(&pc1.join("saves/ie3ogre")),
        saves::Marks { modified: true, imported: true }
    );
    assert!(srv.db.lock().unwrap().saves[0].versions.iter().any(|v| v.kind == "conflict"));

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

#[test]
fn ie3_3ds_sync_all_across_devices_and_editions() {
    let srv = MockCloudServer::start();
    let pc1 = tmp_dir("ie3-syncall-pc1");
    let pc2 = tmp_dir("ie3-syncall-pc2");
    seed_session(&pc1, &srv.url);
    seed_session(&pc2, &srv.url);

    // PC1 uploads Bomb Blast and Lightning Bolt saves.
    let bomb_v1 = make_ie3_save(1, true, 2, "Mark");
    let spark_v1 = make_ie3_save(1, true, 3, "Axel");
    std::fs::create_dir_all(pc1.join("saves/ie3bomb/save")).unwrap();
    std::fs::create_dir_all(pc1.join("saves/ie3spark/save")).unwrap();
    std::fs::write(pc1.join("saves/ie3bomb/save/ina3B_save.dat"), &bomb_v1).unwrap();
    std::fs::write(pc1.join("saves/ie3spark/save/ina3S_save.dat"), &spark_v1).unwrap();
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3bomb").unwrap().status, "uploaded");
    assert_eq!(push_save(&pc1, &srv.url, "ie3-eu", "ie3spark").unwrap().status, "uploaded");

    // PC2 has ie3bomb.ini and ie3spark.ini installed -> sync_all pulls both cleanly without colliding!
    std::fs::write(pc2.join("ie3bomb.ini"), b"[video]\n").unwrap();
    std::fs::write(pc2.join("ie3spark.ini"), b"[video]\n").unwrap();
    let s1 = sync_all_for(&pc2, &srv.url, "ie3-eu", Some("ie3bomb")).unwrap();
    assert_eq!((s1.pushed, s1.pulled, s1.conflicts.len()), (0, 2, 0));
    assert_eq!(std::fs::read(pc2.join("saves/ie3bomb/save/ina3B_save.dat")).unwrap(), bomb_v1);
    assert_eq!(std::fs::read(pc2.join("saves/ie3spark/save/ina3S_save.dat")).unwrap(), spark_v1);

    // PC2 advances Bomb Blast locally -> sync_all pushes 1 and leaves Spark up_to_date.
    let bomb_v2 = make_ie3_save(1, true, 5, "Mark");
    std::fs::write(pc2.join("saves/ie3bomb/save/ina3B_save.dat"), &bomb_v2).unwrap();
    let s2 = sync_all_for(&pc2, &srv.url, "ie3-eu", Some("ie3bomb")).unwrap();
    assert_eq!((s2.pushed, s2.pulled, s2.up_to_date, s2.conflicts.len()), (1, 0, 1, 0));

    // PC1 advances its linked Bomb Blast locally without pulling v2 -> sync_all reports conflict without overwriting.
    let bomb_conflict = make_ie3_save(1, true, 6, "Mark");
    std::fs::write(pc1.join("saves/ie3bomb/save/ina3B_save.dat"), &bomb_conflict).unwrap();
    let s3 = sync_all(&pc1, &srv.url, "ie3-eu").unwrap();
    assert_eq!((s3.pushed, s3.pulled, s3.conflicts.len()), (0, 0, 1));
    assert_eq!(std::fs::read(pc1.join("saves/ie3bomb/save/ina3B_save.dat")).unwrap(), bomb_conflict);

    let _ = std::fs::remove_dir_all(&pc1);
    let _ = std::fs::remove_dir_all(&pc2);
}

mod real_game;
