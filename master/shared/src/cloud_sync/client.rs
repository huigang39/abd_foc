use super::{
    config::{clear_auth_session, load_config, save_auth_session},
    protocol::{
        AuthResponse, AuthUser, BlobUploadResponse, CollabDeleteResponse, CollabPublishRequest,
        CollabSessionEntry, CollabSessionsListResponse, HealthResponse, LoginRequest,
        MissingBlobsRequest, MissingBlobsResponse, RegisterRequest, RemoteEvent, RemoteModelDoc,
        RemoteRun, RemoteSession, RemoteSnapshot, RemoteUnit, SessionBlocksUploadResponse,
        SyncConfig, SyncPullResponse, SyncPushRequest, SyncPushResponse, SyncReport,
        UsersListResponse, normalize_collab_short_code,
    },
    rtblk::{BlockBundleEntry, BlockBundleHeader, MAGIC, read_bundle_header},
    schema::{get_state, machine_id, now_ms, open_rw, set_state},
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, Instant},
};

const BLOB_BATCH_SIZE: usize = 200;
const SESSION_PUSH_BATCH: usize = 20;
const PULL_PAGE_LIMIT: usize = 50;

#[allow(deprecated)]
pub fn ensure_tls_provider() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn build_agent(timeout_secs: u64) -> ureq::Agent {
    ensure_tls_provider();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .build();
    ureq::Agent::new_with_config(config)
}

fn require_url(config: &SyncConfig) -> Result<String, String> {
    let base = config.normalized_url();
    if base.is_empty() {
        return Err("尚未配置云端同步服务地址".into());
    }
    Ok(base)
}

fn require_auth(config: &SyncConfig) -> Result<String, String> {
    let tok = config.auth_token.trim();
    if tok.is_empty() {
        return Err("请先登录云端账户".into());
    }
    Ok(format!("Bearer {tok}"))
}

fn format_http_error(action: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(401) => format!("{action}失败: 登录状态无效或已过期, 请重新登录"),
        ureq::Error::StatusCode(403) => format!("{action}失败: 权限不足或邀请码错误"),
        ureq::Error::StatusCode(409) => format!("{action}失败: 用户名已存在或数据冲突"),
        other => format!("{action}失败: {other}"),
    }
}

fn local_machine_name() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn check_health(server_url: &str) -> Result<HealthResponse, String> {
    let base = server_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("云端服务地址不能为空".into());
    }
    let agent = build_agent(15);
    let mut resp = agent
        .get(&format!("{base}/api/v1/health"))
        .call()
        .map_err(|e| format_http_error("连接云端服务", e))?;
    resp.body_mut()
        .read_json::<HealthResponse>()
        .map_err(|e| format!("解析云端健康状态失败: {e}"))
}

pub fn register_account(
    db_path: &Path,
    server_url: &str,
    username: &str,
    password: &str,
    display_name: Option<&str>,
    invite_code: Option<&str>,
    auto_sync: bool,
) -> Result<SyncConfig, String> {
    let base = server_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("云端地址须以 http:// 或 https:// 开头".into());
    }
    let conn = open_rw(db_path)?;
    let mid = machine_id(&conn)?;
    drop(conn);
    let agent = build_agent(30);
    let mut resp = agent
        .post(&format!("{base}/api/v1/auth/register"))
        .send_json(&RegisterRequest {
            username: username.trim().to_owned(),
            password: password.to_owned(),
            display_name: display_name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            invite_code: invite_code
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            machine_id: mid,
            machine_name: local_machine_name(),
        })
        .map_err(|e| format_http_error("注册云端账户", e))?;
    let auth = resp
        .body_mut()
        .read_json::<AuthResponse>()
        .map_err(|e| format!("解析注册响应失败: {e}"))?;
    save_auth_session(db_path, base, &auth, auto_sync)
}

pub fn login_account(
    db_path: &Path,
    server_url: &str,
    username: &str,
    password: &str,
    auto_sync: bool,
) -> Result<SyncConfig, String> {
    let base = server_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("云端地址须以 http:// 或 https:// 开头".into());
    }
    let conn = open_rw(db_path)?;
    let mid = machine_id(&conn)?;
    drop(conn);
    let agent = build_agent(30);
    let mut resp = agent
        .post(&format!("{base}/api/v1/auth/login"))
        .send_json(&LoginRequest {
            username: username.trim().to_owned(),
            password: password.to_owned(),
            machine_id: mid,
            machine_name: local_machine_name(),
        })
        .map_err(|e| format_http_error("登录云端账户", e))?;
    let auth = resp
        .body_mut()
        .read_json::<AuthResponse>()
        .map_err(|e| format!("解析登录响应失败: {e}"))?;
    save_auth_session(db_path, base, &auth, auto_sync)
}

pub fn logout_account(db_path: &Path) -> Result<SyncConfig, String> {
    if let Ok(cfg) = load_config(db_path)
        && cfg.is_logged_in()
    {
        let base = cfg.normalized_url();
        let auth = format!("Bearer {}", cfg.auth_token.trim());
        let agent = build_agent(10);
        let _ = agent
            .post(&format!("{base}/api/v1/auth/logout"))
            .header("Authorization", &auth)
            .send_empty();
    }
    clear_auth_session(db_path)
}

