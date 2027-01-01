use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct ToastItem {
    pub id: u64,
    pub key: Option<String>,
    pub tone: String,
    pub resolved: bool,
    pub title: String,
    pub detail: String,
    pub progress: Option<f32>,
    pub created_at: Instant,
}

impl ToastItem {
    pub fn is_error(&self) -> bool {
        matches!(self.tone.as_str(), "danger" | "error")
    }

    pub fn active_error(&self) -> bool {
        self.is_error() && !self.resolved
    }

    fn resolved_by(&self, success: &str) -> bool {
        let Some(key) = self.key.as_deref() else {
            return false;
        };
        self.active_error()
            && (key == success
                || match success {
                    "job:build" => key.starts_with("config:") || key == "job:generate",
                    "job:open" | "job:new" => {
                        key.starts_with("config:")
                            || matches!(
                                key,
                                "job:generate" | "job:build" | "job:save" | "job:open" | "job:new"
                            )
                    }
                    _ => false,
                })
    }

    pub fn summary(&self) -> String {
        let first = self
            .detail
            .lines()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("");
        let mut brief: String = first.chars().take(72).collect();
        if brief.len() < first.len() {
            brief.push_str("...");
        }
        brief
    }

    pub fn has_details(&self) -> bool {
        let trimmed = self.detail.trim();
        self.tone != "loading"
            && !trimmed.is_empty()
            && (trimmed.contains(['\n', '\r']) || trimmed.chars().count() > 72)
    }

    pub fn age_label(&self) -> String {
        let secs = self.created_at.elapsed().as_secs();
        if secs < 5 {
            "刚刚".into()
        } else if secs < 60 {
            format!("{secs} 秒前")
        } else if secs < 3600 {
            format!("{} 分钟前", secs / 60)
        } else {
            format!("{} 小时前", secs / 3600)
        }
    }
}

fn normalize_toast_title(title: String) -> String {
    rt_shared::diagnostics::ascii_punctuation(&title)
}

