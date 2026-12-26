use crate::{
    local_fs::LocalFsStore, postgres::PostgresStore, s3::S3Store, sqlite_store::SqliteStore,
};
use axum::{
    Json,
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rt_shared::cloud_sync::{
    AuthResponse, AuthUser, SyncPullResponse, SyncPushRequest, SyncPushResponse, UserSummary,
};
use serde::Serialize;

#[derive(Debug)]
pub enum StoreError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    Internal(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadRequest(m)
            | Self::Unauthorized(m)
            | Self::Forbidden(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::Internal(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for StoreError {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    error: String,
}

impl IntoResponse for StoreError {
    fn into_response(self) -> Response {
        let (code, msg) = match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m),
            Self::Forbidden(m) => (StatusCode::FORBIDDEN, m),
            Self::NotFound(m) => (StatusCode::NOT_FOUND, m),
            Self::Conflict(m) => (StatusCode::CONFLICT, m),
            Self::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, m),
        };
        (code, Json(ErrorBody { error: msg })).into_response()
    }
}

async fn run_blocking<T, F>(f: F) -> Result<T, StoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, StoreError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| StoreError::Internal(format!("后台存储任务异常: {e}")))?
}

pub enum MetadataBackend {
    Postgres(PostgresStore),
    Sqlite(SqliteStore),
}

impl MetadataBackend {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Postgres(_) => "postgres",
            Self::Sqlite(_) => "sqlite",
        }
    }

    pub async fn register_user(
        &self,
        username: &str,
        display_name: &str,
        password_hash: &str,
        machine_id: &str,
        machine_name: &str,
    ) -> Result<AuthResponse, StoreError> {
        match self {
            Self::Postgres(pg) => {
                pg.register_user(
                    username,
                    display_name,
                    password_hash,
                    machine_id,
                    machine_name,
                )
                .await
            }
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let u = username.to_owned();
                let d = display_name.to_owned();
                let p = password_hash.to_owned();
                let mid = machine_id.to_owned();
                let mname = machine_name.to_owned();
                run_blocking(move || store.register_user(&u, &d, &p, &mid, &mname)).await
            }
        }
    }

    pub async fn login_user(
        &self,
        username: &str,
        password: &str,
        machine_id: &str,
        machine_name: &str,
    ) -> Result<AuthResponse, StoreError> {
        match self {
            Self::Postgres(pg) => {
                pg.login_user(username, password, machine_id, machine_name)
                    .await
            }
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let u = username.to_owned();
                let p = password.to_owned();
                let mid = machine_id.to_owned();
                let mname = machine_name.to_owned();
                run_blocking(move || store.login_user(&u, &p, &mid, &mname)).await
            }
        }
    }

    pub async fn authenticate_token(&self, token_hash: &str) -> Result<AuthUser, StoreError> {
        match self {
            Self::Postgres(pg) => pg.authenticate_token(token_hash).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let th = token_hash.to_owned();
                run_blocking(move || store.authenticate_token(&th)).await
            }
        }
    }

    pub async fn revoke_token(&self, token_hash: &str) -> Result<(), StoreError> {
        match self {
            Self::Postgres(pg) => pg.revoke_token(token_hash).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let th = token_hash.to_owned();
                run_blocking(move || store.revoke_token(&th)).await
            }
        }
    }

    pub async fn list_users(&self) -> Result<Vec<UserSummary>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.list_users().await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                run_blocking(move || store.list_users()).await
            }
        }
    }

    pub async fn missing_blobs(&self, sha256s: Vec<String>) -> Result<Vec<String>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.missing_blobs(&sha256s).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                run_blocking(move || store.missing_blobs(&sha256s)).await
            }
        }
    }

    pub async fn record_blob(
        &self,
        sha256: &str,
        bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        match self {
            Self::Postgres(pg) => pg.record_blob(sha256, bytes, cloud_key, user).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let sha = sha256.to_owned();
                let key = cloud_key.to_owned();
                let u = user.clone();
                run_blocking(move || store.record_blob(&sha, bytes, &key, &u)).await
            }
        }
    }

    pub async fn blob_cloud_key(&self, sha256: &str) -> Result<Option<String>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.blob_cloud_key(sha256).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let sha = sha256.to_owned();
                run_blocking(move || store.blob_cloud_key(&sha)).await
            }
        }
    }

    pub async fn mark_session_blocks_ready(
        &self,
        session_uuid: &str,
        blocks_total: i64,
        blocks_bytes: i64,
        cloud_key: &str,
        user: &AuthUser,
    ) -> Result<(), StoreError> {
        match self {
            Self::Postgres(pg) => {
                pg.mark_session_blocks_ready(
                    session_uuid,
                    blocks_total,
                    blocks_bytes,
                    cloud_key,
                    user,
                )
                .await
            }
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let su = session_uuid.to_owned();
                let key = cloud_key.to_owned();
                let u = user.clone();
                run_blocking(move || {
                    store.mark_session_blocks_ready(&su, blocks_total, blocks_bytes, &key, &u)
                })
                .await
            }
        }
    }

    pub async fn session_blocks_key(
        &self,
        session_uuid: &str,
    ) -> Result<Option<String>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.session_blocks_key(session_uuid).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                let su = session_uuid.to_owned();
                run_blocking(move || store.session_blocks_key(&su)).await
            }
        }
    }

    pub async fn push_sync(
        &self,
        req: SyncPushRequest,
        user: AuthUser,
    ) -> Result<SyncPushResponse, StoreError> {
        match self {
            Self::Postgres(pg) => pg.push_sync(&req, &user).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                run_blocking(move || store.push_sync(&req, &user)).await
            }
        }
    }

    pub async fn pull_sync(
        &self,
        since: i64,
        limit: usize,
    ) -> Result<SyncPullResponse, StoreError> {
        match self {
            Self::Postgres(pg) => pg.pull_sync(since, limit).await,
            Self::Sqlite(sq) => {
                let store = sq.clone();
                run_blocking(move || store.pull_sync(since, limit)).await
            }
        }
    }
}

pub enum ObjectBackend {
    S3(S3Store),
    LocalFs(LocalFsStore),
}

impl ObjectBackend {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::S3(_) => "s3",
            Self::LocalFs(_) => "local_fs",
        }
    }

    pub async fn put_blob(&self, key: &str, data: Bytes) -> Result<(), StoreError> {
        match self {
            Self::S3(s3) => s3.put_blob(key, data).await,
            Self::LocalFs(fs) => fs.put_blob(key, data).await,
        }
    }

    pub async fn get_blob(&self, key: &str) -> Result<Option<Bytes>, StoreError> {
        match self {
            Self::S3(s3) => s3.get_blob(key).await,
            Self::LocalFs(fs) => fs.get_blob(key).await,
        }
    }
}
