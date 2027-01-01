use super::HardwareTestState;
use crate::ui::{
    cli_client::CliOrchestrator,
    state::StudioCtx,
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, choice_bar_reactive, compact_icon_btn_stateful, num_input_box,
        status_badge, text_input_box, value_slider_box_opts,
    },
};
use nsh_base::{button, tab, tabs};
use nsh_core::{
    element::{blocking, set_interval},
    prelude::*,
};
use rtdevice::ts1000::{
    AdsSymbolInfo, ZhifangControlMode, ZhifangCylinderState, ZhifangStatusSnapshot,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{rc::Rc, sync::Arc, time::Duration};

const MAX_BENCH_LOGS: usize = 64;
const BENCH_TOAST_KEY: &str = "zhifang-bench";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZhifangLogEntry {
    pub timestamp: String,
    pub action: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Copy)]
pub struct ZhifangBenchState {
    pub status: Signal<Rc<ZhifangStatusSnapshot>>,
    pub auto_poll: Signal<bool>,
    poll_inflight: Signal<bool>,
    pub busy_op: Signal<Option<String>>,
    pub show_addr: Signal<bool>,
    pub desired_cylinder_lock: Signal<bool>,
    pub target_unit: Signal<ZhifangControlMode>,
    pub target_value: Signal<f64>,
    pub target_interacting: Signal<bool>,
    pub target_input: Signal<String>,
    pub retained_error: Signal<Option<Rc<ZhifangLogEntry>>>,
    pub logs: Signal<Rc<Vec<ZhifangLogEntry>>>,
    pub scanned_symbols: Signal<Rc<Vec<AdsSymbolInfo>>>,
    pub total_exported_symbols: Signal<usize>,
}

fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

fn default_snapshot() -> ZhifangStatusSnapshot {
    ZhifangStatusSnapshot {
        connected: false,
        virtual_transport: false,
        claimed: false,
        selected_mode: ZhifangControlMode::Speed,
        commanded_target: None,
        mode_write_available: false,
        position_write_available: false,
        position_read_available: false,
        config: rtdevice::ts1000::ZhifangSymbolConfig::default(),
        resolved_count: 0,
        missing_optional: Vec::new(),
        feedback: None,
        dut: rtdevice::ts1000::DutSafetySnapshot::default(),
        last_action: None,
        last_error: None,
    }
}

fn ensure_claimed_orch(orch: &CliOrchestrator, snap: &mut Value) -> Result<(), String> {
    if snap["claimed"] != true {
        *snap = orch.call("rtlink", "bench.zhifang_claim", json!({}))?;
    }
    Ok(())
}

fn ensure_stopped_orch(orch: &CliOrchestrator, snap: &mut Value) -> Result<(), String> {
    if snap["feedback"]["loadRunning"] == true {
        *snap = orch.call("rtlink", "bench.zhifang_stop_load", json!({}))?;
        for _ in 0..12 {
            if snap["feedback"]["loadRunning"] != true
                && snap["feedback"]["loadStationary"] == true
                && snap["feedback"]["unloaded"] == true
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(polled) = orch.call("rtlink", "bench.zhifang_poll", json!({})) {
                *snap = polled;
            }
        }
    }
    Ok(())
}

impl ZhifangBenchState {
    pub fn new() -> Self {
        Self {
            status: signal(Rc::new(default_snapshot())),
            auto_poll: signal(true),
            poll_inflight: signal(false),
            busy_op: signal(None),
            show_addr: signal(false),
            desired_cylinder_lock: signal(false),
            target_unit: signal(ZhifangControlMode::Speed),
            target_value: signal(0.0),
            target_interacting: signal(false),
            target_input: signal("0".into()),
            retained_error: signal(None),
            logs: signal(Rc::new(Vec::new())),
            scanned_symbols: signal(Rc::new(Vec::new())),
            total_exported_symbols: signal(0),
        }
    }

    pub fn set_target_value(&self, val: f64) {
        let clean = if !val.is_finite() || val.abs() < 1e-12 {
            0.0
        } else {
            val
        };
        self.target_value.set(clean);
        self.target_input
            .set(crate::ui::format::format_smart_num(clean));
    }

    pub fn set_target_draft_str(&self, raw: &str) {
        let trimmed = raw.trim();
        self.target_input.set(trimmed.to_owned());
        let cleaned = trimmed
            .strip_suffix("deg")
            .or_else(|| trimmed.strip_suffix('°'))
            .or_else(|| trimmed.strip_suffix("rpm"))
            .or_else(|| trimmed.strip_suffix("N.m"))
            .or_else(|| trimmed.strip_suffix("N·m"))
            .or_else(|| trimmed.strip_suffix("Nm"))
            .unwrap_or(trimmed)
            .trim();
        if let Ok(val) = cleaned.parse::<f64>()
            && val.is_finite()
        {
            self.target_value
                .set(if val.abs() < 1e-12 { 0.0 } else { val });
        }
    }

