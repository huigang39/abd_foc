use crate::{
    auth::{
        constant_time_eq, hash_password_async, normalize_username, now_ms, sha256_hex,
        validate_password,
    },
    collab::CollabLobby,
    store::{MetadataBackend, ObjectBackend, StoreError},
};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post, put},
};
use rt_shared::cloud_sync::{
    AuthResponse, AuthUser, BlobUploadResponse, CollabDeleteResponse, CollabPublishRequest,
    CollabSessionEntry, CollabSessionsListResponse, HealthResponse, LoginRequest,
    MissingBlobsRequest, MissingBlobsResponse, RegisterRequest, SessionBlocksUploadResponse,
    SyncPullResponse, SyncPushRequest, SyncPushResponse, UsersListResponse,
    rtblk::inspect_bundle_header,
};
use serde::Deserialize;
use std::sync::Arc;

const MAX_UPLOAD_BYTES: usize = 512 * 1024 * 1024;
const MAX_JSON_BODY_BYTES: usize = 16 * 1024 * 1024;

pub struct AppState {
    pub metadata: MetadataBackend,
    pub objects: ObjectBackend,
    pub invite_code: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullQuery {
    #[serde(default)]
    since: i64,
    #[serde(default = "default_pull_limit")]
    limit: usize,
}

fn default_pull_limit() -> usize {
    50
}

fn extract_bearer_hash(headers: &HeaderMap) -> Result<String, StoreError> {
    let raw = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| StoreError::Unauthorized("缺少登录认证信息".into()))?;
    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| StoreError::Unauthorized("认证头格式无效".into()))?;
    Ok(sha256_hex(token.as_bytes()))
}

async fn require_user(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, StoreError> {
    let token_hash = extract_bearer_hash(headers)?;
    state.metadata.authenticate_token(&token_hash).await
}

fn is_valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_uuid_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn health(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        ok: true,
        storage: format!(
            "{}+{}",
            state.metadata.kind_name(),
            state.objects.kind_name()
        ),
        server_time_ms: now_ms(),
        auth_required: true,
    })
}

async fn register(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<AuthResponse>, StoreError> {
    if let Some(expected) = state
        .invite_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let provided = req.invite_code.as_deref().map(str::trim).unwrap_or("");
        if !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
            return Err(StoreError::Forbidden("注册邀请码无效".into()));
        }
    }
    let username = normalize_username(&req.username).map_err(StoreError::BadRequest)?;
    validate_password(&req.password).map_err(StoreError::BadRequest)?;
    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_owned();
    let machine_id = req.machine_id.trim().to_owned();
    if machine_id.is_empty() {
        return Err(StoreError::BadRequest("缺少设备标识 machineId".into()));
    }
    let machine_name = req.machine_name.as_deref().unwrap_or("").trim().to_owned();
    let password_hash = hash_password_async(req.password)
        .await
        .map_err(StoreError::Internal)?;
    let resp = state
        .metadata
        .register_user(
            &username,
            &display_name,
            &password_hash,
            &machine_id,
            &machine_name,
        )
        .await?;
    Ok(Json(resp))
}

