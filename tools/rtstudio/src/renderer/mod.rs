mod actions;
mod catalog;
mod device;
mod dock;
mod fields;
mod gravity;
mod indicators;
mod layout;
mod logs;
mod midi;
mod motion;
mod navigation;
mod parameters;
mod pdo;
mod preview;
mod scope;
mod sdo;
mod statistics;
mod tables;
mod timing;
mod workflows;
mod workspace;

use actions::*;
use catalog::*;
use dock::*;
use fields::*;
use gravity::*;
use indicators::*;
use layout::*;
use logs::*;
use midi::*;
use motion::*;
use navigation::*;
use parameters::*;
use pdo::*;
use preview::*;
use scope::*;
use sdo::render_sdo_table_block;
pub(crate) use sdo::visible_sdo_entry;
use statistics::*;
use tables::*;
use timing::*;
use workflows::*;
use workspace::*;

use crate::{
    canvas_plot::{
        MIDI_PIANO_KEY_W, PwmTimingLabels, PwmTimingViewport, WavePreviewCurve,
        paint_midi_piano_roll_canvas, paint_multi_waveform_preview_canvas,
        paint_pdo_sparkline_canvas, paint_pwm_timing_canvas, paint_waveform_preview_canvas,
        pdo_tile_tinted_rgb, pwm_timing_plot_x_bounds,
    },
    data_bind::{DataContext, value_to_plain_str},
    format::{format_enum_or_value, format_range_bounds, format_smart_num},
    state::{ScopeSampleBuffer, StudioCtx, persist_dock_layouts},
    theme::{animated_tab_icon, dark, icon_svg, pal},
    widgets::{
        BtnTone, CommandSearchEntry, PageTocRegistry, action_btn, action_btn_flex,
        choice_bar_reactive, command_search_box, compact_btn, compact_icon_btn, dropdown_select,
        enable_select, field_cell, kpi_tile, multi_chip_selector, multi_chip_selector_reactive,
        num_input_box, render_page_toc_rail, render_proportion_bar, section_card,
        section_card_stateful, status_badge, tabs_bar_reactive, text_input_box,
        underline_tabs_bar_reactive, value_slider_box_opts, value_slider_box_with_bounds,
        value_slider_box_with_default_max,
    },
};
use nsh_base::{
    CommandEntry, CommandGroup, CommandItem, PopoverEvent, button, command,
    dock::{
        DockAreaApi, DockAreaLayout, DockDropIndicator, DockPanel, DockPanelOptions, DockPlacement,
        DockTab, dock_area,
    },
    popover, tab, tabs,
};
use nsh_core::{
    ContextMenuEvent,
    element::{ClaimRequest, ResponderEvent, TouchClaim, canvas, scroll},
    geometry::Axis,
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

fn parse_btn_tone(s: Option<&str>) -> BtnTone {
    match s.unwrap_or("outline") {
        "primary" => BtnTone::Primary,
        "danger" => BtnTone::Danger,
        "subtle" => BtnTone::Subtle,
        "ghost" => BtnTone::Ghost,
        _ => BtnTone::Outline,
    }
}

fn with_tracked_data<R>(
    ctx: &StudioCtx,
    track_fast_link: bool,
    track_scope: bool,
    f: impl FnOnce(&DataContext<'_>) -> R,
) -> R {
    let wb = ctx.workbench.get();
    let code = ctx.code_state.get();
    let lf = ctx.link_full.get();
    let lfast = if track_fast_link {
        ctx.link_fast.get()
    } else {
        ctx.link_fast.get_untracked()
    };
    let sc = if track_scope {
        ctx.scope_frame.get()
    } else {
        ctx.scope_frame.get_untracked()
    };
    let ui = ctx.ui_state.get();
    let dc = DataContext {
        code: &code,
        link_full: &lf,
        link_fast: &lfast,
        scope: &sc,
        ui: &ui,
        aliases: &wb["aliases"],
    };
    f(&dc)
}

fn path_needs_fast_link(path: &str) -> bool {
    path.starts_with("$link/connected")
        || path.starts_with("$link/enabled")
        || path.starts_with("$link/actualSampleHz")
        || path.starts_with("$link/transport")
        || path.starts_with("$link/statusSummary")
        || path.starts_with("$link/diagnostics")
        || path.starts_with("$link/txpdoValues")
        || path.starts_with("$link/rxpdoActualValues")
        || path.starts_with("$link/hostCommandValues")
        || path.starts_with("$link/rxpdoValues")
        || path.starts_with("$link/effectiveMode")
        || path.starts_with("$link/modeHasVelFf")
        || path.starts_with("$link/modeHasTrqFf")
        || path.starts_with("$link/waveforms")
        || path.starts_with("$link/gravity")
        || path.starts_with("$link/midi")
        || path.starts_with("$link/workflows")
        || path.starts_with("$link/logs")
}

pub fn render_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    match ws_spec["kind"].as_str().unwrap_or("sidebar_pages") {
        "dock_area" => render_dock_workspace(ctx, ws_spec),
        _ => render_sidebar_pages_workspace(ctx, ws_spec),
    }
}

pub fn render_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    if !block["when"].is_null() {
        let cond = block["when"].clone();
        let mut stripped = block.clone();
        if let Some(obj) = stripped.as_object_mut() {
            obj.remove("when");
        }
        let needs_fast = cond["path"].as_str().is_some_and(path_needs_fast_link);
        let c_vis = ctx.clone();
        let is_visible = computed(move || {
            with_tracked_data(&c_vis, needs_fast, false, |dc| dc.eval_when(&cond))
        });
        let c = ctx.clone();
        let saved_toc = use_context::<PageTocRegistry>();
        return dynamic(move || {
            if is_visible.get() {
                if let Some(ref t) = saved_toc {
                    provide_context(t.clone());
                }
                render_block_unconditional(&c, &stripped)
            } else {
                view().into_element()
            }
        })
        .into_element();
    }
    render_block_unconditional(ctx, block)
}

