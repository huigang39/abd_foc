CREATE TABLE IF NOT EXISTS runs (
    id TEXT PRIMARY KEY,
    started_us INTEGER NOT NULL,
    ended_us INTEGER,
    metadata_json TEXT NOT NULL,
    dropped_items INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS streams (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id),
    source TEXT NOT NULL,
    source_session TEXT NOT NULL,
    started_us INTEGER NOT NULL,
    started_monotonic_us INTEGER NOT NULL,
    UNIQUE(run_id, source, source_session)
);
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id),
    source TEXT NOT NULL,
    wall_us INTEGER NOT NULL,
    monotonic_us INTEGER NOT NULL,
    kind TEXT NOT NULL,
    level TEXT NOT NULL,
    message TEXT NOT NULL,
    details TEXT NOT NULL,
    data_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS events_timeline ON events(run_id, monotonic_us);
CREATE TABLE IF NOT EXISTS samples (
    id INTEGER PRIMARY KEY,
    stream_id INTEGER NOT NULL REFERENCES streams(id),
    time_s REAL NOT NULL,
    wall_us INTEGER NOT NULL,
    monotonic_us INTEGER NOT NULL,
    device_sequence INTEGER NOT NULL,
    device_time_us INTEGER NOT NULL,
    iq_a REAL,
    speed_rpm REAL,
    target_rpm REAL,
    bus_v REAL,
    motor_position_rad REAL,
    output_position_rad REAL,
    position_rad REAL,
    electromagnetic_torque_nm REAL,
    load_torque_nm REAL,
    inverter_temperature_c REAL,
    motor_temperature_c REAL,
    temperature_protection INTEGER NOT NULL,
    temperature_warnings INTEGER NOT NULL,
    command_speed_rpm REAL,
    command_iq_a REAL,
    command_position_rad REAL,
    command_torque_nm REAL,
    command_mode INTEGER,
    command_controlword INTEGER,
    command_sequence INTEGER,
    command_live INTEGER,
    variables_le BLOB NOT NULL,
    channels_le BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS samples_timeline ON samples(stream_id, monotonic_us);
CREATE TABLE IF NOT EXISTS variables (
    stream_id INTEGER NOT NULL REFERENCES streams(id),
    variable_id TEXT NOT NULL,
    definition_json TEXT NOT NULL,
    PRIMARY KEY(stream_id, variable_id)
);

