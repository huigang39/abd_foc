use crate::{
    auth::{TOKEN_TTL_MS, generate_token, now_ms, verify_password},
    store::StoreError,
};
use rt_shared::cloud_sync::{
    AuthResponse, AuthUser, RemoteEvent, RemoteModelDoc, RemoteRun, RemoteSession, RemoteSnapshot,
    RemoteUnit, SyncPullResponse, SyncPushRequest, SyncPushResponse, UserSummary,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

const SCHEMA_SQLITE: &str = "
CREATE TABLE IF NOT EXISTS seq_counter (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    val INTEGER NOT NULL
);
INSERT OR IGNORE INTO seq_counter(id, val) VALUES (1, 0);

CREATE TABLE IF NOT EXISTS users (
    user_id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'member',
    created_at INTEGER NOT NULL,
    disabled_at INTEGER
);

CREATE TABLE IF NOT EXISTS auth_tokens (
    token_hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    machine_id TEXT NOT NULL,
    machine_name TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_auth_tokens_user ON auth_tokens(user_id);

CREATE TABLE IF NOT EXISTS doc_blobs (
    sha256 TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    cloud_key TEXT NOT NULL,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_doc_blobs_uploader ON doc_blobs(uploaded_by_user_id);

CREATE TABLE IF NOT EXISTS units (
    model TEXT NOT NULL,
    unit_sn TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    server_seq INTEGER NOT NULL,
    PRIMARY KEY (model, unit_sn)
);
CREATE INDEX IF NOT EXISTS idx_units_seq ON units(server_seq);

CREATE TABLE IF NOT EXISTS model_docs (
    doc_uuid TEXT PRIMARY KEY,
    model_name TEXT NOT NULL,
    file_name TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    blob_created_at INTEGER NOT NULL,
    cloud_key TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    server_seq INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_model_docs_seq ON model_docs(server_seq);
CREATE INDEX IF NOT EXISTS idx_model_docs_uploader ON model_docs(uploaded_by_user_id);

CREATE TABLE IF NOT EXISTS sessions (
    session_uuid TEXT PRIMARY KEY,
    origin_machine TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL,
    unit_sn TEXT NOT NULL,
    sn TEXT,
    project TEXT NOT NULL,
    transport TEXT NOT NULL,
    started_at TEXT NOT NULL,
    connected_at TEXT,
    ended_at TEXT,
    samples INTEGER NOT NULL DEFAULT 0,
    recording_error TEXT,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    blocks_total INTEGER NOT NULL DEFAULT 0,
    blocks_bytes INTEGER NOT NULL DEFAULT 0,
    blocks_remote_ready INTEGER NOT NULL DEFAULT 0,
    blocks_cloud_key TEXT,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    server_seq INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_seq ON sessions(server_seq);
CREATE INDEX IF NOT EXISTS idx_sessions_uploader ON sessions(uploaded_by_user_id);

CREATE TABLE IF NOT EXISTS session_blocks_staging (
    session_uuid TEXT PRIMARY KEY,
    blocks_total INTEGER NOT NULL,
    blocks_bytes INTEGER NOT NULL,
    cloud_key TEXT NOT NULL,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    uploaded_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS session_events (
    session_uuid TEXT NOT NULL REFERENCES sessions(session_uuid) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    recorded_at TEXT NOT NULL,
    time_s REAL,
    level TEXT,
    source TEXT,
    message TEXT,
    PRIMARY KEY (session_uuid, seq)
);

CREATE TABLE IF NOT EXISTS session_snapshots (
    session_uuid TEXT NOT NULL REFERENCES sessions(session_uuid) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    recorded_at TEXT NOT NULL,
    action TEXT,
    source TEXT,
    entries_json TEXT NOT NULL,
    PRIMARY KEY (session_uuid, seq)
);

CREATE TABLE IF NOT EXISTS session_runs (
    session_uuid TEXT NOT NULL REFERENCES sessions(session_uuid) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    recorded_at TEXT NOT NULL,
    workflow TEXT NOT NULL,
    variant TEXT,
    first_row INTEGER NOT NULL,
    end_row INTEGER NOT NULL,
    friction_json TEXT,
    curve_json TEXT,
    PRIMARY KEY (session_uuid, seq)
);
";

#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

fn next_seq(conn: &Connection) -> Result<i64, StoreError> {
    let mut stmt = conn
        .prepare_cached("UPDATE seq_counter SET val = val + 1 WHERE id = 1 RETURNING val")
        .map_err(|e| StoreError::Internal(format!("准备同步序号失败: {e}")))?;
    stmt.query_row([], |r| r.get(0))
        .map_err(|e| StoreError::Internal(format!("递增同步序号失败: {e}")))
}

fn is_unique_violation(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(ffi_err, _)
            if ffi_err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                || ffi_err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    )
}

fn prune_expired_tokens(conn: &Connection, now: i64) -> Result<(), StoreError> {
    let mut stmt = conn
        .prepare_cached("DELETE FROM auth_tokens WHERE expires_at <= ?1 OR revoked_at IS NOT NULL")
        .map_err(|e| StoreError::Internal(format!("准备清理过期令牌语句失败: {e}")))?;
    stmt.execute([now])
        .map_err(|e| StoreError::Internal(format!("清理过期令牌失败: {e}")))?;
    Ok(())
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| StoreError::Internal(format!("创建元数据目录失败: {e}")))?;
        }
        let conn = Connection::open(path)
            .map_err(|e| StoreError::Internal(format!("打开云端元数据 SQLite 失败: {e}")))?;
        conn.busy_timeout(Duration::from_millis(5000))
            .map_err(|e| StoreError::Internal(format!("设置超时失败: {e}")))?;
        conn.execute_batch(
            "PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -65536;
             PRAGMA mmap_size = 268435456;",
        )
        .map_err(|e| StoreError::Internal(format!("配置 SQLite 失败: {e}")))?;
        conn.execute_batch(SCHEMA_SQLITE)
            .map_err(|e| StoreError::Internal(format!("初始化云端 SQLite 表结构失败: {e}")))?;
        conn.set_prepared_statement_cache_capacity(64);
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn register_user(
        &self,
        username: &str,
        display_name: &str,
        password_hash: &str,
        machine_id: &str,
        machine_name: &str,
    ) -> Result<AuthResponse, StoreError> {
        let user_id = uuid::Uuid::now_v7().to_string();
        let now = now_ms();
        let (token, token_hash) = generate_token().map_err(StoreError::Internal)?;
        let expires_at = now + TOKEN_TTL_MS;

        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| StoreError::Internal(format!("开启注册事务失败: {e}")))?;
        let res = (|| -> Result<&'static str, StoreError> {
            let exists: Option<i64> = {
                let mut stmt = conn
                    .prepare_cached("SELECT 1 FROM users WHERE username = ?1")
                    .map_err(|e| StoreError::Internal(format!("检查用户名失败: {e}")))?;
                stmt.query_row([username], |r| r.get(0))
                    .optional()
                    .map_err(|e| StoreError::Internal(format!("检查用户名失败: {e}")))?
            };
            if exists.is_some() {
                return Err(StoreError::Conflict(format!("用户名 {username} 已存在")));
            }
            let count: i64 = {
                let mut stmt = conn
                    .prepare_cached("SELECT COUNT(*) FROM users")
                    .map_err(|e| StoreError::Internal(format!("统计用户数量失败: {e}")))?;
                stmt.query_row([], |r| r.get(0))
                    .map_err(|e| StoreError::Internal(format!("统计用户数量失败: {e}")))?
            };
            let role = if count == 0 { "admin" } else { "member" };
            {
                let mut stmt = conn
                    .prepare_cached(
                        "INSERT INTO users(user_id, username, display_name, password_hash, role, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备写入用户语句失败: {e}")))?;
                stmt.execute(params![
                    &user_id,
                    username,
                    display_name,
                    password_hash,
                    role,
                    now
                ])
                .map_err(|e| {
                    if is_unique_violation(&e) {
                        StoreError::Conflict(format!("用户名 {username} 已存在"))
                    } else {
                        StoreError::Internal(format!("写入用户失败: {e}"))
                    }
                })?;
            }
            prune_expired_tokens(&conn, now)?;
            {
                let mut stmt = conn
                    .prepare_cached(
                        "INSERT INTO auth_tokens(token_hash, user_id, machine_id, machine_name, created_at, expires_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备写入令牌语句失败: {e}")))?;
                stmt.execute(params![
                    &token_hash,
                    &user_id,
                    machine_id,
                    machine_name,
                    now,
                    expires_at
                ])
                .map_err(|e| StoreError::Internal(format!("写入令牌失败: {e}")))?;
            }
            Ok(role)
        })();
        let role = match res {
            Ok(role) => {
                if let Err(e) = conn.execute_batch("COMMIT;") {
                    let _ = conn.execute_batch("ROLLBACK;");
                    return Err(StoreError::Internal(format!("提交注册事务失败: {e}")));
                }
                role
            }
            Err(err) => {
                let _ = conn.execute_batch("ROLLBACK;");
                return Err(err);
            }
        };
        Ok(AuthResponse {
            token,
            expires_at,
            user: AuthUser {
                user_id,
                username: username.to_owned(),
                display_name: display_name.to_owned(),
                role: role.to_owned(),
                created_at: now,
            },
        })
    }

    pub fn login_user(
        &self,
        username: &str,
        password: &str,
        machine_id: &str,
        machine_name: &str,
    ) -> Result<AuthResponse, StoreError> {
        let row = {
            let conn = self
                .conn
                .lock()
                .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
            let mut stmt = conn
                .prepare_cached(
                    "SELECT user_id, username, display_name, password_hash, role, created_at, disabled_at
                     FROM users WHERE username = ?1",
                )
                .map_err(|e| StoreError::Internal(format!("查询用户失败: {e}")))?;
            stmt.query_row([username], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                ))
            })
            .optional()
            .map_err(|e| StoreError::Internal(format!("查询用户失败: {e}")))?
            .ok_or_else(|| StoreError::Unauthorized("用户名或密码错误".into()))?
        };
        if row.6.is_some() {
            return Err(StoreError::Forbidden("该账户已被停用".into()));
        }
        if !verify_password(password, &row.3) {
            return Err(StoreError::Unauthorized("用户名或密码错误".into()));
        }
        let user = AuthUser {
            user_id: row.0,
            username: row.1,
            display_name: row.2,
            role: row.4,
            created_at: row.5,
        };
        let (token, token_hash) = generate_token().map_err(StoreError::Internal)?;
        let now = now_ms();
        let expires_at = now + TOKEN_TTL_MS;
        {
            let conn = self
                .conn
                .lock()
                .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
            prune_expired_tokens(&conn, now)?;
            let mut stmt = conn
                .prepare_cached(
                    "INSERT INTO auth_tokens(token_hash, user_id, machine_id, machine_name, created_at, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(|e| StoreError::Internal(format!("准备写入令牌语句失败: {e}")))?;
            stmt.execute(params![
                &token_hash,
                &user.user_id,
                machine_id,
                machine_name,
                now,
                expires_at
            ])
            .map_err(|e| StoreError::Internal(format!("写入令牌失败: {e}")))?;
        }
        Ok(AuthResponse {
            token,
            expires_at,
            user,
        })
    }

    pub fn authenticate_token(&self, token_hash: &str) -> Result<AuthUser, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let now = now_ms();
        let mut stmt = conn
            .prepare_cached(
                "SELECT u.user_id, u.username, u.display_name, u.role, u.created_at
                 FROM auth_tokens t
                 JOIN users u ON u.user_id = t.user_id
                 WHERE t.token_hash = ?1
                   AND t.revoked_at IS NULL
                   AND t.expires_at > ?2
                   AND u.disabled_at IS NULL",
            )
            .map_err(|e| StoreError::Internal(format!("准备校验令牌语句失败: {e}")))?;
        stmt.query_row(params![token_hash, now], |r| {
            Ok(AuthUser {
                user_id: r.get(0)?,
                username: r.get(1)?,
                display_name: r.get(2)?,
                role: r.get(3)?,
                created_at: r.get(4)?,
            })
        })
        .optional()
        .map_err(|e| StoreError::Internal(format!("校验令牌失败: {e}")))?
        .ok_or_else(|| StoreError::Unauthorized("登录令牌无效或已过期".into()))
    }

    pub fn revoke_token(&self, token_hash: &str) -> Result<(), StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let now = now_ms();
        let mut stmt = conn
            .prepare_cached("UPDATE auth_tokens SET revoked_at = ?1 WHERE token_hash = ?2")
            .map_err(|e| StoreError::Internal(format!("准备注销令牌语句失败: {e}")))?;
        stmt.execute(params![now, token_hash])
            .map_err(|e| StoreError::Internal(format!("注销令牌失败: {e}")))?;
        Ok(())
    }

    pub fn list_users(&self) -> Result<Vec<UserSummary>, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT u.user_id,
                        u.username,
                        u.display_name,
                        u.role,
                        u.created_at,
                        COALESCE(s.cnt, 0),
                        COALESCE(d.cnt, 0),
                        COALESCE(b.cnt, 0)
                 FROM users u
                 LEFT JOIN (
                     SELECT uploaded_by_user_id, COUNT(*) AS cnt
                     FROM sessions
                     WHERE deleted_at IS NULL
                     GROUP BY uploaded_by_user_id
                 ) s ON s.uploaded_by_user_id = u.user_id
                 LEFT JOIN (
                     SELECT uploaded_by_user_id, COUNT(*) AS cnt
                     FROM model_docs
                     WHERE deleted_at IS NULL
                     GROUP BY uploaded_by_user_id
                 ) d ON d.uploaded_by_user_id = u.user_id
                 LEFT JOIN (
                     SELECT uploaded_by_user_id, COUNT(*) AS cnt
                     FROM doc_blobs
                     GROUP BY uploaded_by_user_id
                 ) b ON b.uploaded_by_user_id = u.user_id
                 ORDER BY u.created_at ASC",
            )
            .map_err(|e| StoreError::Internal(format!("查询用户列表失败: {e}")))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(UserSummary {
                    user_id: r.get(0)?,
                    username: r.get(1)?,
                    display_name: r.get(2)?,
                    role: r.get(3)?,
                    created_at: r.get(4)?,
                    uploaded_sessions: r.get(5)?,
                    uploaded_docs: r.get(6)?,
                    uploaded_blobs: r.get(7)?,
                })
            })
            .map_err(|e| StoreError::Internal(format!("遍历用户列表失败: {e}")))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| StoreError::Internal(format!("读取用户列表行失败: {e}")))
    }

    pub fn missing_blobs(&self, sha256s: &[String]) -> Result<Vec<String>, StoreError> {
        if sha256s.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let mut stmt = conn
            .prepare_cached("SELECT 1 FROM doc_blobs WHERE sha256 = ?1")
            .map_err(|e| StoreError::Internal(format!("查询资料块失败: {e}")))?;
        let mut missing = Vec::new();
        for sha in sha256s {
            let exists = if sha.bytes().any(|b| b.is_ascii_uppercase()) {
                let norm = sha.to_ascii_lowercase();
                stmt.exists([norm.as_str()])
            } else {
                stmt.exists([sha.as_str()])
            }
            .map_err(|e| StoreError::Internal(format!("检查资料块失败: {e}")))?;
            if !exists {
                missing.push(sha.clone());
            }
        }
        Ok(missing)
    }

    pub fn record_blob(
        &self,
        sha256: &str,
        bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        let norm_sha = sha256.to_ascii_lowercase();
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let now = now_ms();
        let mut stmt = conn
            .prepare_cached(
                "INSERT OR IGNORE INTO doc_blobs(sha256, bytes, created_at, cloud_key, uploaded_by_user_id, uploaded_by_username)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(|e| StoreError::Internal(format!("准备记录资料块语句失败: {e}")))?;
        stmt.execute(params![
            &norm_sha,
            bytes,
            now,
            cloud_key,
            &user.user_id,
            &user.username
        ])
        .map_err(|e| StoreError::Internal(format!("记录资料块失败: {e}")))?;
        Ok(())
    }

    pub fn blob_cloud_key(&self, sha256: &str) -> Result<Option<String>, StoreError> {
        let norm_sha = sha256.to_ascii_lowercase();
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let mut stmt = conn
            .prepare_cached("SELECT cloud_key FROM doc_blobs WHERE sha256 = ?1")
            .map_err(|e| StoreError::Internal(format!("准备查询资料路径语句失败: {e}")))?;
        stmt.query_row([&norm_sha], |r| r.get(0))
            .optional()
            .map_err(|e| StoreError::Internal(format!("查询资料路径失败: {e}")))
    }

    pub fn mark_session_blocks_ready(
        &self,
        session_uuid: &str,
        blocks_total: i64,
        blocks_bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let now = now_ms();
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| StoreError::Internal(format!("开启波形登记事务失败: {e}")))?;
        let res = (|| -> Result<(), StoreError> {
            let exists = {
                let mut stmt = conn
                    .prepare_cached("SELECT 1 FROM sessions WHERE session_uuid = ?1")
                    .map_err(|e| StoreError::Internal(format!("查询会话存在性失败: {e}")))?;
                stmt.query_row([session_uuid], |_| Ok(true))
                    .optional()
                    .map_err(|e| StoreError::Internal(format!("读取会话存在性失败: {e}")))?
                    .unwrap_or(false)
            };
            if exists {
                let seq = next_seq(&conn)?;
                let mut upd = conn
                    .prepare_cached(
                        "UPDATE sessions
                         SET blocks_total = MAX(blocks_total, ?2),
                             blocks_bytes = MAX(blocks_bytes, ?3),
                             blocks_remote_ready = 1,
                             blocks_cloud_key = ?4,
                             server_seq = ?5
                         WHERE session_uuid = ?1",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备更新会话波形语句失败: {e}")))?;
                upd.execute(params![
                    session_uuid,
                    blocks_total,
                    blocks_bytes,
                    cloud_key,
                    seq
                ])
                .map_err(|e| StoreError::Internal(format!("更新会话波形标记失败: {e}")))?;
                let mut del = conn
                    .prepare_cached("DELETE FROM session_blocks_staging WHERE session_uuid = ?1")
                    .map_err(|e| StoreError::Internal(format!("准备清理暂存波形语句失败: {e}")))?;
                del.execute([session_uuid])
                    .map_err(|e| StoreError::Internal(format!("清理暂存波形失败: {e}")))?;
            } else {
                let mut ins = conn
                    .prepare_cached(
                        "INSERT INTO session_blocks_staging(
                            session_uuid, blocks_total, blocks_bytes, cloud_key,
                            uploaded_by_user_id, uploaded_by_username, uploaded_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT(session_uuid) DO UPDATE
                         SET blocks_total = excluded.blocks_total,
                             blocks_bytes = excluded.blocks_bytes,
                             cloud_key = excluded.cloud_key,
                             uploaded_by_user_id = excluded.uploaded_by_user_id,
                             uploaded_by_username = excluded.uploaded_by_username,
                             uploaded_at = excluded.uploaded_at",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备暂存波形语句失败: {e}")))?;
                ins.execute(params![
                    session_uuid,
                    blocks_total,
                    blocks_bytes,
                    cloud_key,
                    &user.user_id,
                    &user.username,
                    now
                ])
                .map_err(|e| StoreError::Internal(format!("暂存波形失败: {e}")))?;
            }
            Ok(())
        })();
        if let Err(err) = res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(err);
        }
        if let Err(e) = conn.execute_batch("COMMIT;") {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(StoreError::Internal(format!("提交波形登记失败: {e}")));
        }
        Ok(())
    }

    pub fn session_blocks_key(&self, session_uuid: &str) -> Result<Option<String>, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let mut sess_stmt = conn
            .prepare_cached(
                "SELECT blocks_cloud_key FROM sessions WHERE session_uuid = ?1 AND blocks_cloud_key IS NOT NULL",
            )
            .map_err(|e| StoreError::Internal(format!("准备查询会话波形路径语句失败: {e}")))?;
        if let Some(k) = sess_stmt
            .query_row([session_uuid], |r| r.get::<_, String>(0))
            .optional()
            .map_err(|e| StoreError::Internal(format!("查询会话波形路径失败: {e}")))?
        {
            return Ok(Some(k));
        }
        let mut stage_stmt = conn
            .prepare_cached("SELECT cloud_key FROM session_blocks_staging WHERE session_uuid = ?1")
            .map_err(|e| StoreError::Internal(format!("准备查询暂存波形路径语句失败: {e}")))?;
        stage_stmt
            .query_row([session_uuid], |r| r.get::<_, String>(0))
            .optional()
            .map_err(|e| StoreError::Internal(format!("查询暂存波形路径失败: {e}")))
    }

    pub fn push_sync(
        &self,
        req: &SyncPushRequest,
        user: &AuthUser,
    ) -> Result<SyncPushResponse, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| StoreError::Internal(format!("开启推送事务失败: {e}")))?;
        let res = (|| -> Result<i64, StoreError> {
            let mut max_seq: i64 = {
                let mut stmt = conn
                    .prepare_cached("SELECT val FROM seq_counter WHERE id = 1")
                    .map_err(|e| StoreError::Internal(format!("准备读取同步序号语句失败: {e}")))?;
                stmt.query_row([], |r| r.get(0))
                    .map_err(|e| StoreError::Internal(format!("读取同步序号失败: {e}")))?
            };

            if !req.units.is_empty() {
                let mut unit_stmt = conn
                    .prepare_cached(
                        "INSERT INTO units(
                            model, unit_sn, created_at, updated_at, deleted_at,
                            uploaded_by_user_id, uploaded_by_username, server_seq
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(model, unit_sn) DO UPDATE
                         SET updated_at = excluded.updated_at,
                             deleted_at = excluded.deleted_at,
                             server_seq = excluded.server_seq
                         WHERE excluded.updated_at >= units.updated_at",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备写入设备编号语句失败: {e}")))?;
                for u in &req.units {
                    let seq = next_seq(&conn)?;
                    let affected = unit_stmt
                        .execute(params![
                            &u.model,
                            &u.unit_sn,
                            &u.created_at,
                            u.updated_at,
                            u.deleted_at,
                            &user.user_id,
                            &user.username,
                            seq
                        ])
                        .map_err(|e| StoreError::Internal(format!("写入设备编号失败: {e}")))?;
                    if affected > 0 {
                        max_seq = max_seq.max(seq);
                    }
                }
            }

            if !req.model_docs.is_empty() {
                let mut doc_stmt = conn
                    .prepare_cached(
                        "INSERT INTO model_docs(
                            doc_uuid, model_name, file_name, sha256, bytes, blob_created_at,
                            cloud_key, added_at, updated_at, deleted_at,
                            uploaded_by_user_id, uploaded_by_username, server_seq
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                         ON CONFLICT(doc_uuid) DO UPDATE
                         SET model_name = excluded.model_name,
                             file_name = excluded.file_name,
                             sha256 = excluded.sha256,
                             bytes = excluded.bytes,
                             blob_created_at = excluded.blob_created_at,
                             cloud_key = COALESCE(excluded.cloud_key, model_docs.cloud_key),
                             updated_at = excluded.updated_at,
                             deleted_at = excluded.deleted_at,
                             uploaded_by_user_id = excluded.uploaded_by_user_id,
                             uploaded_by_username = excluded.uploaded_by_username,
                             server_seq = excluded.server_seq
                         WHERE excluded.updated_at >= model_docs.updated_at",
                    )
                    .map_err(|e| {
                        StoreError::Internal(format!("准备写入资料元数据语句失败: {e}"))
                    })?;
                for d in &req.model_docs {
                    let seq = next_seq(&conn)?;
                    let norm_sha = d.sha256.to_ascii_lowercase();
                    let cloud_key = format!("blobs/{norm_sha}");
                    let affected = doc_stmt
                        .execute(params![
                            &d.doc_uuid,
                            &d.model_name,
                            &d.file_name,
                            &norm_sha,
                            d.bytes,
                            d.blob_created_at,
                            &cloud_key,
                            d.added_at,
                            d.updated_at,
                            d.deleted_at,
                            &user.user_id,
                            &user.username,
                            seq
                        ])
                        .map_err(|e| StoreError::Internal(format!("写入资料元数据失败: {e}")))?;
                    if affected > 0 {
                        max_seq = max_seq.max(seq);
                    }
                }
            }

            if !req.sessions.is_empty() {
                let mut staged_stmt = conn
                    .prepare_cached(
                        "SELECT blocks_total, blocks_bytes, cloud_key
                         FROM session_blocks_staging
                         WHERE session_uuid = ?1",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备读取暂存波形语句失败: {e}")))?;
                let mut del_staged_stmt = conn
                    .prepare_cached("DELETE FROM session_blocks_staging WHERE session_uuid = ?1")
                    .map_err(|e| StoreError::Internal(format!("准备清理暂存波形语句失败: {e}")))?;
                let mut promote_staged_stmt = conn
                    .prepare_cached(
                        "UPDATE sessions
                         SET blocks_total = MAX(blocks_total, ?2),
                             blocks_bytes = MAX(blocks_bytes, ?3),
                             blocks_remote_ready = 1,
                             blocks_cloud_key = ?4,
                             server_seq = ?5
                         WHERE session_uuid = ?1",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备升级暂存波形语句失败: {e}")))?;
                let mut sess_stmt = conn
                    .prepare_cached(
                        "INSERT INTO sessions(
                            session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                            started_at, connected_at, ended_at, samples, recording_error,
                            updated_at, deleted_at, blocks_total, blocks_bytes,
                            blocks_remote_ready, blocks_cloud_key,
                            uploaded_by_user_id, uploaded_by_username, server_seq
                         ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)
                         ON CONFLICT(session_uuid) DO UPDATE
                         SET sn = COALESCE(excluded.sn, sessions.sn),
                             connected_at = COALESCE(excluded.connected_at, sessions.connected_at),
                             ended_at = COALESCE(excluded.ended_at, sessions.ended_at),
                             samples = MAX(sessions.samples, excluded.samples),
                             recording_error = COALESCE(excluded.recording_error, sessions.recording_error),
                             updated_at = excluded.updated_at,
                             deleted_at = excluded.deleted_at,
                             blocks_total = MAX(sessions.blocks_total, excluded.blocks_total),
                             blocks_bytes = MAX(sessions.blocks_bytes, excluded.blocks_bytes),
                             blocks_remote_ready = MAX(sessions.blocks_remote_ready, excluded.blocks_remote_ready),
                             blocks_cloud_key = COALESCE(excluded.blocks_cloud_key, sessions.blocks_cloud_key),
                             server_seq = excluded.server_seq
                         WHERE excluded.updated_at >= sessions.updated_at",
                    )
                    .map_err(|e| {
                        StoreError::Internal(format!("准备写入会话元数据语句失败: {e}"))
                    })?;
                let mut ev_stmt = conn
                    .prepare_cached(
                        "INSERT OR IGNORE INTO session_events(session_uuid, seq, recorded_at, time_s, level, source, message)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备写入会话事件语句失败: {e}")))?;
                let mut snap_stmt = conn
                    .prepare_cached(
                        "INSERT OR IGNORE INTO session_snapshots(session_uuid, seq, recorded_at, action, source, entries_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备写入参数快照语句失败: {e}")))?;
                let mut run_stmt = conn
                    .prepare_cached(
                        "INSERT OR IGNORE INTO session_runs(session_uuid, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    )
                    .map_err(|e| StoreError::Internal(format!("准备写入校准记录语句失败: {e}")))?;

                for s in &req.sessions {
                    let seq = next_seq(&conn)?;
                    let staged: Option<(i64, i64, String)> = staged_stmt
                        .query_row([&s.session_uuid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .optional()
                        .map_err(|e| StoreError::Internal(format!("读取暂存波形失败: {e}")))?;
                    let (bt, bb, br, bk) = if let Some((st, sb, ref sk)) = staged {
                        (
                            s.blocks_total.max(st),
                            s.blocks_bytes.max(sb),
                            1i64,
                            Some(sk.clone()),
                        )
                    } else {
                        let canonical_blocks_key = format!("blocks/{}.rtblk", s.session_uuid);
                        (
                            s.blocks_total,
                            s.blocks_bytes,
                            i64::from(s.blocks_remote_ready),
                            s.blocks_cloud_key
                                .as_ref()
                                .filter(|k| k.as_str() == canonical_blocks_key)
                                .cloned(),
                        )
                    };
                    let origin = if s.origin_machine.is_empty() {
                        req.machine_id.as_str()
                    } else {
                        s.origin_machine.as_str()
                    };
                    let affected = sess_stmt
                        .execute(params![
                            &s.session_uuid,
                            origin,
                            &s.model,
                            &s.unit_sn,
                            &s.sn,
                            &s.project,
                            &s.transport,
                            &s.started_at,
                            &s.connected_at,
                            &s.ended_at,
                            s.samples,
                            &s.recording_error,
                            s.updated_at,
                            s.deleted_at,
                            bt,
                            bb,
                            br,
                            &bk,
                            &user.user_id,
                            &user.username,
                            seq
                        ])
                        .map_err(|e| StoreError::Internal(format!("写入会话元数据失败: {e}")))?;
                    if affected > 0 {
                        max_seq = max_seq.max(seq);
                        if staged.is_some() {
                            del_staged_stmt.execute([&s.session_uuid]).map_err(|e| {
                                StoreError::Internal(format!("清理暂存波形失败: {e}"))
                            })?;
                        }
                    } else if let Some((st, sb, sk)) = staged {
                        let p_seq = next_seq(&conn)?;
                        promote_staged_stmt
                            .execute(params![&s.session_uuid, st, sb, &sk, p_seq])
                            .map_err(|e| StoreError::Internal(format!("升级暂存波形失败: {e}")))?;
                        max_seq = max_seq.max(p_seq);
                        del_staged_stmt
                            .execute([&s.session_uuid])
                            .map_err(|e| StoreError::Internal(format!("清理暂存波形失败: {e}")))?;
                    }

                    for ev in &s.events {
                        ev_stmt
                            .execute(params![
                                &s.session_uuid,
                                ev.seq,
                                &ev.recorded_at,
                                ev.time_s,
                                &ev.level,
                                &ev.source,
                                &ev.message
                            ])
                            .map_err(|e| StoreError::Internal(format!("写入会话事件失败: {e}")))?;
                    }
                    for snap in &s.snapshots {
                        snap_stmt
                            .execute(params![
                                &s.session_uuid,
                                snap.seq,
                                &snap.recorded_at,
                                &snap.action,
                                &snap.source,
                                &snap.entries_json
                            ])
                            .map_err(|e| StoreError::Internal(format!("写入参数快照失败: {e}")))?;
                    }
                    for run in &s.runs {
                        run_stmt
                            .execute(params![
                                &s.session_uuid,
                                run.seq,
                                &run.recorded_at,
                                &run.workflow,
                                &run.variant,
                                run.first_row,
                                run.end_row,
                                &run.friction_json,
                                &run.curve_json
                            ])
                            .map_err(|e| StoreError::Internal(format!("写入校准记录失败: {e}")))?;
                    }
                }
            }
            Ok(max_seq)
        })();
        match res {
            Ok(max_seq) => {
                if let Err(e) = conn.execute_batch("COMMIT;") {
                    let _ = conn.execute_batch("ROLLBACK;");
                    return Err(StoreError::Internal(format!("提交推送事务失败: {e}")));
                }
                Ok(SyncPushResponse {
                    server_seq: max_seq,
                    accepted_units: req.units.len(),
                    accepted_docs: req.model_docs.len(),
                    accepted_sessions: req.sessions.len(),
                    uploaded_by_user_id: Some(user.user_id.clone()),
                    uploaded_by_username: Some(user.username.clone()),
                })
            }
            Err(err) => {
                let _ = conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    pub fn pull_sync(&self, since: i64, limit: usize) -> Result<SyncPullResponse, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        conn.execute_batch("SAVEPOINT rtcloud_pull;")
            .map_err(|e| StoreError::Internal(format!("开启拉取读快照失败: {e}")))?;

        let result = (|| -> Result<SyncPullResponse, StoreError> {
            let page_limit = limit.clamp(1, 200) as i64;
            let fetch_limit = page_limit + 1;

            let seqs: Vec<i64> = {
                let mut stmt = conn
                    .prepare_cached(
                        "SELECT server_seq FROM (
                            SELECT server_seq FROM units WHERE server_seq > ?1
                            UNION ALL
                            SELECT server_seq FROM model_docs WHERE server_seq > ?1
                            UNION ALL
                            SELECT server_seq FROM sessions WHERE server_seq > ?1
                         )
                         ORDER BY server_seq ASC
                         LIMIT ?2",
                    )
                    .map_err(|e| StoreError::Internal(format!("查询增量游标失败: {e}")))?;
                let rows = stmt
                    .query_map(params![since, fetch_limit], |r| r.get::<_, i64>(0))
                    .map_err(|e| StoreError::Internal(format!("读取增量游标失败: {e}")))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| StoreError::Internal(format!("读取增量游标行失败: {e}")))?
            };
            if seqs.is_empty() {
                return Ok(SyncPullResponse {
                    units: Vec::new(),
                    model_docs: Vec::new(),
                    sessions: Vec::new(),
                    next_seq: since,
                    has_more: false,
                });
            }
            let has_more = seqs.len() as i64 > page_limit;
            let next_seq = if has_more {
                seqs[(page_limit - 1) as usize]
            } else {
                *seqs.last().unwrap_or(&since)
            };

            let units: Vec<RemoteUnit> = {
                let mut stmt = conn
                    .prepare_cached(
                        "SELECT model, unit_sn, created_at, updated_at, deleted_at,
                                uploaded_by_user_id, uploaded_by_username
                         FROM units
                         WHERE server_seq > ?1 AND server_seq <= ?2
                         ORDER BY server_seq ASC",
                    )
                    .map_err(|e| StoreError::Internal(format!("拉取设备编号失败: {e}")))?;
                let rows = stmt
                    .query_map(params![since, next_seq], |r| {
                        Ok(RemoteUnit {
                            model: r.get(0)?,
                            unit_sn: r.get(1)?,
                            created_at: r.get(2)?,
                            updated_at: r.get(3)?,
                            deleted_at: r.get(4)?,
                            uploaded_by_user_id: Some(r.get(5)?),
                            uploaded_by_username: Some(r.get(6)?),
                        })
                    })
                    .map_err(|e| StoreError::Internal(format!("遍历设备编号失败: {e}")))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| StoreError::Internal(format!("读取设备编号行失败: {e}")))?
            };

            let model_docs: Vec<RemoteModelDoc> = {
                let mut stmt = conn
                    .prepare_cached(
                        "SELECT doc_uuid, model_name, file_name, sha256, bytes, blob_created_at,
                                cloud_key, added_at, updated_at, deleted_at,
                                uploaded_by_user_id, uploaded_by_username
                         FROM model_docs
                         WHERE server_seq > ?1 AND server_seq <= ?2
                         ORDER BY server_seq ASC",
                    )
                    .map_err(|e| StoreError::Internal(format!("拉取资料元数据失败: {e}")))?;
                let rows = stmt
                    .query_map(params![since, next_seq], |r| {
                        Ok(RemoteModelDoc {
                            doc_uuid: r.get(0)?,
                            model_name: r.get(1)?,
                            file_name: r.get(2)?,
                            sha256: r.get(3)?,
                            bytes: r.get(4)?,
                            blob_created_at: r.get(5)?,
                            cloud_key: r.get(6)?,
                            added_at: r.get(7)?,
                            updated_at: r.get(8)?,
                            deleted_at: r.get(9)?,
                            uploaded_by_user_id: Some(r.get(10)?),
                            uploaded_by_username: Some(r.get(11)?),
                        })
                    })
                    .map_err(|e| StoreError::Internal(format!("遍历资料元数据失败: {e}")))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| StoreError::Internal(format!("读取资料元数据行失败: {e}")))?
            };

            let mut sessions: Vec<RemoteSession> = {
                let mut stmt = conn
                    .prepare_cached(
                        "SELECT session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                                started_at, connected_at, ended_at, samples, recording_error,
                                updated_at, deleted_at, blocks_total, blocks_bytes,
                                blocks_remote_ready, blocks_cloud_key,
                                uploaded_by_user_id, uploaded_by_username
                         FROM sessions
                         WHERE server_seq > ?1 AND server_seq <= ?2
                         ORDER BY server_seq ASC",
                    )
                    .map_err(|e| StoreError::Internal(format!("拉取会话元数据失败: {e}")))?;
                let rows = stmt
                    .query_map(params![since, next_seq], |r| {
                        Ok(RemoteSession {
                            session_uuid: r.get(0)?,
                            origin_machine: r.get(1)?,
                            model: r.get(2)?,
                            unit_sn: r.get(3)?,
                            sn: r.get(4)?,
                            project: r.get(5)?,
                            transport: r.get(6)?,
                            started_at: r.get(7)?,
                            connected_at: r.get(8)?,
                            ended_at: r.get(9)?,
                            samples: r.get(10)?,
                            recording_error: r.get(11)?,
                            updated_at: r.get(12)?,
                            deleted_at: r.get(13)?,
                            blocks_total: r.get(14)?,
                            blocks_bytes: r.get(15)?,
                            blocks_remote_ready: r.get::<_, i64>(16)? != 0,
                            blocks_cloud_key: r.get(17)?,
                            uploaded_by_user_id: Some(r.get(18)?),
                            uploaded_by_username: Some(r.get(19)?),
                            events: Vec::new(),
                            snapshots: Vec::new(),
                            runs: Vec::new(),
                        })
                    })
                    .map_err(|e| StoreError::Internal(format!("遍历会话元数据失败: {e}")))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| StoreError::Internal(format!("读取会话元数据行失败: {e}")))?
            };

            if !sessions.is_empty() {
                let mut ev_map: HashMap<String, Vec<RemoteEvent>> =
                    HashMap::with_capacity(sessions.len());
                {
                    let mut e_stmt = conn
                        .prepare_cached(
                            "SELECT e.session_uuid, e.seq, e.recorded_at, e.time_s, e.level, e.source, e.message
                             FROM session_events e
                             JOIN sessions s ON s.session_uuid = e.session_uuid
                             WHERE s.server_seq > ?1 AND s.server_seq <= ?2
                             ORDER BY s.server_seq ASC, e.seq ASC",
                        )
                        .map_err(|e| StoreError::Internal(format!("读取会话事件失败: {e}")))?;
                    let rows = e_stmt
                        .query_map(params![since, next_seq], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                RemoteEvent {
                                    seq: r.get(1)?,
                                    recorded_at: r.get(2)?,
                                    time_s: r.get(3)?,
                                    level: r.get(4)?,
                                    source: r.get(5)?,
                                    message: r.get(6)?,
                                },
                            ))
                        })
                        .map_err(|e| StoreError::Internal(format!("遍历会话事件失败: {e}")))?;
                    for item in rows {
                        let (su, ev) = item.map_err(|e| {
                            StoreError::Internal(format!("读取会话事件行失败: {e}"))
                        })?;
                        ev_map.entry(su).or_default().push(ev);
                    }
                }

                let mut snap_map: HashMap<String, Vec<RemoteSnapshot>> =
                    HashMap::with_capacity(sessions.len());
                {
                    let mut s_stmt = conn
                        .prepare_cached(
                            "SELECT p.session_uuid, p.seq, p.recorded_at, p.action, p.source, p.entries_json
                             FROM session_snapshots p
                             JOIN sessions s ON s.session_uuid = p.session_uuid
                             WHERE s.server_seq > ?1 AND s.server_seq <= ?2
                             ORDER BY s.server_seq ASC, p.seq ASC",
                        )
                        .map_err(|e| StoreError::Internal(format!("读取参数快照失败: {e}")))?;
                    let rows = s_stmt
                        .query_map(params![since, next_seq], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                RemoteSnapshot {
                                    seq: r.get(1)?,
                                    recorded_at: r.get(2)?,
                                    action: r.get(3)?,
                                    source: r.get(4)?,
                                    entries_json: r.get(5)?,
                                },
                            ))
                        })
                        .map_err(|e| StoreError::Internal(format!("遍历参数快照失败: {e}")))?;
                    for item in rows {
                        let (su, snap) = item.map_err(|e| {
                            StoreError::Internal(format!("读取参数快照行失败: {e}"))
                        })?;
                        snap_map.entry(su).or_default().push(snap);
                    }
                }

                let mut run_map: HashMap<String, Vec<RemoteRun>> =
                    HashMap::with_capacity(sessions.len());
                {
                    let mut r_stmt = conn
                        .prepare_cached(
                            "SELECT c.session_uuid, c.seq, c.recorded_at, c.workflow, c.variant, c.first_row, c.end_row, c.friction_json, c.curve_json
                             FROM session_runs c
                             JOIN sessions s ON s.session_uuid = c.session_uuid
                             WHERE s.server_seq > ?1 AND s.server_seq <= ?2
                             ORDER BY s.server_seq ASC, c.seq ASC",
                        )
                        .map_err(|e| StoreError::Internal(format!("读取校准记录失败: {e}")))?;
                    let rows = r_stmt
                        .query_map(params![since, next_seq], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                RemoteRun {
                                    seq: r.get(1)?,
                                    recorded_at: r.get(2)?,
                                    workflow: r.get(3)?,
                                    variant: r.get(4)?,
                                    first_row: r.get(5)?,
                                    end_row: r.get(6)?,
                                    friction_json: r.get(7)?,
                                    curve_json: r.get(8)?,
                                },
                            ))
                        })
                        .map_err(|e| StoreError::Internal(format!("遍历校准记录失败: {e}")))?;
                    for item in rows {
                        let (su, run) = item.map_err(|e| {
                            StoreError::Internal(format!("读取校准记录行失败: {e}"))
                        })?;
                        run_map.entry(su).or_default().push(run);
                    }
                }

                for sess in &mut sessions {
                    sess.events = ev_map.remove(&sess.session_uuid).unwrap_or_default();
                    sess.snapshots = snap_map.remove(&sess.session_uuid).unwrap_or_default();
                    sess.runs = run_map.remove(&sess.session_uuid).unwrap_or_default();
                }
            }

            Ok(SyncPullResponse {
                units,
                model_docs,
                sessions,
                next_seq,
                has_more,
            })
        })();

        if result.is_err() {
            let _ = conn.execute_batch("ROLLBACK TO SAVEPOINT rtcloud_pull;");
        }
        let _ = conn.execute_batch("RELEASE SAVEPOINT rtcloud_pull;");
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{hash_password, sha256_hex};

    #[test]
    fn enforces_roles_duplicate_conflict_token_pruning_and_revocation() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(&dir.path().join("meta.sqlite3")).unwrap();
        let h1 = hash_password("secret123").unwrap();
        let a = store
            .register_user("alice", "Alice", &h1, "m1", "PC1")
            .unwrap();
        assert_eq!(a.user.role, "admin");

        let dup = store.register_user("alice", "Alice2", &h1, "m2", "PC2");
        assert!(matches!(dup, Err(StoreError::Conflict(_))));

        let h2 = hash_password("secret456").unwrap();
        let b = store.register_user("bob", "Bob", &h2, "m2", "PC2").unwrap();
        assert_eq!(b.user.role, "member");

        let tok_hash = sha256_hex(b.token.as_bytes());
        assert_eq!(store.authenticate_token(&tok_hash).unwrap().username, "bob");
        store.revoke_token(&tok_hash).unwrap();
        assert!(matches!(
            store.authenticate_token(&tok_hash),
            Err(StoreError::Unauthorized(_))
        ));

        let bad_pw = store.login_user("bob", "wrongpass", "m2", "PC2");
        assert!(matches!(bad_pw, Err(StoreError::Unauthorized(_))));

        let relogin = store.login_user("bob", "secret456", "m2", "PC2").unwrap();
        assert_eq!(relogin.user.username, "bob");
        let revoked_remaining: i64 = store
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM auth_tokens WHERE revoked_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(revoked_remaining, 0);
    }

    #[test]
    fn preserves_newer_lww_records_promotes_and_cleans_staged_blocks_and_paginates() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(&dir.path().join("meta.sqlite3")).unwrap();
        let hash = hash_password("secret123").unwrap();
        let alice = store
            .register_user("alice", "Alice", &hash, "m1", "PC1")
            .unwrap();
        let bob = store
            .register_user("bob", "Bob", &hash, "m2", "PC2")
            .unwrap();

        let sess_uuid = "01950000-0000-7000-8000-000000001001".to_owned();
        store
            .mark_session_blocks_ready(
                &sess_uuid,
                3,
                1024,
                "blocks/01950000-0000-7000-8000-000000001001.rtblk",
                &alice.user,
            )
            .unwrap();
        assert_eq!(
            store.session_blocks_key(&sess_uuid).unwrap().as_deref(),
            Some("blocks/01950000-0000-7000-8000-000000001001.rtblk")
        );

        let doc_uuid = "01950000-0000-7000-8000-000000002001".to_owned();
        let sha_v1 = "AA".repeat(32);
        let sha_v2 = "BB".repeat(32);

        let push_newer = SyncPushRequest {
            machine_id: "m1".into(),
            units: vec![RemoteUnit {
                model: "NEO_75H_LD".into(),
                unit_sn: "SN-1".into(),
                created_at: "2026-12-24T00:00:00Z".into(),
                updated_at: 2000,
                deleted_at: Some(2000),
                uploaded_by_user_id: None,
                uploaded_by_username: None,
            }],
            model_docs: vec![RemoteModelDoc {
                doc_uuid: doc_uuid.clone(),
                model_name: "NEO_75H_LD".into(),
                file_name: "spec_v1.pdf".into(),
                sha256: sha_v1.clone(),
                bytes: 128,
                blob_created_at: 1900,
                cloud_key: None,
                added_at: 1900,
                updated_at: 2000,
                deleted_at: None,
                uploaded_by_user_id: None,
                uploaded_by_username: None,
            }],
            sessions: vec![RemoteSession {
                session_uuid: sess_uuid.clone(),
                origin_machine: String::new(),
                model: "NEO_75H_LD".into(),
                unit_sn: "SN-1".into(),
                sn: Some("HW-SN-1".into()),
                project: "NEO_75H_LD".into(),
                transport: "ethercat".into(),
                started_at: "2026-12-24T00:00:00Z".into(),
                connected_at: Some("2026-12-24T00:00:02Z".into()),
                ended_at: None,
                samples: 300,
                recording_error: None,
                updated_at: 2000,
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
        store.push_sync(&push_newer, &alice.user).unwrap();

        let staged_left: i64 = store
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM session_blocks_staging", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(staged_left, 0);

        store
            .mark_session_blocks_ready(
                &sess_uuid,
                5,
                2048,
                "blocks/01950000-0000-7000-8000-000000001001.rtblk",
                &alice.user,
            )
            .unwrap();
        let staged_after_direct: i64 = store
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM session_blocks_staging", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(staged_after_direct, 0);

        let push_update = SyncPushRequest {
            machine_id: "m2".into(),
            units: Vec::new(),
            model_docs: vec![RemoteModelDoc {
                doc_uuid: doc_uuid.clone(),
                model_name: "NEO_75H_LD".into(),
                file_name: "spec_v2.pdf".into(),
                sha256: sha_v2.clone(),
                bytes: 4096,
                blob_created_at: 2950,
                cloud_key: None,
                added_at: 1900,
                updated_at: 3000,
                deleted_at: None,
                uploaded_by_user_id: None,
                uploaded_by_username: None,
            }],
            sessions: vec![RemoteSession {
                session_uuid: sess_uuid.clone(),
                origin_machine: "m1".into(),
                model: "NEO_75H_LD".into(),
                unit_sn: "SN-1".into(),
                sn: None,
                project: "NEO_75H_LD".into(),
                transport: "ethercat".into(),
                started_at: "2026-12-24T00:00:00Z".into(),
                connected_at: None,
                ended_at: Some("2026-12-24T00:01:00Z".into()),
                samples: 600,
                recording_error: None,
                updated_at: 3000,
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
        store.push_sync(&push_update, &bob.user).unwrap();
        let cursor_before_stale = store.pull_sync(0, 50).unwrap().next_seq;

        let push_stale = SyncPushRequest {
            machine_id: "m2".into(),
            units: vec![RemoteUnit {
                model: "NEO_75H_LD".into(),
                unit_sn: "SN-1".into(),
                created_at: "2026-12-24T00:00:00Z".into(),
                updated_at: 1000,
                deleted_at: None,
                uploaded_by_user_id: None,
                uploaded_by_username: None,
            }],
            model_docs: vec![RemoteModelDoc {
                doc_uuid: doc_uuid.clone(),
                model_name: "NEO_75H_LD".into(),
                file_name: "stale.pdf".into(),
                sha256: sha_v1,
                bytes: 1,
                blob_created_at: 500,
                cloud_key: None,
                added_at: 500,
                updated_at: 1000,
                deleted_at: Some(1000),
                uploaded_by_user_id: None,
                uploaded_by_username: None,
            }],
            sessions: vec![RemoteSession {
                session_uuid: sess_uuid.clone(),
                origin_machine: "m2".into(),
                model: "NEO_75H_LD".into(),
                unit_sn: "SN-1".into(),
                sn: Some("STALE-SN".into()),
                project: "NEO_75H_LD".into(),
                transport: "ethercat".into(),
                started_at: "2026-12-24T00:00:00Z".into(),
                connected_at: Some("2020-01-01T00:00:00Z".into()),
                ended_at: None,
                samples: 10,
                recording_error: None,
                updated_at: 1000,
                deleted_at: Some(1000),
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
        store.push_sync(&push_stale, &alice.user).unwrap();

        let after_stale = store.pull_sync(cursor_before_stale, 50).unwrap();
        assert!(after_stale.units.is_empty());
        assert!(after_stale.model_docs.is_empty());
        assert!(after_stale.sessions.is_empty());

        let p1 = store.pull_sync(0, 1).unwrap();
        assert!(p1.has_more);
        assert_eq!(p1.units.len() + p1.model_docs.len() + p1.sessions.len(), 1);
        let p2 = store.pull_sync(p1.next_seq, 10).unwrap();
        assert!(!p2.has_more);

        let all = store.pull_sync(0, 10).unwrap();
        assert_eq!(all.units.len(), 1);
        assert_eq!(all.units[0].updated_at, 2000);
        assert_eq!(all.units[0].deleted_at, Some(2000));

        assert_eq!(all.model_docs.len(), 1);
        assert_eq!(all.model_docs[0].sha256, sha_v2.to_ascii_lowercase());
        assert_eq!(all.model_docs[0].bytes, 4096);
        assert_eq!(all.model_docs[0].blob_created_at, 2950);
        assert_eq!(all.model_docs[0].file_name, "spec_v2.pdf");
        assert_eq!(
            all.model_docs[0].uploaded_by_username.as_deref(),
            Some("bob")
        );
        assert_eq!(all.model_docs[0].deleted_at, None);

        assert_eq!(all.sessions.len(), 1);
        assert!(all.sessions[0].blocks_remote_ready);
        assert_eq!(all.sessions[0].blocks_total, 5);
        assert_eq!(all.sessions[0].blocks_bytes, 2048);
        assert_eq!(all.sessions[0].origin_machine, "m1");
        assert_eq!(all.sessions[0].sn.as_deref(), Some("HW-SN-1"));
        assert_eq!(
            all.sessions[0].connected_at.as_deref(),
            Some("2026-12-24T00:00:02Z")
        );
        assert_eq!(
            all.sessions[0].ended_at.as_deref(),
            Some("2026-12-24T00:01:00Z")
        );
        assert_eq!(all.sessions[0].samples, 600);
        assert_eq!(all.sessions[0].deleted_at, None);
    }
}
