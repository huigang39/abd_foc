CREATE TABLE IF NOT EXISTS sessions (
    id INTEGER PRIMARY KEY, sn TEXT, project TEXT NOT NULL, transport TEXT NOT NULL,
    started_at TEXT NOT NULL, connected_at TEXT, ended_at TEXT, samples INTEGER NOT NULL DEFAULT 0,
    recording_error TEXT
);
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL, recorded_at TEXT NOT NULL,
    time_s REAL, level TEXT, source TEXT, message TEXT
);
CREATE INDEX IF NOT EXISTS events_by_session ON events(session_id);
CREATE VIEW IF NOT EXISTS errors AS
    SELECT * FROM events WHERE level IN ('warn','warning','error','danger');
CREATE TABLE IF NOT EXISTS settings.snapshots (
    id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL, recorded_at TEXT NOT NULL,
    action TEXT, source TEXT, entries_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS settings.snapshots_by_session ON snapshots(session_id);
CREATE TABLE IF NOT EXISTS calibration.runs (
    id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL, recorded_at TEXT NOT NULL,
    workflow TEXT NOT NULL, variant TEXT, first_row INTEGER NOT NULL, end_row INTEGER NOT NULL,
    friction_json TEXT, curve_json TEXT
);
CREATE INDEX IF NOT EXISTS calibration.runs_by_session ON runs(session_id);
CREATE TABLE IF NOT EXISTS scope.layouts (
    id INTEGER PRIMARY KEY, channels_json TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS scope.blocks (
    session_id INTEGER NOT NULL, first_row INTEGER NOT NULL, nrows INTEGER NOT NULL,
    start_s REAL, end_s REAL, layout_id INTEGER NOT NULL, codec TEXT NOT NULL, payload BLOB NOT NULL,
    PRIMARY KEY (session_id,first_row)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS scope.blocks_by_session_time ON blocks(session_id, start_s, end_s);
