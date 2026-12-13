use super::*;

impl StudioCtx {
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
        let state_obj = if raw.get("state").is_some_and(Value::is_object) {
            raw["state"].take()
        } else {
            raw
        };

        if state_obj.get("revision").is_some() || state_obj.get("connected").is_some() {
            let fast_patch = if state_obj.get("sdoEntries").is_none() {
                state_obj.clone()
            } else {
                let mut patch = serde_json::Map::new();
                for key in [
                    "tool",
                    "revision",
                    "fullRevision",
                    "connected",
                    "enabled",
                    "actualSampleHz",
                    "transport",
                    "statusSummary",
                    "diagnostics",
                    "connectionSummary",
                    "effectiveMode",
                    "targetUnit",
                    "targetMax",
                    "modeHasVelFf",
                    "modeHasTrqFf",
                    "effortUnit",
                    "effortFfLabel",
                    "velSpan",
                    "effortSpan",
                    "txpdoValues",
                    "rxpdoValues",
                    "rxpdoActualValues",
                    "hostCommandValues",
                    "workflows",
                    "logs",
                    "waveforms",
                    "gravity",
                ] {
                    if let Some(value) = state_obj.get(key) {
                        patch.insert(key.into(), value.clone());
                    }
                }
                let midi = &state_obj["midi"];
                patch.insert("midi".into(),json!({"songName":midi["songName"],"playing":midi["playing"],
                    "paused":midi["paused"],"positionS":midi["positionS"],"durationS":midi["durationS"],"activeHz":midi["activeHz"]}));
                Value::Object(patch)
            };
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
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        if m == "conn.flash" {
            let Some(updates) = ctx.start_job("conn.flash", "job:flash", "正在烧录固件…")
            else {
                return;
            };
            self.spawn_task(async move {
                let res = blocking(move || orch.run_job("conn.flash", params, &updates))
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
        let toggling = matches!(method, "conn.toggle" | "conn.disconnect");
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
            match reply {
                Ok(Ok(payload)) => ctx.apply_rtlink_payload(payload, ok_msg),
                Ok(Err(e)) => ctx.push_toast("danger", "通信操作失败", e),
                Err(_) => ctx.push_toast("danger", "通信任务异常退出", ""),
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
            String::new(),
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
