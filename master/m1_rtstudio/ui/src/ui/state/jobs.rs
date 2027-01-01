use super::*;
use crate::ui::cli_client::JobUpdate;
use nsh_core::element::timer;
use std::sync::mpsc::{Sender, channel};

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub method: &'static str,
    pub percent: u8,
    pub detail: String,
    pub seconds: u64,
    #[serde(skip)]
    started: Instant,
}

impl StudioCtx {
    pub fn start_job(
        &self,
        method: &'static str,
        key: &'static str,
        title: impl Into<String>,
    ) -> Option<Sender<JobUpdate>> {
        if self.active_job.get_untracked().is_some() {
            return None;
        }
        let title = title.into();
        let mut current = JobProgress {
            method,
            percent: 0,
            detail: "正在准备...".into(),
            seconds: 0,
            started: Instant::now(),
        };
        self.active_job.set(Some(title.clone()));
        self.job_progress.set(Some(current.clone()));
        let id = self.push_keyed_toast(key, "loading", &title, &current.detail);
        let (tx, rx) = channel::<JobUpdate>();
        let progress = self.job_progress;
        let toasts = self.toast_contents;
        self.spawn_task(async move {
            loop {
                timer(Duration::from_millis(60)).await;
                if !progress
                    .get_untracked()
                    .is_some_and(|p| p.started == current.started)
                {
                    break;
                }
                let elapsed = current.started.elapsed().as_secs();
                let next = rx.try_iter().last();
                if current.seconds == elapsed && next.is_none() {
                    continue;
                }
                if let Some(update) = next {
                    current.percent = current.percent.max(update.percent.min(99));
                    current.detail = update.detail;
                    if toasts.get_untracked().contains_key(&id) {
                        toasts.update(|items| {
                            if let Some(item) = items.get_mut(&id) {
                                item.progress = Some(current.percent as f32 / 100.);
                                item.detail = current.detail.clone();
                            }
                        });
                    }
                }
                current.seconds = elapsed;
                progress.set(Some(current.clone()));
            }
        });
        Some(tx)
    }

    pub fn finish_job(&self, key: &str, tone: &str, title: &str, detail: impl Into<String>) {
        self.job_progress.set(None);
        self.active_job.set(None);
        let detail = detail.into();
        if let Some(reply) = self.job_reply.borrow_mut().take() {
            let ok = tone == "success";
            let mut result = json!({"ok":ok,"message":title,"detail":detail});
            if !ok {
                result["error"] = format!("{title} {detail}").into();
            }
            let _ = reply.send(result);
        }
        self.finish_keyed_toast(key, tone, title, detail);
        self.flush_deferred_project_edits();
    }
}
