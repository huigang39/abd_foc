use crate::{diagnostics, panels, releases};
use rtstudio_ui::extension::{self, Axis, Diagnostics, Extension, Updates};

static WORKBENCH: Extension = Extension {
    template: include_str!("../../../catalog/templates/joint-module.rtstudio.json"),
    template_path: "catalog/templates/joint-module.rtstudio.json",
    validate_project: actuator_model::project::is_v3,
    sync_operations: &["apply_actuator_preset", "apply_board_preset", "set_mcu"],
    link_protocol: actuator_model::status::RTLINK_PROTOCOL_VERSION,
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
        root_file: actuator_updates::ROOT_FILE,
        installed_base: actuator_updates::installed_base,
        ready: actuator_updates::ready,
        modal_section: releases::modal_section,
    }),
    capture_target: Some(panels::capture_target),
    on_capture_saved: Some(panels::on_capture_saved),
};

pub fn install() {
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
        "app-control" => Some("sliders"),
        "app-communication" => Some("link"),
        "app-calibration" => Some("target"),
        "app-fault" => Some("shield"),
        "actuator" | "motor" => Some("gear"),
        "midi" => Some("music"),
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
        "温度" => Some("thermometer"),
        "状态" | "velocityFf" => Some("activity"),
        "硬件" | "jlink" => Some("cpu"),
        "算法" => Some("code"),
        "应用" => Some("layout"),
        "ethercat" => Some("topology"),
        "canfd" => Some("link"),
        "none" => Some("circle-x"),
        "managed" => Some("hammer"),
        "external" => Some("folder"),
        _ => None,
    }
}
