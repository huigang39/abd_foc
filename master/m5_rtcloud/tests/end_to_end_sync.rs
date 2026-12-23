use rt_shared::cloud_sync::{
    check_health, fetch_doc_blob, fetch_me, fetch_session_blocks, fetch_users, login_account,
    logout_account, new_uuid_v7, now_ms, open_rw, register_account, sync_now, sync_status,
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
