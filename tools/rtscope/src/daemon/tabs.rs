use super::*;

impl RtscopeDaemonState {
    pub fn open_tab(
        &mut self,
        tab_id: String,
        title_override: Option<String>,
        channels_override: Option<Vec<String>>,
    ) {
        let preset = self
            .profile
            .as_ref()
            .and_then(|p| p.preset_tabs.iter().find(|t| t.id == tab_id))
            .cloned();

        let title = title_override
            .filter(|s| !s.is_empty())
            .or_else(|| preset.as_ref().map(|p| p.title.clone()))
            .unwrap_or_else(|| tab_id.clone());
        let channels = channels_override
            .filter(|c| !c.is_empty())
            .or_else(|| preset.as_ref().map(|p| p.channels.clone()))
            .unwrap_or_default();
        let removable = preset.as_ref().map(|p| p.removable).unwrap_or(true);
        if let Some(p) = &preset {
            if let Some(w) = p.window_seconds {
                self.window_s = w.max(0.02);
            }
            if let Some(sm) = &p.scale_mode {
                self.scale_mode = sm.clone();
            }
        }

        let kind = if preset.as_ref().is_some_and(|p| p.kind == "fft") {
            ScopeTabKind::FftSpectrum {
                channels,
                removable,
            }
        } else {
            ScopeTabKind::LiveTimeDomain {
                channels,
                removable,
            }
        };

        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.title = title;
            existing.kind = kind;
        } else {
            self.tabs.push(ScopeTab {
                id: tab_id.clone(),
                title,
                kind,
            });
        }
        self.active_tab = tab_id;
        self.ui_revision += 1;
    }

    pub fn open_model(
        &mut self,
        model_id: &str,
        tab_id_override: Option<&str>,
        committed: bool,
        param_values: &BTreeMap<String, f64>,
        measured_scatter: &[[f64; 2]],
    ) -> Result<(), String> {
        let model = self
            .profile
            .as_ref()
            .and_then(|p| p.models.iter().find(|m| m.id == model_id))
            .cloned()
            .ok_or_else(|| format!("当前 .rtscope.json 未定义模型 '{model_id}'"))?;

        let mut vars = BTreeMap::new();
        for (var_name, p_def) in &model.parameters {
            let v = param_values
                .get(&p_def.param_key)
                .or_else(|| param_values.get(var_name))
                .copied()
                .unwrap_or(p_def.default);
            vars.insert(var_name.clone(), v);
        }

        let x_min = model.x_domain[0];
        let x_max = model.x_domain[1];
        let count = (model.x_domain[2].round() as usize).clamp(2, 4096);

        let mut evaluated_series = Vec::new();
        for s_def in &model.series {
            if s_def.source.as_deref() == Some("measured_scatter") {
                if !measured_scatter.is_empty() {
                    evaluated_series.push(StaticSeries {
                        id: s_def.id.clone(),
                        label: s_def.label.clone(),
                        color: s_def.color.clone(),
                        style: s_def.style.clone(),
                        dashed: s_def.dashed,
                        points: measured_scatter.to_vec(),
                    });
                }
            } else if let Some(formula) = &s_def.expr {
                let ast = Expr::parse(formula)?;
                let mut pts = Vec::with_capacity(count);
                for i in 0..count {
                    let frac = (i as f64) / ((count - 1) as f64);
                    let x = x_min + frac * (x_max - x_min);
                    pts.push([x, ast.eval(x, &vars)]);
                }
                evaluated_series.push(StaticSeries {
                    id: s_def.id.clone(),
                    label: s_def.label.clone(),
                    color: s_def.color.clone(),
                    style: s_def.style.clone(),
                    dashed: s_def.dashed,
                    points: pts,
                });
            }
        }

        let tab_id = tab_id_override
            .filter(|s| !s.is_empty())
            .unwrap_or(model_id)
            .to_owned();
        let title = if committed {
            format!("{} (已写入)", model.tab_title)
        } else {
            format!("{} (待确认)", model.tab_title)
        };

        let kind = ScopeTabKind::ResultModel {
            x_label: model.x_label,
            y_label: model.y_label,
            committed,
            series: evaluated_series,
        };

        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.title = title;
            existing.kind = kind;
        } else {
            self.tabs.push(ScopeTab {
                id: tab_id.clone(),
                title,
                kind,
            });
        }
        self.active_tab = tab_id;
        self.ui_revision += 1;
        Ok(())
    }

    pub fn export_csv(&mut self, path: Option<&str>) -> Result<PathBuf, String> {
        let out_path = match path {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => std::env::temp_dir().join("rtscope").join("capture.csv"),
        };
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut csv = String::from("time_s");
        for ch in &self.channels {
            csv.push(',');
            csv.push_str(ch);
        }
        csv.push('\n');
        for row in &self.samples {
            csv.push_str(&format!("{:.6}", row[0]));
            for i in 0..self.channels.len() {
                let v = row.get(1 + i).copied().unwrap_or(f64::NAN);
                if v.is_finite() {
                    csv.push_str(&format!(",{v:.6}"));
                } else {
                    csv.push(',');
                }
            }
            csv.push('\n');
        }
        fs::write(&out_path, csv).map_err(|e| format!("导出 CSV 失败: {e}"))?;
        self.last_export_path = Some(out_path.display().to_string());
        Ok(out_path)
    }

    pub fn apply_scope_action(&mut self, params: &Value) -> Result<Value, String> {
        let action = params["action"]
            .as_str()
            .or_else(|| params["id"].as_str())
            .unwrap_or("");
        let value = params.get("value").cloned().unwrap_or(Value::Null);

        if action == "viewport_px" || action == "scope.viewport_px" {
            if let Some(px) = value.as_u64().or_else(|| params["px"].as_u64()) {
                self.viewport_px = (px as usize).clamp(240, 4096);
            }
        } else if action == "wheel_zoom" || action == "plot.wheel_dy" {
            if let Some(dy) = value.as_f64().or_else(|| params["dy"].as_f64()) {
                let factor = if dy < 0.0 { 0.8 } else { 1.25 };
                self.window_s = (self.window_s * factor).max(0.02);
                self.ui_revision += 1;
            }
        } else if action == "place_cursor" || action == "scope.place_cursor" {
            let payload = if value.is_object() { &value } else { params };
            let x_opt = payload.get("x").and_then(Value::as_f64).or_else(|| {
                let ratio = payload
                    .get("ratio")
                    .and_then(Value::as_f64)?
                    .clamp(0.0, 1.0);
                let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(self.window_s);
                let lo = (latest_t - self.window_s).max(0.0);
                let hi = latest_t.max(lo + 1e-3);
                Some(lo + ratio * (hi - lo))
            });
            if let Some(x) = x_opt {
                match payload.get("slot").and_then(Value::as_str) {
                    Some("a") => self.cursor_a = Some(x),
                    Some("b") => self.cursor_b = Some(x),
                    _ => {
                        if !self.next_cursor_is_b {
                            self.cursor_a = Some(x);
                            self.next_cursor_is_b = true;
                        } else {
                            self.cursor_b = Some(x);
                            self.next_cursor_is_b = false;
                        }
                    }
                }
                self.ui_revision += 1;
            }
        } else if action == "select_tab" || action == "scope.active_tab" {
            if let Some(tab_id) = value.as_str().or_else(|| params["tabId"].as_str()) {
                self.active_tab = tab_id.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "close_tab" || action == "scope.close_tab" {
            if let Some(tab_id) = value.as_str().or_else(|| params["tabId"].as_str()) {
                self.close_tab(tab_id);
                self.ui_revision += 1;
            }
        } else if action == "toggle_channel" {
            if let Some(ch) = value.as_str().or_else(|| params["channel"].as_str()) {
                self.toggle_channel_visibility(ch);
                self.ui_revision += 1;
            }
        } else if let Some(ch) = action.strip_prefix("scope.toggle_channel:") {
            self.toggle_channel_visibility(ch);
            self.ui_revision += 1;
        } else if action == "solo_channel" {
            if let Some(ch) = value.as_str().or_else(|| params["channel"].as_str())
                && self.channels.iter().any(|c| c == ch)
            {
                self.user_customized_channels = true;
                self.visible_channels = vec![ch.to_owned()];
                self.trigger_channel = ch.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "reset_channels" || action == "scope.reset_channels" {
            self.user_customized_channels = false;
            self.refresh_default_visible_channels();
            self.ui_revision += 1;
        } else if action == "toggle_pause" || action == "scope.toggle_pause" {
            self.paused = !self.paused;
            if !self.paused && self.single_triggered_at.is_some() && self.trigger_mode == "single" {
                self.trigger_mode = "auto".into();
                self.single_triggered_at = None;
                self.single_armed = false;
            }
            self.ui_revision += 1;
        } else if action == "arm_single" || action == "scope.arm_single" {
            self.trigger_mode = "single".into();
            self.single_armed = true;
            self.single_triggered_at = None;
            self.paused = false;
            if self.trigger_channel.is_empty()
                && let Some(first) = self.visible_channels.first()
            {
                self.trigger_channel = first.clone();
            }
            self.ui_revision += 1;
        } else if action == "clear" || action == "scope.clear" {
            self.samples.clear();
            self.clear_seq = self.clear_seq.wrapping_add(1);
            self.cursor_a = None;
            self.cursor_b = None;
            self.single_triggered_at = None;
            self.ui_revision += 1;
        } else if action == "set_fft_points" || action == "scope.fft_points" {
            let size = value
                .as_u64()
                .or_else(|| params["fftPoints"].as_u64())
                .and_then(|n| usize::try_from(n).ok())
                .filter(|size| crate::spectrum_math::FFT_SIZES.contains(size))
                .ok_or("FFT 点数需要是 64 到 16384 之间的 2 的幂")?;
            self.fft_points = size;
            self.ui_revision += 1;
        } else if action == "set_window_s" || action == "scope.window_s" {
            if let Some(w) = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.parse::<f64>().ok()))
                .or_else(|| params["windowS"].as_f64())
            {
                self.window_s = w.max(0.02);
                self.ui_revision += 1;
            }
        } else if action == "set_scale_mode" || action == "scope.scale_mode" {
            if let Some(m) = value.as_str().or_else(|| params["scaleMode"].as_str())
                && matches!(m, "dual" | "normalized" | "single")
            {
                self.scale_mode = m.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_mode" || action == "scope.trigger_mode" {
            if let Some(m) = value.as_str().or_else(|| params["mode"].as_str())
                && matches!(m, "auto" | "normal" | "single")
            {
                self.trigger_mode = m.to_owned();
                if m == "single" {
                    self.single_armed = true;
                    self.single_triggered_at = None;
                    self.paused = false;
                } else {
                    self.single_armed = false;
                    self.single_triggered_at = None;
                }
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_edge" || action == "scope.trigger_edge" {
            if let Some(e) = value.as_str().or_else(|| params["edge"].as_str())
                && matches!(e, "rising" | "falling")
            {
                self.trigger_edge = e.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_channel" || action == "scope.trigger_channel" {
            if let Some(ch) = value.as_str().or_else(|| params["channel"].as_str()) {
                self.trigger_channel = ch.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_level" || action == "scope.trigger_level" {
            if let Some(lvl) = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
                .or_else(|| params["level"].as_f64())
            {
                self.trigger_level = lvl;
                self.ui_revision += 1;
            }
        } else if action == "trigger_auto_level" || action == "scope.trigger_auto_level" {
            let ch = if !self.trigger_channel.is_empty() {
                self.trigger_channel.clone()
            } else {
                self.visible_channels.first().cloned().unwrap_or_default()
            };
            if let Some(col) = self.channels.iter().position(|c| c == &ch) {
                let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
                let floor_t = (latest_t - self.window_s).max(0.0);
                let vals: Vec<f64> = self
                    .samples
                    .iter()
                    .filter(|r| r[0] >= floor_t)
                    .filter_map(|r| r.get(1 + col).copied().filter(|v| v.is_finite()))
                    .collect();
                if !vals.is_empty() {
                    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
                    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    self.trigger_level = ((lo + hi) * 0.5 * 1000.0).round() / 1000.0;
                    self.ui_revision += 1;
                }
            }
        } else if action == "toggle_cursors" || action == "scope.cursors_toggle" {
            if self.cursor_a.is_some() || self.cursor_b.is_some() {
                self.cursor_a = None;
                self.cursor_b = None;
                self.next_cursor_is_b = false;
            } else {
                let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(self.window_s);
                let lo = (latest_t - self.window_s).max(0.0);
                let span = (latest_t - lo).max(self.window_s * 0.5).max(0.1);
                self.cursor_a = Some(lo + span * 0.28);
                self.cursor_b = Some(lo + span * 0.72);
                self.next_cursor_is_b = false;
            }
            self.ui_revision += 1;
        } else if action == "clear_cursors" || action == "scope.cursors_clear" {
            self.cursor_a = None;
            self.cursor_b = None;
            self.next_cursor_is_b = false;
            self.ui_revision += 1;
        } else if action == "export_csv" || action == "scope.export_csv" {
            let p = value.as_str().or_else(|| params["path"].as_str());
            let exported = self.export_csv(p)?;
            return Ok(json!({
                "exportedPath": exported.display().to_string(),
                "frame": self.build_scope_frame()
            }));
        }

        Ok(self.build_scope_frame())
    }

    pub(super) fn toggle_channel_visibility(&mut self, ch: &str) {
        if !self.user_customized_channels && self.visible_channels.is_empty() {
            self.refresh_default_visible_channels();
        }
        self.user_customized_channels = true;
        if let Some(pos) = self.visible_channels.iter().position(|c| c == ch) {
            if self.visible_channels.len() > 1 {
                self.visible_channels.remove(pos);
            }
        } else if self.channels.iter().any(|c| c == ch) {
            self.visible_channels.push(ch.to_owned());
        } else {
            self.channels.push(ch.to_owned());
            self.visible_channels.push(ch.to_owned());
        }
        if (self.trigger_channel.is_empty()
            || !self.visible_channels.contains(&self.trigger_channel))
            && let Some(first) = self.visible_channels.first()
        {
            self.trigger_channel = first.clone();
        }
    }

    pub(super) fn close_tab(&mut self, tab_id: &str) {
        self.tabs.retain(|t| {
            t.id != tab_id
                || matches!(
                    t.kind,
                    ScopeTabKind::LiveTimeDomain {
                        removable: false,
                        ..
                    } | ScopeTabKind::FftSpectrum {
                        removable: false,
                        ..
                    }
                )
        });
        if !self.tabs.iter().any(|t| t.id == self.active_tab) {
            self.active_tab = self
                .tabs
                .first()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "main".into());
        }
    }
}
