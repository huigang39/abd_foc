use super::*;

#[derive(Default)]
pub struct RemoteCollabSyncState {
    pub last_event_seq: u64,
    pub last_view_seq: u64,
    pub last_focus_peer: String,
    pub last_focus_seq: u64,
    pub last_scope_rev: u64,
    pub last_host_running: (bool, bool, bool),
}

fn remote_role(fast: &Value) -> &'static str {
    let r = &fast["remote"];
    if r["active"] != true {
        return "off";
    }
    match r["role"].as_str() {
        Some("host") => "host",
        Some("guest") => "guest",
        _ => "off",
    }
}

impl StudioCtx {
    pub fn sync_remote_collab_state(&self, next_fast: &Value) {
        let remote = &next_fast["remote"];
        let role = remote_role(next_fast);
        let wave_run = next_fast["waveforms"]["running"] == true;
        let traj_run = next_fast["trajectory"]["running"] == true;
        let ramp_run = next_fast["manualRamp"]["running"] == true;

        let mut pending_toasts: Vec<(String, String, String)> = Vec::new();
        let mut auto_motion_mode: Option<&'static str> = None;
        let mut view_to_apply: Option<(Value, Option<String>, Option<Vec<String>>)> = None;

        {
            let mut st = self.remote_collab_sync.borrow_mut();

            if let Some(events) = remote["events"].as_array() {
                for ev in events {
                    let seq = ev["seq"].as_u64().unwrap_or(0);
                    if seq > st.last_event_seq {
                        st.last_event_seq = seq;
                        let tone = ev["tone"].as_str().unwrap_or("info").to_owned();
                        let title = ev["title"].as_str().unwrap_or("远程控制").to_owned();
                        let detail = ev["detail"].as_str().unwrap_or("").to_owned();
                        pending_toasts.push((tone, title, detail));
                    }
                }
            }

            let prev_run = st.last_host_running;
            st.last_host_running = (wave_run, traj_run, ramp_run);
            if role == "host" {
                if !prev_run.0 && wave_run {
                    auto_motion_mode = Some("waveform");
                } else if !prev_run.1 && traj_run {
                    auto_motion_mode = Some("trajectory");
                } else if !prev_run.2 && ramp_run {
                    auto_motion_mode = Some("manual");
                }
            }

            let can_follow_view =
                role == "host" && remote["permission"].as_str() != Some("readonly");
            if can_follow_view && let Some(pv) = remote.get("peerView").filter(|v| v.is_object()) {
                let seq = pv["seq"].as_u64().unwrap_or(0);
                if seq > st.last_view_seq {
                    st.last_view_seq = seq;
                    let peer_label = pv["peerLabel"].as_str().unwrap_or("").to_owned();
                    if st.last_focus_peer != peer_label {
                        st.last_focus_peer = peer_label;
                        st.last_focus_seq = 0;
                        st.last_scope_rev = 0;
                    }
                    let v = &pv["view"];
                    let focused_panel = v["focusSeq"]
                        .as_u64()
                        .filter(|&fseq| fseq > st.last_focus_seq)
                        .and_then(|fseq| {
                            st.last_focus_seq = fseq;
                            v["focusedPanel"]
                                .as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty() && !is_history_scope_id(s))
                                .map(str::to_owned)
                        });
                    let scope_channels = v["scopeRev"]
                        .as_u64()
                        .filter(|&srev| srev > st.last_scope_rev)
                        .and_then(|srev| {
                            st.last_scope_rev = srev;
                            v["scopeChannels"].as_array().map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>()
                            })
                        });
                    if v.is_object() {
                        view_to_apply = Some((v.clone(), focused_panel, scope_channels));
                    }
                }
            } else if role != "host" || remote.get("peerView").is_none_or(Value::is_null) {
                st.last_focus_peer.clear();
                st.last_focus_seq = 0;
                st.last_scope_rev = 0;
            }
        }

        for (tone, title, detail) in pending_toasts {
            self.push_toast(&tone, title, detail);
        }

        if let Some(mode) = auto_motion_mode
            && self.motion_input_mode.get_untracked() != mode
        {
            self.motion_input_mode.set(mode.to_owned());
        }

        if let Some((view, focused_panel, scope_channels)) = view_to_apply {
            self.apply_remote_peer_view(&view, focused_panel.as_deref(), scope_channels);
        }
    }

    fn apply_remote_peer_view(
        &self,
        view: &Value,
        focused_panel: Option<&str>,
        scope_channels: Option<Vec<String>>,
    ) {
        let wb = self.workbench.get_untracked();
        let target_ws = view["workspace"]
            .as_str()
            .map(str::trim)
            .filter(|ws| !matches!(*ws, "" | "database" | "assistant"))
            .filter(|ws| {
                self.workspace_allowed(ws)
                    && wb["workspaces"]
                        .as_array()
                        .is_some_and(|arr| arr.iter().any(|w| w["id"].as_str() == Some(*ws)))
            });

        if let Some(ws) = target_ws {
            let valid_page = view["page"]
                .as_str()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .filter(|p| {
                    wb["pages"].as_array().is_some_and(|pages| {
                        pages.iter().any(|it| {
                            it["id"].as_str() == Some(*p)
                                && it["workspace"].as_str().unwrap_or(ws) == ws
                        })
                    })
                });
            if let Some(page) = valid_page {
                let need_nav = self.active_workspace.get_untracked() != ws
                    || self
                        .active_pages
                        .get_untracked()
                        .get(ws)
                        .map(String::as_str)
                        != Some(page);
                if need_nav {
                    self.navigate_page(Some(ws), page);
                }
            } else if self.active_workspace.get_untracked() != ws {
                self.active_workspace.set(ws.to_owned());
            }
        }

        {
            let mut ui = (*self.ui_state.get_untracked()).clone();
            let mut ui_changed = false;
            if let Some(ct) = view["controlTab"]
                .as_str()
                .filter(|s| matches!(*s, "motion" | "calibration" | "status"))
                && ui["controlTab"].as_str() != Some(ct)
            {
                ui["controlTab"] = json!(ct);
                ui_changed = true;
            }
            if let Some(pt) = view["pdoTab"]
                .as_str()
                .filter(|s| matches!(*s, "txpdo" | "rxpdo"))
                && ui["pdoTab"].as_str() != Some(pt)
            {
                ui["pdoTab"] = json!(pt);
                ui_changed = true;
            }
            if ui_changed {
                self.ui_state.set(Rc::new(ui));
            }
        }

        if let Some(m_mode) = view["motionInputMode"]
            .as_str()
            .filter(|s| matches!(*s, "manual" | "waveform" | "trajectory"))
            && self.motion_input_mode.get_untracked() != m_mode
        {
            self.motion_input_mode.set(m_mode.to_owned());
        }
        if let Some(m_ch) = view["motionWaveChannel"]
            .as_str()
            .filter(|s| matches!(*s, "target" | "velocityFf" | "torqueFf"))
            && self.motion_wave_channel.get_untracked() != m_ch
        {
            self.motion_wave_channel.set(m_ch.to_owned());
        }
        if let Some(layer) = view["sdoLayer"].as_str().filter(|s| !s.is_empty())
            && self.sdo_layer.get_untracked() != layer
        {
            self.sdo_layer.set(layer.to_owned());
        }
        if let Some(group) = view["sdoGroup"].as_str().filter(|s| !s.is_empty())
            && self.sdo_group.get_untracked() != group
        {
            self.sdo_group.set(group.to_owned());
        }
        if let Some(pgroup) = view["pdoGroup"].as_str().filter(|s| !s.is_empty())
            && self.pdo_group.get_untracked() != pgroup
        {
            self.pdo_group.set(pgroup.to_owned());
        }

        if let Some(panel_id) = focused_panel {
            let eff_ws = target_ws
                .map(str::to_owned)
                .unwrap_or_else(|| self.active_workspace.get_untracked());
            let ws_spec = wb["workspaces"].as_array().and_then(|arr| {
                arr.iter()
                    .find(|w| w["id"].as_str() == Some(eff_ws.as_str()))
            });
            let panel_valid = ws_spec.is_some_and(|ws_s| {
                let dock_panels = crate::ui::workbench::panels::dock_panels(&wb, ws_s);
                crate::ui::workbench::panels::resolve(&dock_panels, panel_id).is_some()
            });
            if panel_valid {
                self.focus_or_open_dock_panel(Some(&eff_ws), panel_id);
            }
        }

        if let Some(channels) = scope_channels
            && let Some(scope_id) = self.active_scope()
            && let Some(handle) = self.scope_controls.borrow().get(&scope_id).cloned()
        {
            let _ = handle(&json!({ "op": "channels", "value": channels }));
            self.refresh_active_scope_channels();
        }
    }

    pub fn bind_remote_collab(&self) {
        let fast_sig = self.link_fast;
        let guest_controlling = computed(move || {
            let fast = fast_sig.get();
            let r = &fast["remote"];
            r["active"] == true
                && r["role"].as_str() == Some("guest")
                && r["permission"].as_str() != Some("readonly")
        });

        let active_ws = self.active_workspace;
        let active_pages = self.active_pages;
        let dock_layouts = self.dock_layouts;
        let ui_state = self.ui_state;
        let motion_mode = self.motion_input_mode;
        let motion_ch = self.motion_wave_channel;
        let sdo_layer = self.sdo_layer;
        let sdo_group = self.sdo_group;
        let pdo_group = self.pdo_group;
        let scope_chs = self.active_scope_channels;
        let scope_rev = self.scope_channels_rev;

        #[derive(Default)]
        struct GuestViewTracker {
            active: bool,
            last_sync_ws: String,
            prev_panels: Vec<String>,
            prev_ctrl: (String, String, String),
            prev_sdo: (String, String),
            prev_pdo: (String, String),
            focus_seq: u64,
            focused_panel: Option<String>,
            last_seen_scope_rev: u64,
            sent_scope_seq: u64,
        }

        let tracker = Rc::new(RefCell::new(GuestViewTracker::default()));
        let tr_memo = Rc::clone(&tracker);

        let view_payload = computed(move || -> Option<Value> {
            let controlling = guest_controlling.get();
            let ws_raw = active_ws.get();
            let pages = active_pages.get();
            let layouts = dock_layouts.get();
            let ui = ui_state.get();
            let m_mode = motion_mode.get();
            let m_ch = motion_ch.get();
            let s_lay = sdo_layer.get();
            let s_grp = sdo_group.get();
            let p_grp = pdo_group.get();
            let sc_list = scope_chs.get();
            let sc_r = scope_rev.get();

            let mut tr = tr_memo.borrow_mut();
            if !controlling {
                *tr = GuestViewTracker::default();
                return None;
            }

            let ctrl_tab = ui["controlTab"].as_str().unwrap_or("motion").to_owned();
            let pdo_tab = ui["pdoTab"].as_str().unwrap_or("txpdo").to_owned();
            let cur_ctrl = (ctrl_tab.clone(), m_mode.clone(), m_ch.clone());
            let cur_sdo = (s_lay.clone(), s_grp.clone());
            let cur_pdo = (pdo_tab.clone(), p_grp.clone());

            let sync_ws = if matches!(ws_raw.as_str(), "database" | "assistant") {
                if tr.last_sync_ws.is_empty() {
                    "operate".to_owned()
                } else {
                    tr.last_sync_ws.clone()
                }
            } else {
                ws_raw.clone()
            };
            let cur_panels = layouts
                .get(&sync_ws)
                .map(collect_active_layout_panels)
                .unwrap_or_default();

            if !tr.active {
                tr.active = true;
                tr.last_sync_ws = sync_ws.clone();
                tr.prev_panels = cur_panels;
                tr.prev_ctrl = cur_ctrl;
                tr.prev_sdo = cur_sdo;
                tr.prev_pdo = cur_pdo;
                tr.last_seen_scope_rev = sc_r;
            } else {
                let mut newly_focused: Option<String> = None;
                if tr.last_sync_ws == sync_ws {
                    if let Some(p) = cur_panels.iter().find(|p| !tr.prev_panels.contains(*p)) {
                        newly_focused = Some(p.clone());
                    } else if sync_ws == "operate" && cur_ctrl != tr.prev_ctrl {
                        newly_focused = Some("op::control".to_owned());
                    } else if sync_ws == "operate" && cur_sdo != tr.prev_sdo {
                        newly_focused = Some("op::sdo".to_owned());
                    } else if sync_ws == "operate" && cur_pdo != tr.prev_pdo {
                        newly_focused = Some("op::pdo".to_owned());
                    }
                }
                tr.last_sync_ws = sync_ws.clone();
                tr.prev_panels = cur_panels;
                tr.prev_ctrl = cur_ctrl;
                tr.prev_sdo = cur_sdo;
                tr.prev_pdo = cur_pdo;
                if let Some(fp) = newly_focused {
                    tr.focus_seq += 1;
                    tr.focused_panel = Some(fp);
                }
                if sc_r != tr.last_seen_scope_rev {
                    tr.last_seen_scope_rev = sc_r;
                    tr.sent_scope_seq += 1;
                }
            }

            let page = pages.get(&sync_ws).cloned().unwrap_or_default();
            let mut out = json!({
                "workspace": sync_ws,
                "page": page,
                "controlTab": ctrl_tab,
                "pdoTab": pdo_tab,
                "motionInputMode": m_mode,
                "motionWaveChannel": m_ch,
                "sdoLayer": s_lay,
                "sdoGroup": s_grp,
                "pdoGroup": p_grp,
                "focusSeq": tr.focus_seq,
                "focusedPanel": tr.focused_panel,
            });
            if tr.sent_scope_seq > 0 {
                out["scopeRev"] = json!(tr.sent_scope_seq);
                out["scopeChannels"] = json!(sc_list);
            }
            Some(out)
        });

        let c_send = self.clone();
        effect(move || {
            let Some(payload) = view_payload.get() else {
                return;
            };
            let orch = Arc::clone(&c_send.orch);
            if c_send.headless {
                let _ = orch.try_call_nonblocking("rtlink", "remote.sync_view", payload);
            } else {
                c_send.spawn_task(async move {
                    let _ = blocking(move || {
                        orch.try_call_nonblocking("rtlink", "remote.sync_view", payload)
                    })
                    .await;
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, Size, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct RemoteCollabSyncTestProps {}

    #[test]
    fn remote_events_push_toasts_once_and_peer_view_syncs_host_navigation() {
        crate::install();

        #[component]
        fn RemoteCollabSyncTestApp(
            _props: RemoteCollabSyncTestProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let ctx = StudioCtx::new_headless(doc, true);
            ctx.navigate_page(Some("configure"), "overview");
            assert_eq!(ctx.active_workspace.get_untracked(), "configure");

            ctx.apply_rtlink_payload(
                json!({
                    "revision": 2,
                    "connected": true,
                    "waveforms": { "running": false },
                    "remote": {
                        "role": "host",
                        "active": true,
                        "permission": "control",
                        "peerCount": 1,
                        "events": [
                            {
                                "seq": 1,
                                "tone": "info",
                                "title": "远端控制方已连接",
                                "detail": "\"工程师B\" 已接入 (协同控制)"
                            }
                        ],
                        "peerView": {
                            "seq": 1,
                            "peerLabel": "工程师B",
                            "view": {
                                "workspace": "operate",
                                "controlTab": "calibration",
                                "pdoTab": "rxpdo",
                                "motionInputMode": "waveform",
                                "motionWaveChannel": "torqueFf",
                                "sdoLayer": "高级",
                                "sdoGroup": "速度环",
                                "pdoGroup": "反馈",
                                "focusSeq": 1,
                                "focusedPanel": "op::sdo"
                            }
                        }
                    }
                }),
                None,
            );

            assert_eq!(ctx.notifications.get_untracked().len(), 1);
            assert_eq!(
                ctx.notifications.get_untracked()[0].title,
                "远端控制方已连接"
            );
            assert_eq!(ctx.active_workspace.get_untracked(), "operate");
            assert_eq!(ctx.ui_state.get_untracked()["controlTab"], "calibration");
            assert_eq!(ctx.ui_state.get_untracked()["pdoTab"], "rxpdo");
            assert_eq!(ctx.motion_input_mode.get_untracked(), "waveform");
            assert_eq!(ctx.motion_wave_channel.get_untracked(), "torqueFf");
            assert_eq!(ctx.sdo_layer.get_untracked(), "高级");
            assert_eq!(ctx.sdo_group.get_untracked(), "速度环");
            assert_eq!(ctx.pdo_group.get_untracked(), "反馈");

            ctx.apply_rtlink_payload(
                json!({
                    "revision": 3,
                    "connected": true,
                    "remote": {
                        "role": "host",
                        "active": true,
                        "permission": "control",
                        "peerCount": 1,
                        "events": [
                            {
                                "seq": 1,
                                "tone": "info",
                                "title": "远端控制方已连接",
                                "detail": "\"工程师B\" 已接入 (协同控制)"
                            }
                        ],
                        "peerView": {
                            "seq": 2,
                            "peerLabel": "工程师B",
                            "view": {
                                "workspace": "database"
                            }
                        }
                    }
                }),
                None,
            );
            assert_eq!(ctx.notifications.get_untracked().len(), 1);
            assert_eq!(ctx.active_workspace.get_untracked(), "operate");

            ctx.apply_rtlink_payload(
                json!({
                    "revision": 4,
                    "connected": true,
                    "remote": {
                        "role": "host",
                        "active": true,
                        "permission": "readonly",
                        "peerCount": 0,
                        "events": [
                            {
                                "seq": 2,
                                "tone": "warning",
                                "title": "远端已断开连接",
                                "detail": "\"工程师B\" 已离线, 断线失能保护已自动使电机失能"
                            }
                        ],
                        "peerView": {
                            "seq": 3,
                            "peerLabel": "工程师B",
                            "view": {
                                "workspace": "configure",
                                "page": "board"
                            }
                        }
                    }
                }),
                None,
            );
            assert_eq!(ctx.notifications.get_untracked().len(), 2);
            assert_eq!(ctx.notifications.get_untracked()[0].title, "远端已断开连接");
            assert_eq!(ctx.active_workspace.get_untracked(), "operate");

            view()
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.0), px(600.0)));
        core.mount_root(&Root::new::<RemoteCollabSyncTestApp>(
            RemoteCollabSyncTestProps::default,
        ));
        let _ = core.commit();
    }
}