fn has_cjk_prose(text: &str) -> bool {
    text.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

fn ensure_prose_period(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || !has_cjk_prose(trimmed)
        || trimmed.ends_with(['.', '!', '?', ':', ';', ')', ']', '"', '\''])
        || trimmed.ends_with("...")
    {
        trimmed.to_owned()
    } else {
        format!("{trimmed}.")
    }
}

fn normalize_toast_detail(detail: String) -> String {
    let trimmed = detail.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let single_line = !trimmed.contains(['\n', '\r']);
    if single_line {
        let path = std::path::Path::new(trimmed);
        if path.exists()
            || (!trimmed.chars().any(char::is_whitespace) && path.extension().is_some())
        {
            return trimmed.to_owned();
        }
    }
    let normalized = rt_shared::diagnostics::ascii_punctuation(trimmed);
    match rt_shared::diagnostics::split(&normalized) {
        (summary, Some(rest)) => {
            format!(
                "{}{}{rest}",
                ensure_prose_period(summary),
                rt_shared::diagnostics::DETAIL_SEPARATOR
            )
        }
        (summary, None) if !summary.contains(['\n', '\r']) => ensure_prose_period(summary),
        _ => normalized,
    }
}

pub const INPUT_WARNING_TOAST_KEY: &str = "input:invalid";

impl StudioCtx {
    pub fn notify_input_warning(&self, title: impl Into<String>, detail: impl Into<String>) {
        let _ = self.push_keyed_toast(INPUT_WARNING_TOAST_KEY, "warning", title, detail);
    }

    pub fn clear_input_warning(&self) {
        self.resolve_keyed_notification(INPUT_WARNING_TOAST_KEY);
    }

    pub fn resolve_keyed_notification(&self, key: &str) {
        let active_id = self.keyed_toast_ids.borrow().get(key).copied();
        if let Some(id) = active_id {
            self.dismiss_toast(id);
        }
        let mut history = self.notifications.get_untracked();
        let mut changed = false;
        for item in history
            .iter_mut()
            .filter(|item| !item.resolved && item.key.as_deref() == Some(key))
        {
            item.resolved = true;
            changed = true;
        }
        if changed {
            self.notifications.set(history);
        }
    }

    fn default_toast_timeout(tone: &str) -> Option<Duration> {
        match tone {
            "loading" => None,
            "danger" | "error" => Some(Duration::from_millis(6500)),
            "warning" | "warn" => Some(Duration::from_millis(5500)),
            _ => Some(Duration::from_millis(4800)),
        }
    }

    pub(super) fn resolve_errors(&self, success: &str) {
        let mut history = self.notifications.get_untracked();
        let mut changed = false;
        for item in history.iter_mut().filter(|item| item.resolved_by(success)) {
            item.resolved = true;
            changed = true;
            if self
                .toast_contents
                .get_untracked()
                .get(&item.id)
                .is_some_and(ToastItem::is_error)
            {
                self.dismiss_toast(item.id);
            }
        }
        if changed {
            self.notifications.set(history);
        }
    }

    fn record_notification_item(&self, item: &ToastItem) {
        if item.tone == "loading" {
            return;
        }
        let mut hist = self.notifications.get_untracked();
        let prev_unread = self.unread_count.get_untracked();
        let mut replaced_unread = false;
        if let Some(ref k) = item.key
            && !k.starts_with("job:")
            && let Some(pos) = hist
                .iter()
                .position(|n| n.key.as_deref() == Some(k.as_str()))
        {
            replaced_unread = (pos as u32) < prev_unread;
            hist.remove(pos);
            hist.insert(0, item.clone());
        } else {
            hist.insert(0, item.clone());
            if hist.len() > 40 {
                let last_error = hist
                    .iter()
                    .filter(|item| item.active_error())
                    .max_by_key(|item| item.created_at)
                    .map(|item| item.id);
                let last = hist.len() - 1;
                let drop_index = if Some(hist[last].id) == last_error {
                    last - 1
                } else {
                    last
                };
                hist.remove(drop_index);
            }
        }
        let max_unread = hist.len() as u32;
        self.notifications.set(hist);
        let next_unread = if replaced_unread {
            prev_unread.min(max_unread)
        } else {
            prev_unread.saturating_add(1).min(max_unread)
        };
        self.unread_count.set(next_unread);
    }

    pub fn sync_visible_toasts(&self) {
        let next: Vec<(u64, ToastTransitionStatus)> = self
            .toast_manager
            .borrow()
            .visible(3)
            .map(|(id, _, st)| (*id, st))
            .collect();
        if self.visible_toasts.get_untracked() != next {
            self.visible_toasts.set(next);
        }
    }

    pub fn advance_toasts(&self, paused: bool) {
        const TICK: Duration = Duration::from_millis(50);
        if !paused {
            let mut expired = Vec::new();
            {
                let mut ling = self.lingering_timeouts.borrow_mut();
                for (&id, left) in ling.iter_mut() {
                    if *left > TICK {
                        *left -= TICK;
                    } else {
                        expired.push(id);
                    }
                }
                for id in &expired {
                    ling.remove(id);
                }
            }
            if !expired.is_empty() {
                let ts = nsh_now();
                let mut mgr = self.toast_manager.borrow_mut();
                for id in expired {
                    mgr.dismiss(&id, ts);
                }
            }
        }

        let adv = self.toast_manager.borrow_mut().advance(nsh_now(), paused);
        if !adv.removed.is_empty() {
            let mut contents = self.toast_contents.get_untracked();
            let mut keyed = self.keyed_toast_ids.borrow_mut();
            let mut ling = self.lingering_timeouts.borrow_mut();
            for (gone_id, _) in adv.removed {
                if let Some(removed_item) = contents.remove(&gone_id)
                    && let Some(ref k) = removed_item.key
                    && keyed.get(k) == Some(&gone_id)
                {
                    keyed.remove(k);
                }
                ling.remove(&gone_id);
            }
            self.toast_contents.set(contents);
        }
        if adv.changed {
            self.sync_visible_toasts();
        }
    }

    pub fn push_toast(&self, tone: &str, title: impl Into<String>, detail: impl Into<String>) {
        let _ = self.push_toast_inner(None, tone, title.into(), detail.into(), None);
    }

    pub fn push_keyed_toast(
        &self,
        key: &str,
        tone: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> u64 {
        self.push_toast_inner(
            Some(key.to_owned()),
            tone,
            title.into(),
            detail.into(),
            None,
        )
    }

    fn push_toast_inner(
        &self,
        key: Option<String>,
        tone: &str,
        title: String,
        detail: String,
        progress: Option<f32>,
    ) -> u64 {
        if tone == "loading"
            && let Some(key) = key.as_deref()
            && let Some(previous) = self.keyed_toast_ids.borrow_mut().remove(key)
        {
            self.dismiss_toast(previous);
        }
        let existing_id = key
            .as_ref()
            .and_then(|k| self.keyed_toast_ids.borrow().get(k).copied());
        let id = existing_id.unwrap_or_else(|| {
            let mut n = self.next_toast_id.borrow_mut();
            *n += 1;
            *n
        });
        if let Some(ref k) = key {
            self.keyed_toast_ids.borrow_mut().insert(k.clone(), id);
        }
        self.lingering_timeouts.borrow_mut().remove(&id);

        let title = normalize_toast_title(title);
        let detail = normalize_toast_detail(detail);
        let is_capture = key.as_deref().is_some_and(|k| k.starts_with("capture:"));
        let item = ToastItem {
            id,
            key,
            tone: tone.to_owned(),
            resolved: false,
            title,
            detail,
            progress,
            created_at: Instant::now(),
        };
        self.record_notification_item(&item);

        let mut contents = self.toast_contents.get_untracked();
        contents.insert(id, item);
        self.toast_contents.set(contents);

        let timeout = if is_capture {
            Some(Duration::from_secs(12))
        } else {
            Self::default_toast_timeout(tone)
        };
        let opts = ToastOptions::timeout(timeout);
        self.toast_manager
            .borrow_mut()
            .push(id, (), opts, nsh_now());
        self.sync_visible_toasts();
        id
    }

    pub fn finish_keyed_toast(
        &self,
        key: &str,
        tone: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        if tone == "success" {
            self.resolve_errors(key);
        }
        let title_s = normalize_toast_title(title.into());
        let detail_s = normalize_toast_detail(detail.into());
        let active_id = self
            .keyed_toast_ids
            .borrow()
            .get(key)
            .copied()
            .filter(|id| {
                self.toast_manager
                    .borrow()
                    .iter()
                    .any(|(eid, _, st)| *eid == *id && st != ToastTransitionStatus::Ending)
            });

        if let Some(id) = active_id {
            let updated = ToastItem {
                id,
                key: Some(key.to_owned()),
                tone: tone.to_owned(),
                resolved: false,
                title: title_s,
                detail: detail_s,
                progress: (tone == "success" && matches!(key, "job:flash" | "job:build"))
                    .then_some(1.0),
                created_at: Instant::now(),
            };
            self.record_notification_item(&updated);
            let mut contents = self.toast_contents.get_untracked();
            contents.insert(id, updated);
            self.toast_contents.set(contents);

            if let Some(dur) = Self::default_toast_timeout(tone) {
                self.lingering_timeouts.borrow_mut().insert(id, dur);
            }
        } else {
            let _ = self.push_toast_inner(Some(key.to_owned()), tone, title_s, detail_s, None);
        }
    }

    pub fn dismiss_toast(&self, id: u64) {
        self.lingering_timeouts.borrow_mut().remove(&id);
        if self.toast_manager.borrow_mut().dismiss(&id, nsh_now()) {
            self.sync_visible_toasts();
        }
    }

    pub fn dismiss_newest_toast(&self) {
        let newest = self
            .visible_toasts
            .get_untracked()
            .into_iter()
            .rev()
            .find(|(_, st)| *st != ToastTransitionStatus::Ending)
            .map(|(id, _)| id);
        if let Some(id) = newest {
            self.dismiss_toast(id);
        }
    }

    #[cfg(test)]
    pub fn dismiss_all_toasts(&self) {
        self.lingering_timeouts.borrow_mut().clear();
        if !self
            .toast_manager
            .borrow_mut()
            .dismiss_all(nsh_now())
            .is_empty()
        {
            self.sync_visible_toasts();
        }
    }

    pub fn dismiss_non_loading_toasts(&self) {
        let contents = self.toast_contents.get_untracked();
        let ids: Vec<u64> = self
            .visible_toasts
            .get_untracked()
            .into_iter()
            .filter_map(|(id, st)| {
                (st != ToastTransitionStatus::Ending
                    && contents.get(&id).is_none_or(|t| t.tone != "loading"))
                .then_some(id)
            })
            .collect();
        for id in ids {
            self.dismiss_toast(id);
        }
    }

    pub fn dismiss_notification(&self, id: u64) {
        let mut list = self.notifications.get_untracked();
        list.retain(|n| n.id != id);
        let remaining = list.len() as u32;
        self.notifications.set(list);
        let unread = self.unread_count.get_untracked();
        if unread > remaining {
            self.unread_count.set(remaining);
        }
    }

    pub fn clear_notifications(&self) {
        self.notifications.set(Vec::new());
        self.unread_count.set(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_first_line_is_used_in_toasts_and_the_original_log_is_retained() {
        let log = format!(
            "\r\n无法连接芯片\r\n{}",
            "SWD Error: Failed to initialize DAP\n".repeat(500)
        );
        let mut item = ToastItem {
            id: 1,
            key: None,
            tone: "danger".into(),
            resolved: false,
            title: "烧录失败".into(),
            detail: log.clone(),
            progress: None,
            created_at: Instant::now(),
        };
        assert_eq!(item.summary(), "无法连接芯片");
        assert!(item.has_details());
        assert_eq!(item.detail, log);
        item.detail = "错误".repeat(400);
        assert_eq!(item.summary().chars().count(), 75);
        assert!(item.has_details());
        item.detail = "请先连接设备".into();
        assert!(!item.has_details());
    }

    #[test]
    fn success_resolves_only_the_related_error() {
        let mut error = ToastItem {
            id: 9,
            key: Some("config:set_address".into()),
            tone: "danger".into(),
            resolved: false,
            title: "配置操作失败".into(),
            detail: "地址无效".into(),
            progress: None,
            created_at: Instant::now(),
        };
        assert!(!error.resolved_by("config:set_velocity"));
        assert!(error.resolved_by("config:set_address"));
        assert!(error.resolved_by("job:build"));
        error.key = Some("link:sdo.refresh:normal:".into());
        assert!(!error.resolved_by("link:sdo.save_flash:normal:"));
        assert!(error.resolved_by("link:sdo.refresh:normal:"));
        error.key = Some("job:build".into());
        assert!(!error.resolved_by("job:generate"));
        assert!(error.resolved_by("job:build"));
        error.key = Some("job:flash".into());
        assert!(!error.resolved_by("job:build"));
        assert!(error.resolved_by("job:flash"));
        error.resolved = true;
        assert!(error.is_error() && !error.active_error());
    }

    #[test]
    fn toast_detail_normalizes_punctuation_and_appends_period_for_cjk_prose_only() {
        assert_eq!(normalize_toast_detail("YITA_100P_C".into()), "YITA_100P_C");
        assert_eq!(
            normalize_toast_detail("请先连接设备\u{ff0c}再重试".into()),
            "请先连接设备, 再重试."
        );
        assert_eq!(
            normalize_toast_detail("完整升级包超过升级存储分区\u{ff1b}原固件未被修改".into()),
            "完整升级包超过升级存储分区; 原固件未被修改."
        );
        assert_eq!(normalize_toast_detail("report.csv".into()), "report.csv");
        assert_eq!(normalize_toast_detail("   ".into()), "");
    }
}
