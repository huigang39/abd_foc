use super::*;
use rusqlite::{Connection, OpenFlags, params};
use std::io::BufWriter;

pub(super) fn open_ro(db_path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_millis(5000))?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
    Ok(db)
}

fn list(db_path: &Path, model: &str, unit_sn: &str) -> Result<Value> {
    let db = open_ro(db_path)?;
    let mut query = db.prepare(
        "SELECT id, sn, started_at, connected_at, ended_at, samples, recording_error
         FROM sessions
         WHERE model = ?1 AND unit_sn = ?2
         ORDER BY id DESC",
    )?;
    let mut sessions = query
        .query_map(params![model, unit_sn], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "sn": r.get::<_, Option<String>>(1)?,
                "startedAt": r.get::<_, String>(2)?,
                "connectedAt": r.get::<_, Option<String>>(3)?,
                "endedAt": r.get::<_, Option<String>>(4)?,
                "samples": r.get::<_, i64>(5)?,
                "recordingError": r.get::<_, Option<String>>(6)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if sessions.iter().any(|s| s["endedAt"].is_null()) {
        let mut counts =
            db.prepare("SELECT COALESCE(SUM(nrows),0) FROM blocks WHERE session_id=?")?;
        for s in sessions.iter_mut().filter(|s| s["endedAt"].is_null()) {
            let id = s["id"].as_i64().ok_or("连接编号无效")?;
            let n: i64 = counts.query_row([id], |r| r.get(0))?;
            s["samples"] = json!(n);
        }
    }
    let mut query = db.prepare(
        "SELECT r.id, r.session_id, r.recorded_at, r.workflow, r.variant, r.end_row - r.first_row,
         CASE WHEN json_valid(r.curve_json) THEN json_extract(r.curve_json, '$.title') END
         FROM runs r
         JOIN sessions s ON s.id = r.session_id
         WHERE s.model = ?1 AND s.unit_sn = ?2
         ORDER BY r.id DESC",
    )?;
    let runs = query
        .query_map(params![model, unit_sn], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "session": r.get::<_, i64>(1)?,
                "recordedAt": r.get::<_, String>(2)?,
                "workflow": r.get::<_, String>(3)?,
                "variant": r.get::<_, Option<String>>(4)?,
                "title": r.get::<_, Option<String>>(6)?,
                "samples": r.get::<_, i64>(5)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"sessions": sessions, "calibrations": runs}))
}

pub(super) fn sample_blocks(
    db: &Connection,
    session: i64,
    first: i64,
    end: i64,
    mut consume: impl FnMut(&[String], &[f64]) -> io::Result<()>,
) -> Result<i64> {
    let mut query = db.prepare(
        "SELECT first_row, nrows, channels_json, codec, payload, layout_id
         FROM blocks
         JOIN layouts ON layout_id = layouts.id
         WHERE session_id = ? AND first_row >= ? AND first_row < ?
         ORDER BY first_row",
    )?;
    let mut blocks = query.query(params![
        session,
        first.saturating_sub(codec::ROWS as i64),
        end
    ])?;
    let mut count = 0;
    let mut layout = None;
    let mut channels: Vec<String> = Vec::new();
    while let Some(row) = blocks.next()? {
        let offset = row.get::<_, i64>(0)?;
        let n = row.get::<_, u32>(1)? as usize;
        let start = first.max(offset);
        let stop = end.min(offset.saturating_add(n as i64));
        if start >= stop {
            continue;
        }
        if start != first + count {
            return Err("示波器采样记录不连续".into());
        }
        let id = row.get::<_, i64>(5)?;
        if layout != Some(id) {
            channels = serde_json::from_str(row.get_ref(2)?.as_str()?)?;
            layout = Some(id);
        }
        let name = row.get_ref(3)?.as_str()?;
        if name != codec::CODEC {
            return Err(format!("不支持的采样格式 {name}").into());
        }
        let width = channels.len() + 1;
        let values = codec::decode(row.get_ref(4)?.as_blob()?, n, width)?;
        let range = (start - offset) as usize * width..(stop - offset) as usize * width;
        consume(&channels, &values[range])?;
        count += stop - start;
    }
    Ok(count)
}

fn unique_scope_export_path(target_dir: &Path, id: i64) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let stem = format!("scope-{id}-{stamp}");
    let mut path = target_dir.join(format!("{stem}.csv"));
    let mut seq = 1u32;
    while path.exists() {
        path = target_dir.join(format!("{stem}-{seq}.csv"));
        seq += 1;
    }
    path
}

