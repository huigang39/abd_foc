use serde_json::Value;

mod stage;
pub use stage::stage_description;

pub fn can_confirm(wf: &Value) -> bool {
    wf["requiresConfirm"] == true
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ProgressSegments {
    pub per_row: usize,
    pub completed: usize,
    pub scanning: bool,
}

pub struct SegmentView<'a> {
    pub rows: &'a [Value],
    pub progress: ProgressSegments,
    pub status: Option<&'a str>,
}

fn inferred_stage(wf: &Value, offset: usize, count: usize, single_row: bool) -> Option<usize> {
    let spec = &wf["progressView"];
    let percent = if single_row {
        spec["singleRowStepPercent"].as_f64()
    } else {
        None
    }
    .or_else(|| spec["stepPercent"].as_f64())?;
    let step = (percent * 10.).round() as usize;
    let tenths = (wf["progressPct"].as_f64()?.clamp(0., 100.) * 10.).round() as usize;
    if step == 0 || tenths == 0 || !tenths.is_multiple_of(step) || tenths / step > count {
        return None;
    }
    Some(offset + tenths / step - 1)
}

pub fn segment_view(wf: &Value) -> Option<SegmentView<'_>> {
    let spec = &wf["progressView"];
    if spec["type"] != "segments" || wf["phase"] != "running" {
        return None;
    }
    let rows = spec["rows"].as_array()?.as_slice();
    let per_row = spec["perRow"].as_u64().filter(|n| (1..=256).contains(n))? as usize;
    if !(1..=32).contains(&rows.len()) {
        return None;
    }
    let first = spec["firstStage"].as_u64().unwrap_or(1) as usize;
    let selected = wf["activeVariant"]
        .as_str()
        .and_then(|id| rows.iter().position(|r| r["variant"] == id));
    let offset = selected.unwrap_or(0) * per_row;
    let visible = selected.map_or(rows, |i| &rows[i..=i]);
    let count = per_row * visible.len();
    let position = if wf["feedbackSeen"] == false {
        None
    } else if let Some(stage) = wf["stage"].as_u64().filter(|stage| *stage > 0) {
        (stage as usize)
            .checked_sub(first)
            .filter(|index| *index <= per_row * rows.len())
            .map(|index| {
                if selected.is_some() && offset > 0 && index < per_row {
                    index + offset
                } else {
                    index
                }
            })
    } else {
        inferred_stage(wf, offset, count, selected.is_some())
    };
    let status = match position {
        None => spec["waiting"].as_str(),
        Some(index) if index == per_row * rows.len() => spec["finishing"].as_str(),
        Some(index) => rows[index / per_row]["status"].as_str(),
    };
    Some(SegmentView {
        rows: visible,
        progress: ProgressSegments {
            per_row,
            completed: position
                .unwrap_or_default()
                .saturating_sub(offset)
                .min(count),
            scanning: position.is_some_and(|i| (offset..offset + count).contains(&i)),
        },
        status,
    })
}

fn duration(project: &Value, field: &Value) -> f64 {
    field["path"]
        .as_str()
        .and_then(|path| project.pointer(path))
        .and_then(Value::as_f64)
        .filter(|n| *n > 0.)
        .or_else(|| field["default"].as_f64())
        .unwrap_or(0.)
        .max(0.)
}

pub fn cycle_progress(
    spec: &Value,
    project: &Value,
    stage: u64,
    percent: f64,
) -> Option<ProgressSegments> {
    let rows = spec["rows"].as_array()?;
    let per_row = project.pointer(spec["countPath"].as_str()?)?.as_f64()? as usize;
    if !(1..=256).contains(&per_row) || !(1..=32).contains(&rows.len()) {
        return None;
    }
    let timing = &spec["timing"];
    let start = duration(project, &timing["start"]);
    let end = duration(project, &timing["end"]);
    let span: f64 = timing["cycle"]
        .as_array()?
        .iter()
        .map(|v| duration(project, v))
        .sum();
    if span <= 0. || !span.is_finite() {
        return None;
    }
    let count = rows.len() * per_row;
    let total = start + count as f64 * span + end;
    let elapsed = total * percent.clamp(0., 100.) / 100.;
    let index = ((elapsed - start) / span).floor() as usize;
    let active = rows.iter().position(|row| row["stage"] == stage);
    let completed = if let Some(row) = active {
        index.clamp(row * per_row, (row + 1) * per_row - 1)
    } else if spec["completeStages"]
        .as_array()
        .is_some_and(|codes| codes.iter().any(|v| *v == stage))
    {
        count
    } else {
        0
    };
    Some(ProgressSegments {
        per_row,
        completed,
        scanning: active.is_some(),
    })
}