pub fn fetch_me(config: &SyncConfig) -> Result<AuthUser, String> {
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(15);
    let mut resp = agent
        .get(&format!("{base}/api/v1/auth/me"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format_http_error("获取当前账户信息", e))?;
    resp.body_mut()
        .read_json::<AuthUser>()
        .map_err(|e| format!("解析当前账户信息失败: {e}"))
}

pub fn fetch_users(config: &SyncConfig) -> Result<UsersListResponse, String> {
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(30);
    let mut resp = agent
        .get(&format!("{base}/api/v1/users"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format_http_error("查询云端用户列表", e))?;
    resp.body_mut()
        .read_json::<UsersListResponse>()
        .map_err(|e| format!("解析云端用户列表失败: {e}"))
}

fn pack_session_to_tempfile(
    conn: &Connection,
    session_id: i64,
    session_uuid: &str,
) -> Result<(tempfile::NamedTempFile, usize, i64), String> {
    conn.execute_batch("SAVEPOINT rt_pack_session;")
        .map_err(|e| format!("开启波形打包读快照失败: {e}"))?;
    let result = (|| {
        let mut layout_map: HashMap<i64, usize> = HashMap::new();
        let mut layouts: Vec<String> = Vec::new();
        let mut entries: Vec<BlockBundleEntry> = Vec::new();
        let mut total_payload_bytes: i64 = 0;

        let mut stmt = conn
            .prepare(
                "SELECT b.first_row, b.nrows, b.start_s, b.end_s, b.layout_id, l.channels_json, b.codec, b.payload_bytes
                 FROM blocks b
                 JOIN layouts l ON l.id = b.layout_id
                 WHERE b.session_id = ?1
                 ORDER BY b.first_row ASC",
            )
            .map_err(|e| format!("查询波形块元数据失败: {e}"))?;
        let rows = stmt
            .query_map([session_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<f64>>(2)?,
                    r.get::<_, Option<f64>>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            })
            .map_err(|e| format!("遍历波形块元数据失败: {e}"))?;
        for item in rows {
            let (first_row, nrows, start_s, end_s, layout_id, channels_json, codec, payload_bytes) =
                item.map_err(|e| format!("读取波形块元数据行失败: {e}"))?;
            let layout_idx = match layout_map.get(&layout_id).copied() {
                Some(idx) => idx,
                None => {
                    let idx = layouts.len();
                    layouts.push(channels_json);
                    layout_map.insert(layout_id, idx);
                    idx
                }
            };
            let p_len = payload_bytes.max(0) as usize;
            total_payload_bytes += payload_bytes.max(0);
            entries.push(BlockBundleEntry {
                first_row,
                nrows,
                start_s,
                end_s,
                layout_idx,
                codec,
                payload_bytes: p_len,
            });
        }

        let header = BlockBundleHeader {
            session_uuid: session_uuid.to_owned(),
            layouts,
            blocks: entries,
        };
        let header_bytes =
            serde_json::to_vec(&header).map_err(|e| format!("序列化波形包头失败: {e}"))?;
        let header_len =
            u32::try_from(header_bytes.len()).map_err(|_| "波形包头超过最大长度".to_owned())?;

        let mut tmp =
            tempfile::NamedTempFile::new().map_err(|e| format!("创建临时波形包文件失败: {e}"))?;
        {
            let mut writer = BufWriter::new(tmp.as_file_mut());
            writer
                .write_all(MAGIC)
                .map_err(|e| format!("写入波形包魔数失败: {e}"))?;
            writer
                .write_all(&header_len.to_le_bytes())
                .map_err(|e| format!("写入波形包头长度失败: {e}"))?;
            writer
                .write_all(&header_bytes)
                .map_err(|e| format!("写入波形包头失败: {e}"))?;
            let mut payload_stmt = conn
                .prepare("SELECT payload FROM blocks WHERE session_id = ?1 ORDER BY first_row ASC")
                .map_err(|e| format!("查询波形块内容失败: {e}"))?;
            let mut payload_rows = payload_stmt
                .query([session_id])
                .map_err(|e| format!("读取波形块内容失败: {e}"))?;
            let mut idx = 0usize;
            while let Some(row) = payload_rows
                .next()
                .map_err(|e| format!("读取下一波形块失败: {e}"))?
            {
                let blob: Vec<u8> = row.get(0).map_err(|e| format!("解码波形块字节失败: {e}"))?;
                let expected = header.blocks.get(idx).map(|b| b.payload_bytes).unwrap_or(0);
                if blob.len() != expected {
                    return Err("波形块实际长度与索引长度不一致".into());
                }
                writer
                    .write_all(&blob)
                    .map_err(|e| format!("写入波形块字节失败: {e}"))?;
                idx += 1;
            }
            if idx != header.blocks.len() {
                return Err("波形块数量在打包期间发生变化".into());
            }
            writer
                .flush()
                .map_err(|e| format!("刷新临时波形包失败: {e}"))?;
        }
        tmp.as_file_mut()
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("重置临时波形包游标失败: {e}"))?;
        Ok((tmp, header.blocks.len(), total_payload_bytes))
    })();
    if result.is_err() {
        let _ = conn.execute_batch("ROLLBACK TO SAVEPOINT rt_pack_session;");
    }
    let _ = conn.execute_batch("RELEASE SAVEPOINT rt_pack_session;");
    result
}

fn push_doc_blobs(
    conn: &Connection,
    agent: &ureq::Agent,
    base: &str,
    auth: &str,
) -> Result<usize, String> {
    let mut stmt = conn
        .prepare("SELECT sha256 FROM doc_blobs WHERE synced_at IS NULL AND data IS NOT NULL")
        .map_err(|e| format!("查询待上传资料块失败: {e}"))?;
    let all_shas: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| format!("读取待上传资料块失败: {e}"))?
        .flatten()
        .collect();
    if all_shas.is_empty() {
        return Ok(0);
    }

    let mut uploaded = 0usize;
    for chunk in all_shas.chunks(BLOB_BATCH_SIZE) {
        let mut resp = agent
            .post(&format!("{base}/api/v1/blobs/missing"))
            .header("Authorization", auth)
            .send_json(&MissingBlobsRequest {
                sha256s: chunk.to_vec(),
            })
            .map_err(|e| format_http_error("检查云端资料去重", e))?;
        let missing = resp
            .body_mut()
            .read_json::<MissingBlobsResponse>()
            .map_err(|e| format!("解析云端缺失资料列表失败: {e}"))?
            .missing;

        for sha in &missing {
            let data: Option<Vec<u8>> = conn
                .query_row("SELECT data FROM doc_blobs WHERE sha256 = ?1", [sha], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(|e| format!("读取资料二进制失败: {e}"))?
                .flatten();
            let Some(bytes) = data else {
                continue;
            };
            let mut put_resp = agent
                .put(&format!("{base}/api/v1/blobs/{sha}"))
                .header("Authorization", auth)
                .header("Content-Type", "application/octet-stream")
                .send(&bytes[..])
                .map_err(|e| format_http_error("上传资料二进制", e))?;
            let info = put_resp
                .body_mut()
                .read_json::<BlobUploadResponse>()
                .map_err(|e| format!("解析资料上传响应失败: {e}"))?;
            let now = now_ms();
            conn.execute(
                "UPDATE doc_blobs
                 SET synced_at = ?1,
                     cloud_key = ?2,
                     uploaded_by_user_id = COALESCE(uploaded_by_user_id, ?3),
                     uploaded_by_username = COALESCE(uploaded_by_username, ?4)
                 WHERE sha256 = ?5",
                params![
                    now,
                    info.cloud_key,
                    info.uploaded_by_user_id,
                    info.uploaded_by_username,
                    sha
                ],
            )
            .map_err(|e| format!("更新资料同步状态失败: {e}"))?;
            uploaded += 1;
        }

        let now = now_ms();
        for sha in chunk {
            let default_key = format!("blobs/{sha}");
            conn.execute(
                "UPDATE doc_blobs
                 SET synced_at = COALESCE(synced_at, ?1),
                     cloud_key = COALESCE(cloud_key, ?2)
                 WHERE sha256 = ?3",
                params![now, default_key, sha],
            )
            .map_err(|e| format!("标记资料已秒传失败: {e}"))?;
        }
    }
    Ok(uploaded)
}

fn push_session_block_bundles(
    conn: &Connection,
    agent: &ureq::Agent,
    base: &str,
    auth: &str,
) -> Result<usize, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, session_uuid
             FROM sessions
             WHERE deleted_at IS NULL
               AND ended_at IS NOT NULL
               AND blocks_total > 0
               AND blocks_local_cached = 1
               AND blocks_remote_ready = 0
             ORDER BY id ASC",
        )
        .map_err(|e| format!("查询待上传波形包失败: {e}"))?;
    let targets: Vec<(i64, String)> = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| format!("读取待上传波形包失败: {e}"))?
        .flatten()
        .collect();

    let mut uploaded = 0usize;
    for (session_id, session_uuid) in targets {
        let (tmp, block_count, payload_bytes) =
            pack_session_to_tempfile(conn, session_id, &session_uuid)?;
        if block_count == 0 {
            conn.execute(
                "UPDATE sessions SET blocks_total = 0, blocks_bytes = 0 WHERE id = ?1",
                [session_id],
            )
            .map_err(|e| format!("修正空波形统计失败: {e}"))?;
            continue;
        }
        let file = File::open(tmp.path()).map_err(|e| format!("重新打开临时波形包失败: {e}"))?;
        let mut resp = agent
            .put(&format!("{base}/api/v1/sessions/{session_uuid}/blocks"))
            .header("Authorization", auth)
            .header("Content-Type", "application/octet-stream")
            .send(ureq::SendBody::from_owned_reader(file))
            .map_err(|e| format_http_error("上传波形包", e))?;
        let info = resp
            .body_mut()
            .read_json::<SessionBlocksUploadResponse>()
            .map_err(|e| format!("解析波形包上传响应失败: {e}"))?;
        conn.execute(
            "UPDATE sessions
             SET blocks_remote_ready = 1,
                 blocks_cloud_key = ?1,
                 blocks_total = ?2,
                 blocks_bytes = ?3,
                 uploaded_by_user_id = COALESCE(uploaded_by_user_id, ?4),
                 uploaded_by_username = COALESCE(uploaded_by_username, ?5),
                 synced_at = NULL
             WHERE id = ?6",
            params![
                info.cloud_key,
                block_count as i64,
                payload_bytes,
                info.uploaded_by_user_id,
                info.uploaded_by_username,
                session_id
            ],
        )
        .map_err(|e| format!("更新会话波形云端状态失败: {e}"))?;
        uploaded += 1;
    }
    Ok(uploaded)
}

