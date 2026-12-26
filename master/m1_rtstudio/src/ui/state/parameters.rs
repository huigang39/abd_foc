use super::*;

pub fn live_parameter(
    ctx: StudioCtx,
    method: &'static str,
    key: &'static str,
) -> impl Fn(f64) + Clone {
    live_parameter_extra(ctx, method, key, Value::Null)
}

pub fn live_parameter_extra(
    ctx: StudioCtx,
    method: &'static str,
    key: &'static str,
    extra: Value,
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
        let extra = extra.clone();
        let fast_rpc = matches!(
            method,
            "sound.set"
                | "audio.mic_set"
                | "gravity.set_params"
                | "sysid.set_params"
                | "band.set_params"
                | "band.set_track"
                | "acoustic.set_params"
        );
        ctx.spawn_task(async move {
            while let Some(value) = queue.take() {
                let orch = sender.orch.clone();
                let mut params = match &extra {
                    Value::Object(map) => Value::Object(map.clone()),
                    _ => json!({}),
                };
                params[key] = json!(value);
                if fast_rpc {
                    params["fast"] = json!(true);
                }
                let reply = nsh_core::element::blocking(move || {
                    let reply = orch.call("rtlink", method, params);
                    std::thread::sleep(Duration::from_millis(16));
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