    pub fn clear_target_draft(&self) {
        self.target_value.set(0.0);
        self.target_input.set("0".into());
    }

    pub fn switch_target_unit(&self, mode: ZhifangControlMode) {
        self.target_unit.set(mode);
        self.clear_target_draft();
    }

    pub fn dismiss_error(&self) {
        self.retained_error.set(None);
    }

    pub fn clear_logs(&self) {
        self.logs.set(Rc::new(Vec::new()));
    }

    fn push_log(&self, action: impl Into<String>, ok: bool, message: impl Into<String>) {
        let entry = ZhifangLogEntry {
            timestamp: now_hms(),
            action: action.into(),
            ok,
            message: message.into(),
        };
        if ok {
            self.retained_error.set(None);
        } else {
            self.retained_error.set(Some(Rc::new(entry.clone())));
        }
        let mut next = (*self.logs.get_untracked()).clone();
        next.insert(0, entry);
        if next.len() > MAX_BENCH_LOGS {
            next.truncate(MAX_BENCH_LOGS);
        }
        self.logs.set(Rc::new(next));
    }

    fn apply_snapshot_value(&self, val: Value, log_action: Option<&str>) {
        if let Ok(snap) = serde_json::from_value::<ZhifangStatusSnapshot>(val) {
            if let Some(act) = log_action {
                let msg = snap
                    .last_action
                    .clone()
                    .unwrap_or_else(|| format!("{act}已执行"));
                self.push_log(act, true, msg);
            }
            if let Some(ref fb) = snap.feedback {
                let locked =
                    fb.cylinder_commanded_lock || fb.cylinder_state == ZhifangCylinderState::Locked;
                self.desired_cylinder_lock.set(locked);
            } else if !snap.connected {
                self.desired_cylinder_lock.set(false);
            }
            if self.target_unit.get_untracked() != snap.selected_mode {
                self.target_unit.set(snap.selected_mode);
            }
            self.status.set(Rc::new(snap));
        }
    }

    pub fn sync_status_blocking(&self, ctx: &StudioCtx) {
        if let Ok(val) = ctx.orch.call("rtlink", "bench.zhifang_status", json!({})) {
            self.apply_snapshot_value(val, None);
        }
    }

    pub fn run_action_blocking(
        &self,
        ctx: &StudioCtx,
        method: &str,
        params: Value,
        action_label: &str,
    ) -> Result<Value, String> {
        if method == "bench.zhifang_select_mode"
            && let Some(m) = params["mode"].as_str()
        {
            self.switch_target_unit(ZhifangControlMode::parse(m));
        }
        match ctx.orch.call("rtlink", method, params) {
            Ok(val) => {
                if method == "bench.zhifang_scan_symbols" {
                    let total = val["totalExported"].as_u64().unwrap_or(0) as usize;
                    let list: Vec<AdsSymbolInfo> =
                        serde_json::from_value(val["symbols"].clone()).unwrap_or_default();
                    self.total_exported_symbols.set(total);
                    self.scanned_symbols.set(Rc::new(list));
                    self.push_log(action_label, true, format!("已扫描 {total} 个符号"));
                } else {
                    self.apply_snapshot_value(val.clone(), Some(action_label));
                }
                Ok(val)
            }
            Err(err) => {
                self.push_log(action_label, false, err.clone());
                ctx.push_keyed_toast(BENCH_TOAST_KEY, "warning", action_label, err.clone());
                self.sync_status_blocking(ctx);
                Err(err)
            }
        }
    }

