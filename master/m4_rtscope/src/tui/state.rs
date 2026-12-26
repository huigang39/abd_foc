use super::*;

impl ScopeTuiApp {
    #[inline]
    pub(super) const fn tr<'a>(&self, en: &'a str, zh: &'a str) -> &'a str {
        if self.zh { zh } else { en }
    }

    pub(super) fn set_status(&mut self, msg: impl Into<String>, err: bool) {
        self.status_msg = msg.into();
        self.status_err = err;
    }

    pub(super) fn refresh_measured_rate(&mut self) {
        if let Ok(guard) = self.hub.lock() {
            if guard.total_ingested < self.rate_base_idx {
                self.rate_base_idx = 0;
                self.last_ingested = 0;
            }
            if guard.total_ingested > self.last_ingested {
                self.last_ingested = guard.total_ingested;
                self.last_data_at = Some(Instant::now());
            }
            let dt = self.rate_check_at.elapsed().as_secs_f64();
            if dt >= 0.4 {
                let delta = guard.total_ingested.saturating_sub(self.rate_base_idx);
                self.measured_hz = delta as f64 / dt;
                self.rate_base_idx = guard.total_ingested;
                self.rate_check_at = Instant::now();
            }
        }
    }

    pub(super) fn latest_hub_time(&self) -> f64 {
        self.hub
            .lock()
            .ok()
            .and_then(|g| g.buffer.back().and_then(|r| r.first().copied()))
            .or_else(|| self.ring.back_time())
            .unwrap_or(0.0)
            .max(0.0)
    }

