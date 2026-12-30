use super::{
    protocol::{AuthResponse, SyncConfig, SyncStatus},
    schema::{get_state, machine_id, open_ro, open_rw, set_state},
};
use std::path::Path;

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

pub fn load_config(db_path: &Path) -> Result<SyncConfig, String> {
    let mut cfg = SyncConfig::default();
    if db_path.is_file()
        && let Ok(conn) = open_ro(db_path)
    {
        cfg.server_url = get_state(&conn, "server_url").unwrap_or_default();
        cfg.auth_token = get_state(&conn, "auth_token").unwrap_or_default();
        cfg.user_id = get_state(&conn, "user_id").unwrap_or_default();
        cfg.username = get_state(&conn, "username").unwrap_or_default();
        cfg.display_name = get_state(&conn, "display_name").unwrap_or_default();
        cfg.user_role = get_state(&conn, "user_role").unwrap_or_default();
        cfg.auto_sync = get_state(&conn, "auto_sync").is_some_and(|v| v == "1" || v == "true");
        cfg.machine_id = get_state(&conn, "machine_id").unwrap_or_default();
    }
    if cfg.server_url.trim().is_empty()
        && let Some(url) = env_non_empty("RTCLOUD_URL")
    {
        cfg.server_url = url;
    }
    if cfg.auth_token.trim().is_empty()
        && let Some(token) = env_non_empty("RTCLOUD_TOKEN")
    {
        cfg.auth_token = token;
    }
    Ok(cfg)
}

pub fn save_server_settings(
    db_path: &Path,
    server_url: &str,
    auto_sync: bool,
) -> Result<SyncConfig, String> {
    let trimmed_url = server_url.trim().trim_end_matches('/').to_owned();
    if !trimmed_url.is_empty()
        && !trimmed_url.starts_with("http://")
        && !trimmed_url.starts_with("https://")
    {
        return Err("云端地址须以 http:// 或 https:// 开头".into());
    }
    let conn = open_rw(db_path)?;
    let _ = machine_id(&conn)?;
    let old_url = get_state(&conn, "server_url").unwrap_or_default();
    set_state(&conn, "server_url", &trimmed_url)?;
    set_state(&conn, "auto_sync", if auto_sync { "1" } else { "0" })?;
    if !old_url.is_empty() && old_url != trimmed_url {
        set_state(&conn, "auth_token", "")?;
        set_state(&conn, "user_id", "")?;
        set_state(&conn, "username", "")?;
        set_state(&conn, "display_name", "")?;
        set_state(&conn, "user_role", "")?;
        set_state(&conn, "last_pull_seq", "0")?;
    }
    drop(conn);
    load_config(db_path)
}

pub fn save_auth_session(
    db_path: &Path,
    server_url: &str,
    auth: &AuthResponse,
    auto_sync: bool,
) -> Result<SyncConfig, String> {
    let trimmed_url = server_url.trim().trim_end_matches('/').to_owned();
    let conn = open_rw(db_path)?;
    let mid = machine_id(&conn)?;
    let old_url = get_state(&conn, "server_url").unwrap_or_default();
    set_state(&conn, "server_url", &trimmed_url)?;
    set_state(&conn, "auth_token", &auth.token)?;
    set_state(&conn, "user_id", &auth.user.user_id)?;
    set_state(&conn, "username", &auth.user.username)?;
    set_state(&conn, "display_name", &auth.user.display_name)?;
    set_state(&conn, "user_role", &auth.user.role)?;
    set_state(&conn, "auto_sync", if auto_sync { "1" } else { "0" })?;
    if !old_url.is_empty() && old_url != trimmed_url {
        set_state(&conn, "last_pull_seq", "0")?;
    }
    Ok(SyncConfig {
        server_url: trimmed_url,
        auth_token: auth.token.clone(),
        user_id: auth.user.user_id.clone(),
        username: auth.user.username.clone(),
        display_name: auth.user.display_name.clone(),
        user_role: auth.user.role.clone(),
        auto_sync,
        machine_id: mid,
    })
}

pub fn clear_auth_session(db_path: &Path) -> Result<SyncConfig, String> {
    let conn = open_rw(db_path)?;
    set_state(&conn, "auth_token", "")?;
    set_state(&conn, "user_id", "")?;
    set_state(&conn, "username", "")?;
    set_state(&conn, "display_name", "")?;
    set_state(&conn, "user_role", "")?;
    drop(conn);
    load_config(db_path)
}