    fn spawn_orch_step(
        &self,
        ctx: &StudioCtx,
        action_label: &'static str,
        allow_preempt: bool,
        work: impl FnOnce(&CliOrchestrator) -> Result<Value, String> + Send + 'static,
    ) {
        if !allow_preempt && self.busy_op.get_untracked().is_some() {
            return;
        }
        self.busy_op.set(Some(action_label.to_owned()));
        let st = *self;
        let orch = Arc::clone(&ctx.orch);
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || {
                let primary = work(&orch);
                let fallback = if primary.is_err() {
                    orch.call("rtlink", "bench.zhifang_status", json!({})).ok()
                } else {
                    None
                };
                (primary, fallback)
            })
            .await;
            st.busy_op.set(None);
            match res {
                Ok((Ok(val), _)) => {
                    st.show_addr.set(false);
                    st.apply_snapshot_value(val, Some(action_label));
                }
                Ok((Err(err), fallback)) => {
                    if let Some(fb) = fallback {
                        st.apply_snapshot_value(fb, None);
                    }
                    st.push_log(action_label, false, err.clone());
                    c.push_keyed_toast(BENCH_TOAST_KEY, "warning", action_label, err);
                }
                Err(join_err) => {
                    let msg = format!("后台任务异常: {join_err}");
                    st.push_log(action_label, false, msg.clone());
                    c.push_keyed_toast(BENCH_TOAST_KEY, "danger", action_label, msg);
                }
            }
        });
    }

    pub fn invoke_async(
        &self,
        ctx: &StudioCtx,
        method: &'static str,
        params: Value,
        action_label: &'static str,
        allow_preempt: bool,
    ) {
        self.spawn_orch_step(ctx, action_label, allow_preempt, move |orch| {
            orch.call("rtlink", method, params)
        });
    }

    pub fn connect_smart_async(&self, ctx: &StudioCtx) {
        self.show_addr.set(false);
        let cfg = self.status.get_untracked().config.clone();
        self.spawn_orch_step(ctx, "连接台架", false, move |orch| {
            let mut snap = orch.call(
                "rtlink",
                "bench.zhifang_connect",
                json!({
                    "netId": cfg.net_id,
                    "adsPort": cfg.ads_port,
                    "timeoutMs": cfg.timeout_ms,
                }),
            )?;
            if let Ok(claimed) = orch.call("rtlink", "bench.zhifang_claim", json!({})) {
                snap = claimed;
            }
            Ok(snap)
        });
    }

    pub fn disconnect_smart_async(&self, ctx: &StudioCtx) {
        self.clear_target_draft();
        self.spawn_orch_step(ctx, "断开台架", true, move |orch| {
            orch.call("rtlink", "bench.zhifang_disconnect", json!({}))
        });
    }

    pub fn enable_load_smart_async(&self, ctx: &StudioCtx) {
        let desired_mode = self.target_unit.get_untracked();
        self.spawn_orch_step(ctx, "负载使能", false, move |orch| {
            let mut snap = orch.call("rtlink", "bench.zhifang_poll", json!({}))?;
            ensure_claimed_orch(orch, &mut snap)?;
            let _ = orch.call(
                "rtlink",
                "bench.zhifang_select_mode",
                json!({"mode": desired_mode}),
            );
            orch.call("rtlink", "bench.zhifang_enable_load", json!({}))
        });
    }

    pub fn stop_load_smart_async(&self, ctx: &StudioCtx) {
        self.clear_target_draft();
        self.spawn_orch_step(ctx, "负载失能", true, move |orch| {
            orch.call("rtlink", "bench.zhifang_stop_load", json!({}))
        });
    }

    pub fn select_mode_smart_async(&self, ctx: &StudioCtx, mode: ZhifangControlMode) {
        if self.target_unit.get_untracked() == mode {
            return;
        }
        self.switch_target_unit(mode);
        if !self.status.get_untracked().connected {
            let mut next = (*self.status.get_untracked()).clone();
            next.selected_mode = mode;
            self.status.set(Rc::new(next));
            return;
        }
        self.spawn_orch_step(ctx, "切换模式", false, move |orch| {
            let mut snap = orch.call("rtlink", "bench.zhifang_poll", json!({}))?;
            ensure_stopped_orch(orch, &mut snap)?;
            ensure_claimed_orch(orch, &mut snap)?;
            orch.call("rtlink", "bench.zhifang_select_mode", json!({"mode": mode}))
        });
    }

    pub fn set_cylinder_smart_async(&self, ctx: &StudioCtx, lock: bool) {
        if !self.status.get_untracked().connected {
            return;
        }
        self.desired_cylinder_lock.set(lock);
        let label = if lock { "气缸锁死" } else { "气缸松开" };
        self.spawn_orch_step(ctx, label, false, move |orch| {
            let mut snap = orch.call("rtlink", "bench.zhifang_poll", json!({}))?;
            ensure_stopped_orch(orch, &mut snap)?;
            if lock {
                ensure_claimed_orch(orch, &mut snap)?;
            } else {
                let _ = ensure_claimed_orch(orch, &mut snap);
            }
            orch.call("rtlink", "bench.zhifang_cylinder", json!({"lock": lock}))
        });
    }

    pub fn submit_target_smart_async(&self, ctx: &StudioCtx) {
        let mode = self.target_unit.get_untracked();
        let val = self.target_value.get_untracked();
        if !val.is_finite() {
            ctx.push_keyed_toast(BENCH_TOAST_KEY, "warning", "输入的数值无效", "");
            return;
        }
        self.spawn_orch_step(ctx, "下发目标", false, move |orch| {
            let mut snap = orch.call("rtlink", "bench.zhifang_poll", json!({}))?;
            ensure_claimed_orch(orch, &mut snap)?;
            orch.call(
                "rtlink",
                "bench.zhifang_set_target",
                json!({
                    "mode": mode,
                    "value": val,
                }),
            )
        });
    }

    pub fn update_config_async(&self, ctx: &StudioCtx, patch: Value) {
        let mut optimistic = (*self.status.get_untracked()).clone();
        optimistic.config.apply_patch(&patch);
        self.status.set(Rc::new(optimistic));
        let st = *self;
        let orch = Arc::clone(&ctx.orch);
        ctx.spawn_task(async move {
            if let Ok(Ok(val)) =
                blocking(move || orch.call("rtlink", "bench.zhifang_configure", patch)).await
            {
                st.apply_snapshot_value(val, None);
            }
        });
    }

    pub fn poll_tick(&self, ctx: &StudioCtx) {
        if !self.auto_poll.get_untracked()
            || self.poll_inflight.get_untracked()
            || self.busy_op.get_untracked().is_some()
            || !self.status.get_untracked().connected
        {
            return;
        }
        self.poll_inflight.set(true);
        let st = *self;
        let orch = Arc::clone(&ctx.orch);
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let res = blocking(move || orch.call("rtlink", "bench.zhifang_poll", json!({}))).await;
            st.poll_inflight.set(false);
            match res {
                Ok(Ok(val)) => st.apply_snapshot_value(val, None),
                Ok(Err(err)) => {
                    let same = st
                        .retained_error
                        .get_untracked()
                        .is_some_and(|prev| prev.message == err);
                    if !same {
                        st.push_log("台架轮询", false, err.clone());
                        c.push_keyed_toast(BENCH_TOAST_KEY, "warning", "台架通信异常", err);
                    }
                }
                Err(_) => {}
            }
        });
    }

    pub fn snapshot_json(&self) -> Value {
        let st = self.status.get_untracked();
        json!({
            "autoPoll": self.auto_poll.get_untracked(),
            "busyOp": self.busy_op.get_untracked(),
            "targetUnit": self.target_unit.get_untracked(),
            "targetValue": self.target_value.get_untracked(),
            "targetInput": self.target_input.get_untracked(),
            "retainedError": self.retained_error.get_untracked().as_deref(),
            "logCount": self.logs.get_untracked().len(),
            "logs": &*self.logs.get_untracked(),
            "scannedSymbolCount": self.scanned_symbols.get_untracked().len(),
            "totalExportedSymbols": self.total_exported_symbols.get_untracked(),
            "plc": &*st,
        })
    }
}

