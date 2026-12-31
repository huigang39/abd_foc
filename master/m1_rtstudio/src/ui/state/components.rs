use super::*;

#[derive(Clone, Default, PartialEq)]
pub(crate) struct ComponentJobs {
    pub running: Vec<Value>,
    pub queued: Vec<Value>,
    pub results: BTreeMap<String, bool>,
}

impl ComponentJobs {
    pub fn status(&self, id: &str) -> Option<&'static str> {
        if self.running.iter().any(|row| row["component"] == id) {
            Some("安装中")
        } else if self.queued.iter().any(|row| row["component"] == id) {
            Some("已排队")
        } else {
            None
        }
    }
}

impl StudioCtx {
    pub(crate) fn pick_component_files(&self, target: String) {
        let ctx = self.clone();
        self.spawn_task(async move {
            let dialog = OpenDialog::files()
                .multiple(true)
                .title("选择组件安装包 (可多选)")
                .filter(FileFilter::new("ZIP", ["zip"]));
            match pick_paths(dialog).await {
                Ok(Some(paths)) => ctx.install_component_files(&target, paths),
                Ok(None) => {}
                Err(e) => ctx.push_toast("danger", "无法选择组件", e),
            }
        });
    }

    pub(crate) fn install_component_files(&self, target: &str, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            self.push_toast("warning", "请拖入组件目录或 ZIP 文件", "");
            return;
        }
        let single = paths.len() == 1;
        self.install_components(
            paths
                .into_iter()
                .map(|path| {
                    if single {
                        json!({"component":target,"path":path})
                    } else {
                        json!({"path":path})
                    }
                })
                .collect(),
        );
    }

    pub(crate) fn install_components(&self, mut items: Vec<Value>) {
        let mut jobs = self.component_jobs.get_untracked();
        let running = !jobs.running.is_empty();
        if self.is_booting() || (!running && self.active_job.get_untracked().is_some()) {
            self.push_toast("warning", "请等待当前任务完成后再安装组件", "");
            return;
        }
        items.retain(|it| {
            !jobs.running.iter().chain(&jobs.queued).any(|prev| {
                prev == it || (it["component"].is_string() && prev["component"] == it["component"])
            })
        });
        if items.is_empty() {
            return;
        }
        if jobs.queued.len() + items.len() > 32 {
            self.push_toast("warning", "一次最多选择 32 个组件包", "");
            return;
        }
        if running {
            jobs.queued.extend(items);
            self.component_jobs.set(jobs);
            return;
        }
        jobs.running = items;
        jobs.results.clear();
        self.component_jobs.set(jobs);
        self.active_job.set(Some("正在安装组件...".to_owned()));
        let ctx = self.clone();
        self.spawn_task(async move {
            let mut installed = 0;
            let mut failures = Vec::new();
            loop {
                let batch = ctx.component_jobs.get_untracked().running;
                let orch = Arc::clone(&ctx.orch);
                let result = blocking(move || {
                    orch.call("rtcode", "components.install", json!({"items":batch}))
                })
                .await
                .unwrap_or_else(|_| Err("组件安装任务中断".into()));
                let mut jobs = ctx.component_jobs.get_untracked();
                match result {
                    Ok(payload) => {
                        for item in payload["results"].as_array().into_iter().flatten() {
                            let ok = item["ok"] == true;
                            if let Some(id) = item["component"].as_str().filter(|id| !id.is_empty())
                            {
                                jobs.results.insert(id.to_owned(), ok);
                            }
                            if ok {
                                installed += 1;
                            } else {
                                let msg = format!(
                                    "{} · {}",
                                    item["label"].as_str().unwrap_or("组件"),
                                    item["error"].as_str().unwrap_or("安装失败")
                                );
                                if !failures.contains(&msg) {
                                    failures.push(msg);
                                }
                            }
                        }
                        ctx.apply_rtcode_payload(payload);
                    }
                    Err(e) => failures.push(e),
                }
                jobs.running = std::mem::take(&mut jobs.queued);
                let finished = jobs.running.is_empty();
                ctx.component_jobs.set(jobs);
                if finished {
                    break;
                }
            }
            ctx.active_job.set(None);
            ctx.flush_deferred_project_edits();
            if failures.is_empty() {
                ctx.push_toast("success", format!("已安装 {installed} 个组件"), "");
            } else if installed == 0 {
                ctx.push_toast("danger", "组件安装失败", failures.join("\n"));
            } else {
                ctx.push_toast(
                    "danger",
                    format!("已安装 {installed} 个组件, {} 个失败", failures.len()),
                    failures.join("\n"),
                );
            }
        });
    }
}
