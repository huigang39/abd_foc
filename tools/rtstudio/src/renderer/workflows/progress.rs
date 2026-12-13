use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
struct ProgressSegments {
    per_row: usize,
    completed: usize,
    scanning: bool,
}

fn electrical_cycles(project: &Value, stage: u32, percent: f64) -> Option<ProgressSegments> {
    let pairs = project["actuator"]["motor"]["polePairs"].as_f64()? as usize;
    if !(1..=256).contains(&pairs) {
        return None;
    }
    let policy = &project["firmware"]["policy"];
    let time =
        |key: &str, fallback: f64| policy[key].as_f64().filter(|v| *v > 0.).unwrap_or(fallback);
    let start = time("calibrationStartS", 1.2);
    let ramp = time("calibrationRampS", 1.);
    let span = time("calibrationSweepS", 1.) + time("calibrationHoldS", 1.);
    let total = start + (2 * pairs) as f64 * span + ramp;
    let elapsed = total * percent.clamp(0., 100.) / 100.;
    let index = ((elapsed - start) / span).floor() as usize;
    let completed = match stage {
        2 => index.min(pairs - 1),
        3 => index.clamp(pairs, 2 * pairs - 1),
        4 | 5 => 2 * pairs,
        _ => 0,
    };
    Some(ProgressSegments {
        per_row: pairs,
        completed,
        scanning: matches!(stage, 2 | 3),
    })
}

fn cycle_rows(progress: ProgressSegments, labels: &[&str]) -> AnyElement {
    let mut rows = view().w_full().flex().flex_col().gap_1p5();
    for (direction, &label) in labels.iter().enumerate() {
        let offset = direction * progress.per_row;
        let completed = progress
            .completed
            .saturating_sub(offset)
            .min(progress.per_row);
        let active =
            progress.scanning && (offset..offset + progress.per_row).contains(&progress.completed);
        let mut track = view().flex().flex_col().flex_1().gap(px(3.));
        for start in (0..progress.per_row).step_by(24) {
            let mut group = view().w_full().flex().flex_row().gap(px(2.));
            for i in start..(start + 24).min(progress.per_row) {
                let current = active && i == completed;
                let color = if i < completed {
                    pal::PRIMARY
                } else if current {
                    pal::SUCCESS
                } else {
                    pal::BORDER
                };
                group = group.child(
                    view()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(8.))
                        .rounded(px(2.))
                        .bg(color),
                );
            }
            track = track.child(group);
        }
        let color = if active {
            pal::SUCCESS
        } else {
            pal::TEXT_SECONDARY
        };
        let count = completed + usize::from(active);
        rows = rows.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(text(label.to_owned()).text_xs().text_color(color))
                .child(track)
                .child(
                    text(format!("{count}/{}", progress.per_row))
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .text_color(color),
                ),
        );
    }
    rows.into_element()
}

fn encoder_stages(stage: u32, variant: &str) -> (ProgressSegments, &'static [&'static str]) {
    let (start, labels): (usize, &[&str]) = match variant {
        "motor" => (1, &["电机轴"]),
        "output" => (9, &["输出轴"]),
        _ => (1, &["电机轴", "输出轴"]),
    };
    let max = labels.len() * 8;
    let stage = stage as usize;
    let completed = if stage > 17 {
        0
    } else {
        stage.saturating_sub(start).min(max)
    };
    (
        ProgressSegments {
            per_row: 8,
            completed,
            scanning: (start..start + max).contains(&stage),
        },
        labels,
    )
}

fn step_labels(id: &str, stage: u32) -> (&'static [&'static str], usize) {
    match id {
        "friction_id" => (
            &["静摩擦", "速度采样", "停转", "拟合", "写入"],
            match stage {
                0x51 | 0x52 => 1,
                0x5d => 2,
                0x55 => 3,
                0x5e => 4,
                _ => 0,
            },
        ),
        "torque_ripple" => (
            &["正向", "停转", "反向", "停转", "拟合", "写入"],
            stage.saturating_sub(1).min(4) as usize,
        ),
        "load_torque_zero" => (
            &["预热", "预定位", "靠近", "稳定", "采样", "写入"],
            stage.min(4) as usize,
        ),
        "electrical_zero" => (
            &["启动", "正向", "反向", "降流", "写入"],
            stage.saturating_sub(1).min(4) as usize,
        ),
        _ => (&[], 0),
    }
}

