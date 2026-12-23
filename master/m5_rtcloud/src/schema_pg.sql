CREATE SEQUENCE IF NOT EXISTS sync_seq START 1;

CREATE TABLE IF NOT EXISTS users (
    user_id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'member',
    created_at BIGINT NOT NULL,
    disabled_at BIGINT
);

CREATE TABLE IF NOT EXISTS auth_tokens (
    token_hash TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    machine_id TEXT NOT NULL,
    machine_name TEXT NOT NULL DEFAULT '',
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL,
    revoked_at BIGINT
);
CREATE INDEX IF NOT EXISTS idx_auth_tokens_user ON auth_tokens(user_id);

CREATE TABLE IF NOT EXISTS doc_blobs (
    sha256 TEXT PRIMARY KEY,
    bytes BIGINT NOT NULL,
    created_at BIGINT NOT NULL,
    cloud_key TEXT NOT NULL,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_doc_blobs_uploader ON doc_blobs(uploaded_by_user_id);

CREATE TABLE IF NOT EXISTS units (
    model TEXT NOT NULL,
    unit_sn TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at BIGINT NOT NULL,
    deleted_at BIGINT,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    server_seq BIGINT NOT NULL,
    PRIMARY KEY (model, unit_sn)
);
CREATE INDEX IF NOT EXISTS idx_units_seq ON units(server_seq);

CREATE TABLE IF NOT EXISTS model_docs (
    doc_uuid TEXT PRIMARY KEY,
    model_name TEXT NOT NULL,
    file_name TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    bytes BIGINT NOT NULL,
    blob_created_at BIGINT NOT NULL,
    cloud_key TEXT,
    added_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    deleted_at BIGINT,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    server_seq BIGINT NOT NULL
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
    samples BIGINT NOT NULL DEFAULT 0,
    recording_error TEXT,
    updated_at BIGINT NOT NULL,
    deleted_at BIGINT,
    blocks_total BIGINT NOT NULL DEFAULT 0,
    blocks_bytes BIGINT NOT NULL DEFAULT 0,
    blocks_remote_ready BOOLEAN NOT NULL DEFAULT FALSE,
    blocks_cloud_key TEXT,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    server_seq BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_seq ON sessions(server_seq);
CREATE INDEX IF NOT EXISTS idx_sessions_uploader ON sessions(uploaded_by_user_id);

CREATE TABLE IF NOT EXISTS session_blocks_staging (
    session_uuid TEXT PRIMARY KEY,
    blocks_total BIGINT NOT NULL,
    blocks_bytes BIGINT NOT NULL,
    cloud_key TEXT NOT NULL,
    uploaded_by_user_id TEXT NOT NULL,
    uploaded_by_username TEXT NOT NULL,
    uploaded_at BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_events (
    session_uuid TEXT NOT NULL REFERENCES sessions(session_uuid) ON DELETE CASCADE,
    seq BIGINT NOT NULL,
    recorded_at TEXT NOT NULL,
    time_s DOUBLE PRECISION,
    level TEXT,
    source TEXT,
    message TEXT,
    PRIMARY KEY (session_uuid, seq)
);

CREATE TABLE IF NOT EXISTS session_snapshots (
    session_uuid TEXT NOT NULL REFERENCES sessions(session_uuid) ON DELETE CASCADE,
    seq BIGINT NOT NULL,
    recorded_at TEXT NOT NULL,
    action TEXT,
    source TEXT,
    entries_json TEXT NOT NULL,
    PRIMARY KEY (session_uuid, seq)
);

CREATE TABLE IF NOT EXISTS session_runs (
    session_uuid TEXT NOT NULL REFERENCES sessions(session_uuid) ON DELETE CASCADE,
    seq BIGINT NOT NULL,
    recorded_at TEXT NOT NULL,
    workflow TEXT NOT NULL,
    variant TEXT,
    first_row BIGINT NOT NULL,
    end_row BIGINT NOT NULL,
    friction_json TEXT,
    curve_json TEXT,
    PRIMARY KEY (session_uuid, seq)
);
