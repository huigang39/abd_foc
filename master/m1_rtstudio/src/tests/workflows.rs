use crate::ui::state::workflow::{can_confirm, cycle_progress, segment_view, step_index};
use serde_json::{Value, json};

fn workflow_fixture(id: &str) -> Value {
    let definitions: Value = serde_json::from_str(include_str!(
        "../../../m2_rtcode/catalog/templates/joint-module.workflows.json"
    ))
    .unwrap();
    let mut workflow = definitions
        .as_array()
        .unwrap()
        .iter()
        .find(|def| def["workflow"]["id"] == id)
        .unwrap()["workflow"]
        .clone();
    workflow["phase"] = Value::from("running");
    workflow
}

#[test]
fn device_feedback_and_inferred_steps_follow_the_active_variant() {
    let mut wf = workflow_fixture("encoder_joint");
    wf["id"] = json!("renamed");
    wf["progressPct"] = json!(66);
    let progress = |w: &Value| segment_view(w).unwrap().progress;
    assert_eq!(progress(&wf).completed, 11);
    wf["stage"] = json!(11);
    wf["activeVariant"] = json!("output");
    assert_eq!(progress(&wf).completed, 2);
    assert_eq!(segment_view(&wf).unwrap().rows[0]["label"], "输出轴");
    wf["stage"] = json!(0);
    wf["progressPct"] = json!(40);
    assert_eq!(progress(&wf).completed, 3);
    wf["activeVariant"] = json!("motor");
    assert_eq!(progress(&wf).completed, 3);
    wf["feedbackSeen"] = json!(false);
    assert!(!progress(&wf).scanning);
    assert!(!can_confirm(&wf));
    wf["requiresConfirm"] = json!(true);
    assert!(can_confirm(&wf));
}

#[test]
fn step_maps_and_offsets_are_profile_driven() {
    let friction = workflow_fixture("friction_id");
    assert_eq!(step_index(&friction["progressView"], 0x52), 3);
    assert_eq!(step_index(&friction["progressView"], 0x5e), 6);
    let ripple = workflow_fixture("harmonic_reducer_torque_ripple");
    assert_eq!(step_index(&ripple["progressView"], 3), 2);
    assert_eq!(step_index(&ripple["progressView"], 6), 4);
}

#[test]
fn electrical_cycles_follow_the_motor_and_the_device_direction() {
    let workflow = workflow_fixture("electrical_zero");
    let spec = &workflow["progressView"];
    let project = json!({"actuator":{"motor":{"polePairs":14}},"firmware":{"policy":{"calibrationStartS":1.2,"calibrationSweepS":1,"calibrationHoldS":1,"calibrationRampS":1}}});
    let cycles = |stage, pct| cycle_progress(spec, &project, stage, pct).unwrap();
    assert_eq!(cycles(1, 0.).completed, 0);
    assert_eq!(cycles(2, 50.).completed, 13);
    assert_eq!(cycles(3, 50.).completed, 14);
    assert_eq!(cycles(3, 74.).completed, 20);
    assert_eq!(cycles(4, 99.).completed, 28);
    assert!(!cycles(5, 100.).scanning);
    let other = json!({"actuator":{"motor":{"polePairs":7}}});
    assert_eq!(cycle_progress(spec, &other, 5, 100.).unwrap().completed, 14);
}
