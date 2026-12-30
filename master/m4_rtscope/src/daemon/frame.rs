use super::*;
mod statistics;
mod trigger;
mod window;

impl RtscopeDaemonState {
    pub(super) fn estimated_rate_hz(&self) -> f64 {
        let n = self.samples.len();
        if n < 4 {
            return 1000.0;
        }
        let start = n.saturating_sub(257);
        let mut dts = [0.0_f64; 256];
        let mut count = 0usize;
        let mut prev_t = self.samples.time_at(start);
        for i in (start + 1)..n {
            let cur_t = self.samples.time_at(i);
            let dt = cur_t - prev_t;
            prev_t = cur_t;
            if dt.is_finite() && dt > 0.0 && count < 256 {
                dts[count] = dt;
                count += 1;
            }
        }
        if count == 0 {
            return 1000.0;
        }
        dts[..count].sort_by(f64::total_cmp);
        let median_dt = dts[count / 2];
        let max_active = median_dt * 2.5;
        let mut sum = 0.0_f64;
        let mut active_n = 0usize;
        for &dt in &dts[..count] {
            if dt <= max_active {
                sum += dt;
                active_n += 1;
            }
        }
        let avg_dt = if active_n > 0 {
            sum / active_n as f64
        } else {
            median_dt
        };
        (1.0 / avg_dt.max(1e-9)).clamp(1.0, 100_000.0)
    }

    pub fn build_scope_frame(&self) -> Value {
        self.frame(false)
    }

