use super::*;
use rt_shared::cloud_sync::{ensure_schema, machine_id, new_uuid_v7, now_ms};
use rusqlite::{Connection, OptionalExtension, params};

fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(super) struct Store {
    db: Connection,
    pub id: i64,
    model: String,
    unit_sn: String,
    saved: i64,
    blocks_total: i64,
    blocks_bytes: i64,
    last_wal_checkpoint_block: i64,
    event_seq: i64,
    snapshot_seq: i64,
    run_seq: i64,
    cached_layout: Option<(u64, Arc<[String]>, i64)>,
}

impl Store {
    pub fn open(
        db_path: &Path,
        model: &str,
        sn: Option<&str>,
        project: &str,
        transport: &str,
    ) -> Result<Self> {
        let parent = db_path.parent().ok_or("数据库目录路径无效")?;
        checked_directory(parent)?;
        if let Ok(meta) = fs::symlink_metadata(db_path)
            && (!meta.is_file() || linked(&meta))
        {
            return Err(format!("数据库路径不是普通文件 {}", db_path.display()).into());
        }
        let db = Connection::open(db_path)?;
        db.busy_timeout(Duration::from_millis(5000))?;
        let _ = db.execute_batch(
            "PRAGMA trusted_schema = OFF;
             PRAGMA foreign_keys = ON;
             PRAGMA auto_vacuum = NONE;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;",
        );
        ensure_schema(&db)?;
        let origin = machine_id(&db)?;
        let session_uuid = new_uuid_v7();
        let unit_sn = sn.unwrap_or(device_sn::UNASSIGNED).to_owned();
        let started_at = now();
        let ts_ms = now_ms();
        db.execute(
            "INSERT OR IGNORE INTO units(model, unit_sn, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![model, &unit_sn, &started_at, ts_ms],
        )?;
        let max_existing: i64 = db
            .query_row("SELECT COALESCE(MAX(id), 0) FROM sessions", [], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        let id = chrono::Utc::now()
            .timestamp_micros()
            .max(max_existing.saturating_add(1));
        db.execute(
            "INSERT INTO sessions (
                id, session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                started_at, updated_at, blocks_total, blocks_bytes, blocks_remote_ready, blocks_local_cached
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 0, 0, 1)",
            params![
                id,
                session_uuid,
                origin,
                model,
                &unit_sn,
                sn,
                project,
                transport,
                started_at,
                ts_ms
            ],
        )?;
        Ok(Self {
            db,
            id,
            model: model.to_owned(),
            unit_sn,
            saved: 0,
            blocks_total: 0,
            blocks_bytes: 0,
            last_wal_checkpoint_block: 0,
            event_seq: 0,
            snapshot_seq: 0,
            run_seq: 0,
            cached_layout: None,
        })
    }

    pub(super) fn friction_reports(&self) -> Result<FrictionReports> {
        let mut reports = FrictionReports::new();
        let mut query = self.db.prepare(
            "SELECT r.friction_json
             FROM runs r
             JOIN sessions s ON s.id = r.session_id
             WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL AND r.friction_json IS NOT NULL
             ORDER BY r.id",
        )?;
        let mut rows = query.query(params![&self.model, &self.unit_sn])?;
        while let Some(row) = rows.next()? {
            if let Ok(raw) = row.get::<_, String>(0)
                && let Ok(report) = serde_json::from_str(&raw)
            {
                remember_friction(&mut reports, &report);
            }
        }
        Ok(reports)
    }