    pub(super) fn snapshot_data(&mut self) -> Snapshot {
        if self.paused
            && let Some(frozen) = &self.frozen_snapshot
        {
            return frozen.clone();
        }
        if let Ok(guard) = self.hub.lock() {
            if guard.clear_seq != self.synced_clear_seq
                || guard.total_ingested < self.synced_ingested
            {
                self.ring.clear();
                self.synced_clear_seq = guard.clear_seq;
                self.synced_ingested = 0;
                self.synced_revision = 0;
            }
            if guard.revision != self.synced_revision || self.ring.is_empty() {
                if self.channels_cache.as_ref() != guard.channels.as_slice() {
                    self.channels_cache = guard.channels.clone().into();
                    self.ring.ensure_channels(self.channels_cache.len());
                }
                let delta = (guard.total_ingested - self.synced_ingested) as usize;
                let avail = guard.buffer.len();
                let take = delta.min(avail);
                if take > 0 {
                    for row in guard.buffer.iter().skip(avail - take) {
                        self.ring.push_dense_row(row);
                    }
                }
                self.synced_ingested = guard.total_ingested;
                self.synced_revision = guard.revision;
            }
        }
        let snap = (Arc::clone(&self.channels_cache), self.ring.clone());
        if self.paused {
            self.frozen_snapshot = Some(snap.clone());
        }
        snap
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
            let page_name = self.tr("Scope 1", "示波器 1").to_owned();
            let panel_title = self.tr("Panel 1", "子示波器 1").to_owned();
            self.pages.push(ScopePage {
                name: page_name,
                panels: vec![ScopePanel {
                    title: panel_title,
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

    pub(super) fn compute_window(&self, ring: &PyramidRing) -> (f64, f64) {
        let win = self.window_s.clamp(0.02, 3600.0);
        let last_t = ring.back_time().unwrap_or(0.0).max(0.0);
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
        ring: &PyramidRing,
        t0: f64,
        t1: f64,
    ) -> Vec<ChannelStats> {
        let page = self.current_page();
        let active_hidden = page.panels.get(page.active_panel).map(|p| &p.hidden);
        let i0 = ring.partition_point_time(|t| t < t0);
        let i1 = ring.partition_point_time(|t| t <= t1).max(i0);
        channels
            .iter()
            .enumerate()
            .map(|(idx, name)| {
                let s = ring.column_stats(idx, i0..i1, false);
                let present = s.count > 0;
                ChannelStats {
                    name: name.clone(),
                    color: SERIES_COLORS[idx % SERIES_COLORS.len()],
                    hidden: active_hidden.is_some_and(|h| h.contains(name)),
                    latest: s.latest.unwrap_or(f64::NAN),
                    mean: s.mean().unwrap_or(f64::NAN),
                    rms: s.rms().unwrap_or(f64::NAN),
                    min: if present { s.min } else { f64::NAN },
                    max: if present { s.max } else { f64::NAN },
                }
            })
            .collect()
    }

    pub(super) fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            self.frozen_snapshot = Some((Arc::clone(&self.channels_cache), self.ring.clone()));
        } else {
            self.frozen_snapshot = None;
        }
        let msg = if self.paused {
            self.tr("Waveform display paused", "波形显示已暂停")
        } else {
            self.tr("Waveform display resumed", "波形显示已恢复")
        };
        self.set_status(msg, false);
    }

    pub(super) fn restore_follow(&mut self) {
        self.follow = true;
        self.pan_end_s = None;
        let msg = self.tr("Following latest samples", "已恢复自动跟随最新数据");
        self.set_status(msg, false);
    }

    pub(super) fn add_new_panel(&mut self) {
        let zh = self.zh;
        let all_chs = self
            .hub
            .lock()
            .map(|g| g.channels.clone())
            .unwrap_or_default();
        let page = self.current_page_mut();
        let seq = page.next_panel_seq;
        page.next_panel_seq += 1;
        let title = if zh {
            format!("子示波器 {seq}")
        } else {
            format!("Panel {seq}")
        };
        page.panels.push(ScopePanel {
            title: title.clone(),
            channels: all_chs,
            hidden: HashSet::new(),
        });
        page.active_panel = page.panels.len() - 1;
        let msg = if zh {
            format!("已新建子示波器: {title}")
        } else {
            format!("Added panel: {title}")
        };
        self.set_status(msg, false);
    }

    pub(super) fn remove_panel_at(&mut self, idx: usize) {
        let zh = self.zh;
        let page = self.current_page_mut();
        if idx >= page.panels.len() {
            let msg = if zh {
                "当前页面没有可删除的子示波器"
            } else {
                "No panels to remove on this page"
            };
            self.set_status(msg, true);
            return;
        }
        let removed = page.panels.remove(idx);
        if page.panels.is_empty() {
            page.active_panel = 0;
        } else if page.active_panel >= page.panels.len() {
            page.active_panel = page.panels.len() - 1;
        }
        let msg = if zh {
            format!("已删除子示波器: {}", removed.title)
        } else {
            format!("Removed panel: {}", removed.title)
        };
        self.set_status(msg, false);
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
        let name = if self.zh {
            format!("示波器 {seq}")
        } else {
            format!("Scope {seq}")
        };
        let panel_title = self.tr("Panel 1", "子示波器 1").to_owned();
        self.pages.push(ScopePage {
            name: name.clone(),
            panels: vec![ScopePanel {
                title: panel_title,
                channels: all_chs.into_iter().take(6).collect(),
                hidden: HashSet::new(),
            }],
            active_panel: 0,
            next_panel_seq: 2,
        });
        self.active_page = self.pages.len() - 1;
        self.follow_active_page = true;
        let msg = if self.zh {
            format!("已新建独立示波器页面: {name}")
        } else {
            format!("Added scope page: {name}")
        };
        self.set_status(msg, false);
    }

    pub(super) fn remove_page_at(&mut self, idx: usize) {
        if self.pages.len() <= 1 {
            let msg = self.tr(
                "At least one scope page must remain open",
                "至少保留一个示波器页面",
            );
            self.set_status(msg, true);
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
        let msg = if self.zh {
            format!("已关闭示波器页面: {}", removed.name)
        } else {
            format!("Closed scope page: {}", removed.name)
        };
        self.set_status(msg, false);
    }

    pub(super) fn clear_buffer(&mut self) {
        if let Ok(mut guard) = self.hub.lock() {
            guard.clear();
            self.synced_clear_seq = guard.clear_seq;
        }
        self.ring.clear();
        self.synced_ingested = 0;
        self.synced_revision = 0;
        self.frozen_snapshot = None;
        self.pan_end_s = None;
        self.follow = true;
        self.last_ingested = 0;
        self.rate_base_idx = 0;
        self.rate_check_at = Instant::now();
        let msg = self.tr("Cleared waveform buffer", "已清空缓冲区波形");
        self.set_status(msg, false);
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
