use super::*;
use crate::ui::state::ScopeControl;

fn apply_channel(
    channels: &mut Vec<String>,
    hidden: &mut std::collections::BTreeSet<String>,
    id: String,
    add_only: bool,
) {
    let was_hidden = hidden.remove(&id);
    if let Some(index) = channels.iter().position(|value| value == &id) {
        if !was_hidden && !add_only {
            channels.remove(index);
        }
    } else {
        channels.push(id);
    }
}

impl ScopeToolbar {
    pub(super) fn pause(self, buf: &ScopeSampleBuffer, paused: bool) {
        if self.is_history {
            return;
        }
        self.resume_after_measurement.set(false);
        if self.paused_sig.get_untracked() != paused {
            self.frozen_t_sig
                .set(if paused { buf.back_time() } else { None });
            self.paused_sig.set(paused);
        }
        if !paused {
            self.show_cursors_sig.set(false);
            self.cursor_a_sig.set(None);
            self.cursor_b_sig.set(None);
        }
    }

    pub(super) fn clear(self, buf: &ScopeSampleBuffer) {
        if self.is_history {
            self.x_mode_sig.set(ScopeXViewMode::All);
            return;
        }
        if let Some(t) = buf.back_time() {
            self.local_min_t_sig.set(Some(t + 1e-6));
        }
        self.pause(buf, false);
        if matches!(self.x_mode_sig.get_untracked(), ScopeXViewMode::Free(_)) {
            self.x_mode_sig.set(ScopeXViewMode::All);
        }
    }

    pub(super) fn bind_controls(
        self,
        ctx: &StudioCtx,
        panel: &str,
        source_buf: &Rc<RefCell<ScopeSampleBuffer>>,
    ) {
        let buf = Rc::clone(source_buf);
        let c_ctrl = ctx.clone();
        let pane_id = panel.to_owned();
        let handle: ScopeControl =
            Rc::new(move |cmd| self.control(&c_ctrl, &pane_id, &buf.borrow(), cmd));
        let views = Rc::clone(&ctx.scope_controls);
        let id = panel.to_owned();
        views.borrow_mut().insert(id.clone(), handle.clone());
        cleanup(move || {
            let mut views = views.borrow_mut();
            if views.get(&id).is_some_and(|v| Rc::ptr_eq(v, &handle)) {
                views.remove(&id);
            }
        });
    }