fn load_session_children(
    conn: &Connection,
    session_id: i64,
) -> Result<(Vec<RemoteEvent>, Vec<RemoteSnapshot>, Vec<RemoteRun>), String> {
    let mut events = Vec::new();
    let mut e_stmt = conn
        .prepare(
            "SELECT id, seq, recorded_at, time_s, level, source, message
             FROM events WHERE session_id = ?1 ORDER BY id ASC",
        )
        .map_err(|e| format!("读取会话事件失败: {e}"))?;
    let e_rows = e_stmt
        .query_map([session_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<f64>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })
        .map_err(|e| format!("遍历会话事件失败: {e}"))?;
    for (idx, row) in e_rows.flatten().enumerate() {
        let (_, seq, recorded_at, time_s, level, source, message) = row;
        events.push(RemoteEvent {
            seq: if seq > 0 { seq } else { (idx + 1) as i64 },
            recorded_at,
            time_s,
            level,
            source,
            message,
        });
    }

    let mut snapshots = Vec::new();
    let mut s_stmt = conn
        .prepare(
            "SELECT id, seq, recorded_at, action, source, entries_json
             FROM snapshots WHERE session_id = ?1 ORDER BY id ASC",
        )
        .map_err(|e| format!("读取参数快照失败: {e}"))?;
    let s_rows = s_stmt
        .query_map([session_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
            ))
        })
        .map_err(|e| format!("遍历参数快照失败: {e}"))?;
    for (idx, row) in s_rows.flatten().enumerate() {
        let (_, seq, recorded_at, action, source, entries_json) = row;
        snapshots.push(RemoteSnapshot {
            seq: if seq > 0 { seq } else { (idx + 1) as i64 },
            recorded_at,
            action,
            source,
            entries_json,
        });
    }

    let mut runs = Vec::new();
    let mut r_stmt = conn
        .prepare(
            "SELECT id, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json
             FROM runs WHERE session_id = ?1 ORDER BY id ASC",
        )
        .map_err(|e| format!("读取校准记录失败: {e}"))?;
    let r_rows = r_stmt
        .query_map([session_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<String>>(8)?,
            ))
        })
        .map_err(|e| format!("遍历校准记录失败: {e}"))?;
    for (idx, row) in r_rows.flatten().enumerate() {
        let (_, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json) =
            row;
        runs.push(RemoteRun {
            seq: if seq > 0 { seq } else { (idx + 1) as i64 },
            recorded_at,
            workflow,
            variant,
            first_row,
            end_row,
            friction_json,
            curve_json,
        });
    }

    Ok((events, snapshots, runs))
}

