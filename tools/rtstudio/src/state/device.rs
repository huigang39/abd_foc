use super::*;

impl StudioCtx {
    pub(crate) fn prepare_link_state(&self, state: &mut Value) {
        let Some(diagnostics) = &crate::extension::current().diagnostics else {
            return;
        };
        (diagnostics.decorate)(state);
        let full = self.link_full.get_untracked();
        let profile = state
            .get("diagnosticProfile")
            .unwrap_or(&full["diagnosticProfile"]);
        if (diagnostics.changed)(&self.link_fast.get_untracked(), state)
            || state
                .get("diagnosticProfile")
                .is_some_and(|v| *v != full["diagnosticProfile"])
        {
            let view = (diagnostics.build)(state, profile);
            if *self.device_diagnostics.get_untracked() != view {
                self.device_diagnostics.set(Rc::new(view));
            }
        }
    }

    pub fn apply_rtlink_payload(&self, mut raw: Value, ok_msg: Option<String>) {
        let mut had_non_success_notice = false;
        if let Some(notice) = raw.get("notice").filter(|v| v.is_object()) {
            let tone = notice["tone"].as_str().unwrap_or("warning");
            let title = notice["title"].as_str().unwrap_or("通信提示");
            let detail = notice["detail"].as_str().unwrap_or("");
            if tone != "success" {
                had_non_success_notice = true;
            }
            self.push_toast(tone, title, detail);
        }

        let detail = raw["message"].as_str().unwrap_or("").to_owned();
        let mut state_obj = if raw.get("state").is_some_and(Value::is_object) {
            raw["state"].take()
        } else {
            raw
        };

        if state_obj.get("revision").is_some() || state_obj.get("connected").is_some() {
            self.prepare_link_state(&mut state_obj);
            let fast_patch = super::telemetry::fast_patch(&state_obj);
            if *self.link_fast.get_untracked() != fast_patch {
                self.link_fast.set(Rc::new(fast_patch));
            }

            if state_obj.get("sdoEntries").is_some() {
                self.link_full.set(Rc::new(state_obj));
            } else if state_obj.get("excitation").is_some() {
                let current = self.link_full.get_untracked();
                if current.is_object() && current["excitation"] != state_obj["excitation"] {
                    let mut merged = (*current).clone();
                    merged["excitation"] = state_obj["excitation"].clone();
                    if !state_obj["fullRevision"].is_null() {
                        merged["fullRevision"] = state_obj["fullRevision"].clone();
                    }
                    self.link_full.set(Rc::new(merged));
                }
            }
        }

        if !had_non_success_notice && let Some(msg) = ok_msg {
            self.push_toast("success", msg, detail);
        }
    }
}
impl StudioCtx {
    pub fn call_rtlink(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let method = if method == "conn.toggle" {
            if self.connection_pending.get_untracked() || self.is_booting() {
                return;
            }
            if self.link_fast.get_untracked()["connected"] == true {
                "conn.disconnect"
            } else if crate::extension::current().connection_prompt.is_some() {
                self.connection_prompt.set(Some(json!({
                    "params": params,
                    "toast": toast_msg,
                    "project": self.code_state.get_untracked()["projectPath"]
                })));
                return;
            } else {
                "conn.connect"
            }
        } else {
            method
        };
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        if m == "conn.flash" {
            let started = Instant::now();
            let Some(updates) = ctx.start_job("conn.flash", "job:flash", "正在烧录固件…")
            else {
                return;
            };
            self.spawn_task(async move {
                if !ctx.edits_ready(started).await {
                    ctx.finish_job(
                        "job:flash",
                        "danger",
                        "烧录已取消",
                        "刚才的配置修改未通过校验",
                    );
                    return;
                }
                let res = blocking(move || {
                    let profile = orch.call("rtcode", "project.profile", json!({}))?;
                    let mut params = params;
                    params["projectFingerprint"] = profile["projectFingerprint"].clone();
                    orch.run_job("conn.flash", params, &updates)
                })
                .await
                .unwrap_or_else(|_| Err("烧录任务异常退出".into()));
                match res {
                    Ok(mut payload) => {
                        let (tone, title, detail) = flash_result(&payload, ok_msg.as_deref());
                        payload["notice"].take();
                        ctx.apply_rtlink_payload(payload, None);
                        ctx.finish_job("job:flash", tone, &title, detail);
                    }
                    Err(e) => ctx.finish_job("job:flash", "danger", "固件烧录失败", e),
                }
            });
            return;
        }
        let toggling = matches!(method, "conn.connect" | "conn.disconnect");
        let switch = if method == "sdo.write" && params["temporary"] == true {
            params["key"].as_str().and_then(|key| {
                self.link_full.with(|full| {
                    live_switch(full, key).map(|(entry, _)| {
                        (
                            key.to_owned(),
                            entry["label"].as_str().unwrap_or(key).to_owned(),
                        )
                    })
                })
            })
        } else {
            None
        };
        let requested = params["value"].as_bool().unwrap_or(params["value"] == 1);
        let sdo = method.starts_with("sdo.");
        if sdo {
            if self.sdo_pending.get_untracked().is_some() || self.connection_pending.get_untracked()
            {
                if method != "sdo.refresh" || ok_msg.is_some() {
                    self.push_toast("warning", "参数正在读写", "请等待本次读写完成");
                }
                return;
            }
            self.sdo_pending.set(Some("SDO".to_owned()));
        }
        if toggling {
            if self.connection_pending.get_untracked() {
                return;
            }
            self.connection_pending.set(true);
        }
        self.spawn_task(async move {
            let reply = blocking(move || orch.call("rtlink", &m, params)).await;
            if toggling {
                ctx.connection_pending.set(false);
            }
            if sdo {
                ctx.sdo_pending.set(None);
            }
            match (reply, switch) {
                (Ok(Ok(payload)), Some((key, label))) => {
                    let confirmed = live_switch(&payload, &key).map(|(_, v)| v) == Some(requested);
                    ctx.apply_rtlink_payload(payload, None);
                    if confirmed {
                        ctx.push_toast(
                            "success",
                            if requested {
                                format!("{label}已开启")
                            } else {
                                format!("{label}已关闭")
                            },
                            "已从设备读回，未保存到 Flash",
                        );
                    } else {
                        ctx.push_toast(
                            "danger",
                            format!("{label}切换未确认"),
                            "请重新读取设备参数",
                        );
                    }
                }
                (Ok(Ok(payload)), _) => ctx.apply_rtlink_payload(payload, ok_msg),
                (Ok(Err(e)), _) => ctx.push_toast("danger", "通信操作失败", e),
                (Err(_), _) => ctx.push_toast("danger", "通信任务异常退出", ""),
            }
        });
    }
}

fn flash_result(payload: &Value, success: Option<&str>) -> (&'static str, String, String) {
    let notice = &payload["notice"];
    let warning = matches!(notice["tone"].as_str(), Some("warn" | "warning"));
    if payload["ok"] == true
        && !warning
        && !matches!(notice["tone"].as_str(), Some("error" | "danger"))
    {
        return (
            "success",
            success.unwrap_or("固件烧录完成").into(),
            payload["message"].as_str().unwrap_or_default().to_owned(),
        );
    }
    (
        if warning { "warning" } else { "danger" },
        notice["title"].as_str().unwrap_or("固件烧录未完成").into(),
        notice["detail"]
            .as_str()
            .or_else(|| payload["message"].as_str())
            .unwrap_or("设备未确认烧录成功")
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_explicit_flash_success_completes_progress() {
        let warning = json!({"ok":false,"notice":{"tone":"warning","title":"无探针"}});
        assert_eq!(flash_result(&warning, Some("已完成")).0, "warning");
        assert_eq!(flash_result(&warning, None).1, "无探针");
        assert_eq!(flash_result(&json!({}), None).0, "danger");
        assert_eq!(flash_result(&json!({"ok":true}), None).0, "success");
    }
}