    fn control(
        self,
        ctx: &StudioCtx,
        panel_id: &str,
        buf: &ScopeSampleBuffer,
        cmd: &Value,
    ) -> Result<Value, String> {
        let controls = self.controls;
        let channel_exists = |id: &str| {
            id.starts_with("zhifang_")
                || buf.channels.iter().any(|c| c == id)
                || controls
                    .channel_defs_memo
                    .get_untracked()
                    .iter()
                    .any(|c| c["id"] == id)
        };
        match cmd["op"].as_str().unwrap_or("status") {
            "status" => {}
            "toggle_pause" => self.pause(buf, !self.paused_sig.get_untracked()),
            "pause" => self.pause(buf, true),
            "resume" => self.pause(buf, false),
            "clear" => self.clear(buf),
            "workflow" => {
                let channels = serde_json::from_value::<Vec<String>>(cmd["channels"].clone())
                    .map_err(|_| "校准通道无效")?;
                batch(|| {
                    self.pause(buf, false);
                    self.x_mode_sig.set(ScopeXViewMode::Follow);
                    self.local_min_t_sig.set(cmd["start"].as_f64());
                    self.win_s_sig.set(cmd["seconds"].as_f64().unwrap_or(4.0));
                    let (mode, channel, edge, level) = trigger_values(&cmd["trigger"]);
                    controls.trig_ch_sig.set(channel);
                    self.trig_edge_sig.set(edge);
                    self.trig_lvl_sig.set(level);
                    controls.trig_mode_sig.set(mode);
                    controls
                        .scale_mode_sig
                        .set(cmd["scaleMode"].as_str().unwrap_or("dual").to_owned());
                    controls.user_customized.set(true);
                    controls.hidden_channels.set(Default::default());
                    controls.visible_channels.set(channels);
                });
            }
            "fft" => self
                .show_fft_sig
                .set(cmd["value"].as_bool().ok_or("频谱需要 on 或 off")?),
            "points" => {
                let size = cmd["value"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| spectrum::FFT_SIZES.contains(n))
                    .ok_or("FFT 点数需要是 64 到 16384 之间的 2 的幂")?;
                self.fft_points.set(size);
            }
            "free" => {
                self.y_reset_sig.update(|n| *n = n.wrapping_add(1));
                self.x_mode_sig.set(ScopeXViewMode::Free(None));
            }
            "follow" => self.x_mode_sig.set(ScopeXViewMode::Follow),
            "all" => self.x_mode_sig.set(ScopeXViewMode::All),
            "window" => {
                let t = cmd["value"]
                    .as_f64()
                    .filter(|t| t.is_finite() && *t >= MIN_TIME_SPAN_S)
                    .ok_or("时间窗口不能小于 0.005 秒")?;
                self.win_s_sig.set(t);
                self.x_mode_sig.set(ScopeXViewMode::Follow);
            }
            "scale" => {
                let m = cmd["value"]
                    .as_str()
                    .filter(|m| matches!(*m, "dual" | "single" | "normalized"))
                    .ok_or("请选择 dual, single 或 normalized")?;
                controls.scale_mode_sig.set(m.into());
            }
            "toggle_channel" | "add_channel" => {
                let id = cmd["channel"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("缺少通道标识")?
                    .to_owned();
                let add = cmd["op"] == "add_channel";
                if add && !channel_exists(&id) {
                    return Err(format!("未找到通道 {id}"));
                }
                let mut next = controls.visible_channels.get_untracked();
                let mut hidden = controls.hidden_channels.get_untracked();
                apply_channel(&mut next, &mut hidden, id.clone(), add);
                let now_shown = next.iter().any(|c| c == &id) && !hidden.contains(&id);
                controls.user_customized.set(true);
                controls.visible_channels.set(next);
                controls.hidden_channels.set(hidden);
                if now_shown {
                    ctx.remove_channel_from_sibling_panes(panel_id, &id);
                }
            }
            "remove_channel" => {
                let id = cmd["channel"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("缺少通道标识")?;
                let mut next = controls.visible_channels.get_untracked();
                let mut hidden = controls.hidden_channels.get_untracked();
                let changed = next.iter().any(|x| x == id) | hidden.remove(id);
                next.retain(|x| x != id);
                if changed {
                    controls.user_customized.set(true);
                    controls.visible_channels.set(next);
                    controls.hidden_channels.set(hidden);
                }
            }
            "channels" => {
                let mut channels = Vec::new();
                for entry in cmd["value"].as_array().ok_or("缺少通道列表")? {
                    let id = entry.as_str().ok_or("通道标识无效")?.to_owned();
                    if !channel_exists(&id) {
                        return Err(format!(
                            "找不到通道 {id}, 可用 rtstudio list channels 查看通道"
                        ));
                    }
                    if !channels.contains(&id) {
                        channels.push(id);
                    }
                }
                controls.user_customized.set(true);
                controls.hidden_channels.set(Default::default());
                controls.visible_channels.set(channels.clone());
                for ch in &channels {
                    ctx.remove_channel_from_sibling_panes(panel_id, ch);
                }
            }
            "trigger" => {
                let mode = cmd["value"]
                    .as_str()
                    .filter(|m| matches!(*m, "auto" | "normal" | "single"))
                    .ok_or("请选择 auto, normal 或 single")?;
                let ch = cmd["channel"].as_str();
                if let Some(ch) = ch
                    && !channel_exists(ch)
                {
                    return Err(format!("找不到触发通道 {ch}"));
                }
                let edge = cmd["edge"].as_str();
                if let Some(edge) = edge
                    && !matches!(edge, "rising" | "falling")
                {
                    return Err("请选择 rising 或 falling".into());
                }
                if mode == "auto" {
                    controls.trig_ch_sig.set(String::new());
                } else if let Some(ch) = ch {
                    controls.trig_ch_sig.set(ch.into());
                }
                if let Some(edge) = edge {
                    self.trig_edge_sig.set(edge.into());
                }
                if let Some(level) = cmd["level"].as_f64() {
                    self.trig_lvl_sig.set(level);
                }
                if mode == "single" || controls.trig_mode_sig.get_untracked() == "single" {
                    self.pause(buf, false);
                }
                if mode == "single" {
                    self.x_mode_sig.set(ScopeXViewMode::Follow);
                }
                controls.trig_mode_sig.set(mode.into());
            }
            _ => return Err("未知示波器操作".into()),
        }
        let hidden = controls.hidden_channels.get_untracked();
        let channels = controls
            .visible_channels
            .get_untracked()
            .into_iter()
            .filter(|c| !hidden.contains(c))
            .collect::<Vec<_>>();
        let view = match self.x_mode_sig.get_untracked() {
            ScopeXViewMode::Follow => "follow",
            ScopeXViewMode::All => "all",
            ScopeXViewMode::Free(_) => "free",
        };
        Ok(
            json!({"paused":self.paused_sig.get_untracked(),"fft":self.show_fft_sig.get_untracked(),"points":self.fft_points.get_untracked(),"window":self.win_s_sig.get_untracked(),"view":view,"scale":controls.scale_mode_sig.get_untracked(),"channels":channels,
        "trigger":{"mode":controls.trig_mode_sig.get_untracked(),"channel":controls.trig_ch_sig.get_untracked(),"level":self.trig_lvl_sig.get_untracked(),"edge":self.trig_edge_sig.get_untracked()}}),
        )
    }
}

#[test]
fn dropping_a_channel_is_idempotent_and_unhides_an_existing_trace() {
    let mut channels = vec!["velocity".into()];
    let mut hidden = std::collections::BTreeSet::from(["velocity".into()]);
    for name in ["velocity", "velocity", "torque", "torque"] {
        apply_channel(&mut channels, &mut hidden, name.to_owned(), true);
    }
    assert_eq!(channels, ["velocity", "torque"]);
    assert!(hidden.is_empty());
    apply_channel(&mut channels, &mut hidden, "velocity".into(), false);
    assert_eq!(channels, ["torque"]);
}
