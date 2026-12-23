CREATE TABLE IF NOT EXISTS sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS doc_blobs (
    sha256 TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    data BLOB,
    cloud_key TEXT,
    synced_at INTEGER,
    uploaded_by_user_id TEXT,
    uploaded_by_username TEXT
);
CREATE TABLE IF NOT EXISTS model_docs (
    id INTEGER PRIMARY KEY,
    doc_uuid TEXT NOT NULL UNIQUE,
    model_name TEXT NOT NULL COLLATE NOCASE,
    file_name TEXT NOT NULL COLLATE NOCASE,
    sha256 TEXT NOT NULL REFERENCES doc_blobs(sha256) ON DELETE RESTRICT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    synced_at INTEGER,
    uploaded_by_user_id TEXT,
    uploaded_by_username TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_model_docs_active_name
    ON model_docs(model_name, file_name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_model_docs_active_sha
    ON model_docs(model_name, sha256) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_model_docs_model
    ON model_docs(model_name, added_at DESC, file_name);
CREATE INDEX IF NOT EXISTS idx_model_docs_sha256
    ON model_docs(sha256);
CREATE TABLE IF NOT EXISTS units (
    model TEXT NOT NULL COLLATE NOCASE,
    unit_sn TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT 0,
    deleted_at INTEGER,
    synced_at INTEGER,
    uploaded_by_user_id TEXT,
    uploaded_by_username TEXT,
    PRIMARY KEY (model, unit_sn)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sessions (
    id INTEGER PRIMARY KEY,
    session_uuid TEXT NOT NULL UNIQUE,
    origin_machine TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL COLLATE NOCASE,
    unit_sn TEXT NOT NULL,
    sn TEXT,
    project TEXT NOT NULL,
    transport TEXT NOT NULL,
    started_at TEXT NOT NULL,
    connected_at TEXT,
    ended_at TEXT,
    samples INTEGER NOT NULL DEFAULT 0,
    recording_error TEXT,
    updated_at INTEGER NOT NULL DEFAULT 0,
    deleted_at INTEGER,
    synced_at INTEGER,
    blocks_total INTEGER NOT NULL DEFAULT 0,
    blocks_bytes INTEGER NOT NULL DEFAULT 0,
    blocks_remote_ready INTEGER NOT NULL DEFAULT 0,
    blocks_local_cached INTEGER NOT NULL DEFAULT 1,
    blocks_cloud_key TEXT,
    uploaded_by_user_id TEXT,
    uploaded_by_username TEXT
);
CREATE INDEX IF NOT EXISTS sessions_by_unit ON sessions(model, unit_sn, id DESC);
CREATE INDEX IF NOT EXISTS sessions_by_sync ON sessions(synced_at, updated_at);
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY,
    session_id INTEGER NOT NULL,
    seq INTEGER NOT NULL DEFAULT 0,
    recorded_at TEXT NOT NULL,
    time_s REAL,
    level TEXT,
    source TEXT,
    message TEXT
);
CREATE INDEX IF NOT EXISTS events_by_session ON events(session_id);
CREATE VIEW IF NOT EXISTS errors AS
    SELECT * FROM events WHERE level IN ('warn','warning','error','danger');
CREATE TABLE IF NOT EXISTS snapshots (
    id INTEGER PRIMARY KEY,
    session_id INTEGER NOT NULL,
    seq INTEGER NOT NULL DEFAULT 0,
    recorded_at TEXT NOT NULL,
    action TEXT,
    source TEXT,
    entries_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS snapshots_by_session ON snapshots(session_id);
CREATE TABLE IF NOT EXISTS runs (
    id INTEGER PRIMARY KEY,
    session_id INTEGER NOT NULL,
    seq INTEGER NOT NULL DEFAULT 0,
    recorded_at TEXT NOT NULL,
    workflow TEXT NOT NULL,
    variant TEXT,
    first_row INTEGER NOT NULL,
    end_row INTEGER NOT NULL,
    friction_json TEXT,
    curve_json TEXT
);
CREATE INDEX IF NOT EXISTS runs_by_session ON runs(session_id);
CREATE TABLE IF NOT EXISTS layouts (
    id INTEGER PRIMARY KEY,
    channels_json TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS blocks (
    session_id INTEGER NOT NULL,
    first_row INTEGER NOT NULL,
    nrows INTEGER NOT NULL,
    start_s REAL,
    end_s REAL,
    layout_id INTEGER NOT NULL,
    codec TEXT NOT NULL,
    payload_bytes INTEGER NOT NULL DEFAULT 0,
    payload BLOB NOT NULL,
    PRIMARY KEY (session_id, first_row)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS blocks_by_session_time
    ON blocks(session_id, start_s, end_s, nrows, layout_id, payload_bytes);
