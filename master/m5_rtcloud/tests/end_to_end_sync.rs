use rt_shared::cloud_sync::{
    AuthResponse, RegisterRequest, RemoteModelDoc, RemoteSession, SyncPullResponse,
    SyncPushRequest, SyncPushResponse, UsersListResponse, check_health, fetch_doc_blob, fetch_me,
    fetch_session_blocks, fetch_users, login_account, logout_account, new_uuid_v7, now_ms, open_rw,
    register_account, sync_now, sync_status,
};
use rtcloud::{
    api::{AppState, build_router},
    local_fs::LocalFsStore,
    sqlite_store::SqliteStore,
    store::{MetadataBackend, ObjectBackend},
};
use rusqlite::params;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tempfile::TempDir;

async fn spawn_test_server(invite_code: Option<String>) -> (TempDir, String) {
    let dir = TempDir::new().unwrap();
    let meta = SqliteStore::open(&dir.path().join("meta.sqlite3")).unwrap();
    let objs = LocalFsStore::new(dir.path().join("objects")).unwrap();
    let state = Arc::new(AppState {
        metadata: MetadataBackend::Sqlite(meta),
        objects: ObjectBackend::LocalFs(objs),
        invite_code,
    });
    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (dir, format!("http://{addr}"))
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[allow(deprecated)]
fn http_client() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder().no_proxy().build().unwrap()
}