pub(super) fn start_poller(ctx: &StudioCtx, bench: ZhifangBenchState) {
    if ctx.headless {
        return;
    }
    let c = ctx.clone();
    set_interval(Duration::from_millis(240), move || {
        bench.poll_tick(&c);
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct AnimatedBtnPalette {
    bg: AdaptiveColor,
    fg: AdaptiveColor,
    border: AdaptiveColor,
    hover_bg: AdaptiveColor,
    hover_border: AdaptiveColor,
}

fn palette_for_tone(tone: BtnTone) -> AnimatedBtnPalette {
    match tone {
        BtnTone::Primary => AnimatedBtnPalette {
            bg: pal::primary(),
            fg: pal::primary_fg(),
            border: pal::primary_border(),
            hover_bg: pal::primary_hover(),
            hover_border: pal::primary(),
        },
        BtnTone::Danger => AnimatedBtnPalette {
            bg: pal::DANGER_SOFT,
            fg: pal::DANGER,
            border: pal::DANGER_BORDER,
            hover_bg: pal::DANGER_HOVER_BG,
            hover_border: pal::DANGER,
        },
        BtnTone::Subtle => AnimatedBtnPalette {
            bg: pal::brand_soft(),
            fg: pal::brand_ink(),
            border: pal::brand_border(),
            hover_bg: pal::HOVER_SURFACE,
            hover_border: pal::brand_ink(),
        },
        BtnTone::Outline | BtnTone::Ghost => AnimatedBtnPalette {
            bg: pal::RAISED_BG,
            fg: pal::TEXT_PRIMARY,
            border: pal::control_border(),
            hover_bg: pal::HOVER_SURFACE,
            hover_border: pal::brand_border(),
        },
    }
}

fn animated_toggle_btn(
    state_memo: Memo<(&'static str, &'static str, BtnTone, bool)>,
    flex_fill: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let spin = !nsh_core::element::reduce_motion();
    let content_memo = computed(move || {
        let (lbl, ico, tone, _) = state_memo.get();
        (lbl, ico, tone)
    });

    button()
        .disabled(move || state_memo.get().3)
        .app_class("group shadow-2xs transition-all duration-200 ease-out active:scale-[0.96]")
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .when(flex_fill, |s| s.flex_1().min_w(px(0.0)))
        .when(!flex_fill, |s| s.flex_shrink_0())
        .h(px(32.0))
        .px_3()
        .rounded(px(8.0))
        .cursor(Cursor::Pointer)
        .opacity(move || {
            if state_memo.get().3 {
                0.45_f32
            } else {
                1.0_f32
            }
        })
        .bg(move || palette_for_tone(state_memo.get().2).bg)
        .border_1()
        .border_color(move || palette_for_tone(state_memo.get().2).border)
        .hover(move |h| {
            h.bg(move || {
                let (_, _, tone, dis) = state_memo.get();
                let p = palette_for_tone(tone);
                if dis { p.bg } else { p.hover_bg }
            })
            .border_color(move || {
                let (_, _, tone, dis) = state_memo.get();
                let p = palette_for_tone(tone);
                if dis { p.border } else { p.hover_border }
            })
        })
        .on_press(move || {
            if !state_memo.get_untracked().3 {
                on_click();
            }
        })
        .child(dynamic(move || {
            let (lbl, ico, tone) = content_memo.get();
            let fg = palette_for_tone(tone).fg;
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_1p5()
                .child(
                    icon_svg(ico, 14.0)
                        .when(ico == "loader-circle" && spin, |s| s.animate_spin())
                        .flex_shrink_0()
                        .text_color(fg),
                )
                .child(
                    text(lbl)
                        .text_sm()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg),
                )
                .into_element()
        }))
        .into_element()
}

fn readout_tile_reactive(
    ctx: &StudioCtx,
    label: &'static str,
    channel_id: &'static str,
    drag_label: &'static str,
    ch_col: AdaptiveColor,
    value_memo: Memo<String>,
    unit: &'static str,
) -> AnyElement {
    let active_channels = ctx.active_scope_channels;
    let scope_active = computed(move || active_channels.get().iter().any(|c| c == channel_id));
    let c_drag = ctx.clone();
    let c_press = ctx.clone();

    let card = view()
        .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .p_2p5()
        .gap_1p5()
        .rounded_lg()
        .bg(pal::card_bg())
        .border(px(1.5))
        .border_color(move || {
            if scope_active.get() {
                ch_col.opacity(0.85)
            } else {
                pal::BORDER
            }
        })
        .hover(move |h| h.border_color(ch_col).bg(pal::CARD_HOVER_BG))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .min_w(px(0.0))
                .child(
                    view()
                        .relative()
                        .size(px(7.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(dynamic(move || {
                            let vis = scope_active.get();
                            view()
                                .relative()
                                .size(px(if vis { 7.0 } else { 5.5 }))
                                .when(vis, |d| {
                                    d.child(
                                        view()
                                            .pointer_events(PointerEvents::None)
                                            .absolute()
                                            .inset(px(-2.0))
                                            .rounded_full()
                                            .bg(ch_col.opacity(0.26)),
                                    )
                                })
                                .child(
                                    view()
                                        .size(px(if vis { 7.0 } else { 5.5 }))
                                        .rounded_full()
                                        .bg(ch_col)
                                        .opacity(if vis { 1.0 } else { 0.55 }),
                                )
                        })),
                )
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_baseline()
                .gap_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .child(
                    text(move || value_memo.get())
                        .app_class("tabular-nums transition-colors duration-150 ease-out")
                        .font_family(pal::FONT_MONO)
                        .text_size(px(19.0))
                        .font_weight(FontWeight::BOLD)
                        .whitespace_nowrap()
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(unit)
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .text_color(pal::TEXT_MUTED),
                ),
        );

    c_drag
        .pdo_drag
        .source(card, &c_drag, channel_id.to_owned(), drag_label.to_owned())
        .cursor(Cursor::Pointer)
        .on_press(move || {
            c_press.toggle_pdo_channel_in_active_scope(channel_id);
        })
        .into_element()
}

pub(super) fn render_zhifang_dock_panel(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let bench = state.zhifang_bench;
    let c_top = ctx.clone();
    let c_read = ctx.clone();
    let c_cmd = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_3()
        .child(render_top_bar(&c_top, bench))
        .child(render_readouts(&c_read, bench))
        .child(render_control_card(&c_cmd, bench))
        .into_element()
}

fn render_top_bar(ctx: &StudioCtx, bench: ZhifangBenchState) -> AnyElement {
    let badge_memo = computed(move || {
        let st = bench.status.get();
        let fb = st.feedback.as_ref();
        let load_running = fb.is_some_and(|f| f.load_running);
        let has_fault =
            fb.is_some_and(|f| f.axis_fault != 0 || f.system_fault != 0 || f.command_error);
        if !st.connected {
            ("未连接", "neutral")
        } else if has_fault {
            ("故障", "danger")
        } else if load_running {
            ("运行中", "info")
        } else {
            ("已就绪", "success")
        }
    });

    let fault_memo = computed(move || {
        let st = bench.status.get();
        let busy = bench.busy_op.get().is_some();
        let fb = st.feedback.as_ref();
        let has_fault =
            fb.is_some_and(|f| f.axis_fault != 0 || f.system_fault != 0 || f.command_error);
        let load_running = fb.is_some_and(|f| f.load_running);
        (st.connected && has_fault, busy || load_running)
    });

    let connected_memo = computed(move || bench.status.get().connected);

    let conn_btn_memo = computed(move || {
        let connected = bench.status.get().connected;
        let busy = bench.busy_op.get();
        match (connected, busy.as_deref()) {
            (_, Some("连接台架")) => ("连接中...", "loader-circle", BtnTone::Primary, true),
            (_, Some("断开台架")) => ("断开中...", "loader-circle", BtnTone::Outline, true),
            (true, Some(_)) => ("断开", "unlink", BtnTone::Outline, true),
            (true, None) => ("断开", "unlink", BtnTone::Outline, false),
            (false, Some(_)) => ("连接台架", "link", BtnTone::Primary, true),
            (false, None) => ("连接台架", "link", BtnTone::Primary, false),
        }
    });

    let load_btn_memo = computed(move || {
        let st = bench.status.get();
        let busy = bench.busy_op.get();
        let fb = st.feedback.as_ref();
        let load_running = fb.is_some_and(|f| f.load_running);
        let has_fault =
            fb.is_some_and(|f| f.axis_fault != 0 || f.system_fault != 0 || f.command_error);
        let cyl_locked = fb.is_some_and(|f| {
            f.cylinder_commanded_lock || f.cylinder_state == ZhifangCylinderState::Locked
        });
        match (load_running, busy.as_deref()) {
            (_, Some("负载使能")) => ("使能中...", "loader-circle", BtnTone::Primary, true),
            (_, Some("负载失能")) => ("失能中...", "loader-circle", BtnTone::Danger, true),
            (true, _) => ("负载失能", "power-off", BtnTone::Danger, !st.connected),
            (false, _) => (
                "负载使能",
                "power-off",
                BtnTone::Primary,
                !st.connected || busy.is_some() || cyl_locked || has_fault,
            ),
        }
    });

    let addr_open_memo = computed(move || !connected_memo.get() && bench.show_addr.get());

    let c_conn = ctx.clone();
    let c_en = ctx.clone();
    let c_rst = ctx.clone();
    let c_addr = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .rounded_lg()
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(26.0))
                .child(dynamic(move || {
                    let (lbl, tone) = badge_memo.get();
                    status_badge(lbl, tone)
                }))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(px(26.0))
                        .gap_1p5()
                        .child(dynamic(move || {
                            let (show_rst, dis_rst) = fault_memo.get();
                            if !show_rst {
                                return view().into_element();
                            }
                            let c_r = c_rst.clone();
                            action_btn(
                                "复位",
                                Some("rotate-ccw"),
                                BtnTone::Outline,
                                dis_rst,
                                move || {
                                    bench.invoke_async(
                                        &c_r,
                                        "bench.zhifang_reset_alarm",
                                        json!({}),
                                        "故障复位",
                                        false,
                                    );
                                },
                            )
                        }))
                        .child(dynamic(move || {
                            let connected = connected_memo.get();
                            let active = !connected && bench.show_addr.get();
                            view()
                                .app_class("transition-transform duration-200 ease-out")
                                .rotate(if active { deg(60.0) } else { deg(0.0) })
                                .child(compact_icon_btn_stateful(
                                    "settings",
                                    "台架地址",
                                    active,
                                    connected,
                                    move || {
                                        if !bench.status.get_untracked().connected {
                                            bench.show_addr.set(!active);
                                        }
                                    },
                                ))
                                .into_element()
                        })),
                ),
        )
        .child(dynamic(move || {
            if !addr_open_memo.get() {
                return view().into_element();
            }
            let cfg = bench.status.get_untracked().config.clone();
            let c_ip = c_addr.clone();
            let c_port = c_addr.clone();
            view()
                .app_class(
                    "transition-all ease-spring-[520,36] starting:opacity-0 starting:-translate-y-1 starting:scale-[0.98]",
                )
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .child(
                    view().flex_1().child(
                        text_input_box(&cfg.net_id, "192.168.2.100.1.1", false, move |s| {
                            bench.update_config_async(&c_ip, json!({"netId": s}));
                            state_sync_net_id(&c_ip, &s);
                        })
                        .font_family(pal::FONT_MONO),
                    ),
                )
                .child(view().w(px(88.0)).child(num_input_box(
                    Some(f64::from(cfg.ads_port)),
                    "",
                    Some(1.0),
                    false,
                    Some(65535.0),
                    false,
                    move |v| {
                        let port = v.round() as u16;
                        bench.update_config_async(&c_port, json!({"adsPort": port}));
                        state_sync_port(&c_port, port);
                    },
                )))
                .into_element()
        }))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .child(animated_toggle_btn(conn_btn_memo, true, move || {
                    if bench.status.get_untracked().connected {
                        bench.disconnect_smart_async(&c_conn);
                    } else {
                        bench.connect_smart_async(&c_conn);
                    }
                }))
                .child(animated_toggle_btn(load_btn_memo, true, move || {
                    let load_running = bench
                        .status
                        .get_untracked()
                        .feedback
                        .as_ref()
                        .is_some_and(|f| f.load_running);
                    if load_running {
                        bench.stop_load_smart_async(&c_en);
                    } else {
                        bench.enable_load_smart_async(&c_en);
                    }
                })),
        )
        .into_element()
}