fn export_scope(db_path: &Path, id: i64, output_dir: Option<&Path>) -> Result<PathBuf> {
    let db = open_ro(db_path)?;
    let mut q = db.prepare(
        "SELECT channels_json FROM layouts
         WHERE id IN (SELECT DISTINCT layout_id FROM blocks WHERE session_id=?)
         ORDER BY id",
    )?;
    let mut columns: Vec<String> = Vec::new();
    for json in q.query_map([id], |r| r.get::<_, String>(0))? {
        for key in serde_json::from_str::<Vec<String>>(&json?)? {
            if !columns.contains(&key) {
                columns.push(key);
            }
        }
    }
    if columns.is_empty() {
        return Err("此连接没有示波器数据".into());
    }
    let target_dir = output_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| db_path.parent().unwrap_or(Path::new(".")).to_path_buf());
    fs::create_dir_all(&target_dir)?;
    let path = unique_scope_export_path(&target_dir, id);
    let mut out = BufWriter::new(fs::File::create_new(&path)?);
    write!(out, "time_s")?;
    for key in &columns {
        archive::write_key(&mut out, key)?;
    }
    writeln!(out)?;
    let mut last = Vec::new();
    let mut indices = Vec::new();
    sample_blocks(&db, id, 0, i64::MAX, |keys, block| {
        if keys != last {
            last = keys.to_vec();
            indices = columns
                .iter()
                .map(|col| keys.iter().position(|k| k == col))
                .collect::<Vec<_>>();
        }
        for row in block.chunks_exact(keys.len() + 1) {
            write!(out, "{}", row[0])?;
            for idx in &indices {
                write!(out, ",")?;
                if let Some(i) = idx
                    && row[i + 1].is_finite()
                {
                    write!(out, "{}", row[i + 1])?;
                }
            }
            writeln!(out)?;
        }
        Ok(())
    })?;
    out.flush()?;
    Ok(path)
}

fn export_curve(db_path: &Path, id: i64, output_dir: Option<&Path>) -> Result<PathBuf> {
    let db = open_ro(db_path)?;
    let (session, first, end, report, spec) = db.query_row(
        "SELECT session_id, first_row, end_row, friction_json, curve_json FROM runs WHERE id=?",
        [id],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        },
    )?;
    let spec = serde_json::from_str(&spec.ok_or("缺少曲线配置, 请导出对应连接的示波器数据")?)?;
    let target_dir = output_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| db_path.parent().unwrap_or(Path::new(".")).to_path_buf());
    let mut curve = archive::Capture::new(&target_dir, spec).ok_or("曲线配置缺少通道")?;
    let report: Option<Value> = report.map(|s| serde_json::from_str(&s)).transpose()?;
    let count = sample_blocks(&db, session, first, end, |keys, block| {
        curve.add_block(keys, block);
        Ok(())
    })?;
    if first + count != end {
        return Err("校准采样记录不完整".into());
    }
    Ok(curve.save(report.as_ref())?)
}

pub fn recordings(
    db_path: &Path,
    model: &str,
    sn: &str,
    session: Option<i64>,
    calibration: Option<i64>,
) -> std::result::Result<Value, String> {
    recordings_to(db_path, Some(model), Some(sn), session, calibration, None)
}

pub fn recordings_to(
    db_path: &Path,
    model: Option<&str>,
    sn: Option<&str>,
    session: Option<i64>,
    calibration: Option<i64>,
    output_dir: Option<&Path>,
) -> std::result::Result<Value, String> {
    let result = match (session, calibration) {
        (None, None) => {
            let model = model
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少 --model 参数".to_owned())?;
            let unit_sn = sn
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(device_sn::UNASSIGNED);
            list(db_path, model, unit_sn)
        }
        (Some(id), None) => {
            export_scope(db_path, id, output_dir).map(|p| json!({"exportedPath": p}))
        }
        (None, Some(id)) => {
            export_curve(db_path, id, output_dir).map(|p| json!({"exportedPath": p}))
        }
        _ => return Err("每次请选择一项记录导出".into()),
    };
    result.map_err(|e| format!("读取设备记录失败, {e}"))
}

#[test]
fn range_export_visits_one_batch_per_block_and_checks_continuity() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        r#"CREATE TABLE layouts(id INTEGER, channels_json TEXT);
           CREATE TABLE blocks(session_id INTEGER, first_row INTEGER, nrows INTEGER, layout_id INTEGER, codec TEXT, payload BLOB);
           INSERT INTO layouts VALUES (1,'["a"]'), (2,'["b"]');"#,
    )
    .unwrap();
    let n = codec::ROWS;
    for i in 0..3 {
        let rows = (i * n..(i + 1) * n)
            .flat_map(|v| [v as f64, 0.5])
            .collect::<Vec<_>>();
        db.execute(
            "INSERT INTO blocks VALUES (1,?,?,?,?,?)",
            params![
                (i * n) as i64,
                n as i64,
                if i < 2 { 1 } else { 2 },
                codec::CODEC,
                codec::encode(&rows, 2).unwrap()
            ],
        )
        .unwrap();
    }
    let mut batches = Vec::new();
    let end = (2 * n + 6) as i64;
    let count = sample_blocks(&db, 1, 4, end, |channels, values| {
        batches.push((channels[0].clone(), values[0] as usize, values.len() / 2));
        Ok(())
    })
    .unwrap();
    assert_eq!(count, end - 4);
    assert_eq!(
        batches,
        [
            ("a".to_owned(), 4, n - 4),
            ("a".to_owned(), n, n),
            ("b".to_owned(), 2 * n, 6)
        ]
    );
    db.execute("DELETE FROM blocks WHERE first_row=?", [n as i64])
        .unwrap();
    assert!(sample_blocks(&db, 1, 4, end, |_, _| Ok(())).is_err());
}
