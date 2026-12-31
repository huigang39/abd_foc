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
    let mut last_pdo_scope_gen = ctx.scope_gen.get_untracked();
    let mut pdo_settle_pending = false;
    let mut idle = 0u32;
    loop {
        if ctx.is_booting() {
            timer(Duration::from_millis(80)).await;
            continue;
        }
        let dock_active = dock.get_untracked();
        let start = Instant::now();
        let (since, meta, epoch, cur_len) = {
            let buf = ctx.scope_buf.borrow();
            (buf.seq, buf.revision, buf.epoch, buf.len())
        };
        let orch = Arc::clone(&ctx.orch);
        let delta = blocking(move || orch.poll_samples(since, meta)).await;
        idle = idle.saturating_add(1);
        let mut buf_len = cur_len;
        let mut has_more = false;
        if let Ok(Some(delta)) = delta {
            has_more = delta.has_more;
            let (changes, next_len) = {
                let mut buf = ctx.scope_buf.borrow_mut();
                if buf.epoch != epoch {
                    continue;
                }
                let ch = buf.apply_delta(delta);
                (ch, buf.len())
            };
            buf_len = next_len;
            if changes.metadata {
                ctx.scope_metadata.update(|n| *n = n.wrapping_add(1));
            }
            if changes.rows || changes.metadata {
                idle = 0;
                ctx.scope_gen.update(|n| *n = n.wrapping_add(1));
            }
        }
        if dock_active {
            let pdo_interval = if buf_len >= 131_072 {
                Duration::from_millis(88)
            } else if buf_len >= 16_384 {
                Duration::from_millis(56)
            } else {
                Duration::from_millis(32)
            };
            let cur_scope_gen = ctx.scope_gen.get_untracked();
            if cur_scope_gen != last_pdo_scope_gen && last_pdo.elapsed() >= pdo_interval {
                last_pdo_scope_gen = cur_scope_gen;
                ctx.pdo_gen.update(|n| *n = n.wrapping_add(1));
                last_pdo = Instant::now();
                pdo_settle_pending = true;
            } else if pdo_settle_pending
                && cur_scope_gen == last_pdo_scope_gen
                && last_pdo.elapsed() >= Duration::from_millis(185)
            {
                ctx.pdo_gen.update(|n| *n = n.wrapping_add(1));
                pdo_settle_pending = false;
            }
        }
        if has_more {
            timer(Duration::from_millis(1)).await;
            continue;
        }
        let period = if !dock_active || idle > 12 {
            48
        } else if buf_len >= 131_072 {
            24
        } else if buf_len >= 16_384 {
            20
        } else {
            16
        };
        let wait = Duration::from_millis(period)
            .saturating_sub(start.elapsed())
            .max(Duration::from_millis(4));
        timer(wait).await;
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
        let summary_interval = if ctx.scope_buf.borrow().len() >= 131_072 {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(180)
        };
        let summary =
            active && summary_gen != Some(generation) && last_summary.elapsed() >= summary_interval;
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
                ctx.sync_recording_error_notice(&fast);
                ctx.sync_remote_collab_state(&fast);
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
