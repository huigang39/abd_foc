use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScopeFreeView {
    pub x: Option<(f64, f64)>,
    pub y_left: Option<(f64, f64)>,
    pub y_right: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ScopeViewMode {
    Follow,
    #[default]
    All,
    Free(ScopeFreeView),
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct ScopeTimeView {
    pub generation: (u64, u64),
    pub mode: ScopeViewMode,
    pub frozen_t: Option<f64>,
}

#[derive(Default, Clone, PartialEq)]
pub struct ScopeSelection {
    pub title: Option<String>,
    pub channels: Vec<String>,
    pub hidden: std::collections::BTreeSet<String>,
    pub from: Option<(u64, f64)>,
    pub window: Option<f64>,
    pub time_view: ScopeTimeView,
    pub scale_mode: Option<String>,
    pub trigger: Value,
}

fn panel_name(tab: &str) -> &str {
    tab.strip_prefix("live-").unwrap_or(tab)
}

fn workflow_tab(workflow: &Value) -> Option<&str> {
    workflow["openScopeTab"].as_str().filter(|s| !s.is_empty())
}

impl ScopeSampleBuffer {
    fn time_preset(&self, key: &str) -> Option<&Value> {
        self.preset_tabs
            .as_ref()?
            .iter()
            .find(|t| t["kind"] == "time" && t["id"] == key)
    }

    fn live_preset(&self, name: &str) -> Option<&Value> {
        self.time_preset(&format!("live-{name}"))
            .or_else(|| self.time_preset(name))
    }

    pub fn scope_title(&self, name: &str, link: &Value) -> String {
        self.live_preset(name)
            .and_then(|p| p["title"].as_str())
            .filter(|title| !title.trim().is_empty())
            .or_else(|| {
                link["workflows"].as_array()?.iter().find_map(|wf| {
                    let key = workflow_tab(wf)
                        .map(panel_name)
                        .or_else(|| wf["id"].as_str())?;
                    (key == name)
                        .then(|| wf["title"].as_str())
                        .flatten()
                        .filter(|title| !title.trim().is_empty())
                })
            })
            .map(str::to_owned)
            .unwrap_or_else(|| format!("示波器 {name}"))
    }

    pub fn scope_defaults(&self, tab: Option<&str>) -> Option<ScopeSelection> {
        let Some(name) = tab else {
            return Some(self.selection(self.time_preset("main").unwrap_or(&Value::Null)));
        };
        self.live_preset(name).map(|tab| self.selection(tab))
    }

    fn selection(&self, tab: &Value) -> ScopeSelection {
        let mut channels = Vec::new();
        for name in tab["channels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !name.is_empty() && !channels.iter().any(|key| key == name) {
                channels.push(name.to_owned());
            }
        }
        if channels.is_empty() {
            channels.clone_from(&self.default_visible);
        }
        let window = tab["windowSeconds"]
            .as_f64()
            .filter(|t| t.is_finite() && *t > 0.)
            .or(self.default_window_s)
            .map(|t| t.max(0.02));
        let scale_mode = [
            tab["scaleMode"].as_str(),
            self.default_scale_mode.as_deref(),
        ]
        .into_iter()
        .flatten()
        .find(|m| matches!(*m, "single" | "dual" | "normalized"))
        .map(str::to_owned);
        ScopeSelection {
            channels,
            window,
            scale_mode,
            trigger: tab["trigger"].clone(),
            ..Default::default()
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct WorkflowScope {
    pub id: String,
    pub selection: ScopeSelection,
    pub running: bool,
}

pub(super) fn active_workflow_scope(
    state: &Value,
    buf: &ScopeSampleBuffer,
) -> Option<WorkflowScope> {
    if state["connected"] != true {
        return None;
    }
    let workflows = state["workflows"].as_array()?;
    for phase in ["running", "pending_confirm"] {
        for wf in workflows.iter().filter(|wf| wf["phase"] == phase) {
            let Some(id) = wf["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            let key = workflow_tab(wf);
            let name = key.map(panel_name).unwrap_or(id);
            if name.is_empty() {
                continue;
            }
            let selection = match key {
                Some(tab) => buf.time_preset(tab),
                None => buf.live_preset(name),
            }
            .map(|tab| buf.selection(tab))
            .or_else(|| {
                if buf
                    .preset_tabs
                    .as_ref()
                    .is_some_and(|tabs| !tabs.is_empty())
                {
                    return None;
                }
                let selection = buf.selection(wf);
                (!selection.channels.is_empty()).then_some(selection)
            });
            let Some(mut selection) = selection else {
                continue;
            };
            if let Some(axis) = wf["activeVariant"].as_str()
                && selection
                    .channels
                    .iter()
                    .any(|c| PositionView::axis(c) == Some(axis))
            {
                selection
                    .channels
                    .retain(|c| PositionView::axis(c).is_none_or(|a| a == axis));
            }
            return Some(WorkflowScope {
                id: name.to_owned(),
                selection,
                running: phase == "running",
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_presets_use_workflow_and_default_signals() {
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(&json!({"defaultVisible":["velocity"], "defaultWindowS":3.0}));
        let mut frame = json!({"connected":true,"workflows":[{"id":"tune","title":"调试","phase":"running","openScopeTab":"live-trace"}]});
        let run = active_workflow_scope(&frame, &buf).unwrap();
        assert_eq!(run.id, "trace");
        assert_eq!(buf.scope_title("trace", &frame), "调试");
        assert_eq!(run.selection.channels, ["velocity"]);
        assert_eq!(run.selection.window, Some(3.0));
        frame["workflows"][0]["channels"] = json!(["position"]);
        assert_eq!(
            active_workflow_scope(&frame, &buf)
                .unwrap()
                .selection
                .channels,
            ["position"]
        );
        frame["workflows"][0]["phase"] = json!("committed");
        assert!(active_workflow_scope(&frame, &buf).is_none());
        assert!(buf.scope_defaults(Some("2")).is_none());
    }

    #[test]
    fn select_only_the_active_calibration_signals() {
        let mut frame = json!({"connected":true,"workflows":[{"id":"align","phase":"running","activeVariant":"output"}]});
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(&json!({"presetTabs":[{"kind":"time","id":"live-align","channels":["motor_position_rad","output_position_rad"]}]}));
        let current = |state: &Value| {
            active_workflow_scope(state, &buf)
                .unwrap()
                .selection
                .channels
        };
        assert_eq!(current(&frame), ["output_position_rad"]);
        frame["workflows"][0]["activeVariant"] = json!("motor");
        assert_eq!(current(&frame), ["motor_position_rad"]);
        frame["workflows"][0]["activeVariant"] = json!("both");
        assert_eq!(
            current(&frame),
            ["motor_position_rad", "output_position_rad"]
        );
        frame["connected"] = json!(false);
        assert!(active_workflow_scope(&frame, &buf).is_none());
    }

    #[test]
    fn custom_workflow_uses_its_declared_signals_title_and_time_window() {
        let mut buf = ScopeSampleBuffer::default();
        assert!(buf.ingest_delta(&json!({
            "seq":4, "uiRevision":7, "defaultScaleMode":"single","defaultWindowS":3.5,
            "defaultVisible":["temperature"],
            "presetTabs":[
                {"kind":"time","id":"warmup-trace","title":"温升观测","channels":["a","b","a"],"windowSeconds":7.5,"scaleMode":"normalized","trigger":{"mode":"normal","channel":"b","edge":"falling","level":2.1}},
                {"kind":"fft","id":"other"}
            ]
        })));
        let main = buf.scope_defaults(None).unwrap();
        assert_eq!(ScopeViewMode::default(), ScopeViewMode::All);
        assert_eq!(main.time_view.mode, ScopeViewMode::All);
        assert_eq!(main.channels, ["temperature"]);
        assert_eq!(main.window, Some(3.5));
        assert_eq!(main.scale_mode.as_deref(), Some("single"));
        let mut frame = json!({"connected":true,"workflows":[{"id":"thermal_test","phase":"running","openScopeTab":"warmup-trace"}]});
        let run = active_workflow_scope(&frame, &buf).unwrap();
        assert_eq!(run.id, "warmup-trace");
        assert_eq!(buf.scope_title(&run.id, &frame), "温升观测");
        assert_eq!(run.selection.channels, ["a", "b"]);
        assert_eq!(run.selection.window, Some(7.5));
        assert_eq!(run.selection.scale_mode.as_deref(), Some("normalized"));
        assert_eq!(run.selection.trigger["channel"], "b");
        frame["workflows"][0]["openScopeTab"] = json!("other");
        assert!(active_workflow_scope(&frame, &buf).is_none());
        assert!(buf.scope_defaults(Some("electrical_zero")).is_none());
    }
}
