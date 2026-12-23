use crate::{
    auth::{TOKEN_TTL_MS, generate_token, now_ms, verify_password},
    store::StoreError,
};
use rt_shared::cloud_sync::{
    AuthResponse, AuthUser, RemoteEvent, RemoteModelDoc, RemoteRun, RemoteSession, RemoteSnapshot,
    RemoteUnit, SyncPullResponse, SyncPushRequest, SyncPushResponse, UserSummary,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashSet, fs, path::Path, sync::Mutex, time::Duration};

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

CREATE TABLE IF NOT EXISTS doc_blobs (
    sha256 TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    cloud_key TEXT NOT NULL,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL
);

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

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

fn next_seq(conn: &Connection) -> Result<i64, StoreError> {
    conn.execute("UPDATE seq_counter SET val = val + 1 WHERE id = 1", [])
        .map_err(|e| StoreError::Internal(format!("递增同步序号失败: {e}")))?;
    conn.query_row("SELECT val FROM seq_counter WHERE id = 1", [], |r| r.get(0))
        .map_err(|e| StoreError::Internal(format!("读取同步序号失败: {e}")))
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
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )
        .map_err(|e| StoreError::Internal(format!("配置 SQLite 失败: {e}")))?;
        conn.execute_batch(SCHEMA_SQLITE)
            .map_err(|e| StoreError::Internal(format!("初始化云端 SQLite 表结构失败: {e}")))?;
        Ok(Self {
            conn: Mutex::new(conn),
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
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let exists: Option<i64> = conn
            .query_row("SELECT 1 FROM users WHERE username = ?1", [username], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| StoreError::Internal(format!("检查用户名失败: {e}")))?;
        if exists.is_some() {
            return Err(StoreError::Conflict(format!("用户名 {username} 已存在")));
        }
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .map_err(|e| StoreError::Internal(format!("统计用户数量失败: {e}")))?;
        let role = if count == 0 { "admin" } else { "member" };
        let user_id = uuid::Uuid::now_v7().to_string();
        let now = now_ms();
        let (token, token_hash) = generate_token().map_err(StoreError::Internal)?;
        let expires_at = now + TOKEN_TTL_MS;
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| StoreError::Internal(format!("开启注册事务失败: {e}")))?;
        let res = (|| -> Result<(), StoreError> {
            conn.execute(
                "INSERT INTO users(user_id, username, display_name, password_hash, role, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![&user_id, username, display_name, password_hash, role, now],
            )
            .map_err(|e| StoreError::Internal(format!("写入用户失败: {e}")))?;
            conn.execute(
                "INSERT INTO auth_tokens(token_hash, user_id, machine_id, machine_name, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![&token_hash, &user_id, machine_id, machine_name, now, expires_at],
            )
            .map_err(|e| StoreError::Internal(format!("写入令牌失败: {e}")))?;
            Ok(())
        })();
        if let Err(err) = res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(err);
        }
        conn.execute_batch("COMMIT;")
            .map_err(|e| StoreError::Internal(format!("提交注册事务失败: {e}")))?;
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
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let row = conn
            .query_row(
                "SELECT user_id, username, display_name, password_hash, role, created_at, disabled_at
                 FROM users WHERE username = ?1",
                [username],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, Option<i64>>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| StoreError::Internal(format!("查询用户失败: {e}")))?
            .ok_or_else(|| StoreError::Unauthorized("用户名或密码错误".into()))?;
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
        conn.execute(
            "INSERT INTO auth_tokens(token_hash, user_id, machine_id, machine_name, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![&token_hash, &user.user_id, machine_id, machine_name, now, expires_at],
        )
        .map_err(|e| StoreError::Internal(format!("写入令牌失败: {e}")))?;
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
        conn.query_row(
            "SELECT u.user_id, u.username, u.display_name, u.role, u.created_at
             FROM auth_tokens t
             JOIN users u ON u.user_id = t.user_id
             WHERE t.token_hash = ?1
               AND t.revoked_at IS NULL
               AND t.expires_at > ?2
               AND u.disabled_at IS NULL",
            params![token_hash, now],
            |r| {
                Ok(AuthUser {
                    user_id: r.get(0)?,
                    username: r.get(1)?,
                    display_name: r.get(2)?,
                    role: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        )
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
        conn.execute(
            "UPDATE auth_tokens SET revoked_at = ?1 WHERE token_hash = ?2",
            params![now, token_hash],
        )
        .map_err(|e| StoreError::Internal(format!("注销令牌失败: {e}")))?;
        Ok(())
    }

    pub fn list_users(&self) -> Result<Vec<UserSummary>, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT u.user_id, u.username, u.display_name, u.role, u.created_at,
                        (SELECT COUNT(*) FROM sessions s WHERE s.uploaded_by_user_id = u.user_id AND s.deleted_at IS NULL),
                        (SELECT COUNT(*) FROM model_docs d WHERE d.uploaded_by_user_id = u.user_id AND d.deleted_at IS NULL),
                        (SELECT COUNT(*) FROM doc_blobs b WHERE b.uploaded_by_user_id = u.user_id)
                 FROM users u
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
        Ok(rows.flatten().collect())
    }

    pub fn missing_blobs(&self, sha256s: &[String]) -> Result<Vec<String>, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let mut existing = HashSet::new();
        let mut stmt = conn
            .prepare("SELECT 1 FROM doc_blobs WHERE sha256 = ?1")
            .map_err(|e| StoreError::Internal(format!("查询资料块失败: {e}")))?;
        for sha in sha256s {
            if stmt.exists([sha]).unwrap_or(false) {
                existing.insert(sha.clone());
            }
        }
        Ok(sha256s
            .iter()
            .filter(|s| !existing.contains(*s))
            .cloned()
            .collect())
    }

    pub fn record_blob(
        &self,
        sha256: &str,
        bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        let now = now_ms();
        conn.execute(
            "INSERT OR IGNORE INTO doc_blobs(sha256, bytes, created_at, cloud_key, uploaded_by_user_id, uploaded_by_username)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![sha256, bytes, now, cloud_key, &user.user_id, &user.username],
        )
        .map_err(|e| StoreError::Internal(format!("记录资料块失败: {e}")))?;
        Ok(())
    }

    pub fn blob_cloud_key(&self, sha256: &str) -> Result<Option<String>, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        conn.query_row(
            "SELECT cloud_key FROM doc_blobs WHERE sha256 = ?1",
            [sha256],
            |r| r.get(0),
        )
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
            conn.execute(
                "INSERT INTO session_blocks_staging(
                    session_uuid, blocks_total, blocks_bytes, cloud_key,
                    uploaded_by_user_id, uploaded_by_username, uploaded_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(session_uuid) DO UPDATE
                 SET blocks_total = excluded.blocks_total,
                     blocks_bytes = excluded.blocks_bytes,
                     cloud_key = excluded.cloud_key,
                     uploaded_at = excluded.uploaded_at",
                params![
                    session_uuid,
                    blocks_total,
                    blocks_bytes,
                    cloud_key,
                    &user.user_id,
                    &user.username,
                    now
                ],
            )
            .map_err(|e| StoreError::Internal(format!("暂存波形失败: {e}")))?;
            let exists: bool = conn
                .query_row(
                    "SELECT 1 FROM sessions WHERE session_uuid = ?1",
                    [session_uuid],
                    |_| Ok(true),
                )
                .optional()
                .unwrap_or(None)
                .unwrap_or(false);
            if exists {
                let seq = next_seq(&conn)?;
                conn.execute(
                    "UPDATE sessions
                     SET blocks_total = MAX(blocks_total, ?2),
                         blocks_bytes = MAX(blocks_bytes, ?3),
                         blocks_remote_ready = 1,
                         blocks_cloud_key = ?4,
                         server_seq = ?5
                     WHERE session_uuid = ?1",
                    params![session_uuid, blocks_total, blocks_bytes, cloud_key, seq],
                )
                .map_err(|e| StoreError::Internal(format!("更新会话波形标记失败: {e}")))?;
            }
            Ok(())
        })();
        if let Err(err) = res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(err);
        }
        conn.execute_batch("COMMIT;")
            .map_err(|e| StoreError::Internal(format!("提交波形登记失败: {e}")))?;
        Ok(())
    }

    pub fn session_blocks_key(&self, session_uuid: &str) -> Result<Option<String>, StoreError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| StoreError::Internal("元数据锁异常".into()))?;
        if let Some(k) = conn
            .query_row(
                "SELECT blocks_cloud_key FROM sessions WHERE session_uuid = ?1 AND blocks_cloud_key IS NOT NULL",
                [session_uuid],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| StoreError::Internal(format!("查询会话波形路径失败: {e}")))?
        {
            return Ok(Some(k));
        }
        conn.query_row(
            "SELECT cloud_key FROM session_blocks_staging WHERE session_uuid = ?1",
            [session_uuid],
            |r| r.get::<_, String>(0),
        )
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
            let mut max_seq: i64 = conn
                .query_row("SELECT val FROM seq_counter WHERE id = 1", [], |r| r.get(0))
                .unwrap_or(0);
            for u in &req.units {
                let seq = next_seq(&conn)?;
                max_seq = max_seq.max(seq);
                conn.execute(
                    "INSERT INTO units(
                        model, unit_sn, created_at, updated_at, deleted_at,
                        uploaded_by_user_id, uploaded_by_username, server_seq
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(model, unit_sn) DO UPDATE
                     SET updated_at = CASE WHEN excluded.updated_at >= units.updated_at THEN excluded.updated_at ELSE units.updated_at END,
                         deleted_at = CASE WHEN excluded.updated_at >= units.updated_at THEN excluded.deleted_at ELSE units.deleted_at END,
                         server_seq = CASE WHEN excluded.updated_at >= units.updated_at THEN excluded.server_seq ELSE units.server_seq END",
                    params![
                        &u.model,
                        &u.unit_sn,
                        &u.created_at,
                        u.updated_at,
                        u.deleted_at,
                        &user.user_id,
                        &user.username,
                        seq
                    ],
                )
                .map_err(|e| StoreError::Internal(format!("写入设备编号失败: {e}")))?;
            }
            for d in &req.model_docs {
                let seq = next_seq(&conn)?;
                max_seq = max_seq.max(seq);
                let cloud_key = d
                    .cloud_key
                    .clone()
                    .unwrap_or_else(|| format!("blobs/{}", d.sha256));
                conn.execute(
                    "INSERT INTO model_docs(
                        doc_uuid, model_name, file_name, sha256, bytes, blob_created_at,
                        cloud_key, added_at, updated_at, deleted_at,
                        uploaded_by_user_id, uploaded_by_username, server_seq
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(doc_uuid) DO UPDATE
                     SET model_name = CASE WHEN excluded.updated_at >= model_docs.updated_at THEN excluded.model_name ELSE model_docs.model_name END,
                         file_name = CASE WHEN excluded.updated_at >= model_docs.updated_at THEN excluded.file_name ELSE model_docs.file_name END,
                         sha256 = CASE WHEN excluded.updated_at >= model_docs.updated_at THEN excluded.sha256 ELSE model_docs.sha256 END,
                         cloud_key = COALESCE(excluded.cloud_key, model_docs.cloud_key),
                         updated_at = CASE WHEN excluded.updated_at >= model_docs.updated_at THEN excluded.updated_at ELSE model_docs.updated_at END,
                         deleted_at = CASE WHEN excluded.updated_at >= model_docs.updated_at THEN excluded.deleted_at ELSE model_docs.deleted_at END,
                         server_seq = CASE WHEN excluded.updated_at >= model_docs.updated_at THEN excluded.server_seq ELSE model_docs.server_seq END",
                    params![
                        &d.doc_uuid,
                        &d.model_name,
                        &d.file_name,
                        &d.sha256,
                        d.bytes,
                        d.blob_created_at,
                        &cloud_key,
                        d.added_at,
                        d.updated_at,
                        d.deleted_at,
                        &user.user_id,
                        &user.username,
                        seq
                    ],
                )
                .map_err(|e| StoreError::Internal(format!("写入资料元数据失败: {e}")))?;
            }
            for s in &req.sessions {
                let seq = next_seq(&conn)?;
                max_seq = max_seq.max(seq);
                let staged: Option<(i64, i64, String)> = conn
                    .query_row(
                        "SELECT blocks_total, blocks_bytes, cloud_key FROM session_blocks_staging WHERE session_uuid = ?1",
                        [&s.session_uuid],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|e| StoreError::Internal(format!("读取暂存波形失败: {e}")))?;
                let (bt, bb, br, bk) = if let Some((st, sb, sk)) = staged {
                    (
                        s.blocks_total.max(st),
                        s.blocks_bytes.max(sb),
                        1i64,
                        Some(sk),
                    )
                } else {
                    (
                        s.blocks_total,
                        s.blocks_bytes,
                        i64::from(s.blocks_remote_ready),
                        s.blocks_cloud_key.clone(),
                    )
                };
                let origin = if s.origin_machine.is_empty() {
                    req.machine_id.as_str()
                } else {
                    s.origin_machine.as_str()
                };
                conn.execute(
                    "INSERT INTO sessions(
                        session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                        started_at, connected_at, ended_at, samples, recording_error,
                        updated_at, deleted_at, blocks_total, blocks_bytes,
                        blocks_remote_ready, blocks_cloud_key,
                        uploaded_by_user_id, uploaded_by_username, server_seq
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)
                     ON CONFLICT(session_uuid) DO UPDATE
                     SET ended_at = COALESCE(excluded.ended_at, sessions.ended_at),
                         samples = MAX(sessions.samples, excluded.samples),
                         recording_error = COALESCE(excluded.recording_error, sessions.recording_error),
                         updated_at = MAX(sessions.updated_at, excluded.updated_at),
                         deleted_at = CASE WHEN excluded.updated_at >= sessions.updated_at THEN excluded.deleted_at ELSE sessions.deleted_at END,
                         blocks_total = MAX(sessions.blocks_total, excluded.blocks_total),
                         blocks_bytes = MAX(sessions.blocks_bytes, excluded.blocks_bytes),
                         blocks_remote_ready = MAX(sessions.blocks_remote_ready, excluded.blocks_remote_ready),
                         blocks_cloud_key = COALESCE(excluded.blocks_cloud_key, sessions.blocks_cloud_key),
                         server_seq = excluded.server_seq",
                    params![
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
                    ],
                )
                .map_err(|e| StoreError::Internal(format!("写入会话元数据失败: {e}")))?;

                for ev in &s.events {
                    conn.execute(
                        "INSERT OR IGNORE INTO session_events(session_uuid, seq, recorded_at, time_s, level, source, message)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            &s.session_uuid,
                            ev.seq,
                            &ev.recorded_at,
                            ev.time_s,
                            &ev.level,
                            &ev.source,
                            &ev.message
                        ],
                    )
                    .map_err(|e| StoreError::Internal(format!("写入会话事件失败: {e}")))?;
                }
                for snap in &s.snapshots {
                    conn.execute(
                        "INSERT OR IGNORE INTO session_snapshots(session_uuid, seq, recorded_at, action, source, entries_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            &s.session_uuid,
                            snap.seq,
                            &snap.recorded_at,
                            &snap.action,
                            &snap.source,
                            &snap.entries_json
                        ],
                    )
                    .map_err(|e| StoreError::Internal(format!("写入参数快照失败: {e}")))?;
                }
                for run in &s.runs {
                    conn.execute(
                        "INSERT OR IGNORE INTO session_runs(session_uuid, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            &s.session_uuid,
                            run.seq,
                            &run.recorded_at,
                            &run.workflow,
                            &run.variant,
                            run.first_row,
                            run.end_row,
                            &run.friction_json,
                            &run.curve_json
                        ],
                    )
                    .map_err(|e| StoreError::Internal(format!("写入校准记录失败: {e}")))?;
                }
            }
            Ok(max_seq)
        })();
        match res {
            Ok(max_seq) => {
                conn.execute_batch("COMMIT;")
                    .map_err(|e| StoreError::Internal(format!("提交推送事务失败: {e}")))?;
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
        let page_limit = limit.clamp(1, 200) as i64;
        let fetch_limit = page_limit + 1;

        let seqs: Vec<i64> = {
            let mut stmt = conn
                .prepare(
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
            stmt.query_map(params![since, fetch_limit], |r| r.get::<_, i64>(0))
                .map_err(|e| StoreError::Internal(format!("读取增量游标失败: {e}")))?
                .flatten()
                .collect()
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
                .prepare(
                    "SELECT model, unit_sn, created_at, updated_at, deleted_at,
                            uploaded_by_user_id, uploaded_by_username
                     FROM units
                     WHERE server_seq > ?1 AND server_seq <= ?2
                     ORDER BY server_seq ASC",
                )
                .map_err(|e| StoreError::Internal(format!("拉取设备编号失败: {e}")))?;
            stmt.query_map(params![since, next_seq], |r| {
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
            .map_err(|e| StoreError::Internal(format!("遍历设备编号失败: {e}")))?
            .flatten()
            .collect()
        };

        let model_docs: Vec<RemoteModelDoc> = {
            let mut stmt = conn
                .prepare(
                    "SELECT doc_uuid, model_name, file_name, sha256, bytes, blob_created_at,
                            cloud_key, added_at, updated_at, deleted_at,
                            uploaded_by_user_id, uploaded_by_username
                     FROM model_docs
                     WHERE server_seq > ?1 AND server_seq <= ?2
                     ORDER BY server_seq ASC",
                )
                .map_err(|e| StoreError::Internal(format!("拉取资料元数据失败: {e}")))?;
            stmt.query_map(params![since, next_seq], |r| {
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
            .map_err(|e| StoreError::Internal(format!("遍历资料元数据失败: {e}")))?
            .flatten()
            .collect()
        };

        let mut sessions: Vec<RemoteSession> = {
            let mut stmt = conn
                .prepare(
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
            stmt.query_map(params![since, next_seq], |r| {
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
            .map_err(|e| StoreError::Internal(format!("遍历会话元数据失败: {e}")))?
            .flatten()
            .collect()
        };

        for sess in &mut sessions {
            let mut e_stmt = conn
                .prepare(
                    "SELECT seq, recorded_at, time_s, level, source, message
                     FROM session_events WHERE session_uuid = ?1 ORDER BY seq ASC",
                )
                .map_err(|e| StoreError::Internal(format!("读取会话事件失败: {e}")))?;
            sess.events = e_stmt
                .query_map([&sess.session_uuid], |r| {
                    Ok(RemoteEvent {
                        seq: r.get(0)?,
                        recorded_at: r.get(1)?,
                        time_s: r.get(2)?,
                        level: r.get(3)?,
                        source: r.get(4)?,
                        message: r.get(5)?,
                    })
                })
                .map_err(|e| StoreError::Internal(format!("遍历会话事件失败: {e}")))?
                .flatten()
                .collect();

            let mut s_stmt = conn
                .prepare(
                    "SELECT seq, recorded_at, action, source, entries_json
                     FROM session_snapshots WHERE session_uuid = ?1 ORDER BY seq ASC",
                )
                .map_err(|e| StoreError::Internal(format!("读取参数快照失败: {e}")))?;
            sess.snapshots = s_stmt
                .query_map([&sess.session_uuid], |r| {
                    Ok(RemoteSnapshot {
                        seq: r.get(0)?,
                        recorded_at: r.get(1)?,
                        action: r.get(2)?,
                        source: r.get(3)?,
                        entries_json: r.get(4)?,
                    })
                })
                .map_err(|e| StoreError::Internal(format!("遍历参数快照失败: {e}")))?
                .flatten()
                .collect();

            let mut r_stmt = conn
                .prepare(
                    "SELECT seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json
                     FROM session_runs WHERE session_uuid = ?1 ORDER BY seq ASC",
                )
                .map_err(|e| StoreError::Internal(format!("读取校准记录失败: {e}")))?;
            sess.runs = r_stmt
                .query_map([&sess.session_uuid], |r| {
                    Ok(RemoteRun {
                        seq: r.get(0)?,
                        recorded_at: r.get(1)?,
                        workflow: r.get(2)?,
                        variant: r.get(3)?,
                        first_row: r.get(4)?,
                        end_row: r.get(5)?,
                        friction_json: r.get(6)?,
                        curve_json: r.get(7)?,
                    })
                })
                .map_err(|e| StoreError::Internal(format!("遍历校准记录失败: {e}")))?
                .flatten()
                .collect();
        }

        Ok(SyncPullResponse {
            units,
            model_docs,
            sessions,
            next_seq,
            has_more,
        })
    }
}
