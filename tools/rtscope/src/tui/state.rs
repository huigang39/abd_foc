use super::*;

impl ScopeTuiApp {
    pub(super) fn set_status(&mut self, msg: impl Into<String>, err: bool) {
        self.status_msg = msg.into();
        self.status_err = err;
    }

    pub(super) fn latest_hub_time(&self) -> f64 {
        self.hub
            .lock()
            .ok()
            .and_then(|g| g.buffer.back().and_then(|r| r.first().copied()))
            .unwrap_or(0.0)
            .max(0.0)
    }

    pub(super) fn snapshot_data(&mut self) -> Snapshot {
        if self.paused
            && let Some((_, snapshot)) = &self.snapshot
        {
            return snapshot.clone();
        }
        let Ok(guard) = self.hub.lock() else {
            return Snapshot::default();
        };
        if let Some((seq, snapshot)) = &self.snapshot
            && *seq == guard.revision
        {
            return snapshot.clone();
        }
        let snapshot: Snapshot = (
            guard.channels.clone().into(),
            guard.buffer.iter().cloned().collect(),
        );
        self.snapshot = Some((guard.revision, snapshot.clone()));
        snapshot
    }

    pub(super) fn current_page(&self) -> &ScopePage {
        &self.pages[self.active_page.min(self.pages.len().saturating_sub(1))]
    }

    pub(super) fn current_page_mut(&mut self) -> &mut ScopePage {
        let idx = self.active_page.min(self.pages.len().saturating_sub(1));
        self.active_page = idx;
        &mut self.pages[idx]
    }

    pub(super) fn sync_panels(&mut self, all_channels: &[String]) {
        if self.pages.is_empty() {
            self.pages.push(ScopePage {
                name: "示波器 1".into(),
                panels: vec![ScopePanel {
                    title: "子示波器 1".into(),
                    channels: all_channels.iter().take(6).cloned().collect(),
                    hidden: HashSet::new(),
                }],
                active_panel: 0,
                next_panel_seq: 2,
            });
            self.active_page = 0;
            self.auto_populated = !all_channels.is_empty();
        } else if !self.auto_populated && !all_channels.is_empty() {
            if let Some(first_panel) = self.pages[0].panels.first_mut()
                && first_panel.channels.is_empty()
            {
                first_panel.channels = all_channels.iter().take(6).cloned().collect();
            }
            self.auto_populated = true;
        }
        if self.active_page >= self.pages.len() {
            self.active_page = self.pages.len().saturating_sub(1);
        }
        let page = self.current_page_mut();
        if page.active_panel >= page.panels.len() {
            page.active_panel = page.panels.len().saturating_sub(1);
        }
    }

    pub(super) fn compute_window(&self, rows: &[Vec<f64>]) -> (f64, f64) {
        let win = self.window_s.clamp(0.02, 3600.0);
        let last_t = rows
            .last()
            .and_then(|r| r.first().copied())
            .unwrap_or(0.0)
            .max(0.0);
        if self.follow {
            clamp_time_window(last_t - win, win)
        } else {
            let end_t = self.pan_end_s.unwrap_or(last_t).max(win);
            clamp_time_window(end_t - win, win)
        }
    }

    pub(super) fn compute_stats(
        &self,
        channels: &[String],
        rows: &[Vec<f64>],
        t0: f64,
        t1: f64,
    ) -> Vec<ChannelStats> {
        use crate::analysis::moments::summarize;
        let page = self.current_page();
        let active_hidden = page.panels.get(page.active_panel).map(|p| &p.hidden);
        let columns: Vec<_> = (0..channels.len()).collect();
        let visible = rows
            .iter()
            .filter(|r| r.first().is_some_and(|t| t0 <= *t && *t <= t1));
        let moments = summarize(visible, &columns);
        channels
            .iter()
            .zip(moments)
            .enumerate()
            .map(|(idx, (name, s))| {
                let present = s.count > 0;
                ChannelStats {
                    name: name.clone(),
                    color: SERIES_COLORS[idx % SERIES_COLORS.len()],
                    hidden: active_hidden.is_some_and(|h| h.contains(name)),
                    latest: if present { s.latest } else { f64::NAN },
                    mean: s.sum / s.count as f64,
                    rms: (s.squares / s.count as f64).sqrt(),
                    min: if present { s.min } else { f64::NAN },
                    max: if present { s.max } else { f64::NAN },
                }
            })
            .collect()
    }

