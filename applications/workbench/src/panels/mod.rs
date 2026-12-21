mod assistant;
pub(crate) use assistant::{before_exit_developer, developer_prompt, task_prompt};
mod backup;
mod flash;
mod friction;
mod gravity;
mod hardware_test;
mod midi;
mod motion;
mod shelf;
mod timing;

use nsh_core::prelude::*;
use rtstudio_ui::state::StudioCtx;
use serde_json::{Value, json};
use std::rc::Rc;

use rtstudio_ui::extension::{CaptureTarget, Panel};
use std::path::Path;

pub(crate) const PANELS: &[Panel] = &[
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
        kind: "midi_panel",
        render: |ctx, _| midi::render(ctx),
        active: Some(|state| state["midi"]["playing"] == true && state["midi"]["paused"] != true),
        toggle: Some(midi::toggle),
    },
    Panel {
        kind: "motion_command_panel",
        render: motion::render,
        active: Some(|state| {
            state["enabled"] == true
                || state["waveforms"]["running"] == true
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
        kind: "shelf_panel",
        render: shelf::render,
        active: None,
        toggle: None,
    },
    Panel {
        kind: "ripple_result",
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
    out["shelf"] = shelf::snapshot(ctx);
    out["pendulumPaints"] = json!(ctx.paint_counter("pendulum").get());
}

pub(crate) fn bind(ctx: &StudioCtx) {
    assistant::bind(ctx);
    backup::bind(ctx);
    friction::bind(ctx);
    hardware_test::bind(ctx);
    midi::bind(ctx);
    shelf::bind(ctx);
}

pub(crate) fn custom_action(ctx: &StudioCtx, spec: &Value) -> Result<Value, String> {
    match spec["action"].as_str() {
        Some("shelf") => shelf::handle_action(ctx, spec),
        _ => hardware_test::handle_action(ctx, spec),
    }
}

pub(crate) fn dynamic_panel(id: &str) -> Option<Value> {
    friction::panel(id)
}

pub(crate) fn capture_target(ctx: &StudioCtx) -> Option<CaptureTarget> {
    shelf::capture_target(ctx)
}

pub(crate) fn on_capture_saved(ctx: &StudioCtx, path: &Path) {
    shelf::on_capture_saved(ctx, path);
}

pub const FAST_FIELDS: &[&str] = &[
    "effectiveMode",
    "motionResetRevision",
    "jogActive",
    "sensorless",
    "torqueLoop",
    "pdoTuningSupported",
    "targetUnit",
    "targetMax",
    "modeHasVelFf",
    "modeHasTrqFf",
    "effortUnit",
    "effortFfLabel",
    "velSpan",
    "effortSpan",
    "gravity",
    "midi",
];

pub(crate) fn project_fast(state: &Value, patch: &mut serde_json::Map<String, Value>) {
    for &key in FAST_FIELDS {
        if let Some(value) = state.get(key) {
            let value = match key {
                "midi" => midi::playback_snapshot(value),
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
        let full = json!({"gravity":{"phase":"idle"},"midi":{"playing":true,"positionS":4.0,"notes":[[64,0,1,20]]}});
        let mut patch = serde_json::Map::new();
        project_fast(&full, &mut patch);
        assert!(patch.keys().all(|k| FAST_FIELDS.contains(&k.as_str())));
        assert_eq!(patch["gravity"], full["gravity"]);
        assert_eq!(patch["midi"]["positionS"], 4.0);
        assert!(patch["midi"].get("notes").is_none());
    }
}