async fn login(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, StoreError> {
    let username = normalize_username(&req.username)
        .map_err(|_| StoreError::Unauthorized("用户名或密码错误".into()))?;
    let machine_id = req.machine_id.trim();
    if machine_id.is_empty() {
        return Err(StoreError::BadRequest("缺少设备标识 machineId".into()));
    }
    let machine_name = req.machine_name.as_deref().unwrap_or("").trim();
    let resp = state
        .metadata
        .login_user(&username, &req.password, machine_id, machine_name)
        .await?;
    Ok(Json(resp))
}

async fn logout(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<StatusCode, StoreError> {
    let token_hash = extract_bearer_hash(&headers)?;
    state.metadata.revoke_token(&token_hash).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<AuthUser>, StoreError> {
    let user = require_user(&state, &headers).await?;
    Ok(Json(user))
}

async fn list_users(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<UsersListResponse>, StoreError> {
    let _user = require_user(&state, &headers).await?;
    let users = state.metadata.list_users().await?;
    Ok(Json(UsersListResponse { users }))
}

async fn missing_blobs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<MissingBlobsRequest>,
) -> Result<Json<MissingBlobsResponse>, StoreError> {
    let _user = require_user(&state, &headers).await?;
    let missing = state.metadata.missing_blobs(req.sha256s).await?;
    Ok(Json(MissingBlobsResponse { missing }))
}

async fn upload_blob(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(sha256): AxumPath<String>,
    body: Bytes,
) -> Result<Json<BlobUploadResponse>, StoreError> {
    let user = require_user(&state, &headers).await?;
    let normalized = sha256.to_ascii_lowercase();
    if !is_valid_sha256(&normalized) {
        return Err(StoreError::BadRequest("无效的 SHA-256 哈希".into()));
    }
    let body_for_hash = body.clone();
    let actual = tokio::task::spawn_blocking(move || sha256_hex(&body_for_hash))
        .await
        .map_err(|e| StoreError::Internal(format!("计算资料哈希失败: {e}")))?;
    if actual != normalized {
        return Err(StoreError::BadRequest(
            "上传资料内容的 SHA-256 校验失败".into(),
        ));
    }
    let cloud_key = format!("blobs/{normalized}");
    let byte_len = body.len() as i64;
    state.objects.put_blob(&cloud_key, body).await?;
    state
        .metadata
        .record_blob(&normalized, byte_len, &cloud_key, &user)
        .await?;
    Ok(Json(BlobUploadResponse {
        sha256: normalized,
        bytes: byte_len,
        cloud_key,
        uploaded_by_user_id: Some(user.user_id),
        uploaded_by_username: Some(user.username),
    }))
}

async fn download_blob(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(sha256): AxumPath<String>,
) -> Result<impl IntoResponse, StoreError> {
    let _user = require_user(&state, &headers).await?;
    let normalized = sha256.to_ascii_lowercase();
    if !is_valid_sha256(&normalized) {
        return Err(StoreError::BadRequest("无效的 SHA-256 哈希".into()));
    }
    let key = state
        .metadata
        .blob_cloud_key(&normalized)
        .await?
        .unwrap_or_else(|| format!("blobs/{normalized}"));
    let data = state
        .objects
        .get_blob(&key)
        .await?
        .ok_or_else(|| StoreError::NotFound("云端找不到对应的资料对象".into()))?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream")], data))
}

async fn upload_session_blocks(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(session_uuid): AxumPath<String>,
    body: Bytes,
) -> Result<Json<SessionBlocksUploadResponse>, StoreError> {
    let user = require_user(&state, &headers).await?;
    if !is_valid_uuid_key(&session_uuid) {
        return Err(StoreError::BadRequest("无效的 sessionUuid".into()));
    }
    let (hdr, total_payload_bytes) =
        inspect_bundle_header(&body).map_err(StoreError::BadRequest)?;
    if hdr.session_uuid != session_uuid {
        return Err(StoreError::BadRequest(
            "波形包内 sessionUuid 与路径不一致".into(),
        ));
    }
    let blocks_total = hdr.blocks.len() as i64;
    let blocks_bytes = total_payload_bytes as i64;
    let cloud_key = format!("blocks/{session_uuid}.rtblk");
    state.objects.put_blob(&cloud_key, body).await?;
    state
        .metadata
        .mark_session_blocks_ready(&session_uuid, blocks_total, blocks_bytes, &cloud_key, &user)
        .await?;
    Ok(Json(SessionBlocksUploadResponse {
        session_uuid,
        blocks_total,
        blocks_bytes,
        cloud_key,
        uploaded_by_user_id: Some(user.user_id),
        uploaded_by_username: Some(user.username),
    }))
}

async fn download_session_blocks(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(session_uuid): AxumPath<String>,
) -> Result<impl IntoResponse, StoreError> {
    let _user = require_user(&state, &headers).await?;
    if !is_valid_uuid_key(&session_uuid) {
        return Err(StoreError::BadRequest("无效的 sessionUuid".into()));
    }
    let key = state
        .metadata
        .session_blocks_key(&session_uuid)
        .await?
        .unwrap_or_else(|| format!("blocks/{session_uuid}.rtblk"));
    let data = state
        .objects
        .get_blob(&key)
        .await?
        .ok_or_else(|| StoreError::NotFound("云端找不到对应的波形包".into()))?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream")], data))
}

async fn sync_push(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SyncPushRequest>,
) -> Result<Json<SyncPushResponse>, StoreError> {
    let user = require_user(&state, &headers).await?;
    for d in &req.model_docs {
        if !is_valid_uuid_key(&d.doc_uuid) {
            return Err(StoreError::BadRequest("无效的 docUuid".into()));
        }
        if !is_valid_sha256(&d.sha256) {
            return Err(StoreError::BadRequest("资料包含无效的 SHA-256 哈希".into()));
        }
    }
    for s in &req.sessions {
        if !is_valid_uuid_key(&s.session_uuid) {
            return Err(StoreError::BadRequest("无效的 sessionUuid".into()));
        }
    }
    let resp = state.metadata.push_sync(req, user).await?;
    Ok(Json(resp))
}

async fn sync_pull(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<PullQuery>,
) -> Result<Json<SyncPullResponse>, StoreError> {
    let _user = require_user(&state, &headers).await?;
    let resp = state.metadata.pull_sync(query.since, query.limit).await?;
    Ok(Json(resp))
}

async fn publish_collab(
    State(state): State<Arc<AppState>>,
    Extension(lobby): Extension<Arc<CollabLobby>>,
    headers: HeaderMap,
    Json(req): Json<CollabPublishRequest>,
) -> Result<Json<CollabSessionEntry>, StoreError> {
    let user = require_user(&state, &headers).await?;
    let entry = lobby.publish(&user, req)?;
    Ok(Json(entry))
}

async fn list_collab(
    State(state): State<Arc<AppState>>,
    Extension(lobby): Extension<Arc<CollabLobby>>,
    headers: HeaderMap,
) -> Result<Json<CollabSessionsListResponse>, StoreError> {
    let _user = require_user(&state, &headers).await?;
    let sessions = lobby.list_active()?;
    Ok(Json(CollabSessionsListResponse { sessions }))
}

async fn get_collab(
    State(state): State<Arc<AppState>>,
    Extension(lobby): Extension<Arc<CollabLobby>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> Result<Json<CollabSessionEntry>, StoreError> {
    let _user = require_user(&state, &headers).await?;
    let entry = lobby.resolve(&code)?;
    Ok(Json(entry))
}

async fn delete_collab(
    State(state): State<Arc<AppState>>,
    Extension(lobby): Extension<Arc<CollabLobby>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> Result<Json<CollabDeleteResponse>, StoreError> {
    let user = require_user(&state, &headers).await?;
    let removed = lobby.remove(&user, &code)?;
    Ok(Json(CollabDeleteResponse { ok: true, removed }))
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let lobby = Arc::new(CollabLobby::new());
    let upload_routes = Router::new()
        .route(
            "/api/v1/blobs/{sha256}",
            put(upload_blob).get(download_blob),
        )
        .route(
            "/api/v1/sessions/{session_uuid}/blocks",
            put(upload_session_blocks).get(download_session_blocks),
        )
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES));

    let json_routes = Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/users", get(list_users))
        .route("/api/v1/blobs/missing", post(missing_blobs))
        .route("/api/v1/sync/push", post(sync_push))
        .route("/api/v1/sync/pull", get(sync_pull))
        .route(
            "/api/v1/collab/sessions",
            get(list_collab).post(publish_collab),
        )
        .route(
            "/api/v1/collab/sessions/{code}",
            get(get_collab).delete(delete_collab),
        )
        .layer(Extension(lobby))
        .layer(DefaultBodyLimit::max(MAX_JSON_BODY_BYTES));

    upload_routes.merge(json_routes).with_state(state)
}
