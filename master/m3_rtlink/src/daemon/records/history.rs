use super::*;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    action: String,
    #[serde(default)]
    sn: String,
    #[serde(default)]
    session: i64,
    #[serde(default)]
    calibration: i64,
    #[serde(default)]
    channels: Vec<String>,
    #[serde(default)]
    start_s: f64,
    #[serde(default)]
    end_s: f64,
    #[serde(default)]
    offset: u32,
}

const PAGE: usize = 24;
const PREVIEW: usize = 96;
const MAX_ROWS: i64 = 200_000;

fn checked(path: &Path, dir: bool) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    if linked(&m) || (dir && !m.is_dir()) || (!dir && !m.is_file()) {
        return Err("历史记录路径无效".into());
    }
    Ok(())
}

fn database(db_path: &Path) -> Result<Connection> {
    if let Some(parent) = db_path.parent() {
        checked(parent, true)?;
    }
    checked(db_path, false)?;
    let db = export::open_ro(db_path)?;
    db.busy_timeout(std::time::Duration::from_millis(600))?;
    Ok(db)
}

fn devices(db_path: &Path, model: &str, offset: u32) -> Result<Value> {
    let mut names = Vec::new();
    if db_path.try_exists()? {
        let db = database(db_path)?;
        let mut stmt = db.prepare(
            "SELECT DISTINCT s.unit_sn
             FROM sessions s
             WHERE s.model = ?1
               AND EXISTS (SELECT 1 FROM blocks b WHERE b.session_id = s.id)
             ORDER BY s.unit_sn",
        )?;
        for name in stmt.query_map([model], |r| r.get::<_, String>(0))? {
            let name = name?;
            if name == device_sn::UNASSIGNED
                || matches!(device_sn::normalize(&name), Ok(Some(sn)) if sn == name)
            {
                names.push(name);
            }
        }
    }
    Ok(json!({
        "total": names.len(),
        "devices": names.into_iter().skip(offset as usize).take(PAGE).collect::<Vec<_>>()
    }))
}

fn sessions(db: &Connection, model: &str, unit_sn: &str, q: &Query) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT id, started_at, connected_at, ended_at, recording_error IS NOT NULL
         FROM sessions
         WHERE model = ?1 AND unit_sn = ?2 AND (?3 = 0 OR id = ?3)
         ORDER BY id DESC LIMIT ?4 OFFSET ?5",
    )?;
    let mut rows = stmt.query(params![
        model,
        unit_sn,
        q.session,
        PAGE as i64 + 1,
        q.offset
    ])?;
    let mut sessions = Vec::new();
    let mut counts = db.prepare(
        "SELECT coalesce(sum(nrows),0), min(start_s), max(end_s) FROM blocks WHERE session_id=?",
    )?;
    let mut next = None;
    while let Some(row) = rows.next()? {
        if sessions.len() == PAGE {
            next = Some(q.offset.saturating_add(PAGE as u32));
            break;
        }
        let id: i64 = row.get(0)?;
        let (samples, first, last): (i64, Option<f64>, Option<f64>) =
            counts.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        sessions.push(json!({
            "session": id,
            "startedAt": row.get::<_, String>(1)?,
            "connectedAt": row.get::<_, Option<String>>(2)?,
            "endedAt": row.get::<_, Option<String>>(3)?,
            "recordingError": row.get::<_, bool>(4)?,
            "samples": samples,
            "firstTimeS": first,
            "lastTimeS": last,
            "durationS": first.zip(last).map(|(a, b)| b - a)
        }));
    }
    Ok(json!({"sessions": sessions, "nextOffset": next}))
}

fn calibrations(db: &Connection, model: &str, unit_sn: &str, q: &Query) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT r.id, r.session_id, r.recorded_at, r.workflow, r.variant, r.first_row, r.end_row
         FROM runs r
         JOIN sessions s ON s.id = r.session_id
         WHERE s.model = ?1 AND s.unit_sn = ?2 AND (?3 = 0 OR r.session_id = ?3)
         ORDER BY r.id DESC LIMIT ?4 OFFSET ?5",
    )?;
    let mut rows = stmt.query(params![
        model,
        unit_sn,
        q.session,
        PAGE as i64 + 1,
        q.offset
    ])?;
    let mut runs = Vec::new();
    let mut next = None;
    while let Some(row) = rows.next()? {
        if runs.len() == PAGE {
            next = Some(q.offset.saturating_add(PAGE as u32));
            break;
        }
        runs.push(json!({
            "id": row.get::<_, i64>(0)?,
            "session": row.get::<_, i64>(1)?,
            "recordedAt": row.get::<_, String>(2)?,
            "workflow": row.get::<_, String>(3)?,
            "variant": row.get::<_, Option<String>>(4)?,
            "firstRow": row.get::<_, i64>(5)?,
            "endRow": row.get::<_, i64>(6)?
        }));
    }
    Ok(json!({"calibrations": runs, "nextOffset": next}))
}

