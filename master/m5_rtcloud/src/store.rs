use crate::{
    local_fs::LocalFsStore, postgres::PostgresStore, s3::S3Store, sqlite_store::SqliteStore,
};
use axum::{
    Json,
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
            Self::Sqlite(sq) => sq.register_user(
                username,
                display_name,
                password_hash,
                machine_id,
                machine_name,
            ),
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
            Self::Sqlite(sq) => sq.login_user(username, password, machine_id, machine_name),
        }
    }

    pub async fn authenticate_token(&self, token_hash: &str) -> Result<AuthUser, StoreError> {
        match self {
            Self::Postgres(pg) => pg.authenticate_token(token_hash).await,
            Self::Sqlite(sq) => sq.authenticate_token(token_hash),
        }
    }

    pub async fn revoke_token(&self, token_hash: &str) -> Result<(), StoreError> {
        match self {
            Self::Postgres(pg) => pg.revoke_token(token_hash).await,
            Self::Sqlite(sq) => sq.revoke_token(token_hash),
        }
    }

    pub async fn list_users(&self) -> Result<Vec<UserSummary>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.list_users().await,
            Self::Sqlite(sq) => sq.list_users(),
        }
    }

    pub async fn missing_blobs(&self, sha256s: &[String]) -> Result<Vec<String>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.missing_blobs(sha256s).await,
            Self::Sqlite(sq) => sq.missing_blobs(sha256s),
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
            Self::Sqlite(sq) => sq.record_blob(sha256, bytes, cloud_key, user),
        }
    }

    pub async fn blob_cloud_key(&self, sha256: &str) -> Result<Option<String>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.blob_cloud_key(sha256).await,
            Self::Sqlite(sq) => sq.blob_cloud_key(sha256),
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
            Self::Sqlite(sq) => sq.mark_session_blocks_ready(
                session_uuid,
                blocks_total,
                blocks_bytes,
                cloud_key,
                user,
            ),
        }
    }

    pub async fn session_blocks_key(
        &self,
        session_uuid: &str,
    ) -> Result<Option<String>, StoreError> {
        match self {
            Self::Postgres(pg) => pg.session_blocks_key(session_uuid).await,
            Self::Sqlite(sq) => sq.session_blocks_key(session_uuid),
        }
    }

    pub async fn push_sync(
        &self,
        req: &SyncPushRequest,
        user: &AuthUser,
    ) -> Result<SyncPushResponse, StoreError> {
        match self {
            Self::Postgres(pg) => pg.push_sync(req, user).await,
            Self::Sqlite(sq) => sq.push_sync(req, user),
        }
    }

    pub async fn pull_sync(
        &self,
        since: i64,
        limit: usize,
    ) -> Result<SyncPullResponse, StoreError> {
        match self {
            Self::Postgres(pg) => pg.pull_sync(since, limit).await,
            Self::Sqlite(sq) => sq.pull_sync(since, limit),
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

    pub async fn put_object(&self, key: &str, data: Vec<u8>) -> Result<(), StoreError> {
        match self {
            Self::S3(s3) => s3.put_object(key, data).await,
            Self::LocalFs(fs) => fs.put_object(key, &data).await,
        }
    }

    pub async fn get_object(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
        match self {
            Self::S3(s3) => s3.get_object(key).await,
            Self::LocalFs(fs) => fs.get_object(key).await,
        }
    }
}
