use super::*;

impl StudioCtx {
    pub fn load_scope_value_labels() -> bool {
        std::fs::read(ToolPathsConfig::config_dir().join("scope.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|doc| doc["showValueLabels"].as_bool())
            .unwrap_or(true)
    }

    pub fn set_scope_value_labels(&self, show: bool) {
        if self.scope_value_labels.get_untracked() == show {
            return;
        }
        self.scope_value_labels.set(show);
        if let Err(e) = std::fs::write(
            ToolPathsConfig::config_dir().join("scope.json"),
            json!({"showValueLabels":show}).to_string(),
        ) {
            self.push_toast("warning", "未能保存示波器显示设置", e.to_string());
        }
    }

    pub fn reset_scope(&self) {
        self.scope_buf.borrow_mut().reset();
        self.scope_metadata.update(|v| *v = v.wrapping_add(1));
        self.scope_gen.update(|v| *v = v.wrapping_add(1));
    }

    pub fn call_rtscope(&self, action_params: Value) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        self.spawn_task(async move {
            let res = blocking(move || orch.call("rtscope", "scope.action", action_params)).await;
            match res {
                Ok(Ok(out)) => {
                    if let Some(csv) = out["exportedCsv"].as_str() {
                        ctx.push_toast("success", "已导出 CSV 波形数据", csv);
                    }
                    if !out["frame"].is_null() {
                        ctx.scope_frame.set(Rc::new(out["frame"].clone()));
                    }
                }
                Ok(Err(e)) => ctx.push_toast("danger", "示波器操作失败", e),
                Err(_) => {}
            }
        });
    }

    pub fn call_rtscope_rpc(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        self.spawn_task(async move {
            let res = blocking(move || orch.call("rtscope", &m, params)).await;
            match res {
                Ok(Ok(out)) => {
                    if out.get("tabs").is_some() || out.get("channels").is_some() {
                        ctx.scope_frame.set(Rc::new(out));
                    } else if !out["frame"].is_null() {
                        ctx.scope_frame.set(Rc::new(out["frame"].clone()));
                    }
                    if let Some(msg) = ok_msg {
                        ctx.push_toast("success", msg, "");
                    }
                }
                Ok(Err(e)) => ctx.push_toast("danger", "示波器操作失败", e),
                Err(_) => {}
            }
        });
    }
}

#[derive(Default, Clone)]
pub(crate) struct ScopeSelection {
    pub channels: Vec<String>,
    pub hidden: std::collections::BTreeSet<String>,
    pub from: Option<(u64, f64)>,
    pub window: Option<f64>,
}

pub(crate) const CALIBRATION_SCOPES: &[(&str, &str, &[&str], f64)] = &[
    (
        "encoder_joint",
        "编码器标定",
        &["motor_position_rad", "output_position_rad"],
        5.0,
    ),
    (
        "electrical_zero",
        "电角度零位校准",
        &["electrical_angle_rad"],
        4.0,
    ),
    (
        "friction_id",
        "摩擦辨识",
        &["output_speed_rad_s", "iq_a"],
        5.0,
    ),
    (
        "torque_ripple",
        "负载力矩倍频辨识",
        &[
            "load_torque_nm",
            "em_torque_nm",
            "electrical_angle_rad",
            "iq_a",
        ],
        4.0,
    ),
    (
        "load_torque_zero",
        "力矩标零",
        &["load_torque_nm", "output_position_rad"],
        3.0,
    ),
];
pub(crate) const FRICTION_RESULT: &str = "op::friction_result";

pub(crate) fn scope_title(suffix: &str) -> String {
    CALIBRATION_SCOPES
        .iter()
        .find(|item| item.0 == suffix)
        .map(|item| item.1.to_owned())
        .unwrap_or_else(|| format!("示波器 {suffix}"))
}

#[derive(Clone, Copy, PartialEq)]
struct Calibration {
    id: &'static str,
    channels: &'static [&'static str],
    seconds: f64,
    running: bool,
}

