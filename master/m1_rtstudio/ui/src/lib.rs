pub mod diagnostics;
pub mod records_io;
pub mod ui;

pub mod workbench_bundle {
    include!(concat!(env!("OUT_DIR"), "/workbench_bundle.rs"));
}

#[cfg(all(test, feature = "rtcode"))]
#[path = "../../../../test/t1_master/project_profiles.rs"]
pub(crate) mod project_profiles;

#[cfg(test)]
pub(crate) fn install() {
    static TEST_EXT: ui::extension::Extension = ui::extension::Extension {
        template: workbench_bundle::WORKBENCH_JSON,
        template_pages: workbench_bundle::WORKBENCH_PAGES,
        template_path: "master/workbench/workbench.rtstudio.json",
        validate_project: rt_shared::model::project::is_v1,
        sync_operations: &["apply_actuator_preset", "apply_board_preset", "set_mcu"],
        connection_prompt: Some(|_| {
            use nsh_core::prelude::*;
            view().child(text("编号标记 (选填)")).into_element()
        }),
        axes: &[
            ui::extension::Axis {
                id: "motor",
                label: "电机轴",
                channels: &[
                    "motor_position_rad",
                    "rx_motor_position_rad",
                    "cmd_motor_position_rad",
                ],
            },
            ui::extension::Axis {
                id: "output",
                label: "输出轴",
                channels: &[
                    "output_position_rad",
                    "rx_output_position_rad",
                    "cmd_output_position_rad",
                ],
            },
        ],
        diagnostics: Some(ui::extension::Diagnostics {
            decorate: diagnostics::decorate,
            changed: diagnostics::changed,
            build: diagnostics::build,
        }),
        ..ui::extension::Extension::EMPTY
    };
    ui::extension::install(&TEST_EXT);
}
