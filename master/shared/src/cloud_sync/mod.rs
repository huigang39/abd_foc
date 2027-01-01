pub mod client;
pub mod config;
pub mod protocol;
pub mod rtblk;

pub use client::{
    check_health, ensure_tls_provider, fetch_doc_blob, fetch_me, fetch_session_blocks,
    fetch_session_blocks_by_uuid, fetch_users, list_collab_sessions, login_account, logout_account,
    publish_collab_session, pull, push, register_account, resolve_collab_session, sync_now,
    unpublish_collab_session,
};
pub use config::{
    clear_auth_session, load_config, save_auth_session, save_server_settings, sync_status,
};
pub use protocol::*;
pub use schema::{
    SCHEMA_SQL, ensure_schema, get_state, machine_id, new_uuid_v7, now_ms, open_ro, open_rw,
    set_state,
};

pub mod schema {
    use rusqlite::{Connection, OptionalExtension, params};
    use std::{
        fs,
        path::Path,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    pub const SCHEMA_SQL: &str = include_str!("schema.sql");

    pub fn now_ms() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    pub fn new_uuid_v7() -> String {
        uuid::Uuid::now_v7().to_string()
    }

    pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| format!("初始化数据库结构失败: {e}"))
    }

    pub fn open_rw(db_path: &Path) -> Result<Connection, String> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建数据库目录失败: {e}"))?;
        }
        let conn = Connection::open(db_path).map_err(|e| format!("打开数据库失败: {e}"))?;
        conn.busy_timeout(Duration::from_millis(5000))
            .map_err(|e| format!("设置数据库超时失败: {e}"))?;
        let _ = conn.execute_batch(
            "PRAGMA trusted_schema = OFF;
             PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;",
        );
        ensure_schema(&conn)?;
        Ok(conn)
    }

    pub fn open_ro(db_path: &Path) -> Result<Connection, String> {
        let conn = Connection::open_with_flags(
            db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("只读打开数据库失败: {e}"))?;
        conn.busy_timeout(Duration::from_millis(5000))
            .map_err(|e| format!("设置数据库超时失败: {e}"))?;
        Ok(conn)
    }

    pub fn get_state(conn: &Connection, key: &str) -> Option<String> {
        conn.query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| {
            r.get::<_, String>(0)
        })
        .optional()
        .ok()
        .flatten()
    }

    pub fn set_state(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
        conn.execute(
            "INSERT INTO sync_state(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("保存同步状态失败: {e}"))?;
        Ok(())
    }

    pub fn machine_id(conn: &Connection) -> Result<String, String> {
        if let Some(existing) = get_state(conn, "machine_id").filter(|s| !s.trim().is_empty()) {
            return Ok(existing);
        }
        let generated = uuid::Uuid::new_v4().to_string();
        set_state(conn, "machine_id", &generated)?;
        Ok(generated)
    }
}