fn state_sync_net_id(ctx: &StudioCtx, net_id: &str) {
    let trimmed = net_id.trim();
    if trimmed.is_empty() {
        return;
    }
    let hw = HardwareTestState::get(ctx);
    hw.update_bench_rig(|r| r.ads_net_id = trimmed.to_owned());
}

fn state_sync_port(ctx: &StudioCtx, port: u16) {
    let hw = HardwareTestState::get(ctx);
    hw.update_bench_rig(|r| r.ads_port = port.max(1));
}

fn render_readouts(ctx: &StudioCtx, bench: ZhifangBenchState) -> AnyElement {
    let pos_memo = computed(move || {
        let st = bench.status.get();
        if !st.connected || !st.position_read_available {
            return "-".into();
        }
        st.feedback
            .as_ref()
            .and_then(|f| f.position_deg)
            .map(|p| format!("{p:.1}"))
            .unwrap_or_else(|| "-".into())
    });
    let spd_memo = computed(move || {
        let st = bench.status.get();
        match (st.connected, st.feedback.as_ref()) {
            (true, Some(f)) => format!("{:.1}", f.speed_rpm),
            _ => "-".into(),
        }
    });
    let trq_memo = computed(move || {
        let st = bench.status.get();
        match (st.connected, st.feedback.as_ref()) {
            (true, Some(f)) => format!("{:.2}", f.torque_nm),
            _ => "-".into(),
        }
    });

    view()
        .flex()
        .flex_row()
        .w_full()
        .gap_2()
        .child(readout_tile_reactive(
            ctx,
            "位置",
            "zhifang_position_deg",
            "台架位置",
            AdaptiveColor::rgb(0x0284c7, 0x38bdf8),
            pos_memo,
            "°",
        ))
        .child(readout_tile_reactive(
            ctx,
            "速度",
            "zhifang_speed_rpm",
            "台架速度",
            AdaptiveColor::rgb(0x059669, 0x34d399),
            spd_memo,
            "rpm",
        ))
        .child(readout_tile_reactive(
            ctx,
            "力矩",
            "zhifang_torque_nm",
            "台架力矩",
            AdaptiveColor::rgb(0xd97706, 0xfbbf24),
            trq_memo,
            "N·m",
        ))
        .into_element()
}

