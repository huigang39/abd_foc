use super::*;
use rusqlite::{Connection, OptionalExtension, params};

pub(super) const FILES: [(&str, &str, &str); 4] = [
    ("main", "logs", "logs.sqlite3"),
    ("settings", "parameters", "parameters.sqlite3"),
    ("calibration", "calibration", "calibration.sqlite3"),
    ("scope", device_sn::SCOPE_DIR, "scope.sqlite3"),
];

fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(super) struct Store {
    db: Connection,
    pub id: i64,
    saved: i64,
    cached_layout: Option<(Vec<String>, i64)>,
}

impl Store {
    pub fn open(dir: &Path, sn: Option<&str>, project: &str, transport: &str) -> Result<Self> {
        let mut paths = Vec::new();
        for (_, category, file) in FILES {
            let parent = dir.join(category);
            checked_directory(&parent)?;
            let path = parent.join(file);
            if let Ok(meta) = fs::symlink_metadata(&path)
                && (!meta.is_file() || linked(&meta))
            {
                return Err(format!("数据库路径不是普通文件 {}", path.display()).into());
            }
            paths.push(path);
        }
        let db = Connection::open(&paths[0])?;
        db.busy_timeout(Duration::from_millis(5000))?;
        let _ = db.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA temp_store = MEMORY;",
        );
        for ((alias, _, _), path) in FILES.iter().zip(&paths).skip(1) {
            db.execute(
                &format!("ATTACH DATABASE ?1 AS {alias}"),
                [path.to_str().ok_or("数据库路径无效")?],
            )?;
            let _ = db.execute_batch(&format!(
                "PRAGMA {alias}.journal_mode = WAL; PRAGMA {alias}.synchronous = NORMAL;"
            ));
        }
        db.execute_batch(include_str!("schema.sql"))?;
        let max_existing: i64 = db
            .query_row("SELECT COALESCE(MAX(id), 0) FROM sessions", [], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        let id = chrono::Utc::now()
            .timestamp_micros()
            .max(max_existing.saturating_add(1));
        db.execute(
            "INSERT INTO sessions (id,sn,project,transport,started_at) VALUES (?,?,?,?,?)",
            params![id, sn, project, transport, now()],
        )?;
        Ok(Self {
            db,
            id,
            saved: 0,
            cached_layout: None,
        })
    }

    pub(super) fn friction_reports(&self) -> Result<FrictionReports> {
        let mut reports = FrictionReports::new();
        let mut query = self.db.prepare(
            "SELECT friction_json FROM calibration.runs WHERE friction_json IS NOT NULL ORDER BY id",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            if let Ok(raw) = row.get::<_, String>(0)
                && let Ok(report) = serde_json::from_str(&raw)
            {
                remember_friction(&mut reports, &report);
            }
        }
        Ok(reports)
    }

    fn write(&mut self, msg: Message) -> Result<()> {
        let id = self.id;
        match msg {
            Message::Connected(at) => {
                self.db.execute(
                    "UPDATE sessions SET connected_at=? WHERE id=?",
                    params![at, id],
                )?;
            }
            Message::Event(entry) => {
                self.db.execute("INSERT INTO events(session_id,recorded_at,time_s,level,source,message) VALUES (?,?,?,?,?,?)",
                    params![id, format!("{} {}",entry.date,entry.timestamp),entry.time_s, entry.level,entry.source,entry.message])?;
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
                        "SELECT entries_json FROM settings.snapshots ORDER BY id DESC LIMIT 1",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;
                if previous.as_ref() != Some(&json) {
                    self.db.execute("INSERT INTO settings.snapshots(session_id,recorded_at,action,source,entries_json) VALUES (?,?,?,?,?)",
                        params![id,now(),action,source,json])?;
                }
            }
            Message::Block {
                channels,
                first,
                values,
            } => {
                let width = channels.len() + 1;
                let n = values.len() / width;
                let payload = codec::encode(&values, width)?;
                let layout = if let Some((ref cached_channels, layout_id)) = self.cached_layout
                    && *cached_channels == channels
                {
                    layout_id
                } else {
                    let json = serde_json::to_string(&channels)?;
                    let existing: Option<i64> = self
                        .db
                        .query_row(
                            "SELECT id FROM scope.layouts WHERE channels_json=?",
                            [&json],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let resolved = if let Some(layout_id) = existing {
                        layout_id
                    } else {
                        self.db.execute(
                            "INSERT INTO scope.layouts(channels_json) VALUES (?)",
                            [&json],
                        )?;
                        self.db.last_insert_rowid()
                    };
                    self.cached_layout = Some((channels, resolved));
                    resolved
                };
                self.db.execute("INSERT INTO scope.blocks(session_id,first_row,nrows,start_s,end_s,layout_id,codec,payload) VALUES (?,?,?,?,?,?,?,?)",
                    params![id,first,n as i64,values[0],values[(n-1)*width],layout,codec::CODEC,payload])?;
                self.saved += n as i64;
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
                let json = friction.map(|v| serde_json::to_string(&v)).transpose()?;
                self.db.execute("INSERT INTO calibration.runs(session_id,recorded_at,workflow,variant,first_row,end_row,friction_json,curve_json) VALUES (?,?,?,?,?,?,?,?)",
                   params![id,now(),workflow,variant,first,end,json,serde_json::to_string(&spec)?])?;
            }
        }
        Ok(())
    }

    pub fn run(mut self, rx: mpsc::Receiver<Message>, error: Arc<OnceLock<String>>) {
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
                    if let Err(e) = self.write(msg) {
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
                && let Err(e) = self.write(msg)
            {
                let _ = error.set(format!("设备记录写入失败, {e}"));
            }
        }
        if let Err(e) = self.db.execute(
            "UPDATE sessions SET ended_at=?,samples=?,recording_error=? WHERE id=?",
            params![now(), self.saved, error.get(), self.id],
        ) {
            let _ = error.set(format!("结束设备记录失败, {e}"));
        }
        for (alias, _, _) in FILES {
            let _ = self.db.execute_batch(&format!(
                "PRAGMA {alias}.wal_checkpoint(TRUNCATE); PRAGMA {alias}.journal_mode = DELETE;"
            ));
        }
    }
}
