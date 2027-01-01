use super::{
    export::{open_ro, sample_blocks},
    *,
};
use rusqlite::{OptionalExtension, params};
use std::f64::consts::TAU;

pub(in crate::daemon) fn dispatch(
    shared: &crate::daemon::StateMutex,
    params: &Value,
) -> std::result::Result<Value, String> {
    let run = || -> Result<Value> {
        let kind = params["workflow"].as_str().ok_or("缺少校准项目")?;
        let (db_path, model, unit_sn, session_id, report, entries, pending) = {
            let state = shared.lock().map_err(|_| "设备状态不可用")?;
            let s = state.device_session.as_ref().ok_or("设备记录不可用")?;
            if !state.connected || Some(s.id) != params["deviceSessionId"].as_i64() {
                return Err("已切换设备".into());
            }
            let entries = state.sdo.entries.as_deref().unwrap_or_default();
            let report = if kind == "friction_id"
                && let Some(target) = params["targetC"].as_u64()
            {
                let view = s.thermal_report(&state.sdo.thermal_models, &state.sdo.friction);
                view["temperatures"]
                    .as_array()
                    .and_then(|list| list.iter().find(|p| p["targetC"] == target))
                    .cloned()
                    .unwrap_or_default()
            } else if state.sdo.friction.is_null() {
                s.saved_friction(entries).cloned().unwrap_or_default()
            } else {
                state.sdo.friction.clone()
            };
            (
                s.db_path.clone(),
                s.model.clone(),
                s.unit_sn.clone(),
                s.id,
                report,
                entries.to_vec(),
                matches!(
                    state.workflow_states.get(kind),
                    Some(WorkflowPhase::PendingConfirm)
                ),
            )
        };
        let result = load(
            &db_path,
            &model,
            &unit_sn,
            kind,
            &report,
            &entries,
            pending.then_some(session_id),
        )?;
        if shared
            .lock()
            .map_err(|_| "设备状态不可用")?
            .device_session
            .as_ref()
            .map(|s| s.id)
            != Some(session_id)
        {
            return Err("已切换设备".into());
        }
        Ok(result)
    };
    run().map_err(|e| e.to_string())
}

fn equal_parameters(saved: &[Value], live: &[Value], keys: &[&str]) -> bool {
    let value = |rows: &[Value], k: &str| {
        let entry = rows.iter().find(|v| v["id"] == k)?;
        bits(&entry["activeValue"]).or_else(|| bits(&entry["value"]))
    };
    keys.iter()
        .all(|k| value(saved, k).is_some_and(|x| value(live, k) == Some(x)))
}

const RIPPLE: &[&str] = &[
    "sdo.1403", "sdo.E302", "sdo.E303", "sdo.E304", "sdo.E305", "sdo.E306", "sdo.E307", "sdo.E308",
    "sdo.E309", "sdo.E30A", "sdo.E30B", "sdo.E30C", "sdo.E30D",
];
const ZERO: &[&str] = &["sdo.1403", "sdo.E401", "sdo.E402", "sdo.E403"];