fn render_cylinder_switcher(ctx: &StudioCtx, bench: ZhifangBenchState) -> AnyElement {
    let cyl_disabled =
        computed(move || !bench.status.get().connected || bench.busy_op.get().is_some());
    let is_locked = computed(move || bench.desired_cylinder_lock.get());
    let c_unlock = ctx.clone();
    let c_lock = ctx.clone();

    tabs()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .flex_1()
        .h(px(32.0))
        .p(px(3.0))
        .gap(px(2.0))
        .rounded(px(8.0))
        .bg(pal::tab_track())
        .opacity(move || if cyl_disabled.get() { 0.5_f32 } else { 1.0_f32 })
        .indicator_class(crate::ui::theme::TAB_PILL_INDICATOR_CLASS)
        .indicator_style(move |s| {
            s.rounded(px(6.0))
                .border_1()
                .bg(move || {
                    if is_locked.get() {
                        pal::DANGER_SOFT
                    } else {
                        pal::brand_soft()
                    }
                })
                .border_color(move || {
                    if is_locked.get() {
                        pal::DANGER_BORDER
                    } else {
                        pal::brand_border()
                    }
                })
        })
        .child(
            tab()
                .relative()
                .selected(move || !is_locked.get())
                .disabled(move || cyl_disabled.get())
                .app_class(crate::ui::theme::TAB_ITEM_CLASS)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .flex_1()
                .h_full()
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .hover(move |h| {
                    h.bg(move || {
                        if !is_locked.get() || cyl_disabled.get() {
                            pal::HOVER_CLEAR
                        } else {
                            pal::HOVER_WHISPER
                        }
                    })
                })
                .on_press(move || {
                    if !cyl_disabled.get_untracked() {
                        bench.set_cylinder_smart_async(&c_unlock, false);
                    }
                })
                .child(
                    text("松开")
                        .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if !is_locked.get() {
                                pal::brand_ink()
                            } else {
                                pal::TEXT_SECONDARY
                            }
                        }),
                ),
        )
        .child(
            tab()
                .relative()
                .selected(move || is_locked.get())
                .disabled(move || cyl_disabled.get())
                .app_class(crate::ui::theme::TAB_ITEM_CLASS)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .flex_1()
                .h_full()
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .hover(move |h| {
                    h.bg(move || {
                        if is_locked.get() || cyl_disabled.get() {
                            pal::HOVER_CLEAR
                        } else {
                            pal::HOVER_WHISPER
                        }
                    })
                })
                .on_press(move || {
                    if !cyl_disabled.get_untracked() {
                        bench.set_cylinder_smart_async(&c_lock, true);
                    }
                })
                .child(
                    text("锁死")
                        .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if is_locked.get() {
                                pal::DANGER
                            } else {
                                pal::TEXT_SECONDARY
                            }
                        }),
                ),
        )
        .into_element()
}