fn push_metadata(
    conn: &Connection,
    agent: &ureq::Agent,
    base: &str,
    auth: &str,
    mid: &str,
) -> Result<(usize, usize, usize, i64), String> {
    let units: Vec<RemoteUnit> = {
        let mut stmt = conn
            .prepare(
                "SELECT model, unit_sn, created_at, updated_at, deleted_at,
                        uploaded_by_user_id, uploaded_by_username
                 FROM units WHERE synced_at IS NULL",
            )
            .map_err(|e| format!("查询待同步设备编号失败: {e}"))?;
        let collected = stmt
            .query_map([], |r| {
                Ok(RemoteUnit {
                    model: r.get(0)?,
                    unit_sn: r.get(1)?,
                    created_at: r.get(2)?,
                    updated_at: r.get(3)?,
                    deleted_at: r.get(4)?,
                    uploaded_by_user_id: r.get(5)?,
                    uploaded_by_username: r.get(6)?,
                })
            })
            .map_err(|e| format!("读取待同步设备编号失败: {e}"))?
            .flatten()
            .collect();
        collected
    };

    let docs: Vec<RemoteModelDoc> = {
        let mut stmt = conn
            .prepare(
                "SELECT m.doc_uuid, m.model_name, m.file_name, m.sha256,
                        b.bytes, b.created_at, b.cloud_key,
                        m.added_at, m.updated_at, m.deleted_at,
                        m.uploaded_by_user_id, m.uploaded_by_username
                 FROM model_docs m
                 JOIN doc_blobs b ON b.sha256 = m.sha256
                 WHERE m.synced_at IS NULL",
            )
            .map_err(|e| format!("查询待同步资料元数据失败: {e}"))?;
        let collected = stmt
            .query_map([], |r| {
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
                    uploaded_by_user_id: r.get(10)?,
                    uploaded_by_username: r.get(11)?,
                })
            })
            .map_err(|e| format!("读取待同步资料元数据失败: {e}"))?
            .flatten()
            .collect();
        collected
    };

    let session_rows: Vec<(i64, RemoteSession)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                        started_at, connected_at, ended_at, samples, recording_error,
                        updated_at, deleted_at, blocks_total, blocks_bytes,
                        blocks_remote_ready, blocks_cloud_key,
                        uploaded_by_user_id, uploaded_by_username
                 FROM sessions
                 WHERE synced_at IS NULL AND ended_at IS NOT NULL
                 ORDER BY id ASC",
            )
            .map_err(|e| format!("查询待同步会话失败: {e}"))?;
        let mut out = Vec::new();
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    RemoteSession {
                        session_uuid: r.get(1)?,
                        origin_machine: r.get(2)?,
                        model: r.get(3)?,
                        unit_sn: r.get(4)?,
                        sn: r.get(5)?,
                        project: r.get(6)?,
                        transport: r.get(7)?,
                        started_at: r.get(8)?,
                        connected_at: r.get(9)?,
                        ended_at: r.get(10)?,
                        samples: r.get(11)?,
                        recording_error: r.get(12)?,
                        updated_at: r.get(13)?,
                        deleted_at: r.get(14)?,
                        blocks_total: r.get(15)?,
                        blocks_bytes: r.get(16)?,
                        blocks_remote_ready: r.get::<_, i64>(17)? != 0,
                        blocks_cloud_key: r.get(18)?,
                        uploaded_by_user_id: r.get(19)?,
                        uploaded_by_username: r.get(20)?,
                        events: Vec::new(),
                        snapshots: Vec::new(),
                        runs: Vec::new(),
                    },
                ))
            })
            .map_err(|e| format!("读取待同步会话失败: {e}"))?;
        for item in rows.flatten() {
            out.push(item);
        }
        out
    };

    let mut pushed_units = 0usize;
    let mut pushed_docs = 0usize;
    let mut pushed_sessions = 0usize;
    let mut latest_seq = 0i64;

    if !units.is_empty() || !docs.is_empty() {
        let mut resp = agent
            .post(&format!("{base}/api/v1/sync/push"))
            .header("Authorization", auth)
            .send_json(&SyncPushRequest {
                machine_id: mid.to_owned(),
                units: units.clone(),
                model_docs: docs.clone(),
                sessions: Vec::new(),
            })
            .map_err(|e| format_http_error("推送设备与资料元数据", e))?;
        let res = resp
            .body_mut()
            .read_json::<SyncPushResponse>()
            .map_err(|e| format!("解析元数据推送响应失败: {e}"))?;
        latest_seq = latest_seq.max(res.server_seq);
        let now = now_ms();
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| format!("开启同步标记事务失败: {e}"))?;
        for u in &units {
            conn.execute(
                "UPDATE units
                 SET synced_at = ?1,
                     uploaded_by_user_id = COALESCE(uploaded_by_user_id, ?2),
                     uploaded_by_username = COALESCE(uploaded_by_username, ?3)
                 WHERE model = ?4 AND unit_sn = ?5 AND updated_at = ?6",
                params![
                    now,
                    &res.uploaded_by_user_id,
                    &res.uploaded_by_username,
                    &u.model,
                    &u.unit_sn,
                    u.updated_at
                ],
            )
            .map_err(|e| format!("标记设备编号已同步失败: {e}"))?;
        }
        for d in &docs {
            conn.execute(
                "UPDATE model_docs
                 SET synced_at = ?1,
                     uploaded_by_user_id = COALESCE(uploaded_by_user_id, ?2),
                     uploaded_by_username = COALESCE(uploaded_by_username, ?3)
                 WHERE doc_uuid = ?4 AND updated_at = ?5",
                params![
                    now,
                    &res.uploaded_by_user_id,
                    &res.uploaded_by_username,
                    &d.doc_uuid,
                    d.updated_at
                ],
            )
            .map_err(|e| format!("标记资料已同步失败: {e}"))?;
        }
        conn.execute_batch("COMMIT;")
            .map_err(|e| format!("提交同步标记事务失败: {e}"))?;
        pushed_units += units.len();
        pushed_docs += docs.len();
    }

    for chunk in session_rows.chunks(SESSION_PUSH_BATCH) {
        let mut batch_sessions = Vec::with_capacity(chunk.len());
        let mut batch_ids = Vec::with_capacity(chunk.len());
        for (sid, sess) in chunk {
            let mut full = sess.clone();
            if full.origin_machine.is_empty() {
                full.origin_machine = mid.to_owned();
            }
            let (events, snapshots, runs) = load_session_children(conn, *sid)?;
            full.events = events;
            full.snapshots = snapshots;
            full.runs = runs;
            let pushed_updated_at = full.updated_at;
            batch_sessions.push(full);
            batch_ids.push((*sid, pushed_updated_at));
        }
        let mut resp = agent
            .post(&format!("{base}/api/v1/sync/push"))
            .header("Authorization", auth)
            .send_json(&SyncPushRequest {
                machine_id: mid.to_owned(),
                units: Vec::new(),
                model_docs: Vec::new(),
                sessions: batch_sessions,
            })
            .map_err(|e| format_http_error("推送会话元数据", e))?;
        let res = resp
            .body_mut()
            .read_json::<SyncPushResponse>()
            .map_err(|e| format!("解析会话推送响应失败: {e}"))?;
        latest_seq = latest_seq.max(res.server_seq);
        let now = now_ms();
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| format!("开启会话同步标记事务失败: {e}"))?;
        for (sid, pushed_updated_at) in batch_ids {
            conn.execute(
                "UPDATE sessions
                 SET synced_at = ?1,
                     uploaded_by_user_id = COALESCE(uploaded_by_user_id, ?2),
                     uploaded_by_username = COALESCE(uploaded_by_username, ?3)
                 WHERE id = ?4 AND updated_at = ?5",
                params![
                    now,
                    &res.uploaded_by_user_id,
                    &res.uploaded_by_username,
                    sid,
                    pushed_updated_at
                ],
            )
            .map_err(|e| format!("标记会话已同步失败: {e}"))?;
        }
        conn.execute_batch("COMMIT;")
            .map_err(|e| format!("提交会话同步标记事务失败: {e}"))?;
        pushed_sessions += chunk.len();
    }

    Ok((pushed_units, pushed_docs, pushed_sessions, latest_seq))
}