fn load(
    db_path: &Path,
    model: &str,
    unit_sn: &str,
    kind: &str,
    report: &Value,
    entries: &[Value],
    pending: Option<i64>,
) -> Result<Value> {
    let keys = match kind {
        "friction_id" if report["start"].is_number() => &[][..],
        "harmonic_reducer_torque_ripple" => RIPPLE,
        "load_torque_zero" => ZERO,
        _ => return Ok(Value::Null),
    };
    let db = open_ro(db_path)?;
    let mut q = db.prepare(
        "SELECT r.session_id, r.first_row, r.end_row, r.recorded_at, r.friction_json
         FROM runs r
         JOIN sessions s ON s.id = r.session_id
         WHERE s.model = ?1 AND s.unit_sn = ?2 AND r.workflow = ?3
         ORDER BY r.id DESC",
    )?;
    let mut rows = q.query(params![model, unit_sn, kind])?;
    while let Some(r) = rows.next()? {
        let session: i64 = r.get(0)?;
        let first: i64 = r.get(1)?;
        let end: i64 = r.get(2)?;
        let at: String = r.get(3)?;
        if first >= end || first < 0 {
            continue;
        }
        if let Some(active) = pending
            && active != session
        {
            return Ok(Value::Null);
        }
        if kind == "friction_id" {
            let Some(stored) = r
                .get::<_, Option<String>>(4)?
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            else {
                continue;
            };
            let stored = stored["temperatures"]
                .as_array()
                .and_then(|v| v.iter().find(|p| p["targetC"] == report["targetC"]))
                .unwrap_or(&stored);
            if stored["targetC"] != report["targetC"]
                || stored["start"] != report["start"]
                || stored["samples"] != report["samples"]
            {
                continue;
            }
        } else if pending.is_none() {
            let event: Option<String> = db
                .query_row(
                    "SELECT message FROM events WHERE session_id=? AND source='calibration'
                 AND recorded_at>=replace(substr(?,1,23),'T',' ') ORDER BY id LIMIT 1",
                    params![session, at],
                    |row| row.get(0),
                )
                .optional()?;
            let matched = event.is_some_and(|s| {
                let confirmed = s.starts_with("已确认") || s.contains("已确认写入");
                confirmed
                    && if kind == "harmonic_reducer_torque_ripple" {
                        s.contains("谐波减速机力矩倍频辨识")
                    } else {
                        s.contains("力矩传感器零位校准") || s.contains("标零")
                    }
            });
            if !matched {
                continue;
            }
            let snapshot: Option<String> = db
                .query_row(
                    "SELECT sn.entries_json
                     FROM snapshots sn
                     JOIN sessions s ON s.id = sn.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND sn.recorded_at >= ?3 AND sn.source = 'firmware'
                     ORDER BY sn.id LIMIT 1",
                    params![model, unit_sn, &at],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(saved) = snapshot.and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
            else {
                continue;
            };
            if !equal_parameters(&saved, entries, keys) {
                continue;
            }
        }
        let mut samples = Vec::new();
        let friction = kind == "friction_id";
        let ripple = kind == "harmonic_reducer_torque_ripple";
        let mut done = false;
        sample_blocks(&db, session, first, end, |channels, data| {
            if done {
                return Ok(());
            }
            let index = |key: &str| {
                channels
                    .iter()
                    .position(|k| k == key)
                    .map(|j| j + 1)
                    .ok_or_else(|| io::Error::other("录波缺少校准通道"))
            };
            let stage = index("pending_calibration_confirm")?;
            let progress = index("calibration_progress")?;
            let x = index(if friction {
                "output_velocity_rad_s"
            } else if ripple {
                "motor_position_rad"
            } else {
                "output_position_rad"
            })?;
            let y = index(if friction { "iq_a" } else { "load_torque_nm" })?;
            let output = if ripple {
                index("output_position_rad").ok()
            } else {
                None
            };
            for a in data.chunks_exact(channels.len() + 1) {
                let phase = a[stage] as u32;
                if friction && report["temperatureMask"] == 7 {
                    let slot = report["targetC"].as_u64().unwrap_or(30).saturating_sub(30) / 20;
                    let tenths = (a[progress] * 10.).round().max(0.) as u64;
                    if ((tenths * 3 + 2) / 1000).min(2) != slot {
                        continue;
                    }
                }
                if friction && phase == 81 {
                    done = true;
                    break;
                }
                if friction && !matches!(phase, 83 | 84) {
                    continue;
                }
                if [a[0], a[x], a[y], a[stage], a[progress]]
                    .iter()
                    .all(|n| n.is_finite())
                {
                    samples.push(Sample {
                        t: a[0],
                        phase,
                        progress: a[progress],
                        x: a[x],
                        y: a[y],
                        output: output.map(|i| a[i]).filter(|x| x.is_finite()),
                    });
                }
            }
            Ok(())
        })?;
        let mut out = match kind {
            "friction_id" => transients(&samples),
            "harmonic_reducer_torque_ripple" => ripple_points(&samples),
            _ => zero_points(&samples),
        };
        if out.is_object() {
            out["recordedAt"] = json!(at);
        }
        return Ok(out);
    }
    Ok(Value::Null)
}

#[derive(Clone, Copy)]
struct Sample {
    t: f64,
    phase: u32,
    progress: f64,
    x: f64,
    y: f64,
    output: Option<f64>,
}

fn transients(samples: &[Sample]) -> Value {
    let mut traces = Vec::new();
    for (i, pair) in samples.windows(2).enumerate() {
        if pair[0].phase != 84 || pair[1].phase != 83 {
            continue;
        }
        let end = pair[1].t;
        let start = samples[..=i].partition_point(|s| s.t < end - 0.18);
        let rows: Vec<_> = samples[start..]
            .iter()
            .take_while(|s| s.t <= end + 0.08)
            .map(|s| [(s.t - end) * 1000., s.x, s.y])
            .collect();
        if rows.len() < 12 || rows[0][0] > -100. || rows.last().unwrap()[0] < 25. {
            return Value::Null;
        }
        traces.push(rows);
    }
    if traces.len() != 8 {
        return Value::Null;
    }
    let trials = &traces[2..];
    for (i, rows) in trials.iter().enumerate() {
        let Some(peak) = rows.iter().max_by(|a, b| a[2].abs().total_cmp(&b[2].abs())) else {
            return Value::Null;
        };
        if (peak[2] > 0.) != (i % 2 == 0) {
            return Value::Null;
        }
    }
    json!({"traces":trials})
}

fn ripple_direction(s: &Sample) -> Option<usize> {
    match s.phase {
        1 if s.progress > 0. && s.progress < 40. => Some(0),
        3 if s.progress > 45. && s.progress < 85. => Some(1),
        _ => None,
    }
}

fn ripple_points(samples: &[Sample]) -> Value {
    const BINS: usize = 360;
    let mut bins = [[(0., 0u32); 2]; BINS];
    for s in samples {
        let Some(dir) = ripple_direction(s) else {
            continue;
        };
        let bin = ((s.x.rem_euclid(TAU) / TAU * BINS as f64) as usize).min(BINS - 1);
        bins[bin][dir].0 += s.y;
        bins[bin][dir].1 += 1;
    }
    let mut points = Vec::new();
    for (i, &[(a, n), (b, m)]) in bins.iter().enumerate() {
        if n == 0 || m == 0 {
            continue;
        }
        points.push([
            (i as f64 + 0.5) * TAU / BINS as f64,
            0.5 * (a / n as f64 + b / m as f64),
        ]);
    }
    if points.len() < BINS / 2 {
        return Value::Null;
    }
    let dc = points.iter().map(|p| p[1]).sum::<f64>() / points.len() as f64;
    for p in &mut points {
        p[1] -= dc;
    }
    json!({"points":points,"center":dc,"orders":identify_harmonics(samples)})
}

fn zero_points(samples: &[Sample]) -> Value {
    let Some(origin) = samples
        .iter()
        .find(|s| matches!(s.phase, 1 | 2))
        .map(|s| s.x)
    else {
        return Value::Null;
    };
    let mut rest = Vec::new();
    let mut release = Vec::new();
    let mut direction = None;
    for group in samples.chunk_by(|a, b| a.phase == b.phase) {
        let first = group[0];
        match first.phase {
            3 => direction = Some(group.last().unwrap().x > first.x),
            4 if direction.is_some() => {
                release.extend(
                    group
                        .iter()
                        .take_while(|row| row.t - first.t < 0.12)
                        .map(|s| [s.x - origin, s.y]),
                );
            }
            5 if direction.is_some() && group.len() >= 3 => {
                let n = group.len() as f64;
                let x = group.iter().map(|r| r.x - origin).sum::<f64>() / n;
                let y = group.iter().map(|r| r.y).sum::<f64>() / n;
                rest.push(([x, y], direction.take().unwrap()));
            }
            _ => {}
        }
    }
    let center = |dir| {
        let mut rows = rest.iter().filter(|(_, d)| *d == dir);
        let count = rows.clone().count();
        (count > 0).then(|| rows.by_ref().map(|(p, _)| p[1]).sum::<f64>() / count as f64)
    };
    let (Some(a), Some(b)) = (center(true), center(false)) else {
        return Value::Null;
    };
    let dc = (a + b) * 0.5;
    let mut points: Vec<_> = rest.into_iter().map(|(p, _)| p).collect();
    for rows in [&mut points, &mut release] {
        for p in rows.iter_mut() {
            p[1] -= dc;
        }
        rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    json!({"points":points,"release":release,"center":dc,"origin":origin})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(t: f64, phase: u32, x: f64, y: f64) -> Sample {
        Sample {
            t,
            phase,
            progress: if phase == 3 { 60. } else { 20. },
            x,
            y,
            output: None,
        }
    }
    #[test]
    fn release_trace_uses_only_the_six_complete_formal_trials() {
        let mut rows = Vec::new();
        for n in 0..8 {
            for j in 0..100 {
                let t = n as f64 + j as f64 * 0.004;
                let y = if n % 2 == 0 { 1. } else { -1. } * (n + 1) as f64;
                rows.push(sample(t, if j < 70 { 84 } else { 83 }, 0., y));
            }
        }
        let result = transients(&rows);
        let traces = result["traces"].as_array().unwrap();
        assert_eq!(traces.len(), 6);
        assert_eq!(traces[0][0][2], 3.);
        assert_eq!(traces[5][0][2], -8.);
        assert!(transients(&rows[100..]).is_null());
    }
    #[test]
    fn ripple_requires_both_passes_in_each_phase_bin_and_removes_dc() {
        let mut samples = Vec::new();
        for i in 0..360 {
            let a = (i as f64 + 0.5) * TAU / 360.;
            samples.push(sample(0., 1, a, 2. + a.sin()));
            if i > 0 {
                samples.push(sample(0., 3, a - TAU, 1. + a.sin()));
            }
        }
        let result = ripple_points(&samples);
        assert_eq!(result["points"].as_array().unwrap().len(), 359);
        assert!((result["center"].as_f64().unwrap() - 1.5).abs() < 0.0001);
        assert!(result["points"][89][1].as_f64().unwrap() > 0.99);
    }
    #[test]
    fn zero_samples_separate_recoil_and_rests_relative_to_the_center() {
        let mut samples = vec![sample(0., 1, 10., 0.)];
        for sign in [1., -1.] {
            samples.push(sample(0., 3, 10. - sign * 0.1, 10.));
            samples.push(sample(1., 3, 10., 9.));
            samples.push(sample(2., 4, 10., 3. + sign * 0.7));
            for i in 0..6 {
                samples.push(sample(
                    3. + i as f64 / 10.,
                    5,
                    10. - sign * 0.001,
                    3. + sign * 0.3,
                ));
            }
        }
        let result = zero_points(&samples);
        assert_eq!(result["points"].as_array().unwrap().len(), 2);
        assert_eq!(result["release"].as_array().unwrap().len(), 2);
        assert!((result["points"][0][0].as_f64().unwrap() + 0.001).abs() < 1e-8);
        assert!((result["points"][0][1].as_f64().unwrap() - 0.3).abs() < 1e-8);
        assert!(zero_points(&samples[..10]).is_null());
    }

    #[test]
    fn independent_encoder_orders_require_both_passes_and_real_angles() {
        let mut samples = Vec::new();
        for (phase, n, sign) in [(1, 36_000, 1.), (3, 30_000, -1.)] {
            for i in 0..n {
                let o = sign * TAU * i as f64 / n as f64 + 0.4;
                let m = 51. * o + 0.6;
                samples.push(Sample {
                    t: i as f64 * 0.001,
                    phase,
                    progress: if phase == 1 { 12. } else { 61. },
                    x: m,
                    output: Some(o),
                    y: 0.5 * sign + 0.03 * (20. * m).cos() - 0.02 * (2. * o).sin(),
                });
            }
        }
        let all = identify_harmonics(&samples);
        assert!((all["output2"]["sin"].as_f64().unwrap() + 0.02).abs() < 0.0001);
        assert!((all["motor20"]["cos"].as_f64().unwrap() - 0.03).abs() < 0.0001);
        assert!(identify_harmonics(&samples[..36_000])["motor20"].is_null());
        for sample in &mut samples {
            sample.output = None;
        }
        assert!(identify_harmonics(&samples)["output2"].is_null());
    }
}

fn identify_harmonics(samples: &[Sample]) -> Value {
    json!({
        "motor20": fold_harmonics(samples, |s| Some(20. * s.x)),
        "output2": fold_harmonics(samples, |s| s.output.map(|x| 2. * x)),
    })
}

fn fold_harmonics(samples: &[Sample], angle: impl Fn(&Sample) -> Option<f64>) -> Value {
    const BINS: usize = 120;
    let mut bins = [[(0., 0u32); BINS]; 2];
    for sample in samples {
        let Some(dir) = ripple_direction(sample) else {
            continue;
        };
        let Some(x) = angle(sample).filter(|x| x.is_finite()) else {
            continue;
        };
        let b = (x.rem_euclid(TAU) / TAU * BINS as f64) as usize;
        let (sum, n) = &mut bins[dir][b.min(BINS - 1)];
        *sum += sample.y;
        *n += 1;
    }
    let mut rows = Vec::new();
    for (i, (&(a, n), &(b, m))) in bins[0].iter().zip(&bins[1]).enumerate() {
        if n > 0 && m > 0 {
            rows.push([
                (i as f64 + 0.5) * TAU / BINS as f64,
                a / n as f64,
                b / m as f64,
            ]);
        }
    }
    if rows.len() < BINS * 9 / 10 {
        return Value::Null;
    }
    let count = rows.len() as f64;
    let mean = |i: usize| rows.iter().map(|v| v[i]).sum::<f64>() / count;
    let center = (mean(1) + mean(2)) / 2.;
    let points: Vec<_> = rows
        .iter()
        .map(|&[x, a, b]| [x, (a + b) / 2. - center])
        .collect();
    let c = rows.iter().map(|p| p[0].cos()).sum::<f64>() / count;
    let s = rows.iter().map(|p| p[0].sin()).sum::<f64>() / count;
    let (mut cc, mut ss, mut cs) = (0., 0., 0.);
    let mut rhs = [[0.; 2]; 2];
    for &[x, a, b] in &rows {
        let (sin, cos) = x.sin_cos();
        let (u, v) = (cos - c, sin - s);
        cc += u * u;
        ss += v * v;
        cs += u * v;
        for (totals, y) in rhs.iter_mut().zip([a, b]) {
            totals[0] += u * y;
            totals[1] += v * y;
        }
    }
    let det = cc * ss - cs * cs;
    if det <= 1e-9 {
        return Value::Null;
    }
    let [f, r] = rhs.map(|[u, v]| [(ss * u - cs * v) / det, (cc * v - cs * u) / det]);
    json!({"points":points, "forward":f[0].hypot(f[1]), "reverse":r[0].hypot(r[1]),
        "cos":(f[0]+r[0])/2., "sin":(f[1]+r[1])/2.})
}