pub(super) fn calibration_steps(ctx: &StudioCtx, wf: &Value, phase: &str) -> AnyElement {
    let id = wf["id"].as_str().unwrap_or_default().to_owned();
    let active = matches!(phase, "running" | "pending_confirm");
    let pending = phase == "pending_confirm";
    let finished = phase == "committed";
    let variant = if active {
        wf["activeVariant"].as_str().unwrap_or_default().to_owned()
    } else {
        String::new()
    };
    if id == "encoder_joint" && !active {
        return view().into_element();
    }
    let fast = ctx.link_fast;
    let code = ctx.code_state;
    let steps = computed(move || {
        let (stage, percent) = if finished || pending {
            (5, 100.)
        } else if active {
            let snapshot = fast.get();
            let item = snapshot["workflows"]
                .as_array()
                .and_then(|list| list.iter().find(|w| w["id"] == id))
                .unwrap_or(&Value::Null);
            let stage = if id == "encoder_joint" {
                crate::state::calibration::encoder_stage(item, &snapshot)
            } else {
                item["stage"].as_u64().unwrap_or_default() as u32
            };
            (stage, item["progressPct"].as_f64().unwrap_or_default())
        } else {
            (0, 0.)
        };
        if id == "encoder_joint" {
            let (stages, labels) = encoder_stages(stage, &variant);
            return (Some(stages), labels, 0);
        }
        let cycles = if id == "electrical_zero" {
            electrical_cycles(&code.get()["v3"], stage, percent)
        } else {
            None
        };
        if let Some(cycles) = cycles {
            return (Some(cycles), &["正向", "反向"][..], 0);
        }
        let (labels, step) = step_labels(&id, stage);
        let step = if finished {
            labels.len()
        } else if pending {
            labels.len().saturating_sub(1)
        } else {
            step
        };
        (cycles, labels, step)
    });
    dynamic(move || {
        let (cycles, labels, step) = steps.get();
        if let Some(progress) = cycles {
            return cycle_rows(progress, labels);
        }
        if labels.is_empty() {
            return view().into_element();
        }
        step_row(labels, step)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoder_tracks_the_axis_reported_by_the_device() {
        let (motor, labels) = encoder_stages(5, "motor");
        assert_eq!(labels, &["电机轴"]);
        assert_eq!(motor.completed, 4);
        let (output, labels) = encoder_stages(11, "output");
        assert_eq!(labels, &["输出轴"]);
        assert_eq!(output.completed, 2);
        assert_eq!(encoder_stages(11, "all").0.completed, 10);
        assert!(!encoder_stages(0, "all").0.scanning);
        assert!(!encoder_stages(0x36, "output").0.scanning);
    }

    #[test]
    fn electrical_cycles_follow_the_motor_and_the_device_direction() {
        let project = json!({"actuator":{"motor":{"polePairs":14}},"firmware":{"policy":{"calibrationStartS":1.2,"calibrationSweepS":1,"calibrationHoldS":1,"calibrationRampS":1}}});
        let cycles = |stage, pct| electrical_cycles(&project, stage, pct).unwrap();
        assert_eq!(cycles(1, 0.).completed, 0);
        assert_eq!(cycles(2, 50.).completed, 13);
        assert_eq!(cycles(3, 50.).completed, 14);
        assert_eq!(cycles(3, 74.).completed, 20);
        assert_eq!(cycles(4, 99.).completed, 28);
        assert!(!cycles(5, 100.).scanning);
        let other = json!({"actuator":{"motor":{"polePairs":7}}});
        assert_eq!(electrical_cycles(&other, 5, 100.).unwrap().completed, 14);
    }
}

fn step_row(labels: &[&'static str], stage: usize) -> AnyElement {
    let mut row = view().flex().flex_row().w_full().items_center();
    for (idx, label) in labels.iter().copied().enumerate() {
        let done = idx < stage;
        let current = idx == stage;
        let connector = |filled: bool| {
            view()
                .flex_1()
                .h(px(2.))
                .bg(if filled { pal::PRIMARY } else { pal::BORDER })
        };
        let mut line = view().flex().flex_row().w_full().items_center();
        line = if idx == 0 {
            line.child(view().flex_1())
        } else {
            line.child(connector(idx <= stage))
        };
        line = line.child(
            view()
                .size(px(16.))
                .rounded_full()
                .border_1()
                .border_color(if current || done {
                    pal::PRIMARY_BORDER
                } else {
                    pal::CONTROL_BORDER
                })
                .bg(if done { pal::PRIMARY } else { pal::CARD_BG })
                .flex()
                .items_center()
                .justify_center()
                .when(done, |dot| {
                    dot.child(icon_svg("check", 11.).text_color(pal::PRIMARY_FG))
                })
                .when(current, |dot| {
                    dot.child(view().size(px(7.)).rounded_full().bg(pal::SUCCESS))
                }),
        );
        line = if idx + 1 == labels.len() {
            line.child(view().flex_1())
        } else {
            line.child(connector(done))
        };
        row = row.child(
            view()
                .flex_1()
                .flex()
                .flex_col()
                .gap_1()
                .items_center()
                .child(line)
                .child(
                    text(label)
                        .text_size(px(11.))
                        .text_color(if done || current {
                            pal::TEXT_PRIMARY
                        } else {
                            pal::TEXT_MUTED
                        }),
                ),
        );
    }
    row.into_element()
}