fn count_query(conn: &rusqlite::Connection, sql: &str) -> usize {
    conn.query_row(sql, [], |r| r.get::<_, i64>(0))
        .unwrap_or(0)
        .max(0) as usize
}

pub fn sync_status(db_path: &Path) -> Result<SyncStatus, String> {
    let cfg = load_config(db_path)?;
    let mut status = SyncStatus {
        configured: cfg.has_server(),
        logged_in: cfg.is_logged_in(),
        server_url: cfg.normalized_url(),
        user_id: cfg.user_id.clone(),
        username: cfg.username.clone(),
        display_name: cfg.display_name.clone(),
        user_role: cfg.user_role.clone(),
        machine_id: cfg.machine_id.clone(),
        ..SyncStatus::default()
    };
    if !db_path.is_file() {
        return Ok(status);
    }
    let conn = open_ro(db_path)?;
    status.last_pull_seq = get_state(&conn, "last_pull_seq")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    status.last_sync_at = get_state(&conn, "last_sync_at")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    status.pending_units = count_query(&conn, "SELECT COUNT(*) FROM units WHERE synced_at IS NULL");
    status.pending_docs = count_query(
        &conn,
        "SELECT COUNT(*) FROM model_docs WHERE synced_at IS NULL",
    );
    status.pending_blobs = count_query(
        &conn,
        "SELECT COUNT(*) FROM doc_blobs WHERE synced_at IS NULL AND data IS NOT NULL",
    );
    status.pending_sessions = count_query(
        &conn,
        "SELECT COUNT(*) FROM sessions WHERE synced_at IS NULL AND ended_at IS NOT NULL",
    );
    status.pending_block_bundles = count_query(
        &conn,
        "SELECT COUNT(*) FROM sessions
         WHERE deleted_at IS NULL
           AND ended_at IS NOT NULL
           AND blocks_total > 0
           AND blocks_local_cached = 1
           AND blocks_remote_ready = 0",
    );
    status.remote_uncached_sessions = count_query(
        &conn,
        "SELECT COUNT(*) FROM sessions
         WHERE deleted_at IS NULL
           AND blocks_total > 0
           AND blocks_local_cached = 0
           AND blocks_remote_ready = 1",
    );
    status.remote_uncached_docs = count_query(
        &conn,
        "SELECT COUNT(*) FROM model_docs m
         JOIN doc_blobs b ON b.sha256 = m.sha256
         WHERE m.deleted_at IS NULL AND b.data IS NULL",
    );
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_sync::protocol::AuthUser;

    fn temp_db_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "rt_shared_cloud_{tag}_{}.sqlite3",
            uuid::Uuid::now_v7()
        ))
    }

    #[test]
    fn manages_server_switch_auth_session_and_status() {
        let db = temp_db_path("cfg");
        let err = save_server_settings(&db, "ftp://invalid.example", true);
        assert!(err.is_err());

        let auth = AuthResponse {
            token: "rtct_demo_token".into(),
            expires_at: 9999999999,
            user: AuthUser {
                user_id: "u-1".into(),
                username: "alice".into(),
                display_name: "Alice".into(),
                role: "admin".into(),
                created_at: 1000,
            },
        };
        let saved = save_auth_session(&db, "http://127.0.0.1:8787/", &auth, true).unwrap();
        assert_eq!(saved.server_url, "http://127.0.0.1:8787");
        assert!(saved.is_logged_in());
        assert!(!saved.machine_id.is_empty());

        {
            let conn = open_rw(&db).unwrap();
            set_state(&conn, "last_pull_seq", "42").unwrap();
        }
        let st = sync_status(&db).unwrap();
        assert!(st.configured && st.logged_in);
        assert_eq!(st.last_pull_seq, 42);
        assert_eq!(st.pending_total(), 0);

        let switched = save_server_settings(&db, "https://cloud.example.com", false).unwrap();
        assert!(!switched.is_logged_in());
        assert_eq!(switched.server_url, "https://cloud.example.com");
        assert_eq!(sync_status(&db).unwrap().last_pull_seq, 0);

        let _ = std::fs::remove_file(&db);
        let _ = std::fs::remove_file(db.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(db.with_extension("sqlite3-shm"));
    }
}
