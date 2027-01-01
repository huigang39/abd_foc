use crate::ui::extension::{self, Axis, Diagnostics, Extension, Updates};
use crate::{diagnostics, panels, releases};

use rtstudio_ui::workbench_bundle;

static WORKBENCH: Extension = Extension {
    template: workbench_bundle::WORKBENCH_JSON,
    template_pages: workbench_bundle::WORKBENCH_PAGES,
    template_path: "master/workbench/workbench.rtstudio.json",
    validate_project: rt_shared::model::project::is_v1,
    sync_operations: &["apply_actuator_preset", "apply_board_preset", "set_mcu"],
    connection_prompt: Some(crate::connection::render),
    task_prompt: Some(panels::task_prompt),
    developer_prompt: Some(panels::developer_prompt),
    before_exit_developer: Some(panels::before_exit_developer),
    tab_icon,
    icon_alias,
    panels: panels::PANELS,
    axes: &[
        Axis {
            id: "motor",
            label: "电机轴",
            channels: &[
                "motor_position_rad",
                "rx_motor_position_rad",
                "cmd_motor_position_rad",
            ],
        },
        Axis {
            id: "output",
            label: "输出轴",
            channels: &[
                "output_position_rad",
                "rx_output_position_rad",
                "cmd_output_position_rad",
            ],
        },
    ],
    bind: panels::bind,
    dynamic_panel: panels::dynamic_panel,
    snapshot: panels::snapshot,
    custom_action: Some(panels::custom_action),
    fast_fields: panels::FAST_FIELDS,
    project_fast: panels::project_fast,
    diagnostics: Some(Diagnostics {
        decorate: diagnostics::decorate,
        changed: diagnostics::changed,
        build: diagnostics::build,
    }),
    updates: Some(Updates {
        root_file: rt_shared::updates::ROOT_FILE,
        installed_base: rt_shared::updates::installed_base,
        ready: rt_shared::updates::ready,
        modal_section: releases::modal_section,
    }),
    capture_target: Some(panels::capture_target),
    on_capture_saved: Some(panels::on_capture_saved),
    sdo_curve_renderer: Some(panels::actuator_tables::render_sdo_curve),
};

pub fn install() {
    rtstudio_panel_test::install_database_hooks(rtstudio_panel_test::DatabaseHooks {
        open_image_preview: panels::database::image_viewer::open_image_preview_window,
        refresh: |ctx| panels::database::DatabaseState::get(ctx).refresh(ctx),
        allocate_test_report_stem: panels::database::store::allocate_test_report_stem,
        save_test_report_with_stem: panels::database::store::save_test_report_with_stem,
    });
    extension::install(&WORKBENCH);
}

fn icon_alias(value: &str) -> Option<&'static str> {
    match value {
        "algo-current" => Some("zap"),
        "algo-modulation" => Some("wave"),
        "algo-observer" => Some("eye"),
        "algo-filter" => Some("filter"),
        "algo-compensator" => Some("refresh"),
        "app-scheduler" => Some("clock"),
        "app-state" => Some("diagram"),
        "algo-control" => Some("sliders"),
        "app-communication" => Some("link"),
        "algo-calibration" => Some("target"),
        "app-fault" => Some("shield"),
        "actuator" | "motor" => Some("gear"),
        "sound" => Some("music"),
        "gravity" => Some("scale"),
        "test" => Some("clipboard-check"),
        _ => None,
    }
}

fn tab_icon(value: &str) -> Option<&'static str> {
    match value {
        "motion" => Some("activity"),
        "calibration" => Some("target"),
        "status" => Some("gauge"),
        "输出轴" | "target" => Some("target"),
        "电机轴" => Some("gear"),
        "电流电压" | "torqueFf" => Some("zap"),
        "功率" => Some("gauge"),
        "温度" => Some("thermometer"),
        "状态" | "velocityFf" => Some("activity"),
        "测量" => Some("gauge"),
        "通信" => Some("link"),
        "采集" => Some("activity"),
        "硬件" | "debugger" => Some("cpu"),
        "算法" => Some("code"),
        "应用" => Some("layout"),
        "ethernet" | "ethercat" | "fsa_v3" | "fsa_v2" => Some("topology"),
        "can" | "canfd" | "canopen" => Some("link"),
        "serial" => Some("terminal"),
        "none" => Some("circle-x"),
        "managed" => Some("hammer"),
        "external" => Some("folder"),
        _ => None,
    }
}