fn apply_pulled_unit(conn: &Connection, u: &RemoteUnit, now: i64) -> Result<(), String> {
    let local_updated: Option<i64> = conn
        .query_row(
            "SELECT updated_at FROM units WHERE model = ?1 AND unit_sn = ?2",
            params![&u.model, &u.unit_sn],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("查询本地设备编号失败: {e}"))?;
    match local_updated {
        None => {
            conn.execute(
                "INSERT INTO units(
                    model, unit_sn, created_at, updated_at, deleted_at, synced_at,
                    uploaded_by_user_id, uploaded_by_username
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    &u.model,
                    &u.unit_sn,
                    &u.created_at,
                    u.updated_at,
                    u.deleted_at,
                    now,
                    &u.uploaded_by_user_id,
                    &u.uploaded_by_username
                ],
            )
            .map_err(|e| format!("写入远端设备编号失败: {e}"))?;
        }
        Some(local_ts) if u.updated_at >= local_ts => {
            conn.execute(
                "UPDATE units
                 SET updated_at = ?1,
                     deleted_at = ?2,
                     synced_at = ?3,
                     uploaded_by_user_id = COALESCE(?4, uploaded_by_user_id),
                     uploaded_by_username = COALESCE(?5, uploaded_by_username)
                 WHERE model = ?6 AND unit_sn = ?7",
                params![
                    u.updated_at,
                    u.deleted_at,
                    now,
                    &u.uploaded_by_user_id,
                    &u.uploaded_by_username,
                    &u.model,
                    &u.unit_sn
                ],
            )
            .map_err(|e| format!("更新远端设备编号失败: {e}"))?;
        }
        Some(_) => {}
    }
    Ok(())
}

fn apply_pulled_doc(conn: &Connection, d: &RemoteModelDoc, now: i64) -> Result<(), String> {
    let cloud_key = d
        .cloud_key
        .clone()
        .unwrap_or_else(|| format!("blobs/{}", d.sha256));
    conn.execute(
        "INSERT OR IGNORE INTO doc_blobs(
            sha256, bytes, created_at, data, cloud_key, synced_at,
            uploaded_by_user_id, uploaded_by_username
         ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7)",
        params![
            &d.sha256,
            d.bytes,
            d.blob_created_at,
            &cloud_key,
            now,
            &d.uploaded_by_user_id,
            &d.uploaded_by_username
        ],
    )
    .map_err(|e| format!("写入远端资料元数据失败: {e}"))?;
    conn.execute(
        "UPDATE doc_blobs
         SET cloud_key = COALESCE(cloud_key, ?1),
             synced_at = COALESCE(synced_at, ?2),
             uploaded_by_user_id = COALESCE(uploaded_by_user_id, ?3),
             uploaded_by_username = COALESCE(uploaded_by_username, ?4)
         WHERE sha256 = ?5",
        params![
            &cloud_key,
            now,
            &d.uploaded_by_user_id,
            &d.uploaded_by_username,
            &d.sha256
        ],
    )
    .map_err(|e| format!("更新资料云端路径失败: {e}"))?;

    let existing: Option<(i64, i64)> = conn
        .query_row(
            "SELECT id, updated_at FROM model_docs WHERE doc_uuid = ?1",
            [&d.doc_uuid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("查询本地资料失败: {e}"))?;

    if d.deleted_at.is_none() {
        let same_sha_conflict: Option<i64> = conn
            .query_row(
                "SELECT id FROM model_docs
                 WHERE model_name = ?1 AND sha256 = ?2 AND deleted_at IS NULL AND doc_uuid != ?3",
                params![&d.model_name, &d.sha256, &d.doc_uuid],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("检查资料哈希冲突失败: {e}"))?;
        if let Some(conflict_id) = same_sha_conflict {
            conn.execute(
                "UPDATE model_docs SET deleted_at = ?1, synced_at = ?1 WHERE id = ?2",
                params![now, conflict_id],
            )
            .map_err(|e| format!("合并同哈希资料记录失败: {e}"))?;
        }
        let same_name_conflict: Option<(i64, i64)> = conn
            .query_row(
                "SELECT id, updated_at FROM model_docs
                 WHERE model_name = ?1 AND file_name = ?2 AND deleted_at IS NULL AND doc_uuid != ?3",
                params![&d.model_name, &d.file_name, &d.doc_uuid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("检查资料重名冲突失败: {e}"))?;
        if let Some((conflict_id, conflict_ts)) = same_name_conflict {
            if d.updated_at >= conflict_ts {
                conn.execute(
                    "UPDATE model_docs SET deleted_at = ?1, synced_at = ?1 WHERE id = ?2",
                    params![now, conflict_id],
                )
                .map_err(|e| format!("覆盖旧版重名资料失败: {e}"))?;
            } else {
                return Ok(());
            }
        }
    }

    match existing {
        None => {
            conn.execute(
                "INSERT INTO model_docs(
                    doc_uuid, model_name, file_name, sha256, added_at, updated_at,
                    deleted_at, synced_at, uploaded_by_user_id, uploaded_by_username
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    &d.doc_uuid,
                    &d.model_name,
                    &d.file_name,
                    &d.sha256,
                    d.added_at,
                    d.updated_at,
                    d.deleted_at,
                    now,
                    &d.uploaded_by_user_id,
                    &d.uploaded_by_username
                ],
            )
            .map_err(|e| format!("插入远端资料记录失败: {e}"))?;
        }
        Some((id, local_ts)) if d.updated_at >= local_ts => {
            conn.execute(
                "UPDATE model_docs
                 SET model_name = ?1,
                     file_name = ?2,
                     sha256 = ?3,
                     updated_at = ?4,
                     deleted_at = ?5,
                     synced_at = ?6,
                     uploaded_by_user_id = COALESCE(?7, uploaded_by_user_id),
                     uploaded_by_username = COALESCE(?8, uploaded_by_username)
                 WHERE id = ?9",
                params![
                    &d.model_name,
                    &d.file_name,
                    &d.sha256,
                    d.updated_at,
                    d.deleted_at,
                    now,
                    &d.uploaded_by_user_id,
                    &d.uploaded_by_username,
                    id
                ],
            )
            .map_err(|e| format!("更新远端资料记录失败: {e}"))?;
        }
        Some(_) => {}
    }
    Ok(())
}