fn current_calibration(state: &Value) -> Option<Calibration> {
    if state["connected"] != true {
        return None;
    }
    let workflows = state["workflows"].as_array()?;
    for phase in ["running", "pending_confirm"] {
        for wf in workflows.iter().filter(|wf| wf["phase"] == phase) {
            if let Some(&(id, _, channels, seconds)) =
                CALIBRATION_SCOPES.iter().find(|item| wf["id"] == item.0)
            {
                let channels = match (id, wf["activeVariant"].as_str()) {
                    ("encoder_joint", Some("motor")) => &channels[..1],
                    ("encoder_joint", Some("output")) => &channels[1..],
                    _ => channels,
                };
                return Some(Calibration {
                    id,
                    channels,
                    seconds,
                    running: phase == "running",
                });
            }
        }
    }
    None
}

impl StudioCtx {
    pub(crate) fn bind_calibration_scopes(&self) {
        let fast = self.link_fast;
        let full = self.link_full;
        let workflow = computed(move || current_calibration(&fast.get()));
        let target = self.clone();
        let previous = std::cell::Cell::new(None::<Calibration>);
        effect(move || {
            let next = workflow.get();
            let last = previous.replace(next);
            if next == last {
                return;
            }
            if let Some(old) = last.filter(|x| x.running)
                && fast.get_untracked()["connected"] == true
                && let Some(handle) = target
                    .scope_controls
                    .borrow()
                    .get(&format!("op::scope:{}", old.id))
                    .cloned()
            {
                let _ = handle(&json!({"op":"pause"}));
                let _ = handle(&json!({"op":"all"}));
            }
            let Some(run) = next else {
                return;
            };
            if !run.running && last.is_some_and(|old| old.id == run.id) {
                return;
            }
            let panel = format!("op::scope:{}", run.id);
            let from = if run.running {
                let buf = target.scope_buf.borrow();
                buf.rows.back().map(|row| (buf.epoch, row[0] + 1e-6))
            } else {
                None
            };
            let channels = run
                .channels
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>();
            target.scope_selections.borrow_mut().insert(
                panel.clone(),
                ScopeSelection {
                    channels: channels.clone(),
                    from,
                    window: Some(run.seconds),
                    ..Default::default()
                },
            );
            let handle = target.scope_controls.borrow().get(&panel).cloned();
            if let Some(handle) = handle {
                let _ = handle(
                    &json!({"op":"calibration","channels":channels,"seconds":run.seconds,"start":from.map(|v|v.1)}),
                );
            }
            target.media_panel.set(panel.clone());
            target.focus_or_open_dock_panel(Some("operate"), &panel);
        });
        let result = computed(move || {
            let state = full.get();
            if state["connected"] != true {
                return None;
            }
            let result = &state["frictionResult"];
            if !result.is_object() {
                return None;
            }
            Some((
                result["start"].as_u64(),
                result["error"].as_str().map(str::to_owned),
            ))
        });
        let ctx = self.clone();
        effect(move || {
            if result.get().is_some() {
                ctx.focus_or_open_dock_panel(Some("operate"), FRICTION_RESULT);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn select_only_the_active_calibration_signals() {
        let mut frame = json!({"connected":true,"workflows":[{"id":"electrical_zero","phase":"idle"},{"id":"encoder_joint","phase":"running","activeVariant":"output"}]});
        let current = |state: &Value| current_calibration(state).unwrap().channels;
        assert_eq!(current(&frame), ["output_position_rad"]);
        frame["workflows"][1]["activeVariant"] = json!("motor");
        assert_eq!(current(&frame), ["motor_position_rad"]);
        frame["workflows"][1]["phase"] = json!("committed");
        assert!(current_calibration(&frame).is_none());
        frame["workflows"][0]["phase"] = json!("running");
        assert_eq!(current(&frame), ["electrical_angle_rad"]);
        frame["connected"] = json!(false);
        assert!(current_calibration(&frame).is_none());
    }
}