    pub(super) fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if !self.paused {
            self.snapshot = None;
        }
        self.set_status(
            if self.paused {
                "波形显示已暂停"
            } else {
                "波形显示已恢复"
            },
            false,
        );
    }

    pub(super) fn restore_follow(&mut self) {
        self.follow = true;
        self.pan_end_s = None;
        self.set_status("已恢复自动跟随最新数据", false);
    }

    pub(super) fn add_new_panel(&mut self) {
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let page = self.current_page_mut();
        let seq = page.next_panel_seq;
        page.next_panel_seq += 1;
        let title = format!("子示波器 {seq}");
        page.panels.push(ScopePanel {
            title: title.clone(),
            channels: all_chs,
            hidden: HashSet::new(),
        });
        page.active_panel = page.panels.len() - 1;
        self.set_status(format!("已新建子示波器: {title}"), false);
    }

    pub(super) fn remove_panel_at(&mut self, idx: usize) {
        let page = self.current_page_mut();
        if idx >= page.panels.len() {
            self.set_status("当前页面没有可删除的子示波器", true);
            return;
        }
        let removed = page.panels.remove(idx);
        if page.panels.is_empty() {
            page.active_panel = 0;
        } else if page.active_panel >= page.panels.len() {
            page.active_panel = page.panels.len() - 1;
        }
        self.set_status(format!("已删除子示波器: {}", removed.title), false);
    }

    pub(super) fn remove_active_panel(&mut self) {
        let idx = self.current_page().active_panel;
        self.remove_panel_at(idx);
    }

    pub(super) fn add_new_page(&mut self) {
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let seq = self.next_page_seq;
        self.next_page_seq += 1;
        let name = format!("示波器 {seq}");
        self.pages.push(ScopePage {
            name: name.clone(),
            panels: vec![ScopePanel {
                title: "子示波器 1".into(),
                channels: all_chs.into_iter().take(6).collect(),
                hidden: HashSet::new(),
            }],
            active_panel: 0,
            next_panel_seq: 2,
        });
        self.active_page = self.pages.len() - 1;
        self.follow_active_page = true;
        self.set_status(format!("已新建独立示波器页面: {name}"), false);
    }

    pub(super) fn remove_page_at(&mut self, idx: usize) {
        if self.pages.len() <= 1 {
            self.set_status("至少保留一个示波器页面", true);
            return;
        }
        if idx >= self.pages.len() {
            return;
        }
        let removed = self.pages.remove(idx);
        if self.active_page >= self.pages.len() {
            self.active_page = self.pages.len() - 1;
        } else if idx < self.active_page {
            self.active_page = self.active_page.saturating_sub(1);
        }
        self.follow_active_page = true;
        self.set_status(format!("已关闭示波器页面: {}", removed.name), false);
    }

    pub(super) fn clear_buffer(&mut self) {
        if let Ok(mut guard) = self.hub.lock() {
            guard.clear();
        }
        self.snapshot = None;
        self.pan_end_s = None;
        self.follow = true;
        self.last_ingested = 0;
        self.set_status("已清空缓冲区波形", false);
    }

    pub(super) fn toggle_channel_at(&mut self, idx: usize, solo: bool) {
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let Some(ch_name) = all_chs.get(idx).cloned() else {
            return;
        };
        let page = self.current_page_mut();
        let Some(panel) = page.panels.get_mut(page.active_panel) else {
            return;
        };
        if !panel.channels.is_empty() && !panel.channels.contains(&ch_name) {
            panel.channels.push(ch_name.clone());
        }
        if solo {
            let candidates: Vec<String> = if panel.channels.is_empty() {
                all_chs
            } else {
                panel.channels.clone()
            };
            let already_solo = !panel.hidden.contains(&ch_name)
                && candidates
                    .iter()
                    .filter(|c| *c != &ch_name)
                    .all(|c| panel.hidden.contains(c));
            panel.hidden.clear();
            if !already_solo {
                for c in candidates {
                    if c != ch_name {
                        panel.hidden.insert(c);
                    }
                }
            }
        } else if panel.hidden.contains(&ch_name) {
            panel.hidden.remove(&ch_name);
        } else {
            panel.hidden.insert(ch_name);
        }
    }
}