fn apply_pulled_session(conn: &Connection, s: &RemoteSession, now: i64) -> Result<(), String> {
    if s.deleted_at.is_none() {
        conn.execute(
            "INSERT OR IGNORE INTO units(
                model, unit_sn, created_at, updated_at, synced_at,
                uploaded_by_user_id, uploaded_by_username
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                &s.model,
                &s.unit_sn,
                &s.started_at,
                s.updated_at,
                now,
                &s.uploaded_by_user_id,
                &s.uploaded_by_username
            ],
        )
        .map_err(|e| format!("补充远端会话设备编号失败: {e}"))?;
    }

    let existing: Option<(i64, i64, i64)> = conn
        .query_row(
            "SELECT id, updated_at, blocks_local_cached FROM sessions WHERE session_uuid = ?1",
            [&s.session_uuid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("查询本地会话失败: {e}"))?;

    let remote_ready = i64::from(s.blocks_remote_ready);
    match existing {
        None => {
            let local_cached = i64::from(s.blocks_total == 0);
            conn.execute(
                "INSERT INTO sessions(
                    session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                    started_at, connected_at, ended_at, samples, recording_error,
                    updated_at, deleted_at, synced_at,
                    blocks_total, blocks_bytes, blocks_remote_ready, blocks_local_cached, blocks_cloud_key,
                    uploaded_by_user_id, uploaded_by_username
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
                params![
                    &s.session_uuid,
                    &s.origin_machine,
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
                    now,
                    s.blocks_total,
                    s.blocks_bytes,
                    remote_ready,
                    local_cached,
                    &s.blocks_cloud_key,
                    &s.uploaded_by_user_id,
                    &s.uploaded_by_username
                ],
            )
            .map_err(|e| format!("插入远端会话失败: {e}"))?;
            let sid = conn.last_insert_rowid();
            for ev in &s.events {
                conn.execute(
                    "INSERT INTO events(session_id, seq, recorded_at, time_s, level, source, message)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        sid,
                        ev.seq,
                        &ev.recorded_at,
                        ev.time_s,
                        &ev.level,
                        &ev.source,
                        &ev.message
                    ],
                )
                .map_err(|e| format!("插入远端事件失败: {e}"))?;
            }
            for snap in &s.snapshots {
                conn.execute(
                    "INSERT INTO snapshots(session_id, seq, recorded_at, action, source, entries_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        sid,
                        snap.seq,
                        &snap.recorded_at,
                        &snap.action,
                        &snap.source,
                        &snap.entries_json
                    ],
                )
                .map_err(|e| format!("插入远端参数快照失败: {e}"))?;
            }
            for run in &s.runs {
                conn.execute(
                    "INSERT INTO runs(session_id, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        sid,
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
                .map_err(|e| format!("插入远端校准记录失败: {e}"))?;
            }
        }
        Some((sid, local_ts, local_cached)) => {
            let keep_cached = if local_cached != 0 || s.blocks_total == 0 {
                1
            } else {
                0
            };
            if s.updated_at >= local_ts {
                conn.execute(
                    "UPDATE sessions
                     SET ended_at = COALESCE(?1, ended_at),
                         samples = MAX(samples, ?2),
                         recording_error = COALESCE(?3, recording_error),
                         updated_at = ?4,
                         deleted_at = ?5,
                         synced_at = ?6,
                         blocks_total = MAX(blocks_total, ?7),
                         blocks_bytes = MAX(blocks_bytes, ?8),
                         blocks_remote_ready = MAX(blocks_remote_ready, ?9),
                         blocks_local_cached = ?10,
                         blocks_cloud_key = COALESCE(?11, blocks_cloud_key),
                         uploaded_by_user_id = COALESCE(?12, uploaded_by_user_id),
                         uploaded_by_username = COALESCE(?13, uploaded_by_username)
                     WHERE id = ?14",
                    params![
                        &s.ended_at,
                        s.samples,
                        &s.recording_error,
                        s.updated_at,
                        s.deleted_at,
                        now,
                        s.blocks_total,
                        s.blocks_bytes,
                        remote_ready,
                        keep_cached,
                        &s.blocks_cloud_key,
                        &s.uploaded_by_user_id,
                        &s.uploaded_by_username,
                        sid
                    ],
                )
                .map_err(|e| format!("更新远端会话失败: {e}"))?;
            } else if remote_ready != 0 {
                conn.execute(
                    "UPDATE sessions
                     SET blocks_remote_ready = 1,
                         blocks_cloud_key = COALESCE(?1, blocks_cloud_key),
                         uploaded_by_user_id = COALESCE(?2, uploaded_by_user_id),
                         uploaded_by_username = COALESCE(?3, uploaded_by_username)
                     WHERE id = ?4",
                    params![
                        &s.blocks_cloud_key,
                        &s.uploaded_by_user_id,
                        &s.uploaded_by_username,
                        sid
                    ],
                )
                .map_err(|e| format!("更新远端波形标记失败: {e}"))?;
            }
        }
    }
    Ok(())
}