fn render_control_card(ctx: &StudioCtx, bench: ZhifangBenchState) -> AnyElement {
    let slider_cfg_memo = computed(move || {
        let st = bench.status.get();
        let mode = bench.target_unit.get();
        let (cap, default_span, unit) = match mode {
            ZhifangControlMode::Position => {
                let c = st.config.max_position_deg.max(1.0);
                (c, 180.0_f64.min(c), "deg")
            }
            ZhifangControlMode::Speed => {
                let c = st.config.max_speed_rpm.max(1.0);
                (c, 300.0_f64.min(c), "rpm")
            }
            ZhifangControlMode::Torque => {
                let c = st.config.max_torque_nm.max(0.1);
                (c, 20.0_f64.min(c), "N·m")
            }
        };
        (st.connected, mode, cap, default_span, unit)
    });
    let send_btn_memo = computed(move || {
        let st = bench.status.get();
        let busy = bench.busy_op.get();
        let fb = st.feedback.as_ref();
        let load_running = fb.is_some_and(|f| f.load_running);
        let cyl_locked = fb.is_some_and(|f| {
            f.cylinder_commanded_lock || f.cylinder_state == ZhifangCylinderState::Locked
        });
        let sending = busy.as_deref() == Some("下发目标");
        (
            if sending { "执行中" } else { "执行" },
            if sending { "loader-circle" } else { "play" },
            BtnTone::Primary,
            !st.connected || busy.is_some() || !load_running || cyl_locked,
        )
    });
    let zero_btn_memo = computed(move || {
        let connected = bench.status.get().connected;
        let busy = bench.busy_op.get().is_some();
        ("归零", "rotate-ccw", BtnTone::Outline, !connected || busy)
    });

    let c_mode = ctx.clone();
    let c_send = ctx.clone();
    let c_zero = ctx.clone();
    let c_cyl = ctx.clone();
    let current_mode = move || match bench.target_unit.get() {
        ZhifangControlMode::Position => "position".to_owned(),
        ZhifangControlMode::Speed => "speed".to_owned(),
        ZhifangControlMode::Torque => "torque".to_owned(),
    };

    view()
        .flex()
        .flex_col()
        .w_full()
        .p_3p5()
        .gap_3()
        .rounded_lg()
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::BORDER)
        .child(choice_bar_reactive(
            current_mode,
            &[("position", "位置"), ("speed", "速度"), ("torque", "力矩")],
            false,
            true,
            move |v| bench.select_mode_smart_async(&c_mode, ZhifangControlMode::parse(&v)),
        ))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .child(view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                    let (connected, _mode, cap, default_span, unit) = slider_cfg_memo.get();
                    value_slider_box_opts(
                        bench.target_value,
                        bench.target_interacting,
                        computed(move || default_span),
                        Some(-cap),
                        Some(cap),
                        Some(default_span),
                        32.0,
                        !connected,
                        computed(move || unit.to_owned()),
                        move |v| {
                            bench.set_target_value(v.clamp(-cap, cap));
                        },
                    )
                })))
                .child(animated_toggle_btn(send_btn_memo, false, move || {
                    bench.submit_target_smart_async(&c_send);
                }))
                .child(animated_toggle_btn(zero_btn_memo, false, move || {
                    bench.clear_target_draft();
                    bench.invoke_async(
                        &c_zero,
                        "bench.zhifang_zero_target",
                        json!({}),
                        "目标归零",
                        true,
                    );
                })),
        )
        .child(view().w_full().h(px(1.0)).bg(pal::BORDER))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_3()
                .child(
                    text("气缸")
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(render_cylinder_switcher(&c_cyl, bench)),
        )
        .into_element()
}