#[tokio::test]
async fn multi_pc_multi_user_sync_attribution_and_on_demand_fetch() {
    let (_srv_dir, url) = spawn_test_server(Some("TEAM-2026".into())).await;
    let pc_a = TempDir::new().unwrap();
    let pc_b = TempDir::new().unwrap();
    let db_a = pc_a.path().join("data").join("abd_foc.sqlite3");
    let db_b = pc_b.path().join("data").join("abd_foc.sqlite3");

    let url_health = url.clone();
    let health = tokio::task::spawn_blocking(move || check_health(&url_health))
        .await
        .unwrap()
        .unwrap();
    assert!(health.ok);
    assert!(health.auth_required);

    let bad_invite_url = url.clone();
    let db_a_bad = db_a.clone();
    let bad_reg = tokio::task::spawn_blocking(move || {
        register_account(
            &db_a_bad,
            &bad_invite_url,
            "alice",
            "password123",
            Some("Alice"),
            Some("WRONG"),
            false,
        )
    })
    .await
    .unwrap();
    assert!(bad_reg.is_err());

    let url_a = url.clone();
    let db_a_reg = db_a.clone();
    let cfg_a = tokio::task::spawn_blocking(move || {
        register_account(
            &db_a_reg,
            &url_a,
            "alice",
            "password123",
            Some("Alice"),
            Some("TEAM-2026"),
            true,
        )
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cfg_a.username, "alice");
    assert_eq!(cfg_a.user_role, "admin");

    let url_b = url.clone();
    let db_b_reg = db_b.clone();
    let cfg_b = tokio::task::spawn_blocking(move || {
        register_account(
            &db_b_reg,
            &url_b,
            "bob",
            "password456",
            Some("Bob"),
            Some("TEAM-2026"),
            true,
        )
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cfg_b.username, "bob");
    assert_eq!(cfg_b.user_role, "member");

    let doc_bytes = b"NEO_75H_LD datasheet PDF content v1".to_vec();
    let doc_sha = sha256_hex(&doc_bytes);
    let doc_uuid = new_uuid_v7();
    let sess_uuid = new_uuid_v7();
    let now = now_ms();
    {
        let conn = open_rw(&db_a).unwrap();
        conn.execute(
            "INSERT INTO units(model, unit_sn, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params!["NEO_75H_LD", "SN-01", "2026-12-23T10:00:00Z", now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO doc_blobs(sha256, bytes, created_at, data) VALUES (?1, ?2, ?3, ?4)",
            params![&doc_sha, doc_bytes.len() as i64, now, &doc_bytes],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO model_docs(doc_uuid, model_name, file_name, sha256, added_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![&doc_uuid, "NEO_75H_LD", "manual.pdf", &doc_sha, now, now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions(
                session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                started_at, ended_at, samples, updated_at, blocks_total, blocks_bytes, blocks_local_cached
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1)",
            params![
                &sess_uuid,
                &cfg_a.machine_id,
                "NEO_75H_LD",
                "SN-01",
                Some("SN-01"),
                "NEO_75H_LD",
                "ethercat",
                "2026-12-23T10:00:00Z",
                Some("2026-12-23T10:01:00Z"),
                200i64,
                now,
                2i64,
                10i64
            ],
        )
        .unwrap();
        let sid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO events(session_id, seq, recorded_at, time_s, level, source, message)
             VALUES (?1, 1, '2026-12-23 10:00:05', 5.0, 'info', 'drive', 'ready')",
            [sid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO layouts(channels_json) VALUES (?1)",
            [r#"["iq","id"]"#],
        )
        .unwrap();
        let lid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO blocks(session_id, first_row, nrows, start_s, end_s, layout_id, codec, payload_bytes, payload)
             VALUES (?1, 0, 100, 0.0, 0.1, ?2, 'delta-f32-zlib-v1', 5, ?3)",
            params![sid, lid, vec![1u8, 2, 3, 4, 5]],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO blocks(session_id, first_row, nrows, start_s, end_s, layout_id, codec, payload_bytes, payload)
             VALUES (?1, 100, 100, 0.1, 0.2, ?2, 'delta-f32-zlib-v1', 5, ?3)",
            params![sid, lid, vec![6u8, 7, 8, 9, 10]],
        )
        .unwrap();
    }

    let db_a_push = db_a.clone();
    let cfg_a_push = cfg_a.clone();
    let rep_a = tokio::task::spawn_blocking(move || sync_now(&db_a_push, &cfg_a_push))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rep_a.uploaded_blobs, 1);
    assert_eq!(rep_a.uploaded_block_bundles, 1);
    assert_eq!(rep_a.pushed_units, 1);
    assert_eq!(rep_a.pushed_docs, 1);
    assert_eq!(rep_a.pushed_sessions, 1);

    let db_b_pull = db_b.clone();
    let cfg_b_pull = cfg_b.clone();
    let rep_b = tokio::task::spawn_blocking(move || sync_now(&db_b_pull, &cfg_b_pull))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rep_b.pulled_units, 1);
    assert_eq!(rep_b.pulled_docs, 1);
    assert_eq!(rep_b.pulled_sessions, 1);

    let st_b = sync_status(&db_b).unwrap();
    assert_eq!(st_b.remote_uncached_sessions, 1);
    assert_eq!(st_b.remote_uncached_docs, 1);

    let (b_sid, b_uploader, b_cached, b_local_blocks): (i64, Option<String>, i64, i64) = {
        let conn = open_rw(&db_b).unwrap();
        let row: (i64, Option<String>, i64) = conn
            .query_row(
                "SELECT id, uploaded_by_username, blocks_local_cached FROM sessions WHERE session_uuid = ?1",
                [&sess_uuid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let blk_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM blocks WHERE session_id = ?1",
                [row.0],
                |r| r.get(0),
            )
            .unwrap();
        (row.0, row.1, row.2, blk_cnt)
    };
    assert_eq!(b_uploader.as_deref(), Some("alice"));
    assert_eq!(b_cached, 0);
    assert_eq!(b_local_blocks, 0);

    let db_b_fetch = db_b.clone();
    let cfg_b_fetch = cfg_b.clone();
    let downloaded_blocks =
        tokio::task::spawn_blocking(move || fetch_session_blocks(&db_b_fetch, &cfg_b_fetch, b_sid))
            .await
            .unwrap()
            .unwrap();
    assert!(downloaded_blocks);

    let db_b_doc = db_b.clone();
    let cfg_b_doc = cfg_b.clone();
    let doc_sha_c = doc_sha.clone();
    let downloaded_doc =
        tokio::task::spawn_blocking(move || fetch_doc_blob(&db_b_doc, &cfg_b_doc, &doc_sha_c))
            .await
            .unwrap()
            .unwrap();
    assert!(downloaded_doc);

    {
        let conn = open_rw(&db_b).unwrap();
        let blk_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM blocks WHERE session_id = ?1",
                [b_sid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(blk_cnt, 2);
        let cached_bytes: Vec<u8> = conn
            .query_row(
                "SELECT data FROM doc_blobs WHERE sha256 = ?1",
                [&doc_sha],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cached_bytes, doc_bytes);
    }

    let cfg_b_users = cfg_b.clone();
    let users = tokio::task::spawn_blocking(move || fetch_users(&cfg_b_users))
        .await
        .unwrap()
        .unwrap();
    let alice = users.users.iter().find(|u| u.username == "alice").unwrap();
    assert_eq!(alice.uploaded_sessions, 1);
    assert_eq!(alice.uploaded_docs, 1);
    assert_eq!(alice.uploaded_blobs, 1);

    {
        let conn = open_rw(&db_a).unwrap();
        let del_ts = now_ms() + 1000;
        conn.execute(
            "UPDATE model_docs SET deleted_at = ?1, updated_at = ?1, synced_at = NULL WHERE doc_uuid = ?2",
            params![del_ts, &doc_uuid],
        )
        .unwrap();
    }
    let db_a_del = db_a.clone();
    let cfg_a_del = cfg_a.clone();
    tokio::task::spawn_blocking(move || sync_now(&db_a_del, &cfg_a_del))
        .await
        .unwrap()
        .unwrap();

    let db_b_del = db_b.clone();
    let cfg_b_del = cfg_b.clone();
    tokio::task::spawn_blocking(move || sync_now(&db_b_del, &cfg_b_del))
        .await
        .unwrap()
        .unwrap();
    {
        let conn = open_rw(&db_b).unwrap();
        let active_docs: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM model_docs WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(active_docs, 0);
    }

    let db_b_logout = db_b.clone();
    tokio::task::spawn_blocking(move || logout_account(&db_b_logout))
        .await
        .unwrap()
        .unwrap();
    let cfg_b_old = cfg_b.clone();
    let me_after_logout = tokio::task::spawn_blocking(move || fetch_me(&cfg_b_old))
        .await
        .unwrap();
    assert!(me_after_logout.is_err());

    let db_b_relogin = db_b.clone();
    let url_relogin = url.clone();
    let cfg_b_new = tokio::task::spawn_blocking(move || {
        login_account(&db_b_relogin, &url_relogin, "bob", "password456", true)
    })
    .await
    .unwrap()
    .unwrap();
    let me_ok = tokio::task::spawn_blocking(move || fetch_me(&cfg_b_new))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(me_ok.username, "bob");
}

#[tokio::test]
async fn model_docs_lww_updates_blob_size_uploader_and_normalizes_sha256() {
    let (_srv_dir, url) = spawn_test_server(None).await;
    let pc_a = TempDir::new().unwrap();
    let pc_b = TempDir::new().unwrap();
    let pc_c = TempDir::new().unwrap();
    let db_a = pc_a.path().join("abd_foc.sqlite3");
    let db_b = pc_b.path().join("abd_foc.sqlite3");
    let db_c = pc_c.path().join("abd_foc.sqlite3");

    let url_a = url.clone();
    let db_a_reg = db_a.clone();
    let cfg_a = tokio::task::spawn_blocking(move || {
        register_account(&db_a_reg, &url_a, "alice", "password123", None, None, true)
    })
    .await
    .unwrap()
    .unwrap();

    let url_b = url.clone();
    let db_b_reg = db_b.clone();
    let cfg_b = tokio::task::spawn_blocking(move || {
        register_account(&db_b_reg, &url_b, "bob", "password456", None, None, true)
    })
    .await
    .unwrap()
    .unwrap();

    let url_c = url.clone();
    let db_c_reg = db_c.clone();
    let cfg_c = tokio::task::spawn_blocking(move || {
        register_account(&db_c_reg, &url_c, "carol", "password789", None, None, true)
    })
    .await
    .unwrap()
    .unwrap();

    let v1_bytes = b"short v1 manual".to_vec();
    let v1_sha = sha256_hex(&v1_bytes);
    let doc_uuid = new_uuid_v7();
    let t1 = 10_000i64;
    {
        let conn = open_rw(&db_a).unwrap();
        conn.execute(
            "INSERT INTO doc_blobs(sha256, bytes, created_at, data) VALUES (?1, ?2, ?3, ?4)",
            params![&v1_sha, v1_bytes.len() as i64, t1, &v1_bytes],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO model_docs(doc_uuid, model_name, file_name, sha256, added_at, updated_at)
             VALUES (?1, 'NEO_75H_LD', 'manual.pdf', ?2, ?3, ?3)",
            params![&doc_uuid, &v1_sha, t1],
        )
        .unwrap();
    }

    let db_a_s1 = db_a.clone();
    let cfg_a_s1 = cfg_a.clone();
    tokio::task::spawn_blocking(move || sync_now(&db_a_s1, &cfg_a_s1))
        .await
        .unwrap()
        .unwrap();

    let db_b_s1 = db_b.clone();
    let cfg_b_s1 = cfg_b.clone();
    tokio::task::spawn_blocking(move || sync_now(&db_b_s1, &cfg_b_s1))
        .await
        .unwrap()
        .unwrap();

    let v2_bytes =
        b"substantially larger v2 manual payload with updated calibration tables and wiring diagrams"
            .to_vec();
    let v2_sha = sha256_hex(&v2_bytes);
    let t2 = 20_000i64;
    {
        let conn = open_rw(&db_b).unwrap();
        conn.execute(
            "INSERT INTO doc_blobs(sha256, bytes, created_at, data) VALUES (?1, ?2, ?3, ?4)",
            params![&v2_sha, v2_bytes.len() as i64, t2, &v2_bytes],
        )
        .unwrap();
        conn.execute(
            "UPDATE model_docs
             SET sha256 = ?1, file_name = 'manual_v2.pdf', updated_at = ?2, synced_at = NULL
             WHERE doc_uuid = ?3",
            params![&v2_sha, t2, &doc_uuid],
        )
        .unwrap();
    }

    let db_b_s2 = db_b.clone();
    let cfg_b_s2 = cfg_b.clone();
    tokio::task::spawn_blocking(move || sync_now(&db_b_s2, &cfg_b_s2))
        .await
        .unwrap()
        .unwrap();

    let client = http_client();
    let stale_push = SyncPushRequest {
        machine_id: "stale-pc".into(),
        units: Vec::new(),
        model_docs: vec![RemoteModelDoc {
            doc_uuid: doc_uuid.clone(),
            model_name: "NEO_75H_LD".into(),
            file_name: "manual_stale.pdf".into(),
            sha256: v1_sha.to_ascii_uppercase(),
            bytes: 1,
            blob_created_at: 500,
            cloud_key: None,
            added_at: t1,
            updated_at: 5_000,
            deleted_at: None,
            uploaded_by_user_id: None,
            uploaded_by_username: None,
        }],
        sessions: Vec::new(),
    };
    let stale_resp = client
        .post(format!("{url}/api/v1/sync/push"))
        .bearer_auth(&cfg_a.auth_token)
        .json(&stale_push)
        .send()
        .await
        .unwrap();
    assert!(stale_resp.status().is_success());

    let db_c_pull = db_c.clone();
    let cfg_c_pull = cfg_c.clone();
    tokio::task::spawn_blocking(move || sync_now(&db_c_pull, &cfg_c_pull))
        .await
        .unwrap()
        .unwrap();

    {
        let conn = open_rw(&db_c).unwrap();
        let (pulled_name, pulled_sha, pulled_uploader): (String, String, Option<String>) = conn
            .query_row(
                "SELECT file_name, sha256, uploaded_by_username FROM model_docs WHERE doc_uuid = ?1",
                [&doc_uuid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(pulled_name, "manual_v2.pdf");
        assert_eq!(pulled_sha, v2_sha);
        assert_eq!(pulled_uploader.as_deref(), Some("bob"));

        let (blob_size, blob_created): (i64, i64) = conn
            .query_row(
                "SELECT bytes, created_at FROM doc_blobs WHERE sha256 = ?1",
                [&v2_sha],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(blob_size, v2_bytes.len() as i64);
        assert_eq!(blob_created, t2);
    }

    let db_c_doc = db_c.clone();
    let cfg_c_doc = cfg_c.clone();
    let v2_sha_fetch = v2_sha.clone();
    let fetched =
        tokio::task::spawn_blocking(move || fetch_doc_blob(&db_c_doc, &cfg_c_doc, &v2_sha_fetch))
            .await
            .unwrap()
            .unwrap();
    assert!(fetched);
}

#[tokio::test]
async fn sessions_lww_preserves_connected_at_and_sn_without_stale_seq_bump() {
    let (_srv_dir, url) = spawn_test_server(None).await;
    let client = http_client();

    let auth: AuthResponse = client
        .post(format!("{url}/api/v1/auth/register"))
        .json(&RegisterRequest {
            username: "alice".into(),
            password: "password123".into(),
            display_name: Some("Alice".into()),
            invite_code: None,
            machine_id: "pc-1".into(),
            machine_name: Some("PC-1".into()),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let sess_uuid = new_uuid_v7();
    let initial = SyncPushRequest {
        machine_id: "pc-1".into(),
        units: Vec::new(),
        model_docs: Vec::new(),
        sessions: vec![RemoteSession {
            session_uuid: sess_uuid.clone(),
            origin_machine: "pc-1".into(),
            model: "NEO_75H_LD".into(),
            unit_sn: "SN-01".into(),
            sn: Some("CHIP-SN-9001".into()),
            project: "NEO_75H_LD".into(),
            transport: "ethercat".into(),
            started_at: "2026-12-24T10:00:00Z".into(),
            connected_at: Some("2026-12-24T10:00:01Z".into()),
            ended_at: None,
            samples: 150,
            recording_error: None,
            updated_at: 2_000,
            deleted_at: None,
            blocks_total: 0,
            blocks_bytes: 0,
            blocks_remote_ready: false,
            blocks_cloud_key: None,
            uploaded_by_user_id: None,
            uploaded_by_username: None,
            events: Vec::new(),
            snapshots: Vec::new(),
            runs: Vec::new(),
        }],
    };
    let _: SyncPushResponse = client
        .post(format!("{url}/api/v1/sync/push"))
        .bearer_auth(&auth.token)
        .json(&initial)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let newer_partial = SyncPushRequest {
        machine_id: "pc-1".into(),
        units: Vec::new(),
        model_docs: Vec::new(),
        sessions: vec![RemoteSession {
            session_uuid: sess_uuid.clone(),
            origin_machine: "pc-1".into(),
            model: "NEO_75H_LD".into(),
            unit_sn: "SN-01".into(),
            sn: None,
            project: "NEO_75H_LD".into(),
            transport: "ethercat".into(),
            started_at: "2026-12-24T10:00:00Z".into(),
            connected_at: None,
            ended_at: Some("2026-12-24T10:02:00Z".into()),
            samples: 450,
            recording_error: None,
            updated_at: 3_000,
            deleted_at: None,
            blocks_total: 0,
            blocks_bytes: 0,
            blocks_remote_ready: false,
            blocks_cloud_key: None,
            uploaded_by_user_id: None,
            uploaded_by_username: None,
            events: Vec::new(),
            snapshots: Vec::new(),
            runs: Vec::new(),
        }],
    };
    let _: SyncPushResponse = client
        .post(format!("{url}/api/v1/sync/push"))
        .bearer_auth(&auth.token)
        .json(&newer_partial)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let pulled: SyncPullResponse = client
        .get(format!("{url}/api/v1/sync/pull?since=0&limit=50"))
        .bearer_auth(&auth.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pulled.sessions.len(), 1);
    assert_eq!(pulled.sessions[0].sn.as_deref(), Some("CHIP-SN-9001"));
    assert_eq!(
        pulled.sessions[0].connected_at.as_deref(),
        Some("2026-12-24T10:00:01Z")
    );
    assert_eq!(
        pulled.sessions[0].ended_at.as_deref(),
        Some("2026-12-24T10:02:00Z")
    );
    assert_eq!(pulled.sessions[0].samples, 450);
    assert_eq!(pulled.sessions[0].updated_at, 3_000);
    let cursor = pulled.next_seq;

    let stale = SyncPushRequest {
        machine_id: "pc-2".into(),
        units: Vec::new(),
        model_docs: Vec::new(),
        sessions: vec![RemoteSession {
            session_uuid: sess_uuid.clone(),
            origin_machine: "pc-2".into(),
            model: "NEO_75H_LD".into(),
            unit_sn: "SN-01".into(),
            sn: Some("OVERWRITE-SN".into()),
            project: "NEO_75H_LD".into(),
            transport: "ethercat".into(),
            started_at: "2026-12-24T10:00:00Z".into(),
            connected_at: Some("1999-01-01T00:00:00Z".into()),
            ended_at: None,
            samples: 10,
            recording_error: None,
            updated_at: 1_500,
            deleted_at: Some(1_500),
            blocks_total: 0,
            blocks_bytes: 0,
            blocks_remote_ready: false,
            blocks_cloud_key: None,
            uploaded_by_user_id: None,
            uploaded_by_username: None,
            events: Vec::new(),
            snapshots: Vec::new(),
            runs: Vec::new(),
        }],
    };
    let stale_resp = client
        .post(format!("{url}/api/v1/sync/push"))
        .bearer_auth(&auth.token)
        .json(&stale)
        .send()
        .await
        .unwrap();
    assert!(stale_resp.status().is_success());

    let after_stale: SyncPullResponse = client
        .get(format!("{url}/api/v1/sync/pull?since={cursor}&limit=50"))
        .bearer_auth(&auth.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(after_stale.sessions.is_empty());
    assert_eq!(after_stale.next_seq, cursor);
}

#[tokio::test]
async fn concurrent_first_user_registration_assigns_single_admin_and_rejects_duplicates() {
    let (_srv_dir, url) = spawn_test_server(Some("TEAM-RACE".into())).await;
    let client = http_client();
    let usernames = [
        "racer0", "racer0", "racer0", "racer1", "racer2", "racer3", "racer1", "racer4",
    ];
    let barrier = Arc::new(tokio::sync::Barrier::new(usernames.len()));

    let mut handles = Vec::with_capacity(usernames.len());
    for (idx, uname) in usernames.into_iter().enumerate() {
        let c = client.clone();
        let u = url.clone();
        let b = barrier.clone();
        handles.push(tokio::spawn(async move {
            b.wait().await;
            let resp = c
                .post(format!("{u}/api/v1/auth/register"))
                .json(&RegisterRequest {
                    username: uname.into(),
                    password: "password123".into(),
                    display_name: Some(format!("Racer {idx}")),
                    invite_code: Some("TEAM-RACE".into()),
                    machine_id: format!("machine-{idx}"),
                    machine_name: Some(format!("PC-{idx}")),
                })
                .send()
                .await
                .unwrap();
            let code = resp.status().as_u16();
            let body = if code == 200 {
                Some(resp.json::<AuthResponse>().await.unwrap())
            } else {
                None
            };
            (code, body)
        }));
    }

    let mut admins = 0usize;
    let mut members = 0usize;
    let mut conflicts = 0usize;
    let mut sample_token = String::new();
    for h in handles {
        let (code, auth_opt) = h.await.unwrap();
        match (code, auth_opt) {
            (200, Some(auth)) => {
                if sample_token.is_empty() {
                    sample_token = auth.token.clone();
                }
                if auth.user.role == "admin" {
                    admins += 1;
                } else {
                    assert_eq!(auth.user.role, "member");
                    members += 1;
                }
            }
            (409, None) => {
                conflicts += 1;
            }
            other => panic!("unexpected registration response: {other:?}"),
        }
    }
    assert_eq!(admins, 1);
    assert_eq!(members, 4);
    assert_eq!(conflicts, 3);

    let list: UsersListResponse = client
        .get(format!("{url}/api/v1/users"))
        .bearer_auth(&sample_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.users.len(), 5);
    assert_eq!(list.users.iter().filter(|u| u.role == "admin").count(), 1);
}

#[tokio::test]
async fn collab_lobby_publishes_resolves_enforces_ownership_and_unpublishes() {
    let (_srv_dir, url) = spawn_test_server(None).await;
    let pc_a = TempDir::new().unwrap();
    let pc_b = TempDir::new().unwrap();
    let pc_c = TempDir::new().unwrap();
    let db_a = pc_a.path().join("data").join("abd_foc.sqlite3");
    let db_b = pc_b.path().join("data").join("abd_foc.sqlite3");
    let db_c = pc_c.path().join("data").join("abd_foc.sqlite3");

    let client = http_client();
    let unauth = client
        .get(format!("{url}/api/v1/collab/sessions"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status().as_u16(), 401);

    let url_a = url.clone();
    let db_a_reg = db_a.clone();
    let cfg_admin = tokio::task::spawn_blocking(move || {
        register_account(
            &db_a_reg,
            &url_a,
            "admin_lead",
            "password123",
            Some("AdminLead"),
            None,
            false,
        )
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cfg_admin.user_role, "admin");

    let url_b = url.clone();
    let db_b_reg = db_b.clone();
    let cfg_host = tokio::task::spawn_blocking(move || {
        register_account(
            &db_b_reg,
            &url_b,
            "host_eng",
            "password123",
            Some("HostEngineer"),
            None,
            false,
        )
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cfg_host.user_role, "member");

    let url_c = url.clone();
    let db_c_reg = db_c.clone();
    let cfg_guest = tokio::task::spawn_blocking(move || {
        register_account(
            &db_c_reg,
            &url_c,
            "guest_eng",
            "password123",
            Some("GuestEngineer"),
            None,
            false,
        )
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cfg_guest.user_role, "member");

    let demo_ticket = "rtlink1:eJyrVkrLzClJLSpWsoqOrQUAJusF6Q".to_owned();
    let cfg_host_pub = cfg_host.clone();
    let ticket_pub = demo_ticket.clone();
    let published = tokio::task::spawn_blocking(move || {
        rt_shared::cloud_sync::publish_collab_session(
            &cfg_host_pub,
            &rt_shared::cloud_sync::CollabPublishRequest {
                short_code: None,
                ticket: ticket_pub,
                host_label: "LAB-BENCH-01".into(),
                device_summary: "YITA-88P · J-Link HSS".into(),
                permission: "control".into(),
                peer_count: 1,
                machine_id: "machine-host-b".into(),
            },
        )
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(published.short_code.len(), 6);
    assert_eq!(published.display_code.len(), 7);
    assert_eq!(published.owner_username, "host_eng");

    let cfg_guest_list = cfg_guest.clone();
    let active_list = tokio::task::spawn_blocking(move || {
        rt_shared::cloud_sync::list_collab_sessions(&cfg_guest_list)
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(active_list.len(), 1);
    assert_eq!(active_list[0].short_code, published.short_code);
    assert!(active_list[0].ticket.is_none());

    let cfg_guest_res = cfg_guest.clone();
    let display_code = published.display_code.clone();
    let resolved = tokio::task::spawn_blocking(move || {
        rt_shared::cloud_sync::resolve_collab_session(&cfg_guest_res, &display_code)
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(resolved.ticket.as_deref(), Some(demo_ticket.as_str()));

    let cfg_guest_del = cfg_guest.clone();
    let code_for_forbidden = published.short_code.clone();
    let forbidden_del = tokio::task::spawn_blocking(move || {
        rt_shared::cloud_sync::unpublish_collab_session(&cfg_guest_del, &code_for_forbidden)
    })
    .await
    .unwrap();
    assert!(forbidden_del.is_err());

    let cfg_host_del = cfg_host.clone();
    let code_for_owner = published.short_code.clone();
    let removed = tokio::task::spawn_blocking(move || {
        rt_shared::cloud_sync::unpublish_collab_session(&cfg_host_del, &code_for_owner)
    })
    .await
    .unwrap()
    .unwrap();
    assert!(removed);

    let cfg_guest_after = cfg_guest.clone();
    let code_after = published.short_code.clone();
    let not_found = tokio::task::spawn_blocking(move || {
        rt_shared::cloud_sync::resolve_collab_session(&cfg_guest_after, &code_after)
    })
    .await
    .unwrap();
    assert!(not_found.is_err());
}