pub fn push(db_path: &Path, config: &SyncConfig) -> Result<SyncReport, String> {
    let started = Instant::now();
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(300);
    let conn = open_rw(db_path)?;
    let mid = machine_id(&conn)?;

    let uploaded_blobs = push_doc_blobs(&conn, &agent, &base, &auth)?;
    let uploaded_block_bundles = push_session_block_bundles(&conn, &agent, &base, &auth)?;
    let (pushed_units, pushed_docs, pushed_sessions, server_seq) =
        push_metadata(&conn, &agent, &base, &auth, &mid)?;
    let now = now_ms();
    set_state(&conn, "last_sync_at", &now.to_string())?;

    Ok(SyncReport {
        uploaded_blobs,
        uploaded_block_bundles,
        pushed_units,
        pushed_docs,
        pushed_sessions,
        pulled_units: 0,
        pulled_docs: 0,
        pulled_sessions: 0,
        server_seq,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

pub fn pull(db_path: &Path, config: &SyncConfig) -> Result<SyncReport, String> {
    let started = Instant::now();
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(120);
    let conn = open_rw(db_path)?;
    let _ = machine_id(&conn)?;

    let mut since = get_state(&conn, "last_pull_seq")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let mut pulled_units = 0usize;
    let mut pulled_docs = 0usize;
    let mut pulled_sessions = 0usize;

    loop {
        let mut resp = agent
            .get(&format!(
                "{base}/api/v1/sync/pull?since={since}&limit={PULL_PAGE_LIMIT}"
            ))
            .header("Authorization", &auth)
            .call()
            .map_err(|e| format_http_error("拉取云端增量元数据", e))?;
        let page = resp
            .body_mut()
            .read_json::<SyncPullResponse>()
            .map_err(|e| format!("解析云端增量响应失败: {e}"))?;

        let now = now_ms();
        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| format!("开启拉取事务失败: {e}"))?;
        let apply_res: Result<(), String> = (|| {
            for u in &page.units {
                apply_pulled_unit(&conn, u, now)?;
            }
            for d in &page.model_docs {
                apply_pulled_doc(&conn, d, now)?;
            }
            for s in &page.sessions {
                apply_pulled_session(&conn, s, now)?;
            }
            if page.next_seq > since {
                set_state(&conn, "last_pull_seq", &page.next_seq.to_string())?;
            }
            Ok(())
        })();
        if let Err(err) = apply_res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(err);
        }
        conn.execute_batch("COMMIT;")
            .map_err(|e| format!("提交拉取事务失败: {e}"))?;

        pulled_units += page.units.len();
        pulled_docs += page.model_docs.len();
        pulled_sessions += page.sessions.len();

        if !page.has_more || page.next_seq <= since {
            since = since.max(page.next_seq);
            break;
        }
        since = page.next_seq;
    }

    let now = now_ms();
    set_state(&conn, "last_sync_at", &now.to_string())?;
    Ok(SyncReport {
        uploaded_blobs: 0,
        uploaded_block_bundles: 0,
        pushed_units: 0,
        pushed_docs: 0,
        pushed_sessions: 0,
        pulled_units,
        pulled_docs,
        pulled_sessions,
        server_seq: since,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

pub fn sync_now(db_path: &Path, config: &SyncConfig) -> Result<SyncReport, String> {
    let started = Instant::now();
    let pushed = push(db_path, config)?;
    let pulled = pull(db_path, config)?;
    Ok(SyncReport {
        uploaded_blobs: pushed.uploaded_blobs,
        uploaded_block_bundles: pushed.uploaded_block_bundles,
        pushed_units: pushed.pushed_units,
        pushed_docs: pushed.pushed_docs,
        pushed_sessions: pushed.pushed_sessions,
        pulled_units: pulled.pulled_units,
        pulled_docs: pulled.pulled_docs,
        pulled_sessions: pulled.pulled_sessions,
        server_seq: pushed.server_seq.max(pulled.server_seq),
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn install_downloaded_blocks(conn: &Connection, session_id: i64, file: File) -> Result<(), String> {
    let mut reader = BufReader::new(file);
    let header = read_bundle_header(&mut reader)?;

    conn.execute_batch("BEGIN IMMEDIATE;")
        .map_err(|e| format!("开启波形落库事务失败: {e}"))?;
    let res: Result<(), String> = (|| {
        let mut local_layouts = Vec::with_capacity(header.layouts.len());
        for channels_json in &header.layouts {
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM layouts WHERE channels_json = ?1",
                    [channels_json],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("查询通道布局失败: {e}"))?;
            let lid = if let Some(id) = existing {
                id
            } else {
                conn.execute(
                    "INSERT INTO layouts(channels_json) VALUES (?1)",
                    [channels_json],
                )
                .map_err(|e| format!("写入通道布局失败: {e}"))?;
                conn.last_insert_rowid()
            };
            local_layouts.push(lid);
        }

        let mut total_bytes: i64 = 0;
        let mut insert_stmt = conn
            .prepare(
                "INSERT OR REPLACE INTO blocks(
                    session_id, first_row, nrows, start_s, end_s, layout_id, codec, payload_bytes, payload
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )
            .map_err(|e| format!("准备写入波形块语句失败: {e}"))?;

        for entry in &header.blocks {
            let mut payload = vec![0u8; entry.payload_bytes];
            reader
                .read_exact(&mut payload)
                .map_err(|e| format!("读取下载波形块内容失败: {e}"))?;
            total_bytes += entry.payload_bytes as i64;
            let lid = local_layouts[entry.layout_idx];
            insert_stmt
                .execute(params![
                    session_id,
                    entry.first_row,
                    entry.nrows,
                    entry.start_s,
                    entry.end_s,
                    lid,
                    &entry.codec,
                    entry.payload_bytes as i64,
                    &payload
                ])
                .map_err(|e| format!("写入本地波形块失败: {e}"))?;
        }
        conn.execute(
            "UPDATE sessions
             SET blocks_local_cached = 1,
                 blocks_remote_ready = 1,
                 blocks_total = ?1,
                 blocks_bytes = ?2
             WHERE id = ?3",
            params![header.blocks.len() as i64, total_bytes, session_id],
        )
        .map_err(|e| format!("标记波形已本地缓存失败: {e}"))?;
        Ok(())
    })();
    if let Err(err) = res {
        let _ = conn.execute_batch("ROLLBACK;");
        return Err(err);
    }
    conn.execute_batch("COMMIT;")
        .map_err(|e| format!("提交波形缓存事务失败: {e}"))
}

fn fetch_blocks_inner(
    db_path: &Path,
    config: &SyncConfig,
    session_id: i64,
    session_uuid: &str,
    local_cached: bool,
    blocks_total: i64,
) -> Result<bool, String> {
    if local_cached || blocks_total <= 0 {
        return Ok(false);
    }
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(300);
    let resp = agent
        .get(&format!("{base}/api/v1/sessions/{session_uuid}/blocks"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format_http_error("按需下载云端波形", e))?;
    let mut tmp =
        tempfile::NamedTempFile::new().map_err(|e| format!("创建临时波形文件失败: {e}"))?;
    {
        let mut reader = resp.into_body().into_reader();
        std::io::copy(&mut reader, tmp.as_file_mut())
            .map_err(|e| format!("保存下载波形流失败: {e}"))?;
        tmp.as_file_mut()
            .flush()
            .map_err(|e| format!("刷新临时波形文件失败: {e}"))?;
    }
    let file = File::open(tmp.path()).map_err(|e| format!("读取临时波形文件失败: {e}"))?;
    let conn = open_rw(db_path)?;
    install_downloaded_blocks(&conn, session_id, file)?;
    Ok(true)
}

pub fn fetch_session_blocks(
    db_path: &Path,
    config: &SyncConfig,
    session_id: i64,
) -> Result<bool, String> {
    let conn = open_rw(db_path)?;
    let row: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT session_uuid, blocks_local_cached, blocks_total FROM sessions WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("查询会话信息失败: {e}"))?;
    let Some((uuid, cached, total)) = row else {
        return Err(format!("找不到会话 #{session_id}"));
    };
    drop(conn);
    fetch_blocks_inner(db_path, config, session_id, &uuid, cached != 0, total)
}

pub fn fetch_session_blocks_by_uuid(
    db_path: &Path,
    config: &SyncConfig,
    session_uuid: &str,
) -> Result<bool, String> {
    let conn = open_rw(db_path)?;
    let row: Option<(i64, i64, i64)> = conn
        .query_row(
            "SELECT id, blocks_local_cached, blocks_total FROM sessions WHERE session_uuid = ?1",
            [session_uuid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("查询会话 UUID 失败: {e}"))?;
    let Some((sid, cached, total)) = row else {
        return Err(format!("找不到会话 {session_uuid}"));
    };
    drop(conn);
    fetch_blocks_inner(db_path, config, sid, session_uuid, cached != 0, total)
}

pub fn fetch_doc_blob(db_path: &Path, config: &SyncConfig, sha256: &str) -> Result<bool, String> {
    let conn = open_rw(db_path)?;
    let already_cached: bool = conn
        .query_row(
            "SELECT data IS NOT NULL FROM doc_blobs WHERE sha256 = ?1",
            [sha256],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| format!("查询本地资料缓存失败: {e}"))?
        .is_some_and(|v| v != 0);
    if already_cached {
        return Ok(false);
    }
    drop(conn);

    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(180);
    let resp = agent
        .get(&format!("{base}/api/v1/blobs/{sha256}"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format_http_error("按需下载云端资料", e))?;
    const MAX_DOC_BLOB_BYTES: usize = 512 * 1024 * 1024;
    let mut bytes = Vec::new();
    let reader = resp.into_body().into_reader();
    reader
        .take(MAX_DOC_BLOB_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取下载资料字节失败: {e}"))?;
    if bytes.len() > MAX_DOC_BLOB_BYTES {
        return Err("云端资料大小超过安全上限".into());
    }
    let actual_sha = hex_sha256(&bytes);
    if !actual_sha.eq_ignore_ascii_case(sha256) {
        return Err("云端资料校验和不一致".into());
    }
    let conn = open_rw(db_path)?;
    let now = now_ms();
    conn.execute(
        "UPDATE doc_blobs
         SET data = ?1, bytes = ?2, synced_at = COALESCE(synced_at, ?3)
         WHERE sha256 = ?4",
        params![bytes, bytes.len() as i64, now, sha256],
    )
    .map_err(|e| format!("写入本地资料缓存失败: {e}"))?;
    Ok(true)
}

pub fn publish_collab_session(
    config: &SyncConfig,
    req: &CollabPublishRequest,
) -> Result<CollabSessionEntry, String> {
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(12);
    let mut resp = agent
        .post(&format!("{base}/api/v1/collab/sessions"))
        .header("Authorization", &auth)
        .send_json(req)
        .map_err(|e| format_http_error("发布云端联调房间", e))?;
    resp.body_mut()
        .read_json::<CollabSessionEntry>()
        .map_err(|e| format!("解析云端联调房间响应失败: {e}"))
}

pub fn list_collab_sessions(config: &SyncConfig) -> Result<Vec<CollabSessionEntry>, String> {
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(12);
    let mut resp = agent
        .get(&format!("{base}/api/v1/collab/sessions"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format_http_error("获取云端在线联调列表", e))?;
    let parsed = resp
        .body_mut()
        .read_json::<CollabSessionsListResponse>()
        .map_err(|e| format!("解析云端在线联调列表失败: {e}"))?;
    Ok(parsed.sessions)
}

pub fn resolve_collab_session(
    config: &SyncConfig,
    raw_code: &str,
) -> Result<CollabSessionEntry, String> {
    let code = normalize_collab_short_code(raw_code)
        .ok_or_else(|| "请输入有效的 6 位数字联调短码 (如 628-419)".to_owned())?;
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(12);
    let mut resp = agent
        .get(&format!("{base}/api/v1/collab/sessions/{code}"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => "未找到该 6 位联调短码, 或主机已结束远程共享".into(),
            other => format_http_error("解析联调短码", other),
        })?;
    resp.body_mut()
        .read_json::<CollabSessionEntry>()
        .map_err(|e| format!("解析云端联调房间信息失败: {e}"))
}

pub fn unpublish_collab_session(config: &SyncConfig, raw_code: &str) -> Result<bool, String> {
    let Some(code) = normalize_collab_short_code(raw_code) else {
        return Ok(false);
    };
    let base = require_url(config)?;
    let auth = require_auth(config)?;
    let agent = build_agent(8);
    let mut resp = agent
        .delete(&format!("{base}/api/v1/collab/sessions/{code}"))
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format_http_error("下线云端联调房间", e))?;
    let parsed = resp
        .body_mut()
        .read_json::<CollabDeleteResponse>()
        .map_err(|e| format!("解析下线联调房间响应失败: {e}"))?;
    Ok(parsed.removed)
}