pub fn step_index(spec: &Value, stage: u64) -> usize {
    let index = if let Some(map) = spec["stageMap"].as_object() {
        map.get(&stage.to_string())
            .and_then(Value::as_u64)
            .unwrap_or(0)
    } else {
        stage.saturating_sub(spec["firstStage"].as_u64().unwrap_or(0))
    };
    let last = spec["labels"]
        .as_array()
        .map_or(0, |labels| labels.len().saturating_sub(1)) as u64;
    index
        .min(spec["lastStep"].as_u64().unwrap_or(last))
        .min(last) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn step_maps_and_offsets_bound_the_displayed_step() {
        let custom = json!({"labels":["warm","cool","off"],"stageMap":{"63":2}});
        assert_eq!(step_index(&custom, 63), 2);
        assert_eq!(step_index(&custom, 4), 0);
        let offset = json!({"labels":["warm","cool","off"],"firstStage":5,"lastStep":1});
        assert_eq!(step_index(&offset, 0), 0);
        assert_eq!(step_index(&offset, 6), 1);
        assert_eq!(step_index(&offset, 12), 1);
    }

    #[test]
    fn cycles_require_valid_timing_and_a_count() {
        let spec = json!({"rows":[{"stage":2}],"countPath":"/steps","timing":{"cycle":[{"path":"/delay"}]}});
        assert!(cycle_progress(&spec, &json!({"steps":4}), 2, 50.).is_none());
        assert!(cycle_progress(&spec, &json!({"delay":1}), 2, 50.).is_none());
        let progress = cycle_progress(&spec, &json!({"steps":4,"delay":1}), 2, 50.).unwrap();
        assert_eq!(progress.completed, 2);
        assert!(progress.scanning);
    }

    #[test]
    fn custom_segments_reject_invalid_lengths_and_unknown_stages() {
        let mut wf = json!({"phase":"running","stage":13,"progressView":{
            "type":"segments","rows":[{"label":"A"},{"label":"B","status":"cooling"}],
            "firstStage":10,"perRow":3,"finishing":"done"
        }});
        assert_eq!(segment_view(&wf).unwrap().status, Some("cooling"));
        wf["stage"] = json!(16);
        assert_eq!(segment_view(&wf).unwrap().status, Some("done"));
        wf["stage"] = json!(30);
        assert!(!segment_view(&wf).unwrap().progress.scanning);
        wf["progressView"]["perRow"] = json!(0);
        assert!(segment_view(&wf).is_none());
    }

    #[test]
    fn single_output_variant_maps_both_local_and_global_stages() {
        let mut wf = json!({
            "phase": "running",
            "activeVariant": "output",
            "feedbackSeen": true,
            "stage": 1,
            "progressView": {
                "type": "segments",
                "firstStage": 1,
                "perRow": 8,
                "waiting": "等待编码器反馈",
                "finishing": "正在读取校准结果",
                "rows": [
                    {"variant": "motor", "label": "电机轴", "status": "电机轴校准中"},
                    {"variant": "output", "label": "输出轴", "status": "输出轴校准中"}
                ]
            }
        });
        let view = segment_view(&wf).unwrap();
        assert_eq!(view.status, Some("输出轴校准中"));
        assert_eq!(view.progress.completed, 0);
        assert!(view.progress.scanning);

        wf["stage"] = json!(3);
        let view = segment_view(&wf).unwrap();
        assert_eq!(view.status, Some("输出轴校准中"));
        assert_eq!(view.progress.completed, 2);
        assert!(view.progress.scanning);

        wf["stage"] = json!(11);
        let view = segment_view(&wf).unwrap();
        assert_eq!(view.status, Some("输出轴校准中"));
        assert_eq!(view.progress.completed, 2);
        assert!(view.progress.scanning);

        wf["stage"] = json!(17);
        let view = segment_view(&wf).unwrap();
        assert_eq!(view.status, Some("正在读取校准结果"));
        assert_eq!(view.progress.completed, 8);
        assert!(!view.progress.scanning);
    }
}
