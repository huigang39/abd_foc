use crate::{
    auth::{TOKEN_TTL_MS, generate_token, now_ms, verify_password},
    store::StoreError,
};
use deadpool_postgres::{Config, Pool, Runtime};
use rt_shared::cloud_sync::{
    AuthResponse, AuthUser, RemoteEvent, RemoteModelDoc, RemoteRun, RemoteSession, RemoteSnapshot,
    RemoteUnit, SyncPullResponse, SyncPushRequest, SyncPushResponse, UserSummary,
};
use std::collections::{HashMap, HashSet};
use tokio_postgres::NoTls;

const SCHEMA_PG: &str = include_str!("schema_pg.sql");

pub struct PostgresStore {
    pool: Pool,
}

impl PostgresStore {
    pub async fn connect(database_url: &str) -> Result<Self, StoreError> {
        let mut cfg = Config::new();
        cfg.url = Some(database_url.to_owned());
        let pool = cfg
            .create_pool(Some(Runtime::Tokio1), NoTls)
            .map_err(|e| StoreError::Internal(format!("创建 PostgreSQL 连接池失败: {e}")))?;
        let client = pool
            .get()
            .await
            .map_err(|e| StoreError::Internal(format!("连接 PostgreSQL 失败: {e}")))?;
        client
            .batch_execute(SCHEMA_PG)
            .await
            .map_err(|e| StoreError::Internal(format!("初始化 PostgreSQL 表结构失败: {e}")))?;
        Ok(Self { pool })
    }

    async fn client(&self) -> Result<deadpool_postgres::Client, StoreError> {
        self.pool
            .get()
            .await
            .map_err(|e| StoreError::Internal(format!("获取数据库连接失败: {e}")))
    }

    pub async fn register_user(
        &self,
        username: &str,
        display_name: &str,
        password_hash: &str,
        machine_id: &str,
        machine_name: &str,
    ) -> Result<AuthResponse, StoreError> {
        let mut client = self.client().await?;
        let tx = client
            .transaction()
            .await
            .map_err(|e| StoreError::Internal(format!("开启注册事务失败: {e}")))?;
        let exists = tx
            .query_opt("SELECT 1 FROM users WHERE username = $1", &[&username])
            .await
            .map_err(|e| StoreError::Internal(format!("检查用户名失败: {e}")))?;
        if exists.is_some() {
            return Err(StoreError::Conflict(format!("用户名 {username} 已存在")));
        }
        let user_count: i64 = tx
            .query_one("SELECT COUNT(*) FROM users", &[])
            .await
            .map_err(|e| StoreError::Internal(format!("统计用户数量失败: {e}")))?
            .get(0);
        let role = if user_count == 0 { "admin" } else { "member" };
        let user_id = uuid::Uuid::now_v7().to_string();
        let now = now_ms();
        tx.execute(
            "INSERT INTO users(user_id, username, display_name, password_hash, role, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &user_id,
                &username,
                &display_name,
                &password_hash,
                &role,
                &now,
            ],
        )
        .await
        .map_err(|e| StoreError::Internal(format!("写入用户失败: {e}")))?;

        let (token, token_hash) = generate_token().map_err(StoreError::Internal)?;
        let expires_at = now + TOKEN_TTL_MS;
        tx.execute(
            "INSERT INTO auth_tokens(token_hash, user_id, machine_id, machine_name, created_at, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
            &[&token_hash, &user_id, &machine_id, &machine_name, &now, &expires_at],
        )
        .await
        .map_err(|e| StoreError::Internal(format!("写入登录令牌失败: {e}")))?;

        tx.commit()
            .await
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

