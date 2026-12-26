use super::*;

impl ScopeTuiApp {
    pub(super) fn apply_control_value(&mut self, idx: usize, new_val: Value) {
        let Some(ctrl) = self.controls.get(idx).cloned() else {
            return;
        };
        let key = ctrl["key"].as_str().unwrap_or("").to_owned();
        let label = ctrl["label"].as_str().unwrap_or(&key).to_owned();
        let started = Instant::now();
        match self.link.write(&key, &new_val) {
            Ok(_) => {
                self.controls[idx]["value"] = new_val.clone();
                let ms = started.elapsed().as_millis();
                let msg = if self.zh {
                    format!("已写入 {label} = {new_val} ({ms} ms)")
                } else {
                    format!("Wrote {label} = {new_val} ({ms} ms)")
                };
                self.set_status(msg, false);
            }
            Err(err) => {
                let msg = if self.zh {
                    format!("写入失败 ({label}): {err}")
                } else {
                    format!("Write failed ({label}): {err}")
                };
                self.set_status(msg, true);
            }
        }
    }

    pub(super) fn set_slider_ratio(&mut self, idx: usize, ratio: f64) {
        let Some(ctrl) = self.controls.get(idx) else {
            return;
        };
        let mn = ctrl["min"].as_f64().unwrap_or(0.0);
        let mx = ctrl["max"].as_f64().unwrap_or(1.0);
        let step = ctrl["step"].as_f64().unwrap_or(0.01).max(1e-6);
        let raw = mn + (mx - mn) * ratio.clamp(0.0, 1.0);
        let snapped = (((raw - mn) / step).round() * step + mn).clamp(mn.min(mx), mn.max(mx));
        let rounded = (snapped * 1e6).round() / 1e6;
        self.apply_control_value(idx, json!(rounded));
    }

    pub(super) fn step_selected_control(&mut self, dir: f64) {
        let Some(idx) = self
            .control_table
            .selected()
            .filter(|&i| i < self.controls.len())
        else {
            return;
        };
        let widget = self.controls[idx]["widget"].as_str().unwrap_or("number");
        match widget {
            "switch" => {
                let on_val = self.controls[idx]
                    .get("on")
                    .cloned()
                    .unwrap_or_else(|| json!(true));
                let off_val = self.controls[idx]
                    .get("off")
                    .cloned()
                    .unwrap_or_else(|| json!(false));
                let cur = self.controls[idx]
                    .get("value")
                    .cloned()
                    .unwrap_or(off_val.clone());
                let next = if cur == on_val { off_val } else { on_val };
                self.apply_control_value(idx, next);
            }
            "select" => {
                let Some(opts) = self.controls[idx]["options"].as_array().cloned() else {
                    return;
                };
                if opts.is_empty() {
                    return;
                }
                let cur = self.controls[idx].get("value");
                let pos = opts
                    .iter()
                    .position(|o| Some(&o["value"]) == cur)
                    .unwrap_or(0);
                let next_pos = if dir >= 0.0 {
                    (pos + 1) % opts.len()
                } else {
                    (pos + opts.len() - 1) % opts.len()
                };
                let next_val = opts[next_pos]["value"].clone();
                self.apply_control_value(idx, next_val);
            }
            "slider" | "number" => {
                let step = self.controls[idx]["step"].as_f64().unwrap_or(0.1).max(1e-6);
                let cur = self.controls[idx]["value"]
                    .as_f64()
                    .or_else(|| self.controls[idx]["min"].as_f64())
                    .unwrap_or(0.0);
                let mut next = cur + dir * step;
                if let Some(mn) = self.controls[idx]["min"].as_f64() {
                    next = next.max(mn);
                }
                if let Some(mx) = self.controls[idx]["max"].as_f64() {
                    next = next.min(mx);
                }
                let rounded = (next * 1e6).round() / 1e6;
                self.apply_control_value(idx, json!(rounded));
            }
            _ => {}
        }
    }

    pub(super) fn begin_edit_selected_control(&mut self) {
        if let Some(idx) = self
            .control_table
            .selected()
            .filter(|&i| i < self.controls.len())
        {
            let w = self.controls[idx]["widget"].as_str().unwrap_or("number");
            if w == "switch" || w == "select" {
                self.step_selected_control(1.0);
            } else {
                self.edit_buf = self.controls[idx]
                    .get("value")
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                self.editing_control = true;
            }
        }
    }

    pub(super) fn sync_profile_params(&mut self) {
        match self.link.fetch_controls() {
            Ok(arr) => {
                if arr.is_empty() {
                    let msg = self.tr(
                        "No --profile configured or profile has no writable parameters",
                        "当前未配置 --profile 或 Profile 参数为空",
                    );
                    self.set_status(msg, true);
                    return;
                }
                let mut added = 0usize;
                for ctrl in arr {
                    if let Some(existing) =
                        self.controls.iter_mut().find(|c| c["key"] == ctrl["key"])
                    {
                        existing["value"] = ctrl["value"].clone();
                        continue;
                    }
                    self.controls.push(ctrl);
                    added += 1;
                }
                if !self.controls.is_empty() && self.control_table.selected().is_none() {
                    self.control_table.select(Some(0));
                }
                self.side_tab = SideTab::Control;
                self.sidebar_open = true;
                let total = self.controls.len();
                let msg = if self.zh {
                    format!("已同步 Profile 参数 (新增 {added} 个控件, 共 {total} 个)")
                } else {
                    format!("Synced profile parameters (added {added} controls, {total} total)")
                };
                self.set_status(msg, false);
            }
            Err(e) => {
                let msg = if self.zh {
                    format!("同步参数失败: {e}")
                } else {
                    format!("Failed to sync parameters: {e}")
                };
                self.set_status(msg, true);
            }
        }
    }
}
