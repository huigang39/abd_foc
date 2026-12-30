use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub ok: bool,
    pub storage: String,
    pub server_time_ms: i64,
    #[serde(default)]
    pub auth_required: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub invite_code: Option<String>,
    pub machine_id: String,
    #[serde(default)]
    pub machine_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    pub machine_id: String,
    #[serde(default)]
    pub machine_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthResponse {
    pub token: String,
    pub expires_at: i64,
    pub user: AuthUser,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub created_at: i64,
    pub uploaded_sessions: i64,
    pub uploaded_docs: i64,
    pub uploaded_blobs: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsersListResponse {
    pub users: Vec<UserSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingBlobsRequest {
    pub sha256s: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingBlobsResponse {
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobUploadResponse {
    pub sha256: String,
    pub bytes: i64,
    pub cloud_key: String,
    #[serde(default)]
    pub uploaded_by_user_id: Option<String>,
    #[serde(default)]
    pub uploaded_by_username: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionBlocksUploadResponse {
    pub session_uuid: String,
    pub blocks_total: i64,
    pub blocks_bytes: i64,
    pub cloud_key: String,
    #[serde(default)]
    pub uploaded_by_user_id: Option<String>,
    #[serde(default)]
    pub uploaded_by_username: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteUnit {
    pub model: String,
    pub unit_sn: String,
    pub created_at: String,
    pub updated_at: i64,
    #[serde(default)]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub uploaded_by_user_id: Option<String>,
    #[serde(default)]
    pub uploaded_by_username: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelDoc {
    pub doc_uuid: String,
    pub model_name: String,
    pub file_name: String,
    pub sha256: String,
    pub bytes: i64,
    pub blob_created_at: i64,
    #[serde(default)]
    pub cloud_key: Option<String>,
    pub added_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub uploaded_by_user_id: Option<String>,
    #[serde(default)]
    pub uploaded_by_username: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEvent {
    pub seq: i64,
    pub recorded_at: String,
    #[serde(default)]
    pub time_s: Option<f64>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSnapshot {
    pub seq: i64,
    pub recorded_at: String,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    pub entries_json: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRun {
    pub seq: i64,
    pub recorded_at: String,
    pub workflow: String,
    #[serde(default)]
    pub variant: Option<String>,
    pub first_row: i64,
    pub end_row: i64,
    #[serde(default)]
    pub friction_json: Option<String>,
    #[serde(default)]
    pub curve_json: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSession {
    pub session_uuid: String,
    #[serde(default)]
    pub origin_machine: String,
    pub model: String,
    pub unit_sn: String,
    #[serde(default)]
    pub sn: Option<String>,
    pub project: String,
    pub transport: String,
    pub started_at: String,
    #[serde(default)]
    pub connected_at: Option<String>,
    #[serde(default)]
    pub ended_at: Option<String>,
    #[serde(default)]
    pub samples: i64,
    #[serde(default)]
    pub recording_error: Option<String>,
    pub updated_at: i64,
    #[serde(default)]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub blocks_total: i64,
    #[serde(default)]
    pub blocks_bytes: i64,
    #[serde(default)]
    pub blocks_remote_ready: bool,
    #[serde(default)]
    pub blocks_cloud_key: Option<String>,
    #[serde(default)]
    pub uploaded_by_user_id: Option<String>,
    #[serde(default)]
    pub uploaded_by_username: Option<String>,
    #[serde(default)]
    pub events: Vec<RemoteEvent>,
    #[serde(default)]
    pub snapshots: Vec<RemoteSnapshot>,
    #[serde(default)]
    pub runs: Vec<RemoteRun>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPushRequest {
    pub machine_id: String,
    #[serde(default)]
    pub units: Vec<RemoteUnit>,
    #[serde(default)]
    pub model_docs: Vec<RemoteModelDoc>,
    #[serde(default)]
    pub sessions: Vec<RemoteSession>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPushResponse {
    pub server_seq: i64,
    pub accepted_units: usize,
    pub accepted_docs: usize,
    pub accepted_sessions: usize,
    #[serde(default)]
    pub uploaded_by_user_id: Option<String>,
    #[serde(default)]
    pub uploaded_by_username: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPullResponse {
    #[serde(default)]
    pub units: Vec<RemoteUnit>,
    #[serde(default)]
    pub model_docs: Vec<RemoteModelDoc>,
    #[serde(default)]
    pub sessions: Vec<RemoteSession>,
    pub next_seq: i64,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    pub server_url: String,
    pub auth_token: String,
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub user_role: String,
    pub auto_sync: bool,
    pub machine_id: String,
}

impl SyncConfig {
    pub fn has_server(&self) -> bool {
        !self.server_url.trim().is_empty()
    }

    pub fn is_logged_in(&self) -> bool {
        self.has_server() && !self.auth_token.trim().is_empty()
    }

    pub fn normalized_url(&self) -> String {
        self.server_url.trim().trim_end_matches('/').to_owned()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub configured: bool,
    pub logged_in: bool,
    pub server_url: String,
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub user_role: String,
    pub machine_id: String,
    pub last_pull_seq: i64,
    pub last_sync_at: i64,
    pub pending_units: usize,
    pub pending_docs: usize,
    pub pending_blobs: usize,
    pub pending_sessions: usize,
    pub pending_block_bundles: usize,
    pub remote_uncached_sessions: usize,
    pub remote_uncached_docs: usize,
}

impl SyncStatus {
    pub fn pending_total(&self) -> usize {
        self.pending_units
            + self.pending_docs
            + self.pending_blobs
            + self.pending_sessions
            + self.pending_block_bundles
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub uploaded_blobs: usize,
    pub uploaded_block_bundles: usize,
    pub pushed_units: usize,
    pub pushed_docs: usize,
    pub pushed_sessions: usize,
    pub pulled_units: usize,
    pub pulled_docs: usize,
    pub pulled_sessions: usize,
    pub server_seq: i64,
    pub elapsed_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollabPublishRequest {
    #[serde(default)]
    pub short_code: Option<String>,
    pub ticket: String,
    pub host_label: String,
    #[serde(default)]
    pub device_summary: String,
    pub permission: String,
    #[serde(default)]
    pub peer_count: usize,
    pub machine_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollabSessionEntry {
    pub short_code: String,
    pub display_code: String,
    pub host_label: String,
    pub device_summary: String,
    pub permission: String,
    pub peer_count: usize,
    pub owner_user_id: String,
    pub owner_username: String,
    pub owner_display_name: String,
    pub machine_id: String,
    pub updated_at: i64,
    pub expires_at: i64,
    #[serde(default)]
    pub ticket: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollabSessionsListResponse {
    pub sessions: Vec<CollabSessionEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollabDeleteResponse {
    pub ok: bool,
    pub removed: bool,
}

pub fn normalize_collab_short_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 16 || trimmed.contains(':') {
        return None;
    }
    let mut digits = String::with_capacity(6);
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if matches!(ch, '-' | ' ') {
            continue;
        } else {
            return None;
        }
    }
    (digits.len() == 6).then_some(digits)
}

pub fn format_collab_short_code(code: &str) -> String {
    if let Some(norm) = normalize_collab_short_code(code) {
        format!("{}-{}", &norm[..3], &norm[3..])
    } else {
        code.trim().to_owned()
    }
}
