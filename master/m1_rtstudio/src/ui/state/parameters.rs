use super::*;

pub fn live_parameter(
    ctx: StudioCtx,
    method: &'static str,
    key: &'static str,
) -> impl Fn(f64) + Clone {
    let pending = Rc::new(std::cell::Cell::new(None::<f64>));
    let busy = Rc::new(std::cell::Cell::new(false));
    move |v| {
        pending.set(Some(v));
        if busy.replace(true) {
            return;
        }
        let queue = pending.clone();
        let running = busy.clone();
        let sender = ctx.clone();
        let fast_rpc = matches!(method, "sound.set" | "audio.mic_set" | "gravity.set_params");
        ctx.spawn_task(async move {
            while let Some(value) = queue.take() {
                let orch = sender.orch.clone();
                let params = if fast_rpc {
                    json!({(key): value, "fast": true})
                } else {
                    json!({(key): value})
                };
                let reply = nsh_core::element::blocking(move || {
                    let reply = orch.call("rtlink", method, params);
                    std::thread::sleep(Duration::from_millis(33));
                    reply
                })
                .await;
                match reply {
                    Ok(Ok(payload)) if queue.get().is_none() => {
                        sender.apply_rtlink_payload(payload, None)
                    }
                    Ok(Ok(_)) => (),
                    Ok(Err(e)) => {
                        sender.push_toast("danger", "参数更新失败", e);
                        break;
                    }
                    Err(_) => {
                        sender.push_toast("danger", "参数更新失败", "通信任务异常退出");
                        break;
                    }
                }
            }
            running.set(false);
        });
    }
}