    pub async fn login_user(
        &self,
        username: &str,
        password: &str,
        machine_id: &str,
        machine_name: &str,
    ) -> Result<AuthResponse, StoreError> {
        let client = self.client().await?;
        let row = client
            .query_opt(
                "SELECT user_id, username, display_name, password_hash, role, created_at, disabled_at
                 FROM users WHERE username = $1",
                &[&username],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("查询用户失败: {e}")))?
            .ok_or_else(|| StoreError::Unauthorized("用户名或密码错误".into()))?;
        let disabled_at: Option<i64> = row.get(6);
        if disabled_at.is_some() {
            return Err(StoreError::Forbidden("该账户已被停用".into()));
        }
        let stored_hash: String = row.get(3);
        if !verify_password(password, &stored_hash) {
            return Err(StoreError::Unauthorized("用户名或密码错误".into()));
        }
        let user = AuthUser {
            user_id: row.get(0),
            username: row.get(1),
            display_name: row.get(2),
            role: row.get(4),
            created_at: row.get(5),
        };
        let (token, token_hash) = generate_token().map_err(StoreError::Internal)?;
        let now = now_ms();
        let expires_at = now + TOKEN_TTL_MS;
        client
            .execute(
                "INSERT INTO auth_tokens(token_hash, user_id, machine_id, machine_name, created_at, expires_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &token_hash,
                    &user.user_id,
                    &machine_id,
                    &machine_name,
                    &now,
                    &expires_at,
                ],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("写入登录令牌失败: {e}")))?;
        Ok(AuthResponse {
            token,
            expires_at,
            user,
        })
    }

    pub async fn authenticate_token(&self, token_hash: &str) -> Result<AuthUser, StoreError> {
        let client = self.client().await?;
        let now = now_ms();
        let row = client
            .query_opt(
                "SELECT u.user_id, u.username, u.display_name, u.role, u.created_at
                 FROM auth_tokens t
                 JOIN users u ON u.user_id = t.user_id
                 WHERE t.token_hash = $1
                   AND t.revoked_at IS NULL
                   AND t.expires_at > $2
                   AND u.disabled_at IS NULL",
                &[&token_hash, &now],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("校验登录令牌失败: {e}")))?
            .ok_or_else(|| StoreError::Unauthorized("登录令牌无效或已过期".into()))?;
        Ok(AuthUser {
            user_id: row.get(0),
            username: row.get(1),
            display_name: row.get(2),
            role: row.get(3),
            created_at: row.get(4),
        })
    }

    pub async fn revoke_token(&self, token_hash: &str) -> Result<(), StoreError> {
        let client = self.client().await?;
        let now = now_ms();
        client
            .execute(
                "UPDATE auth_tokens SET revoked_at = $1 WHERE token_hash = $2",
                &[&now, &token_hash],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("注销令牌失败: {e}")))?;
        Ok(())
    }

    pub async fn list_users(&self) -> Result<Vec<UserSummary>, StoreError> {
        let client = self.client().await?;
        let rows = client
            .query(
                "SELECT u.user_id, u.username, u.display_name, u.role, u.created_at,
                        (SELECT COUNT(*) FROM sessions s WHERE s.uploaded_by_user_id = u.user_id AND s.deleted_at IS NULL),
                        (SELECT COUNT(*) FROM model_docs d WHERE d.uploaded_by_user_id = u.user_id AND d.deleted_at IS NULL),
                        (SELECT COUNT(*) FROM doc_blobs b WHERE b.uploaded_by_user_id = u.user_id)
                 FROM users u
                 ORDER BY u.created_at ASC",
                &[],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("查询用户统计失败: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| UserSummary {
                user_id: r.get(0),
                username: r.get(1),
                display_name: r.get(2),
                role: r.get(3),
                created_at: r.get(4),
                uploaded_sessions: r.get(5),
                uploaded_docs: r.get(6),
                uploaded_blobs: r.get(7),
            })
            .collect())
    }

    pub async fn missing_blobs(&self, sha256s: &[String]) -> Result<Vec<String>, StoreError> {
        if sha256s.is_empty() {
            return Ok(Vec::new());
        }
        let client = self.client().await?;
        let rows = client
            .query(
                "SELECT sha256 FROM doc_blobs WHERE sha256 = ANY($1)",
                &[&sha256s],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("检查云端资料去重失败: {e}")))?;
        let existing: HashSet<String> = rows.into_iter().map(|r| r.get::<_, String>(0)).collect();
        Ok(sha256s
            .iter()
            .filter(|s| !existing.contains(*s))
            .cloned()
            .collect())
    }

    pub async fn record_blob(
        &self,
        sha256: &str,
        bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        let client = self.client().await?;
        let now = now_ms();
        client
            .execute(
                "INSERT INTO doc_blobs(sha256, bytes, created_at, cloud_key, uploaded_by_user_id, uploaded_by_username)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (sha256) DO NOTHING",
                &[
                    &sha256,
                    &bytes,
                    &now,
                    &cloud_key,
                    &user.user_id,
                    &user.username,
                ],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("记录资料元数据失败: {e}")))?;
        Ok(())
    }

    pub async fn blob_cloud_key(&self, sha256: &str) -> Result<Option<String>, StoreError> {
        let client = self.client().await?;
        let row = client
            .query_opt(
                "SELECT cloud_key FROM doc_blobs WHERE sha256 = $1",
                &[&sha256],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("查询资料对象路径失败: {e}")))?;
        Ok(row.map(|r| r.get(0)))
    }

    pub async fn mark_session_blocks_ready(
        &self,
        session_uuid: &str,
        blocks_total: i64,
        blocks_bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        let mut client = self.client().await?;
        let tx = client
            .transaction()
            .await
            .map_err(|e| StoreError::Internal(format!("开启波形登记事务失败: {e}")))?;
        let now = now_ms();
        tx.execute(
            "INSERT INTO session_blocks_staging(
                session_uuid, blocks_total, blocks_bytes, cloud_key,
                uploaded_by_user_id, uploaded_by_username, uploaded_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (session_uuid) DO UPDATE
             SET blocks_total = EXCLUDED.blocks_total,
                 blocks_bytes = EXCLUDED.blocks_bytes,
                 cloud_key = EXCLUDED.cloud_key,
                 uploaded_at = EXCLUDED.uploaded_at",
            &[
                &session_uuid,
                &blocks_total,
                &blocks_bytes,
                &cloud_key,
                &user.user_id,
                &user.username,
                &now,
            ],
        )
        .await
        .map_err(|e| StoreError::Internal(format!("暂存波形包状态失败: {e}")))?;
        tx.execute(
            "UPDATE sessions
             SET blocks_total = GREATEST(blocks_total, $2),
                 blocks_bytes = GREATEST(blocks_bytes, $3),
                 blocks_remote_ready = TRUE,
                 blocks_cloud_key = $4,
                 server_seq = nextval('sync_seq')
             WHERE session_uuid = $1",
            &[&session_uuid, &blocks_total, &blocks_bytes, &cloud_key],
        )
        .await
        .map_err(|e| StoreError::Internal(format!("更新会话波形云端状态失败: {e}")))?;
        tx.commit()
            .await
            .map_err(|e| StoreError::Internal(format!("提交波形登记事务失败: {e}")))?;
        Ok(())
    }

    pub async fn session_blocks_key(
        &self,
        session_uuid: &str,
    ) -> Result<Option<String>, StoreError> {
        let client = self.client().await?;
        if let Some(row) = client
            .query_opt(
                "SELECT blocks_cloud_key FROM sessions WHERE session_uuid = $1 AND blocks_cloud_key IS NOT NULL",
                &[&session_uuid],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("查询会话波形对象路径失败: {e}")))?
        {
            return Ok(row.get(0));
        }
        let staged = client
            .query_opt(
                "SELECT cloud_key FROM session_blocks_staging WHERE session_uuid = $1",
                &[&session_uuid],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("查询暂存波形对象路径失败: {e}")))?;
        Ok(staged.map(|r| r.get(0)))
    }

    pub async fn push_sync(
        &self,
        req: &SyncPushRequest,
        user: &AuthUser,
    ) -> Result<SyncPushResponse, StoreError> {
        let mut client = self.client().await?;
        let tx = client
            .transaction()
            .await
            .map_err(|e| StoreError::Internal(format!("开启同步写入事务失败: {e}")))?;
        let mut max_seq: i64 = tx
            .query_one("SELECT last_value FROM sync_seq", &[])
            .await
            .map(|r| r.get::<_, i64>(0))
            .unwrap_or(0);

        for u in &req.units {
            let seq: i64 = tx
                .query_one("SELECT nextval('sync_seq')", &[])
                .await
                .map_err(|e| StoreError::Internal(format!("分配同步序号失败: {e}")))?
                .get(0);
            max_seq = max_seq.max(seq);
            tx.execute(
                "INSERT INTO units(
                    model, unit_sn, created_at, updated_at, deleted_at,
                    uploaded_by_user_id, uploaded_by_username, server_seq
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (model, unit_sn) DO UPDATE
                 SET updated_at = CASE WHEN EXCLUDED.updated_at >= units.updated_at THEN EXCLUDED.updated_at ELSE units.updated_at END,
                     deleted_at = CASE WHEN EXCLUDED.updated_at >= units.updated_at THEN EXCLUDED.deleted_at ELSE units.deleted_at END,
                     server_seq = CASE WHEN EXCLUDED.updated_at >= units.updated_at THEN EXCLUDED.server_seq ELSE units.server_seq END",
                &[
                    &u.model,
                    &u.unit_sn,
                    &u.created_at,
                    &u.updated_at,
                    &u.deleted_at,
                    &user.user_id,
                    &user.username,
                    &seq,
                ],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("写入设备编号失败: {e}")))?;
        }

        for d in &req.model_docs {
            let seq: i64 = tx
                .query_one("SELECT nextval('sync_seq')", &[])
                .await
                .map_err(|e| StoreError::Internal(format!("分配资料同步序号失败: {e}")))?
                .get(0);
            max_seq = max_seq.max(seq);
            let cloud_key = d
                .cloud_key
                .clone()
                .unwrap_or_else(|| format!("blobs/{}", d.sha256));
            tx.execute(
                "INSERT INTO model_docs(
                    doc_uuid, model_name, file_name, sha256, bytes, blob_created_at,
                    cloud_key, added_at, updated_at, deleted_at,
                    uploaded_by_user_id, uploaded_by_username, server_seq
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
                 ON CONFLICT (doc_uuid) DO UPDATE
                 SET model_name = CASE WHEN EXCLUDED.updated_at >= model_docs.updated_at THEN EXCLUDED.model_name ELSE model_docs.model_name END,
                     file_name = CASE WHEN EXCLUDED.updated_at >= model_docs.updated_at THEN EXCLUDED.file_name ELSE model_docs.file_name END,
                     sha256 = CASE WHEN EXCLUDED.updated_at >= model_docs.updated_at THEN EXCLUDED.sha256 ELSE model_docs.sha256 END,
                     cloud_key = COALESCE(EXCLUDED.cloud_key, model_docs.cloud_key),
                     updated_at = CASE WHEN EXCLUDED.updated_at >= model_docs.updated_at THEN EXCLUDED.updated_at ELSE model_docs.updated_at END,
                     deleted_at = CASE WHEN EXCLUDED.updated_at >= model_docs.updated_at THEN EXCLUDED.deleted_at ELSE model_docs.deleted_at END,
                     server_seq = CASE WHEN EXCLUDED.updated_at >= model_docs.updated_at THEN EXCLUDED.server_seq ELSE model_docs.server_seq END",
                &[
                    &d.doc_uuid,
                    &d.model_name,
                    &d.file_name,
                    &d.sha256,
                    &d.bytes,
                    &d.blob_created_at,
                    &cloud_key,
                    &d.added_at,
                    &d.updated_at,
                    &d.deleted_at,
                    &user.user_id,
                    &user.username,
                    &seq,
                ],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("写入资料元数据失败: {e}")))?;
        }

        for s in &req.sessions {
            let seq: i64 = tx
                .query_one("SELECT nextval('sync_seq')", &[])
                .await
                .map_err(|e| StoreError::Internal(format!("分配会话同步序号失败: {e}")))?
                .get(0);
            max_seq = max_seq.max(seq);
            let staged = tx
                .query_opt(
                    "SELECT blocks_total, blocks_bytes, cloud_key FROM session_blocks_staging WHERE session_uuid = $1",
                    &[&s.session_uuid],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("查询暂存波形信息失败: {e}")))?;
            let (blocks_total, blocks_bytes, blocks_remote_ready, blocks_cloud_key) =
                if let Some(row) = staged {
                    (
                        s.blocks_total.max(row.get::<_, i64>(0)),
                        s.blocks_bytes.max(row.get::<_, i64>(1)),
                        true,
                        Some(row.get::<_, String>(2)),
                    )
                } else {
                    (
                        s.blocks_total,
                        s.blocks_bytes,
                        s.blocks_remote_ready,
                        s.blocks_cloud_key.clone(),
                    )
                };
            let origin = if s.origin_machine.is_empty() {
                req.machine_id.as_str()
            } else {
                s.origin_machine.as_str()
            };
            tx.execute(
                "INSERT INTO sessions(
                    session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                    started_at, connected_at, ended_at, samples, recording_error,
                    updated_at, deleted_at, blocks_total, blocks_bytes,
                    blocks_remote_ready, blocks_cloud_key,
                    uploaded_by_user_id, uploaded_by_username, server_seq
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21)
                 ON CONFLICT (session_uuid) DO UPDATE
                 SET ended_at = COALESCE(EXCLUDED.ended_at, sessions.ended_at),
                     samples = GREATEST(sessions.samples, EXCLUDED.samples),
                     recording_error = COALESCE(EXCLUDED.recording_error, sessions.recording_error),
                     updated_at = GREATEST(sessions.updated_at, EXCLUDED.updated_at),
                     deleted_at = CASE WHEN EXCLUDED.updated_at >= sessions.updated_at THEN EXCLUDED.deleted_at ELSE sessions.deleted_at END,
                     blocks_total = GREATEST(sessions.blocks_total, EXCLUDED.blocks_total),
                     blocks_bytes = GREATEST(sessions.blocks_bytes, EXCLUDED.blocks_bytes),
                     blocks_remote_ready = sessions.blocks_remote_ready OR EXCLUDED.blocks_remote_ready,
                     blocks_cloud_key = COALESCE(EXCLUDED.blocks_cloud_key, sessions.blocks_cloud_key),
                     server_seq = EXCLUDED.server_seq",
                &[
                    &s.session_uuid,
                    &origin,
                    &s.model,
                    &s.unit_sn,
                    &s.sn,
                    &s.project,
                    &s.transport,
                    &s.started_at,
                    &s.connected_at,
                    &s.ended_at,
                    &s.samples,
                    &s.recording_error,
                    &s.updated_at,
                    &s.deleted_at,
                    &blocks_total,
                    &blocks_bytes,
                    &blocks_remote_ready,
                    &blocks_cloud_key,
                    &user.user_id,
                    &user.username,
                    &seq,
                ],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("写入会话元数据失败: {e}")))?;

            for ev in &s.events {
                tx.execute(
                    "INSERT INTO session_events(session_uuid, seq, recorded_at, time_s, level, source, message)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)
                     ON CONFLICT (session_uuid, seq) DO NOTHING",
                    &[
                        &s.session_uuid,
                        &ev.seq,
                        &ev.recorded_at,
                        &ev.time_s,
                        &ev.level,
                        &ev.source,
                        &ev.message,
                    ],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("写入会话事件失败: {e}")))?;
            }
            for snap in &s.snapshots {
                tx.execute(
                    "INSERT INTO session_snapshots(session_uuid, seq, recorded_at, action, source, entries_json)
                     VALUES ($1, $2, $3, $4, $5, $6)
                     ON CONFLICT (session_uuid, seq) DO NOTHING",
                    &[
                        &s.session_uuid,
                        &snap.seq,
                        &snap.recorded_at,
                        &snap.action,
                        &snap.source,
                        &snap.entries_json,
                    ],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("写入参数快照失败: {e}")))?;
            }
            for run in &s.runs {
                tx.execute(
                    "INSERT INTO session_runs(session_uuid, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                     ON CONFLICT (session_uuid, seq) DO NOTHING",
                    &[
                        &s.session_uuid,
                        &run.seq,
                        &run.recorded_at,
                        &run.workflow,
                        &run.variant,
                        &run.first_row,
                        &run.end_row,
                        &run.friction_json,
                        &run.curve_json,
                    ],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("写入校准记录失败: {e}")))?;
            }
        }

        tx.commit()
            .await
            .map_err(|e| StoreError::Internal(format!("提交同步事务失败: {e}")))?;

        Ok(SyncPushResponse {
            server_seq: max_seq,
            accepted_units: req.units.len(),
            accepted_docs: req.model_docs.len(),
            accepted_sessions: req.sessions.len(),
            uploaded_by_user_id: Some(user.user_id.clone()),
            uploaded_by_username: Some(user.username.clone()),
        })
    }

    pub async fn pull_sync(
        &self,
        since: i64,
        limit: usize,
    ) -> Result<SyncPullResponse, StoreError> {
        let client = self.client().await?;
        let page_limit = limit.clamp(1, 200) as i64;
        let fetch_limit = page_limit + 1;

        let seq_rows = client
            .query(
                "SELECT server_seq FROM (
                    SELECT server_seq FROM units WHERE server_seq > $1
                    UNION ALL
                    SELECT server_seq FROM model_docs WHERE server_seq > $1
                    UNION ALL
                    SELECT server_seq FROM sessions WHERE server_seq > $1
                 ) AS all_changes
                 ORDER BY server_seq ASC
                 LIMIT $2",
                &[&since, &fetch_limit],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("查询增量游标失败: {e}")))?;

        if seq_rows.is_empty() {
            return Ok(SyncPullResponse {
                units: Vec::new(),
                model_docs: Vec::new(),
                sessions: Vec::new(),
                next_seq: since,
                has_more: false,
            });
        }

        let has_more = seq_rows.len() as i64 > page_limit;
        let cutoff_idx = if has_more {
            (page_limit - 1) as usize
        } else {
            seq_rows.len() - 1
        };
        let next_seq: i64 = seq_rows[cutoff_idx].get(0);

        let unit_rows = client
            .query(
                "SELECT model, unit_sn, created_at, updated_at, deleted_at,
                        uploaded_by_user_id, uploaded_by_username
                 FROM units
                 WHERE server_seq > $1 AND server_seq <= $2
                 ORDER BY server_seq ASC",
                &[&since, &next_seq],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("拉取设备编号失败: {e}")))?;
        let units: Vec<RemoteUnit> = unit_rows
            .into_iter()
            .map(|r| RemoteUnit {
                model: r.get(0),
                unit_sn: r.get(1),
                created_at: r.get(2),
                updated_at: r.get(3),
                deleted_at: r.get(4),
                uploaded_by_user_id: Some(r.get(5)),
                uploaded_by_username: Some(r.get(6)),
            })
            .collect();

        let doc_rows = client
            .query(
                "SELECT doc_uuid, model_name, file_name, sha256, bytes, blob_created_at,
                        cloud_key, added_at, updated_at, deleted_at,
                        uploaded_by_user_id, uploaded_by_username
                 FROM model_docs
                 WHERE server_seq > $1 AND server_seq <= $2
                 ORDER BY server_seq ASC",
                &[&since, &next_seq],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("拉取资料元数据失败: {e}")))?;
        let model_docs: Vec<RemoteModelDoc> = doc_rows
            .into_iter()
            .map(|r| RemoteModelDoc {
                doc_uuid: r.get(0),
                model_name: r.get(1),
                file_name: r.get(2),
                sha256: r.get(3),
                bytes: r.get(4),
                blob_created_at: r.get(5),
                cloud_key: r.get(6),
                added_at: r.get(7),
                updated_at: r.get(8),
                deleted_at: r.get(9),
                uploaded_by_user_id: Some(r.get(10)),
                uploaded_by_username: Some(r.get(11)),
            })
            .collect();

        let sess_rows = client
            .query(
                "SELECT session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                        started_at, connected_at, ended_at, samples, recording_error,
                        updated_at, deleted_at, blocks_total, blocks_bytes,
                        blocks_remote_ready, blocks_cloud_key,
                        uploaded_by_user_id, uploaded_by_username
                 FROM sessions
                 WHERE server_seq > $1 AND server_seq <= $2
                 ORDER BY server_seq ASC",
                &[&since, &next_seq],
            )
            .await
            .map_err(|e| StoreError::Internal(format!("拉取会话元数据失败: {e}")))?;

        let mut sessions: Vec<RemoteSession> = sess_rows
            .into_iter()
            .map(|r| RemoteSession {
                session_uuid: r.get(0),
                origin_machine: r.get(1),
                model: r.get(2),
                unit_sn: r.get(3),
                sn: r.get(4),
                project: r.get(5),
                transport: r.get(6),
                started_at: r.get(7),
                connected_at: r.get(8),
                ended_at: r.get(9),
                samples: r.get(10),
                recording_error: r.get(11),
                updated_at: r.get(12),
                deleted_at: r.get(13),
                blocks_total: r.get(14),
                blocks_bytes: r.get(15),
                blocks_remote_ready: r.get(16),
                blocks_cloud_key: r.get(17),
                uploaded_by_user_id: Some(r.get(18)),
                uploaded_by_username: Some(r.get(19)),
                events: Vec::new(),
                snapshots: Vec::new(),
                runs: Vec::new(),
            })
            .collect();

        if !sessions.is_empty() {
            let uuids: Vec<String> = sessions.iter().map(|s| s.session_uuid.clone()).collect();
            let mut ev_map: HashMap<String, Vec<RemoteEvent>> = HashMap::new();
            for r in client
                .query(
                    "SELECT session_uuid, seq, recorded_at, time_s, level, source, message
                     FROM session_events WHERE session_uuid = ANY($1) ORDER BY seq ASC",
                    &[&uuids],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("拉取会话事件失败: {e}")))?
            {
                let su: String = r.get(0);
                ev_map.entry(su).or_default().push(RemoteEvent {
                    seq: r.get(1),
                    recorded_at: r.get(2),
                    time_s: r.get(3),
                    level: r.get(4),
                    source: r.get(5),
                    message: r.get(6),
                });
            }
            let mut snap_map: HashMap<String, Vec<RemoteSnapshot>> = HashMap::new();
            for r in client
                .query(
                    "SELECT session_uuid, seq, recorded_at, action, source, entries_json
                     FROM session_snapshots WHERE session_uuid = ANY($1) ORDER BY seq ASC",
                    &[&uuids],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("拉取参数快照失败: {e}")))?
            {
                let su: String = r.get(0);
                snap_map.entry(su).or_default().push(RemoteSnapshot {
                    seq: r.get(1),
                    recorded_at: r.get(2),
                    action: r.get(3),
                    source: r.get(4),
                    entries_json: r.get(5),
                });
            }
            let mut run_map: HashMap<String, Vec<RemoteRun>> = HashMap::new();
            for r in client
                .query(
                    "SELECT session_uuid, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json
                     FROM session_runs WHERE session_uuid = ANY($1) ORDER BY seq ASC",
                    &[&uuids],
                )
                .await
                .map_err(|e| StoreError::Internal(format!("拉取校准记录失败: {e}")))?
            {
                let su: String = r.get(0);
                run_map.entry(su).or_default().push(RemoteRun {
                    seq: r.get(1),
                    recorded_at: r.get(2),
                    workflow: r.get(3),
                    variant: r.get(4),
                    first_row: r.get(5),
                    end_row: r.get(6),
                    friction_json: r.get(7),
                    curve_json: r.get(8),
                });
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
    }
}
