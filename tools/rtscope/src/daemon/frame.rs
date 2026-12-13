use super::*;

impl RtscopeDaemonState {
    pub(super) fn estimated_rate_hz(&self) -> f64 {
        if self.samples.len() < 4 {
            return 1000.0;
        }
        let t0 = self.samples.front().map(|r| r[0]).unwrap_or(0.0);
        let t1 = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
        let span = (t1 - t0).max(1e-6);
        ((self.samples.len() - 1) as f64 / span).clamp(1.0, 100_000.0)
    }

    pub(super) fn compute_dynamic_frame(
        &self,
        summary_only: bool,
    ) -> (Value, Vec<Value>, Vec<Value>, Value, Value, String) {
        let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
        let eff_trig_ch = if !self.trigger_channel.is_empty() {
            self.trigger_channel.clone()
        } else {
            self.visible_channels.first().cloned().unwrap_or_default()
        };

        let (t_min, t_max, trigger_marker) = if self.trigger_mode == "single" {
            if let Some(t_hit) = self.single_triggered_at {
                let lo = (t_hit - self.window_s * 0.30).max(0.0);
                let hi = lo + self.window_s;
                (
                    lo,
                    hi,
                    json!({
                        "t": t_hit,
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": true,
                        "state": if self.paused { "captured" } else { "capturing" }
                    }),
                )
            } else {
                let lo = (latest_t - self.window_s).max(0.0);
                (
                    lo,
                    lo + self.window_s,
                    json!({
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": false,
                        "state": if self.single_armed { "armed" } else { "idle" }
                    }),
                )
            }
        } else if self.trigger_mode == "normal" && !eff_trig_ch.is_empty() {
            if let Some(t_cross) = self.find_recent_trigger_crossing(&eff_trig_ch, latest_t) {
                let lo = (t_cross - self.window_s * 0.25).max(0.0);
                let hi = lo + self.window_s;
                (
                    lo,
                    hi,
                    json!({
                        "t": t_cross,
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": true,
                        "state": "trig"
                    }),
                )
            } else {
                let lo = (latest_t - self.window_s).max(0.0);
                (
                    lo,
                    lo + self.window_s,
                    json!({
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": false,
                        "state": "wait"
                    }),
                )
            }
        } else {
            let lo = (latest_t - self.window_s).max(0.0);
            (lo, latest_t.max(lo + 1e-3), Value::Null)
        };

        let max_buckets = (self.viewport_px / 2).clamp(160, 1800);
        let fallback_visible: Vec<String> = if !self.visible_channels.is_empty() {
            self.visible_channels.clone()
        } else {
            self.channels
                .iter()
                .enumerate()
                .filter(|(i, c)| !self.is_hidden_channel(c, *i))
                .take(3)
                .map(|(_, c)| c.clone())
                .collect()
        };

        let mut chip_items = Vec::new();
        for (idx, ch_name) in self.channels.iter().enumerate() {
            if self.is_hidden_channel(ch_name, idx) {
                continue;
            }
            let meta = self.channel_meta(ch_name, idx);
            let latest = self.latest_value_of(ch_name);
            let visible = fallback_visible.iter().any(|v| v == ch_name);
            let live_text = latest.map(|v| {
                if meta.unit.is_empty() {
                    format_compact_num(v)
                } else {
                    format!("{}{}", format_compact_num(v), meta.unit)
                }
            });
            let val_only = latest.map(format_compact_num);
            chip_items.push(json!({
                "id": meta.id,
                "label": meta.label,
                "unit": meta.unit,
                "color": meta.color,
                "colorIndex": idx,
                "axisGroup": meta.axis_group,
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

        let mut cursor_readout = Value::Null;
        let plot_payload = if summary_only {
            Value::Null
        } else if let Some(tab) = active_tab_obj {
            let win_start_idx = self.samples.partition_point(|r| r[0] < t_min);
            let win_end_idx = self
                .samples
                .partition_point(|r| r[0] <= t_max)
                .max(win_start_idx);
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
                                let g = self.channel_meta(ch_name, col).axis_group;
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

                    let mut series_json = Vec::new();
                    let mut raw_for_cursors: Vec<(ResolvedChannelMeta, Vec<[f64; 2]>)> = Vec::new();
                    let ov_stride = (self.samples.len() / 192).max(1);
                    for ch_name in selected {
                        if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                            let meta = self.channel_meta(ch_name, col);
                            let raw: Vec<[f64; 2]> = self
                                .samples
                                .range(win_start_idx..win_end_idx)
                                .filter_map(|r| {
                                    let y = r.get(1 + col).copied()?;
                                    y.is_finite().then_some([r[0], y])
                                })
                                .collect();
                            let raw_min = raw.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                            let raw_max =
                                raw.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
                            let latest_val = raw.last().map(|p| p[1]);

                            let (plot_pts, y_axis) =
                                if self.scale_mode == "normalized" && !raw.is_empty() {
                                    let mid = (raw_min + raw_max) * 0.5;
                                    let half = ((raw_max - raw_min) * 0.5).max(1e-6);
                                    let norm: Vec<[f64; 2]> = raw
                                        .iter()
                                        .map(|&[t, y]| {
                                            [t, ((y - mid) / half * 85.0).clamp(-100.0, 100.0)]
                                        })
                                        .collect();
                                    (decimate_minmax(&norm, max_buckets), "left")
                                } else {
                                    let axis = if self.scale_mode == "dual"
                                        && left_group.is_some()
                                        && left_group.as_deref() != Some(meta.axis_group.as_str())
                                    {
                                        "right"
                                    } else {
                                        "left"
                                    };
                                    (decimate_minmax(&raw, max_buckets), axis)
                                };

                            let overview_pts: Vec<[f64; 2]> = self
                                .samples
                                .iter()
                                .step_by(ov_stride)
                                .filter_map(|r| {
                                    let y = r.get(1 + col).copied()?;
                                    y.is_finite().then_some([r[0], y])
                                })
                                .collect();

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
                                "rawMin": raw_min.is_finite().then_some(raw_min),
                                "rawMax": raw_max.is_finite().then_some(raw_max),
                                "points": plot_pts,
                                "overview": overview_pts
                            }));
                            raw_for_cursors.push((meta, raw));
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

                    cursor_readout =
                        build_cursor_readout(self.cursor_a, self.cursor_b, &raw_for_cursors);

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
                    if let Some(mut fft) =
                        crate::spectrum_math::WindowFft::new(win_start_idx..win_end_idx, self.fft_points, |i| {
                            self.samples[i][0]
                        })
                    {
                        bin_hz = fft.bin_hz();
                        nyquist = fft.nyquist();
                        for ch_name in selected {
                            let Some(col) = self.channels.iter().position(|c| c == ch_name) else {
                                continue;
                            };
                            let meta = self.channel_meta(ch_name, col);
                            let Some((mean, pts)) =
                                fft.spectrum(|i| self.samples[i].get(1 + col).copied())
                            else {
                                continue;
                            };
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

        let mut stat_rows = Vec::new();
        let mut sparklines = serde_json::Map::new();
        let stat_start_idx = self.samples.partition_point(|r| r[0] < t_min);
        for (col, ch_name) in self.channels.iter().enumerate() {
            let meta = self.channel_meta(ch_name, col);
            let hidden = self.is_hidden_channel(ch_name, col);
            if summary_only && hidden {
                continue;
            }
            let mut win_pts = Vec::new();
            let (mut count, mut sum, mut sum_sq) = (0usize, 0.0, 0.0);
            let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
            let mut latest = 0.0;
            for row in self.samples.range(stat_start_idx..) {
                if let Some(&value) = row.get(col + 1).filter(|v| v.is_finite()) {
                    count += 1;
                    sum += value;
                    sum_sq += value * value;
                    latest = value;
                    min = min.min(value);
                    max = max.max(value);
                    if !summary_only {
                        win_pts.push([row[0], value]);
                    }
                }
            }
            if count > 0 {
                let mean = sum / count as f64;
                if !summary_only {
                    sparklines.insert(
                        ch_name.clone(),
                        json!({
                            "color": meta.color,
                            "colorIndex": col,
                            "mean": mean,
                            "latest": latest,
                            "min": min,
                            "max": max,
                            "points": decimate_minmax(&win_pts, 44)
                        }),
                    );
                }
                if !hidden {
                    let rms = (sum_sq / count as f64).sqrt();
                    let title_with_unit = if meta.unit.is_empty() {
                        meta.label
                    } else {
                        format!("{} ({})", meta.label, meta.unit)
                    };
                    stat_rows.push(json!({
                        "id": ch_name,
                        "cells": [
                            title_with_unit,
                            format!("{latest:.4}"),
                            format!("{mean:.4}"),
                            format!("{rms:.4}"),
                            format!("{:.4}", max - min),
                            format!("{max:.4}"),
                            format!("{min:.4}")
                        ]
                    }));
                }
            } else if !summary_only {
                sparklines.insert(
                    ch_name.clone(),
                    json!({
                        "color": meta.color,
                        "colorIndex": col,
                        "points": []
                    }),
                );
            }
        }

        (
            plot_payload,
            chip_items,
            stat_rows,
            Value::Object(sparklines),
            cursor_readout,
            eff_trig_ch,
        )
    }

    pub fn build_scope_frame(&self) -> Value {
        self.frame(false)
    }

    pub(super) fn frame(&self, summary_only: bool) -> Value {
        let (plot_payload, chip_items, stat_rows, sparklines, cursor_readout, eff_trig_ch) =
            self.compute_dynamic_frame(summary_only);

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

        let trig_channels: Vec<Value> = self
            .channels
            .iter()
            .enumerate()
            .filter(|(i, c)| !self.is_hidden_channel(c, *i))
            .map(|(i, c)| {
                let meta = self.channel_meta(c, i);
                json!({
                    "value": meta.id,
                    "label": meta.label,
                    "unit": meta.unit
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

        json!({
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
                "options": trig_channels
            },
            "hasCursors": self.cursor_a.is_some() || self.cursor_b.is_some(),
            "cursorSummary": cursor_summary,
            "userCustomizedChannels": self.user_customized_channels,
            "visibleChannels": self.visible_channels,
            "channelChips": chip_items,
            "statsRows": stat_rows,
            "sparklines": sparklines,
            "plot": plot_payload
        })
    }
}
