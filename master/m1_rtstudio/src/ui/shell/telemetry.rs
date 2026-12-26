use super::*;
use nsh_core::element::timer;
use std::time::Instant;

pub(super) fn start_telemetry(ctx: &StudioCtx) {
    let workspace = ctx.active_workspace;
    let floating = ctx.floating_panels;
    let workbench = ctx.workbench;
    let layouts = ctx.dock_layouts;
    let dock = computed(move || {
        if floating.with(|panels| !panels.is_empty()) {
            return true;
        }
        let active = workspace.get();
        if workbench.get()["workspaces"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["id"] == active))
            .is_some_and(|item| item["kind"] == "dock_area" || item["liveTelemetry"] == true)
        {
            return true;
        }
        layouts
            .get()
            .get(&active)
            .is_some_and(|layout| !collect_layout_panels(layout).is_empty())
    });
    spawn(stream_samples(ctx.clone(), dock));
    spawn(poll_status(ctx.clone(), dock));
}

async fn stream_samples(ctx: StudioCtx, dock: Memo<bool>) {
    let mut last_pdo = Instant::now();
    let mut idle = 0u32;
    loop {
        if ctx.is_booting() || !dock.get_untracked() {
            timer(Duration::from_millis(80)).await;
            continue;
        }
        let start = Instant::now();
        let (since, meta, epoch) = {
            let buf = ctx.scope_buf.borrow();
            (buf.seq, buf.revision, buf.epoch)
        };
        let orch = Arc::clone(&ctx.orch);
        let delta = blocking(move || orch.poll_samples(since, meta)).await;
        idle = idle.saturating_add(1);
        if let Ok(Some(delta)) = delta {
            let changes = {
                let mut buf = ctx.scope_buf.borrow_mut();
                if buf.epoch != epoch {
                    continue;
                }
                buf.apply_delta(delta)
            };
            if changes.metadata {
                ctx.scope_metadata.update(|n| *n = n.wrapping_add(1));
            }
            if changes.rows || changes.metadata {
                idle = 0;
                ctx.scope_gen.update(|n| *n = n.wrapping_add(1));
            }
        }
        if last_pdo.elapsed() >= Duration::from_millis(32)
            && ctx.pdo_gen.get_untracked() != ctx.scope_gen.get_untracked()
        {
            ctx.pdo_gen.set(ctx.scope_gen.get_untracked());
            last_pdo = Instant::now();
        }
        let period = if idle > 12 { 48 } else { 16 };
        timer(Duration::from_millis(period).saturating_sub(start.elapsed())).await;
    }
}

async fn poll_status(ctx: StudioCtx, dock: Memo<bool>) {
    let mut last_summary = Instant::now();
    let mut summary_gen = None;
    loop {
        let active = dock.get_untracked();
        let connected = ctx.link_fast.get_untracked()["connected"] == true;
        let recording = ctx.link_fast.get_untracked()["sound"]["audio"]["recording"] == true;
        let delay = if (connected && active) || recording {
            32
        } else if connected {
            80
        } else {
            180
        };
        timer(Duration::from_millis(delay)).await;
        if ctx.is_booting() {
            continue;
        }
        let prev_rev = ctx.link_full.get_untracked()["fullRevision"].as_u64();
        let generation = ctx.scope_gen.get_untracked();
        let summary = active
            && summary_gen != Some(generation)
            && last_summary.elapsed() >= Duration::from_millis(180);
        let orch = Arc::clone(&ctx.orch);
        let result = blocking(move || {
            let fast = orch.poll_fast_link();
            let need_full = match &fast {
                Some(crate::ui::cli_client::FastLinkPoll::Unchanged { full_revision }) => {
                    Some(*full_revision) != prev_rev
                }
                Some(crate::ui::cli_client::FastLinkPoll::Updated(value)) => {
                    value["fullRevision"].as_u64() != prev_rev
                }
                None => false,
            };
            let full = need_full
                .then(|| orch.try_call_nonblocking("rtlink", "device.query", json!({})))
                .flatten();
            let scope = summary
                .then(|| {
                    orch.try_call_nonblocking("rtscope", "scope.read", json!({"summaryOnly":true}))
                })
                .flatten();
            (fast, full, scope)
        })
        .await;
        if let Ok((fast, full, scope)) = result {
            if let Some(full) = full {
                ctx.apply_rtlink_payload(full, None);
            } else if let Some(crate::ui::cli_client::FastLinkPoll::Updated(mut fast)) = fast {
                ctx.prepare_link_state(&mut fast);
                if *ctx.link_fast.get_untracked() != fast {
                    ctx.link_fast.set(Rc::new(fast));
                }
            }
            if let Some(frame) = scope {
                summary_gen = Some(generation);
                last_summary = Instant::now();
                if *ctx.scope_frame.get_untracked() != frame {
                    ctx.scope_frame.set(Rc::new(frame));
                }
            }
        }
    }
}