fn channels(db: &Connection, session: i64) -> Result<Vec<String>> {
    let mut stmt = db.prepare(
        "SELECT channels_json FROM layouts
         WHERE id IN (SELECT DISTINCT layout_id FROM blocks WHERE session_id=?)
         ORDER BY id",
    )?;
    let mut names = Vec::new();
    for layout in stmt.query_map([session], |r| r.get::<_, String>(0))? {
        for key in serde_json::from_str::<Vec<String>>(&layout?)? {
            if !names.contains(&key) {
                names.push(key)
            }
        }
    }
    if names.is_empty() {
        return Err("该连接没有已落盘的采样点, 请检查设备与连接编号".into());
    }
    Ok(names)
}

fn samples(db: &Connection, q: &Query, names: &[String]) -> Result<Value> {
    if !(1..=6).contains(&q.channels.len())
        || q.channels
            .iter()
            .enumerate()
            .any(|(i, k)| !names.contains(k) || q.channels[..i].contains(k))
    {
        return Err("请先查询 channels, 再选取 1 至 6 个不同的原始通道".into());
    }
    let tail = q.action == "plot" && q.start_s < 0. && q.end_s == 0.;
    if (!tail && q.start_s < 0.)
        || q.end_s <= q.start_s
        || !q.end_s.is_finite()
        || !q.start_s.is_finite()
    {
        return Err("时间范围应从本段首个采样点起算, 结束秒数须大于起始秒数".into());
    }
    let origin: f64 = db.query_row(
        "SELECT start_s FROM blocks WHERE session_id=? ORDER BY first_row LIMIT 1",
        [q.session],
        |r| r.get(0),
    )?;
    let (start_s, end_s) = if tail {
        let last: f64 = db.query_row(
            "SELECT max(end_s) FROM blocks WHERE session_id=?",
            [q.session],
            |r| r.get(0),
        )?;
        ((last + q.start_s).max(origin), last.next_up())
    } else {
        (origin + q.start_s, origin + q.end_s)
    };
    let (first, end): (Option<i64>, Option<i64>) = db.query_row(
        "SELECT min(first_row), max(first_row+nrows) FROM blocks WHERE session_id=? AND end_s>=? AND start_s<?",
        params![q.session, start_s, end_s],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (Some(first), Some(end)) = (first, end) else {
        return Err("该时间段没有采样点".into());
    };
    if first < 0 || end <= first || end - first > MAX_ROWS {
        return Err("单次最多解码 20 万点, 请缩短时间段分次查询".into());
    }
    let mut rows = Vec::<Vec<f64>>::new();
    let n = export::sample_blocks(db, q.session, first, end, |keys, block| {
        let columns = q
            .channels
            .iter()
            .map(|k| keys.iter().position(|c| c == k))
            .collect::<Vec<_>>();
        for row in block.chunks_exact(keys.len() + 1) {
            if row[0] < start_s || row[0] >= end_s {
                continue;
            }
            let mut point = vec![row[0] - origin];
            point.extend(
                columns
                    .iter()
                    .map(|idx| idx.map_or(f64::NAN, |j| row[1 + j])),
            );
            rows.push(point);
        }
        Ok(())
    })?;
    if n != end - first {
        return Err("采样块不完整".into());
    }
    if rows.is_empty() {
        return Err("该时间段没有采样点".into());
    }
    let mut stats = json!({});
    for (i, key) in q.channels.iter().enumerate() {
        let mut count = 0usize;
        let (mut min, mut max, mut sum, mut squares) = (f64::INFINITY, f64::NEG_INFINITY, 0., 0.);
        for value in rows.iter().map(|row| row[i + 1]).filter(|v| v.is_finite()) {
            count += 1;
            min = min.min(value);
            max = max.max(value);
            sum += value;
            squares += value * value;
        }
        stats[key] = if count == 0 {
            json!({"count": 0})
        } else {
            json!({
                "count": count,
                "min": min,
                "max": max,
                "mean": sum / count as f64,
                "rms": (squares / count as f64).sqrt(),
                "peakToPeak": max - min
            })
        };
    }
    let subsampled = q.action != "plot" && rows.len() > PREVIEW;
    let mut data = json!({
        "session": q.session,
        "originTimeS": origin,
        "rangeS": [start_s - origin, end_s - origin],
        "samples": rows.len(),
        "stats": stats,
        "columns": std::iter::once("elapsed_s").chain(q.channels.iter().map(String::as_str)).collect::<Vec<_>>(),
        "subsampled": subsampled
    });
    data["points"] = if subsampled {
        (0..PREVIEW)
            .map(|i| json!(rows[i * (rows.len() - 1) / (PREVIEW - 1)]))
            .collect()
    } else {
        serde_json::to_value(rows)?
    };
    Ok(data)
}

fn plot_calibration(db: &Connection, model: &str, unit_sn: &str, cal_id: i64) -> Result<Value> {
    let (session_id, recorded_at, workflow, first_row, end_row, curve_raw): (
        i64,
        String,
        String,
        i64,
        i64,
        Option<String>,
    ) = db.query_row(
        "SELECT r.session_id, r.recorded_at, r.workflow, r.first_row, r.end_row, r.curve_json
         FROM runs r
         JOIN sessions s ON s.id = r.session_id
         WHERE r.id = ?1 AND s.model = ?2 AND s.unit_sn = ?3",
        params![cal_id, model, unit_sn],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        },
    )?;
    if first_row < 0 || end_row <= first_row {
        return Err("该校准记录缺少有效采样区间".into());
    }
    let scope_names = channels(db, session_id)?;
    let curve_doc = curve_raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let title = curve_doc
        .as_ref()
        .and_then(|d| d["title"].as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(workflow.as_str())
        .to_owned();

    let mut selected = Vec::new();
    let mut label_map = serde_json::Map::new();
    if let Some(cols) = curve_doc.as_ref().and_then(|d| d["columns"].as_array()) {
        for col in cols {
            let Some(id) = col["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if scope_names.iter().any(|n| n == id) && !selected.iter().any(|s| s == id) {
                selected.push(id.to_owned());
                if let Some(lbl) = col["label"].as_str().filter(|s| !s.is_empty()) {
                    label_map.insert(id.to_owned(), Value::String(lbl.to_owned()));
                }
                if selected.len() == 6 {
                    break;
                }
            }
        }
    }
    if selected.is_empty() {
        for key in [
            "electrical_angle_rad",
            "motor_position_rad",
            "output_position_rad",
            "output_velocity_rad_s",
            "phase_current_rms_a",
            "iq_a",
            "load_torque_nm",
        ] {
            if scope_names.iter().any(|n| n == key) && !selected.iter().any(|s| s == key) {
                selected.push(key.to_owned());
                if selected.len() == 4 {
                    break;
                }
            }
        }
        if selected.is_empty() {
            selected.extend(scope_names.iter().take(4).cloned());
        }
    }

    let total_rows = (end_row - first_row) as usize;
    let stride = total_rows.div_ceil(MAX_ROWS as usize).max(1);
    let mut seen = 0usize;
    let mut origin = None::<f64>;
    let mut last_t = 0.0_f64;
    let mut rows = Vec::<Vec<f64>>::new();
    let count = export::sample_blocks(db, session_id, first_row, end_row, |keys, block| {
        let columns = selected
            .iter()
            .map(|k| keys.iter().position(|c| c == k))
            .collect::<Vec<_>>();
        for row in block.chunks_exact(keys.len() + 1) {
            let idx = seen;
            seen += 1;
            if !idx.is_multiple_of(stride) && idx + 1 != total_rows {
                continue;
            }
            let t = row[0];
            let orig = *origin.get_or_insert(t);
            last_t = t;
            let mut point = vec![t - orig];
            point.extend(
                columns
                    .iter()
                    .map(|col| col.map_or(f64::NAN, |j| row[1 + j])),
            );
            rows.push(point);
        }
        Ok(())
    })?;
    if count != end_row - first_row || rows.len() < 2 {
        return Err("校准采样记录不完整或点数不足".into());
    }
    let orig = origin.unwrap_or(0.0);
    let mut stats = json!({});
    for (i, key) in selected.iter().enumerate() {
        let mut cnt = 0usize;
        let (mut min, mut max, mut sum, mut squares) = (f64::INFINITY, f64::NEG_INFINITY, 0., 0.);
        for value in rows.iter().map(|row| row[i + 1]).filter(|v| v.is_finite()) {
            cnt += 1;
            min = min.min(value);
            max = max.max(value);
            sum += value;
            squares += value * value;
        }
        stats[key] = if cnt == 0 {
            json!({"count": 0})
        } else {
            json!({
                "count": cnt,
                "min": min,
                "max": max,
                "mean": sum / cnt as f64,
                "rms": (squares / cnt as f64).sqrt(),
                "peakToPeak": max - min
            })
        };
    }
    Ok(json!({
        "session": session_id,
        "calibration": cal_id,
        "title": title,
        "startedAt": format!("{title} · {recorded_at}"),
        "originTimeS": orig,
        "rangeS": [0.0, (last_t - orig).max(0.0)],
        "samples": rows.len(),
        "stats": stats,
        "columns": std::iter::once("elapsed_s").chain(selected.iter().map(String::as_str)).collect::<Vec<_>>(),
        "channelLabels": Value::Object(label_map),
        "subsampled": false,
        "points": rows,
    }))
}

fn query(db_path: &Path, model: &str, mut q: Query) -> Result<Value> {
    if q.action == "devices" {
        return devices(db_path, model, q.offset);
    }
    if q.action == "plot" && q.sn.is_empty() {
        let list = devices(db_path, model, 0)?;
        match list["total"].as_u64() {
            Some(1) => {
                if let Some(sn) = list["devices"][0].as_str() {
                    q.sn = sn.to_owned();
                } else {
                    return Err("当前工程没有可用的历史录波设备".into());
                }
            }
            Some(0) => return Err("当前工程没有历史录波".into()),
            _ => return Err("当前工程有多个设备, 请在对话中指定 SN 或未填写 SN".into()),
        }
    }
    let sn = if q.sn == device_sn::UNASSIGNED {
        device_sn::UNASSIGNED
    } else {
        device_sn::normalize(&q.sn)?.ok_or("请先查询 devices, 未填写 SN 的设备使用 _unassigned")?
    };
    let mut db = database(db_path)?;
    let tx = db.transaction()?;
    if q.action == "plot" && q.calibration > 0 {
        let mut v = plot_calibration(&tx, model, sn, q.calibration)?;
        v["sn"] = sn.into();
        return Ok(v);
    }
    if q.action == "plot" && q.session == 0 {
        q.session = tx
            .query_row(
                "SELECT max(b.session_id)
                 FROM blocks b
                 JOIN sessions s ON s.id = b.session_id
                 WHERE s.model = ?1 AND s.unit_sn = ?2 AND b.nrows > 0",
                params![model, sn],
                |r| r.get::<_, Option<i64>>(0),
            )?
            .ok_or("该设备没有历史采样点")?;
    }
    let mut v = match q.action.as_str() {
        "sessions" => sessions(&tx, model, sn, &q)?,
        "calibrations" => calibrations(&tx, model, sn, &q)?,
        "channels" | "samples" | "plot" if q.session > 0 => {
            let owned: Option<String> = tx
                .query_row(
                    "SELECT started_at FROM sessions WHERE id = ?1 AND model = ?2 AND unit_sn = ?3",
                    params![q.session, model, sn],
                    |r| r.get(0),
                )
                .optional()?;
            let started_at = owned.ok_or("未找到对应设备的连接会话")?;
            let names = channels(&tx, q.session)?;
            if q.action == "channels" {
                json!({
                    "session": q.session,
                    "total": names.len(),
                    "channels": names.iter().skip(q.offset as usize).take(128).collect::<Vec<_>>()
                })
            } else {
                if q.action == "plot" && q.channels.is_empty() {
                    for key in ["bus_voltage_v", "phase_current_rms_a", "iq_a", "fault_bits"] {
                        if names.iter().any(|name| name == key) {
                            q.channels.push(key.to_owned());
                        }
                    }
                    if q.channels.is_empty() {
                        q.channels.extend(names.iter().take(3).cloned());
                    }
                }
                let mut data = samples(&tx, &q, &names)?;
                if q.action == "plot" {
                    data["startedAt"] = started_at.into();
                }
                data
            }
        }
        _ => return Err("未知查询或连接编号无效".into()),
    };
    v["sn"] = sn.into();
    Ok(v)
}

pub fn recording_history(
    db_path: &Path,
    model: &str,
    input: &str,
) -> std::result::Result<Value, String> {
    let q = serde_json::from_str(input).map_err(|_| "历史记录查询格式错误".to_owned())?;
    query(db_path, model, q).map_err(|e| format!("读取历史录波失败, {e}"))
}
