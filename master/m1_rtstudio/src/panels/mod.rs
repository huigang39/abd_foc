pub(crate) mod actuator_tables;
mod assistant;
pub(crate) use assistant::{before_exit_developer, developer_prompt, task_prompt};
mod backup;
pub(crate) mod database;
mod device;
mod flash;
mod friction;
mod gravity;
pub(crate) use rtstudio_panel_test as hardware_test;
mod motion;
use rtstudio_panel_sound as sound;
mod sysid;
mod timing;

use crate::ui::state::StudioCtx;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::rc::Rc;

use crate::ui::extension::{CaptureTarget, Panel};
use std::path::Path;

pub(crate) const PANELS: &[Panel] = &[
    Panel {
        kind: "actuator_torque_table",
        render: actuator_tables::render_torque,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "actuator_stall_table",
        render: actuator_tables::render_stall,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "assistant_panel",
        render: assistant::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "backup_panel",
        render: backup::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "external_device_panel",
        render: device::render,
        active: Some(|state| {
            state["connected"] == true && state["devicePanel"]["streaming"] == true
        }),
        toggle: None,
    },
    Panel {
        kind: "flash_partitions",
        render: flash::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "gravity_panel",
        render: |ctx, _| gravity::render(ctx),
        active: Some(|state| {
            matches!(
                state["gravity"]["phase"].as_str(),
                Some("identifying" | "compensating")
            )
        }),
        toggle: None,
    },
    Panel {
        kind: "hardware_test_panel",
        render: hardware_test::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "zhifang_bench_panel",
        render: hardware_test::render_zhifang_panel,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "sound_panel",
        render: |ctx, _| sound::render(ctx),
        active: Some(|state| state["sound"]["playing"] == true && state["sound"]["paused"] != true),
        toggle: Some(sound::toggle),
    },
    Panel {
        kind: "sysid_panel",
        render: |ctx, _| sysid::render(ctx),
        active: Some(|state| state["sysid"]["running"] == true),
        toggle: None,
    },
    Panel {
        kind: "motion_command_panel",
        render: motion::render,
        active: Some(|state| {
            state["enabled"] == true
                || state["waveforms"]["running"] == true
                || state["trajectory"]["running"] == true
                || state["workflows"]
                    .as_array()
                    .is_some_and(|items| items.iter().any(|wf| wf["phase"] == "running"))
        }),
        toggle: None,
    },
    Panel {
        kind: "pwm_timing_diagram",
        render: timing::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "database_panel",
        render: database::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "harmonic_reducer_torque_ripple_result",
        render: |ctx, _| friction::render_torque(ctx, false),
        active: None,
        toggle: None,
    },
    Panel {
        kind: "zero_result",
        render: |ctx, _| friction::render_torque(ctx, true),
        active: None,
        toggle: None,
    },
    Panel {
        kind: "friction_result",
        render: |ctx, _| friction::render(ctx),
        active: None,
        toggle: None,
    },
];

pub(crate) fn snapshot(ctx: &StudioCtx, link: &Value, out: &mut Value) {
    flash::apply_usage(&mut out["flashPlan"], flash::live_storage(link));
    out["pendulum"] = json!(gravity::Pendulum::from_link(link));
    out["backup"] = backup::snapshot(ctx);
    out["assistant"] = assistant::snapshot(ctx);
    out["hardwareTest"] = hardware_test::snapshot(ctx);
    out["database"] = database::snapshot(ctx);
    out["pendulumPaints"] = json!(ctx.paint_counter("pendulum").get());
}

pub(crate) fn bind(ctx: &StudioCtx) {
    assistant::bind(ctx);
    backup::bind(ctx);
    friction::bind(ctx);
    hardware_test::bind(ctx);
    sound::bind(ctx);
    database::bind(ctx);
}

pub(crate) fn custom_action(ctx: &StudioCtx, spec: &Value) -> Result<Value, String> {
    match spec["action"].as_str() {
        Some("database") => database::handle_action(ctx, spec),
        _ => hardware_test::handle_action(ctx, spec),
    }
}

pub(crate) fn dynamic_panel(id: &str) -> Option<Value> {
    friction::panel(id)
}

pub(crate) fn capture_target(ctx: &StudioCtx) -> Option<CaptureTarget> {
    database::capture_target(ctx)
}

pub(crate) fn on_capture_saved(ctx: &StudioCtx, path: &Path) {
    database::on_capture_saved(ctx, path);
}

pub const FAST_FIELDS: &[&str] = &[
    "effectiveMode",
    "commandShaft",
    "reducerRatio",
    "motionResetRevision",
    "jogActive",
    "pdoTuningSupported",
    "targetUnit",
    "targetMax",
    "targetBounds",
    "modeHasVelFf",
    "modeHasTrqFf",
    "modeHasId",
    "effortUnit",
    "effortFfLabel",
    "velSpan",
    "velBounds",
    "effortSpan",
    "effortBounds",
    "idSpan",
    "idBounds",
    "gravity",
    "sysid",
    "sound",
    "trajectory",
    "manualRamp",
];

pub(crate) fn project_fast(state: &Value, patch: &mut serde_json::Map<String, Value>) {
    for &key in FAST_FIELDS {
        if let Some(value) = state.get(key) {
            let value = match key {
                "sound" => sound::playback_snapshot(value),
                "trajectory" => motion::trajectory_fast_snapshot(value),
                _ => value.clone(),
            };
            patch.insert(key.into(), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projected_app_updates_track_live_fields_without_copying_notes() {
        let full = json!({
            "gravity": {"phase": "idle"},
            "sound": {"playing": true, "positionS": 4.0, "notes": [[64, 0, 1, 20]]},
            "trajectory": {"running": true, "loaded": true, "elapsedS": 1.25, "durationS": 10.0, "channels": {"target": {"preview": [[0.0, 1.0]]}}}
        });
        let mut patch = serde_json::Map::new();
        project_fast(&full, &mut patch);
        assert!(patch.keys().all(|k| FAST_FIELDS.contains(&k.as_str())));
        assert_eq!(patch["gravity"], full["gravity"]);
        assert_eq!(patch["sound"]["positionS"], 4.0);
        assert!(patch["sound"].get("notes").is_none());
        assert_eq!(patch["trajectory"]["running"], true);
        assert_eq!(patch["trajectory"]["elapsedS"], 1.25);
        assert!(patch["trajectory"].get("channels").is_none());
    }
}
