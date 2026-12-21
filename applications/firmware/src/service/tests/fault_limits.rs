use super::*;

#[test]
fn fault_thresholds_round_trip_and_reach_firmware_without_changing_response_codes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sandbox = tempfile::tempdir().unwrap();
    let project = sandbox.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(
        root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &project,
    )
    .unwrap();
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let available = build_available_feature_options(&service.configuration);
    let kinds: Vec<_> = configuration::items(&available["faults"])
        .iter()
        .filter(|o| o["value"] != "gate_driver" && o["disabled"] != true)
        .map(|o| o["value"].clone())
        .collect();
    let doc = service
        .apply_mutation(&json!({"op":"set_selected_faults","kinds":kinds}))
        .unwrap();
    let cards = configuration::items(&doc["faultThresholdCards"]);
    let rows = configuration::items(&doc["faultRows"]);
    let fields = |kind: &str| {
        configuration::items(
            &cards
                .iter()
                .find(|c| c["kind"] == kind)
                .unwrap_or_else(|| panic!("missing {kind}"))["fields"],
        )
    };
    for r in rows {
        let card = cards.iter().find(|c| c["id"] == r["id"]);
        assert_eq!(
            r["thresholdTitle"].as_str(),
            card.map(|c| c["title"].as_str().unwrap())
        );
        if r["kind"].as_str().unwrap().starts_with("gw_") || r["kind"] == "calibration_ff07" {
            assert!(card.is_none());
        }
    }
    assert_eq!(fields("phase_current_offset")[0]["value"], 2.5);
    assert_eq!(
        fields("timing")
            .iter()
            .find(|f| f["key"] == "marginPercent")
            .and_then(|f| f["value"].as_f64()),
        Some(20.)
    );
    assert_eq!(
        fields("timing")
            .iter()
            .find(|f| f["key"] == "controlIrqIntervalLimitPercent")
            .and_then(|f| f["value"].as_f64()),
        Some(150.)
    );
    assert_eq!(fields("calibration_ff88")[0]["value"], 1.2);
    let change = |kind: &str, key: &str, n: f64| {
        let f = fields(kind).iter().find(|f| f["key"] == key).unwrap();
        json!({"op":f["op"],"faultId":f["faultId"],"key":key,"value":n})
    };
    let baseline = crate::project_v3::compact_to_v3(&service.configuration);
    for (kind, key, n) in [
        ("phase_current_offset", "adcOffsetTolerancePercent", 2.),
        ("timing", "controlIrqIntervalLimitPercent", 140.),
        ("adc", "adcRailPercent", 0.25),
        ("calibration_ff08", "encoderQueryMs", 750.),
        ("calibration_ff86", "zeroStd", 0.014),
        ("calibration_ff47", "frictionResidualA", 0.12),
        ("calibration_ff66", "rippleResidualNm", 0.2),
        ("calibration_angle", "calibrationRepeatDeg", 18.),
        ("calibration_ff4e", "frictionBandC", 8.),
    ] {
        service.apply_mutation(&change(kind, key, n)).unwrap();
    }
    let compact = crate::project_v3::compact_to_v3(&service.configuration);
    let mut reopened = crate::project_v3::expand_v3_to_internal(&compact);
    configuration::normalize_project(&mut reopened);
    let view = crate::build_view(&reopened);
    let cfg = &crate::generator::foc::configuration(&view).unwrap()["config"];
    assert_eq!(cfg["control_interval_limit_us"], 70);
    assert_eq!(cfg["adc_offset_tolerance"], 0.02);
    assert_eq!(cfg["adc_rail"], 0.0025);
    assert_eq!(cfg["torque"]["zero"]["max_std_nm"], 0.014);
    assert_eq!(cfg["friction_identification"]["residual_a"], 0.12);
    assert_eq!(cfg["torque_ripple_identification"]["residual_nm"], 0.2);
    assert_eq!(
        cfg["calibration"]["repeat_tolerance_rad"],
        18f64.to_radians()
    );
    let header = crate::deployment::fault_limits::Overrides::read(&view)
        .unwrap()
        .render(include_str!(
            "../../../../../codebase/firmware/application/fault/detection_limits.h"
        ))
        .unwrap();
    assert!(header.contains("#define ABD_ENCODER_QUERY_US 750000u"));
    assert!(header.contains("#define ABD_FRICTION_BAND_C 8.0f"));
    for (kind, key) in [
        ("phase_current_offset", "adcOffsetTolerancePercent"),
        ("timing", "controlIrqIntervalLimitPercent"),
        ("adc", "adcRailPercent"),
        ("calibration_ff08", "encoderQueryMs"),
        ("calibration_ff86", "zeroStd"),
        ("calibration_ff47", "frictionResidualA"),
        ("calibration_ff66", "rippleResidualNm"),
        ("calibration_angle", "calibrationRepeatDeg"),
        ("calibration_ff4e", "frictionBandC"),
    ] {
        let original = fields(kind).iter().find(|f| f["key"] == key).unwrap()["value"]
            .as_f64()
            .unwrap();
        service
            .apply_mutation(&change(kind, key, original))
            .unwrap();
    }
    assert!(
        crate::model::canonical(&baseline)
            == crate::model::canonical(&crate::project_v3::compact_to_v3(&service.configuration)),
        "restoring defaults changed the project"
    );
    let state = service
        .apply_mutation(&change("calibration_ff42", "frictionTimeS", 100.))
        .unwrap();
    assert!(state["validation"]["totalErrors"].as_u64().unwrap() > 0);
    assert!(
        crate::generator::foc::configuration(&crate::build_view(&service.configuration)).is_err()
    );
}