fn render_block_unconditional(ctx: &StudioCtx, block: &Value) -> AnyElement {
    match block["kind"].as_str().unwrap_or("stack") {
        "card" => render_card_block(ctx, block),
        "grid" => render_grid_block(ctx, block),
        "row" => render_row_block(ctx, block),
        "stack" => render_stack_block(ctx, block),
        "kpi_grid" => render_kpi_grid_block(ctx, block),
        "env_checks_grid" => render_env_checks_grid_block(ctx, block),
        "segmented_tabs" => render_segmented_tabs_block(ctx, block),
        "field" => render_field_block(ctx, block),
        "param_table" => render_param_table_block(ctx, block),
        "dynamic_fields" => render_dynamic_fields_block(ctx, block),
        "dynamic_cards" => render_dynamic_cards_block(ctx, block),
        "catalog_module" => render_catalog_module_block(ctx, block),
        "nav_matrix" => render_nav_matrix_block(ctx, block),
        "validation_list" => render_validation_list_block(ctx, block),
        "proportion_bar" => render_proportion_bar_block(ctx, block),
        "status_banner" => render_status_banner_block(ctx, block),
        "action_row" => render_action_row_block(ctx, block),
        "device_status" => device::render_device_status(ctx),
        "status_control_box" => render_status_control_box_block(ctx, block),
        "data_table" => render_data_table_block(ctx, block),
        "searchable_table" => render_searchable_table_block(ctx, block),
        "pdo_table" => render_pdo_table_block(ctx, block),
        "sdo_table" => render_sdo_table_block(ctx, block),
        "workflow_list" => render_workflow_list_block(ctx, block),
        "log_table" => render_log_table_block(ctx, block),
        "stats_table" => render_stats_table_block(ctx, block),
        "waveform_preview" => render_waveform_preview_block(ctx, block),
        "motion_command_panel" => render_motion_command_panel_block(ctx),
        "gravity_panel" => render_gravity_panel_block(ctx),
        "midi_panel" => render_midi_panel_block(ctx),
        "pwm_timing_diagram" => render_pwm_timing_diagram_block(ctx, block),
        "oscilloscope" => {
            render_oscilloscope_block(ctx, block["panelId"].as_str().unwrap_or("op::scope"))
        }
        _ => view().into_element(),
    }
}

fn make_synced_slider(
    init_v: f64,
    ext_memo: Memo<f64>,
    span_memo: Memo<f64>,
    min: Option<f64>,
    max: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    disabled: bool,
    unit_memo: Memo<String>,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> (Signal<f64>, AnyElement) {
    let val_sig = signal(init_v);
    let inter_sig = signal(false);
    let last_ts = Rc::new(RefCell::new(None::<Instant>));
    {
        let ts_sync = Rc::clone(&last_ts);
        effect(move || {
            let ext = ext_memo.get();
            if inter_sig.get_untracked() {
                return;
            }
            if ts_sync
                .borrow()
                .is_some_and(|t| t.elapsed() < Duration::from_millis(350))
            {
                return;
            }
            if (val_sig.get_untracked() - ext).abs() > 1e-6 {
                val_sig.set(ext);
            }
        });
    }
    let ts_chg = last_ts;
    let el = value_slider_box_opts(
        val_sig,
        inter_sig,
        span_memo,
        min,
        max,
        default_max,
        height_px,
        disabled,
        unit_memo,
        move |v| {
            *ts_chg.borrow_mut() = Some(Instant::now());
            on_commit(v);
        },
    );
    (val_sig, el)
}

fn live_parameter(ctx: StudioCtx, method: &'static str, key: &'static str) -> impl Fn(f64) + Clone {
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
        ctx.spawn_task(async move {
            while let Some(value) = queue.take() {
                let orch = sender.orch.clone();
                let reply = nsh_core::element::blocking(move || {
                    let reply = orch.call("rtlink", method, json!({(key):value}));
                    std::thread::sleep(Duration::from_millis(12));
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

fn mark_block_readonly(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut next = map.clone();
            if next.get("kind").and_then(Value::as_str) == Some("field") {
                next.insert("readonly".into(), Value::Bool(true));
            }
            if let Some(Value::Array(arr)) = next.get("children") {
                let locked: Vec<Value> = arr.iter().map(mark_block_readonly).collect();
                next.insert("children".into(), Value::Array(locked));
            }
            Value::Object(next)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(mark_block_readonly).collect()),
        other => other.clone(),
    }
}
