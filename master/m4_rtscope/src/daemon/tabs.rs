use super::*;

impl RtscopeDaemonState {
    fn activate_tab(&mut self, tab_id: String, title: String, kind: ScopeTabKind) {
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

        self.activate_tab(tab_id, title, kind);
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

        let mut var_names = Vec::with_capacity(model.parameters.len());
        let mut var_vals = Vec::with_capacity(model.parameters.len());
        for (var_name, p_def) in &model.parameters {
            let v = param_values
                .get(&p_def.param_key)
                .or_else(|| param_values.get(var_name))
                .copied()
                .unwrap_or(p_def.default);
            var_names.push(var_name.clone());
            var_vals.push(v);
        }

        let x_min = model.x_domain[0];
        let x_max = model.x_domain[1];
        if !x_min.is_finite() || !x_max.is_finite() || !model.x_domain[2].is_finite() {
            return Err(format!("模型 '{model_id}' 的 x_domain 包含非有限数值"));
        }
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
                let compiled = ast.compile_bindings(&var_names);
                let mut pts = Vec::with_capacity(count);
                let inv_denom = 1.0 / ((count - 1) as f64);
                let span = x_max - x_min;
                for i in 0..count {
                    let x = x_min + (i as f64) * inv_denom * span;
                    pts.push([x, compiled.eval_slice(x, &var_vals)]);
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

        self.activate_tab(tab_id, title, kind);
        Ok(())
    }

    pub(super) fn toggle_channel_visibility(&mut self, ch: &str) {
        if !self.channels.iter().any(|c| c == ch) {
            return;
        }
        if !self.user_customized_channels && self.visible_channels.is_empty() {
            self.refresh_default_visible_channels();
        }
        self.user_customized_channels = true;
        if let Some(pos) = self.visible_channels.iter().position(|c| c == ch) {
            if self.visible_channels.len() > 1 {
                self.visible_channels.remove(pos);
            }
        } else {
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