    pub(super) fn frame(&self, summary_only: bool) -> Value {
        let (t_min, t_max, trigger_marker, eff_trig_ch) = self.trigger_window();
        let win_start_idx = self.samples.partition_point_time(|t| t < t_min);
        let win_end_idx = self
            .samples
            .partition_point_time(|t| t <= t_max)
            .max(win_start_idx);
        let metadata: Vec<_> = self
            .channels
            .iter()
            .enumerate()
            .map(|(i, id)| self.channel_meta(id, i))
            .collect();
        let max_buckets = (self.viewport_px / 2).clamp(160, 1800);
        let fallback_visible: Vec<String> = if !self.visible_channels.is_empty() {
            self.visible_channels.clone()
        } else {
            self.channels
                .iter()
                .enumerate()
                .filter(|(i, _)| !metadata[*i].hidden)
                .take(3)
                .map(|(_, c)| c.clone())
                .collect()
        };

        let mut chip_items = Vec::with_capacity(metadata.len());
        let mut trig_channels = Vec::with_capacity(metadata.len());
        for (idx, ch_name) in self.channels.iter().enumerate() {
            let meta = &metadata[idx];
            if meta.hidden {
                continue;
            }
            trig_channels.push(json!({"value":meta.id,"label":meta.label,"unit":meta.unit}));
            let latest = self.latest_in_column(idx);
            let visible = fallback_visible.iter().any(|v| v == ch_name);
            let val_only = latest.map(format_compact_num);
            let live_text = val_only.as_ref().map(|s| {
                if meta.unit.is_empty() {
                    s.clone()
                } else {
                    format!("{s} {}", meta.unit)
                }
            });
            chip_items.push(json!({
                "id": meta.id,
                "label": meta.label,
                "group": meta.group,
                "unit": meta.unit,
                "color": meta.color,
                "colorIndex": idx,
                "axisGroup": meta.axis_group,
                "dashed": meta.dashed,
                "active": visible,
                "latest": latest,
                "valueText": val_only,
                "liveText": live_text
            }));
        }

        let active_tab_obj = self
            .tabs
            .iter()
            .find(|t| t.id == self.active_tab)
            .or_else(|| self.tabs.first());

        let win_span = (t_max - t_min).max(1e-9);
        let mut cursor_readout = Value::Null;
        let plot_payload = if summary_only {
            Value::Null
        } else if let Some(tab) = active_tab_obj {
            match &tab.kind {
                ScopeTabKind::LiveTimeDomain { channels, .. } => {
                    let selected = if channels.is_empty() {
                        &fallback_visible
                    } else {
                        channels
                    };
                    let mut left_group: Option<String> = None;
                    let mut right_group: Option<String> = None;
                    if self.scale_mode == "dual" {
                        for ch_name in selected {
                            if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                                let g = metadata[col].axis_group.clone();
                                if left_group.is_none() {
                                    left_group = Some(g);
                                } else if left_group.as_deref() != Some(g.as_str())
                                    && right_group.is_none()
                                {
                                    right_group = Some(g);
                                }
                            }
                        }
                    }

                    let ov_bounds = self
                        .samples
                        .session_start_time()
                        .zip(self.samples.back_time());
                    let mut series_json = Vec::new();
                    let mut cursor_cols: Vec<(ResolvedChannelMeta, usize)> = Vec::new();
                    for ch_name in selected {
                        if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                            let meta = &metadata[col];
                            let col_stats =
                                self.samples.column_stats(col, win_start_idx..win_end_idx);
                            let finite_count = col_stats.count;
                            let raw_min = (finite_count > 0).then_some(col_stats.min);
                            let raw_max = (finite_count > 0).then_some(col_stats.max);
                            let latest_val = col_stats.latest;

                            let mut plot = self.samples.envelope(
                                col,
                                win_start_idx..win_end_idx,
                                t_min,
                                win_span,
                                max_buckets,
                            );
                            let (plot_pts, y_axis) =
                                if self.scale_mode == "normalized" && finite_count > 0 {
                                    let mid = (col_stats.min + col_stats.max) * 0.5;
                                    let half = ((col_stats.max - col_stats.min) * 0.5).max(1e-6);
                                    for point in &mut plot {
                                        point[1] =
                                            ((point[1] - mid) / half * 85.0).clamp(-100.0, 100.0);
                                    }
                                    (plot, "left")
                                } else {
                                    let axis = if self.scale_mode == "dual"
                                        && left_group.is_some()
                                        && left_group.as_deref() != Some(meta.axis_group.as_str())
                                    {
                                        "right"
                                    } else {
                                        "left"
                                    };
                                    (plot, axis)
                                };

                            let overview_pts = if let Some((ov_t0, ov_t1)) = ov_bounds {
                                self.samples.session_envelope(
                                    col,
                                    ov_t0,
                                    (ov_t1 - ov_t0).max(1e-9),
                                    192,
                                )
                            } else {
                                Vec::new()
                            };

                            let display_lbl = if meta.unit.is_empty() {
                                meta.label.clone()
                            } else {
                                format!("{} ({})", meta.label, meta.unit)
                            };
                            series_json.push(json!({
                                "id": ch_name,
                                "label": display_lbl,
                                "shortLabel": meta.label,
                                "unit": meta.unit,
                                "color": meta.color,
                                "colorIndex": col,
                                "yAxis": y_axis,
                                "style": "line",
                                "dashed": meta.dashed,
                                "latest": latest_val,
                                "rawMin": raw_min,
                                "rawMax": raw_max,
                                "points": plot_pts,
                                "overview": overview_pts
                            }));
                            if self.cursor_a.is_some() || self.cursor_b.is_some() {
                                cursor_cols.push((meta.clone(), col));
                            }
                        }
                    }

                    let y_label = if self.scale_mode == "normalized" {
                        "归一化幅值 (%)".to_owned()
                    } else if let Some(lg) = &left_group {
                        self.axis_group_title(lg)
                    } else {
                        "幅值".to_owned()
                    };
                    let y2_label = if self.scale_mode == "dual" {
                        right_group.as_deref().map(|rg| self.axis_group_title(rg))
                    } else {
                        None
                    };

                    cursor_readout = build_cursor_readout_ring(
                        self.cursor_a,
                        self.cursor_b,
                        &self.samples,
                        win_start_idx..win_end_idx,
                        &cursor_cols,
                    );

                    json!({
                        "tabId": tab.id,
                        "xLabel": "时间 (s)",
                        "yLabel": y_label,
                        "y2Label": y2_label,
                        "xMin": t_min,
                        "xMax": t_max,
                        "scaleMode": self.scale_mode,
                        "triggerMarker": trigger_marker,
                        "cursorA": self.cursor_a,
                        "cursorB": self.cursor_b,
                        "cursorsEnabled": self.cursor_a.is_some() || self.cursor_b.is_some(),
                        "cursorReadout": cursor_readout,
                        "series": series_json
                    })
                }
                ScopeTabKind::FftSpectrum { channels, .. } => {
                    let selected = if channels.is_empty() {
                        &fallback_visible
                    } else {
                        channels
                    };
                    let mut series_json = Vec::new();
                    let mut bin_hz = 0.;
                    let mut nyquist = 0.;
                    if let Some(mut fft) = crate::spectrum_math::WindowFft::new(
                        win_start_idx..win_end_idx,
                        self.fft_points,
                        |i| self.samples.time_at(i),
                    ) {
                        bin_hz = fft.bin_hz();
                        nyquist = fft.nyquist();
                        for ch_name in selected {
                            let Some(col) = self.channels.iter().position(|c| c == ch_name) else {
                                continue;
                            };
                            let meta = &metadata[col];
                            let stats = self.samples.column_stats(col, win_start_idx..win_end_idx);
                            let Some(mean) = stats.mean() else {
                                continue;
                            };
                            let pts = fft.spectrum_precomputed(mean, |offset, dst| {
                                self.samples.fill_display_slice(col, offset, mean, dst);
                            });
                            series_json.push(json!({
                                "id":format!("fft.{ch_name}"),
                                "label":format!("{} 频谱",meta.label),
                                "shortLabel":meta.label,
                                "unit":meta.unit,
                                "color":meta.color,
                                "yAxis":"left",
                                "style":"bar",
                                "mean":mean,
                                "points":decimate_minmax(&pts,max_buckets)
                            }));
                        }
                    }
                    json!({
                        "tabId":tab.id,"compact":true,"xMin":0.0,"xMax":nyquist,"yMin":0.0,"binHz":bin_hz,
                        "series":series_json
                    })
                }
                ScopeTabKind::ResultModel {
                    x_label,
                    y_label,
                    committed,
                    series,
                } => {
                    let series_json: Vec<Value> = series
                        .iter()
                        .map(|s| {
                            json!({
                                "id": s.id,
                                "label": s.label,
                                "shortLabel": s.label,
                                "color": s.color,
                                "yAxis": "left",
                                "style": s.style,
                                "dashed": s.dashed,
                                "points": s.points
                            })
                        })
                        .collect();
                    json!({
                        "tabId": tab.id,
                        "committed": committed,
                        "xLabel": x_label,
                        "yLabel": y_label,
                        "series": series_json
                    })
                }
            }
        } else {
            json!({ "xLabel": "X", "yLabel": "Y", "series": [] })
        };

        let (stat_rows, sparklines) = self.statistics(
            win_start_idx..win_end_idx,
            t_min,
            win_span,
            &metadata,
            summary_only,
        );
        let rate = self.estimated_rate_hz();
        let tab_items: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| {
                let (kind_str, removable) = match &t.kind {
                    ScopeTabKind::LiveTimeDomain { removable, .. } => ("time", *removable),
                    ScopeTabKind::FftSpectrum { removable, .. } => ("fft", *removable),
                    ScopeTabKind::ResultModel { .. } => ("model", true),
                };
                json!({
                    "id": t.id,
                    "title": t.title,
                    "kind": kind_str,
                    "closable": removable
                })
            })
            .collect();

        let cursor_summary = if cursor_readout.is_null() {
            Value::Null
        } else {
            let (head, sub) = format_cursor_banner_texts(&cursor_readout);
            json!({
                "headline": head,
                "details": sub,
                "raw": cursor_readout
            })
        };

        let mut frame = json!({
            "tool": "rtscope",
            "revision": self.ui_revision,
            "profileName": self.profile.as_ref().map(|p| p.name.as_str()).unwrap_or(""),
            "paused": self.paused,
            "singleArmed": self.single_armed,
            "sampleCount": self.samples.len(),
            "estimatedRateHz": rate,
            "activeTab": self.active_tab,
            "tabs": tab_items,
            "windowS": self.window_s,
            "fftPoints":self.fft_points,
            "scaleMode": self.scale_mode,
            "trigger": {
                "mode": self.trigger_mode,
                "channel": eff_trig_ch,
                "edge": self.trigger_edge,
                "level": self.trigger_level,
            },
            "hasCursors": self.cursor_a.is_some() || self.cursor_b.is_some(),
            "userCustomizedChannels": self.user_customized_channels,
            "visibleChannels": self.visible_channels,
        });
        frame["trigger"]["options"] = Value::Array(trig_channels);
        frame["cursorSummary"] = cursor_summary;
        frame["channelChips"] = Value::Array(chip_items);
        frame["statsRows"] = Value::Array(stat_rows);
        frame["sparklines"] = sparklines;
        frame["plot"] = plot_payload;
        frame
    }
}