    fn write(&mut self, msg: Message, recycle_tx: &mpsc::SyncSender<Vec<f64>>) -> Result<()> {
        let id = self.id;
        match msg {
            Message::Connected(at) => {
                self.db.execute(
                    "UPDATE sessions SET connected_at=? WHERE id=?",
                    params![at, id],
                )?;
            }
            Message::Event(entry) => {
                self.event_seq += 1;
                self.db.execute(
                    "INSERT INTO events(session_id,seq,recorded_at,time_s,level,source,message) VALUES (?,?,?,?,?,?,?)",
                    params![
                        id,
                        self.event_seq,
                        format!("{} {}", entry.date, entry.timestamp),
                        entry.time_s,
                        entry.level,
                        entry.source,
                        entry.message
                    ],
                )?;
            }
            Message::Snapshot {
                action,
                source,
                entries,
            } => {
                let json = serde_json::to_string(&entries)?;
                let previous: Option<String> = self
                    .db
                    .query_row(
                        "SELECT sn.entries_json
                         FROM snapshots sn
                         JOIN sessions s ON s.id = sn.session_id
                         WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                         ORDER BY sn.id DESC LIMIT 1",
                        params![&self.model, &self.unit_sn],
                        |r| r.get(0),
                    )
                    .optional()?;
                if previous.as_ref() != Some(&json) {
                    self.snapshot_seq += 1;
                    self.db.execute(
                        "INSERT INTO snapshots(session_id,seq,recorded_at,action,source,entries_json) VALUES (?,?,?,?,?,?)",
                        params![id, self.snapshot_seq, now(), action, source, json],
                    )?;
                }
            }
            Message::Block {
                channel_version,
                channels,
                first,
                mut values,
            } => {
                let width = channels.len() + 1;
                let n = values.len() / width;
                let payload = codec::encode(&values, width)?;
                let layout = if let Some((cached_ver, ref cached_channels, layout_id)) =
                    self.cached_layout
                    && ((channel_version != 0 && cached_ver == channel_version)
                        || Arc::ptr_eq(cached_channels, &channels)
                        || cached_channels.as_ref() == channels.as_ref())
                {
                    layout_id
                } else {
                    let json = serde_json::to_string(channels.as_ref())?;
                    let existing: Option<i64> = self
                        .db
                        .query_row(
                            "SELECT id FROM layouts WHERE channels_json=?",
                            [&json],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let resolved = if let Some(layout_id) = existing {
                        layout_id
                    } else {
                        self.db
                            .execute("INSERT INTO layouts(channels_json) VALUES (?)", [&json])?;
                        self.db.last_insert_rowid()
                    };
                    self.cached_layout = Some((channel_version, channels, resolved));
                    resolved
                };
                let payload_bytes = payload.len() as i64;
                let start_s = values[0];
                let end_s = values[(n - 1) * width];
                values.clear();
                let _ = recycle_tx.try_send(values);
                self.db.execute(
                    "INSERT INTO blocks(session_id,first_row,nrows,start_s,end_s,layout_id,codec,payload_bytes,payload) VALUES (?,?,?,?,?,?,?,?,?)",
                    params![
                        id,
                        first,
                        n as i64,
                        start_s,
                        end_s,
                        layout,
                        codec::CODEC,
                        payload_bytes,
                        payload
                    ],
                )?;
                self.saved += n as i64;
                self.blocks_total += 1;
                self.blocks_bytes += payload_bytes;
            }
            Message::Curve {
                workflow,
                variant,
                first,
                end,
                friction,
                spec,
            } => {
                if self.saved < end {
                    return Err("校准采样未完整写入".into());
                }
                self.run_seq += 1;
                let json = friction.map(|v| serde_json::to_string(&v)).transpose()?;
                self.db.execute(
                    "INSERT INTO runs(session_id,seq,recorded_at,workflow,variant,first_row,end_row,friction_json,curve_json) VALUES (?,?,?,?,?,?,?,?,?)",
                    params![
                        id,
                        self.run_seq,
                        now(),
                        workflow,
                        variant,
                        first,
                        end,
                        json,
                        serde_json::to_string(&spec)?
                    ],
                )?;
            }
        }
        Ok(())
    }

    pub fn run(
        mut self,
        rx: mpsc::Receiver<Message>,
        recycle_tx: mpsc::SyncSender<Vec<f64>>,
        error: Arc<OnceLock<String>>,
    ) {
        while let Ok(first) = rx.recv() {
            let mut batch = Vec::with_capacity(32);
            batch.push(first);
            while batch.len() < 32 {
                match rx.try_recv() {
                    Ok(next) => batch.push(next),
                    Err(_) => break,
                }
            }
            if batch.len() > 1 {
                if let Err(e) = self.db.execute_batch("BEGIN IMMEDIATE;") {
                    let _ = error.set(format!("设备记录事务启动失败, {e}"));
                    continue;
                }
                let mut batch_err = None;
                for msg in batch {
                    if let Err(e) = self.write(msg, &recycle_tx) {
                        batch_err = Some(format!("设备记录写入失败, {e}"));
                        break;
                    }
                }
                if let Some(msg) = batch_err {
                    let _ = self.db.execute_batch("ROLLBACK;");
                    let _ = error.set(msg);
                } else if let Err(e) = self.db.execute_batch("COMMIT;") {
                    let _ = self.db.execute_batch("ROLLBACK;");
                    let _ = error.set(format!("设备记录事务提交失败, {e}"));
                }
            } else if let Some(msg) = batch.pop()
                && let Err(e) = self.write(msg, &recycle_tx)
            {
                let _ = error.set(format!("设备记录写入失败, {e}"));
            }
            if self.blocks_total - self.last_wal_checkpoint_block >= 256 {
                self.last_wal_checkpoint_block = self.blocks_total;
                let _ = self.db.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
            }
        }
        if let Err(e) = self.db.execute(
            "UPDATE sessions
             SET ended_at = ?1,
                 samples = ?2,
                 recording_error = ?3,
                 updated_at = ?4,
                 blocks_total = ?5,
                 blocks_bytes = ?6,
                 blocks_local_cached = 1,
                 synced_at = NULL
             WHERE id = ?7",
            params![
                now(),
                self.saved,
                error.get(),
                now_ms(),
                self.blocks_total,
                self.blocks_bytes,
                self.id
            ],
        ) {
            let _ = error.set(format!("结束设备记录失败, {e}"));
        }
        let _ = self
            .db
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE;");
    }
}
