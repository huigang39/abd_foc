mod actions;
mod catalog;
mod connection;
pub use connection::render_connection_settings_popover;
mod device;
mod dock;
pub use dock::render_dock_panel_body;
mod fields;
mod indicators;
mod layout;
mod logs;
mod navigation;
mod parameters;
mod pdo;
pub mod pdo_drag;
mod scope;
pub use scope::history::HistoryPlot;
mod sdo;
mod spec_grid;
mod statistics;
mod tables;
mod workflows;
mod workspace;

use actions::*;
use catalog::*;
use dock::*;
use fields::*;
use indicators::*;
use layout::*;
use logs::*;
use navigation::*;
use parameters::*;
use pdo::*;
use scope::*;
use sdo::render_sdo_table_block;
pub use sdo::{render_backup_table, render_sdo_snapshot_table};
use statistics::*;
use tables::*;
use workflows::*;
use workspace::*;

use crate::ui::{
    canvas_plot::{paint_pdo_sparkline_canvas, pdo_tile_tinted_rgb},
    data_bind::value_to_plain_str,
    format::{format_enum_or_value, format_range_bounds, format_smart_num},
    state::{
        ScopeSampleBuffer, StudioCtx, live_parameter, path_needs_fast_link,
        template_needs_fast_link, with_tracked_data,
    },
    theme::{animated_tab_icon, dark, icon_svg, pal},
    widgets::{
        BtnTone, CommandSearchEntry, PageTocRegistry, action_btn, action_btn_fixed,
        action_btn_fixed_opts, action_btn_flex, action_btn_flex_with_tooltip,
        binary_choice_eligible, binary_choice_select_reactive, choice_bar_reactive,
        choice_or_dropdown_select, collapsible_sidebar_shell, command_search_box, compact_btn,
        compact_btn_stateful, compact_icon_btn, dropdown_select, dropdown_select_plain,
        empty_state, empty_state_compact, empty_state_overlay, empty_state_warning,
        empty_state_with_action, empty_state_with_hint, enable_select, enable_select_reactive,
        estimate_action_btn_width, field_cell, filter_selectable_options, header_pill, kpi_tile,
        multi_chip_selector, multi_chip_selector_reactive, num_input_box, page_header_bar,
        page_header_title, render_page_toc_rail_responsive, render_usage_meters, search_filter_box,
        section_card, section_card_reactive, section_card_with_toc, sidebar_rail_divider,
        sidebar_rail_tooltip, sidebar_toggle_btn, status_badge, tabs_bar_reactive, text_input_box,
        toggle_reactive, underline_tabs_bar_reactive, value_slider_box_with_bounds,
        value_slider_box_with_commit_mode, value_slider_box_with_default_max,
    },
};
use nsh_base::{
    CommandEntry, CommandGroup, CommandItem, PopoverEvent, button, command,
    dock::{
        DockAreaApi, DockAreaLayout, DockDropIndicator, DockPanel, DockPanelOptions, DockPlacement,
        DockTab, PanelId, dock_area,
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

pub fn render_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    let kind = ws_spec["kind"].as_str().unwrap_or("sidebar_pages");
    if kind == "dock_area" {
        return render_dock_workspace(ctx, ws_spec);
    }
    let has_dock = ws_spec["customDockHost"] != true
        && !crate::ui::workbench::panels::dock_panels(&ctx.workbench.get_untracked(), ws_spec)
            .is_empty();
    if !has_dock {
        return match kind {
            "single_page" if ws_spec["customDockHost"] == true => {
                render_block(ctx, &ws_spec["block"])
            }
            "single_page" => view()
                .flex()
                .flex_col()
                .flex_1()
                .size_full()
                .rounded_lg()
                .border_1()
                .border_color(pal::BORDER)
                .overflow_hidden()
                .child(render_block(ctx, &ws_spec["block"]))
                .into_element(),
            _ => render_sidebar_pages_workspace(ctx, ws_spec, true),
        };
    }
    let c = ctx.clone();
    let spec = ws_spec.clone();
    let is_single = kind == "single_page";
    render_hosted_dock_workspace(ctx, ws_spec, move || {
        if is_single {
            render_block(&c, &spec["block"])
        } else {
            render_sidebar_pages_workspace(&c, &spec, false)
        }
    })
}

fn when_needs_fast_link(cond: &Value) -> bool {
    if let Some(arr) = cond["all"].as_array() {
        return arr.iter().any(when_needs_fast_link);
    }
    if let Some(arr) = cond["any"].as_array() {
        return arr.iter().any(when_needs_fast_link);
    }
    cond["path"].as_str().is_some_and(path_needs_fast_link)
}

pub fn render_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    if !block["when"].is_null() {
        let cond = block["when"].clone();
        let mut stripped = block.clone();
        if let Some(obj) = stripped.as_object_mut() {
            obj.remove("when");
        }
        let needs_fast = when_needs_fast_link(&cond);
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

pub(super) fn render_block_unconditional(ctx: &StudioCtx, block: &Value) -> AnyElement {
    match block["kind"].as_str().unwrap_or("stack") {
        "card" => render_card_block(ctx, block),
        "grid" => render_grid_block(ctx, block),
        "row" => render_row_block(ctx, block),
        "stack" => render_stack_block(ctx, block),
        "kpi_grid" => render_kpi_grid_block(ctx, block),
        "env_checks_grid" => render_env_checks_grid_block(ctx, block),
        "boot_details" => render_boot_details(ctx),
        "component_updates" => render_component_updates(ctx, block),
        "segmented_tabs" => render_segmented_tabs_block(ctx, block),
        "field" => render_field_block(ctx, block),
        "param_table" => render_param_table_block(ctx, block),
        "spec_grid" => spec_grid::render_spec_grid_block(ctx, block),
        "dynamic_fields" => render_dynamic_fields_block(ctx, block),
        "dynamic_cards" => render_dynamic_cards_block(ctx, block),
        "catalog_module" => render_catalog_module_block(ctx, block),
        "nav_matrix" => render_nav_matrix_block(ctx, block),
        "validation_list" => render_validation_list_block(ctx, block),
        "usage_meters" => render_usage_meters_block(ctx, block),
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
        "oscilloscope" => render_oscilloscope_block(
            ctx,
            block["panelId"].as_str().unwrap_or("scope"),
            block["scopeTab"].as_str(),
        ),
        _ => crate::ui::extension::current()
            .panel(block["kind"].as_str().unwrap_or_default())
            .map(|panel| (panel.render)(ctx, block))
            .unwrap_or_else(|| view().into_element()),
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
