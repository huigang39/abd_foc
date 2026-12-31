use super::*;

#[test]
fn fault_thresholds_round_trip_and_reach_firmware_without_changing_response_codes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sandbox = tempfile::tempdir().unwrap();
    let project = sandbox.path().join("project.json");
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
        if matches!(
            r["kind"].as_str().unwrap(),
            "gw_overvelocity" | "gw_airgap" | "calibration_ff17"
        ) {
            assert!(card.is_none());
        }
    }
    let phase_cur = fields("phase_current");
    assert_eq!(phase_cur.len(), 2);
    assert_eq!(phase_cur[0]["key"], "effectiveMaxCurrentA");
    assert_eq!(phase_cur[0]["label"], "峰值相电流");
    assert_eq!(phase_cur[0]["value"], 33.234);
    assert_eq!(phase_cur[0]["disabled"], true);
    assert_eq!(phase_cur[0]["readonly"], true);
    assert_eq!(
        phase_cur[0]["rangeText"],
        "min(电机峰值相电流, 驱动板峰值相电流)"
    );
    assert_eq!(phase_cur[1]["key"], "phaseOvercurrentTripA");
    assert_eq!(phase_cur[1]["label"], "过流保护阈值");
    assert_eq!(phase_cur[1]["value"], 41.5425);
    assert_eq!(phase_cur[1]["disabled"], true);
    assert_eq!(phase_cur[1]["readonly"], true);
    assert_eq!(phase_cur[1]["rangeText"], "1.25 × 峰值相电流");
    assert_eq!(fields("phase_current_offset")[0]["value"], 2.5);
    assert_eq!(
        fields("phase_current_offset")
            .iter()
            .find(|f| f["key"] == "offsetLimitA")
            .map(|f| (
                f["value"].as_f64(),
                f["readonly"].as_bool(),
                f["disabled"].as_bool()
            )),
        Some((Some(3.3), Some(true), Some(true)))
    );
    assert_eq!(
        fields("gw_overtemperature")
            .iter()
            .find(|f| f["key"] == "encoderOvertemperatureC")
            .map(|f| (f["value"].as_f64(), f["readonly"].as_bool())),
        Some((Some(125.0), Some(true)))
    );
    assert_eq!(
        fields("numeric")
            .iter()
            .map(|f| (
                f["key"].as_str(),
                f["value"].as_f64(),
                f["readonly"].as_bool()
            ))
            .collect::<Vec<_>>(),
        vec![
            (Some("dutyMin"), Some(0.04), Some(true)),
            (Some("dutyMax"), Some(0.99), Some(true)),
        ]
    );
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
    assert_eq!(
        fields("timing")
            .iter()
            .find(|f| f["key"] == "focMaxOverruns")
            .and_then(|f| f["value"].as_f64()),
        Some(3.)
    );
    assert_eq!(
        fields("timing")
            .iter()
            .find(|f| f["key"] == "focBudgetUs")
            .map(|f| (f["value"].as_f64(), f["readonly"].as_bool())),
        Some((Some(40.0), Some(true)))
    );
    assert_eq!(
        fields("timing")
            .iter()
            .find(|f| f["key"] == "controlIntervalLimitUs")
            .map(|f| (f["value"].as_f64(), f["readonly"].as_bool())),
        Some((Some(75.0), Some(true)))
    );
    assert_eq!(
        fields("calibration_ff43")
            .iter()
            .find(|f| f["key"] == "frictionCurrentLimitA")
            .map(|f| (f["value"].as_f64(), f["readonly"].as_bool())),
        Some((Some(10.889), Some(true)))
    );
    assert_eq!(
        fields("calibration_ff4b")
            .iter()
            .find(|f| f["key"] == "frictionVelocityLevels")
            .map(|f| (f["value"].as_i64(), f["readonly"].as_bool())),
        Some((Some(9), Some(true)))
    );
    assert_eq!(
        fields("calibration_ff64")
            .iter()
            .find(|f| f["key"] == "harmonicReducerTorqueRippleVelocityLimitRadS")
            .map(|f| (f["value"].as_f64(), f["readonly"].as_bool())),
        Some((Some(0.25), Some(true)))
    );
    assert_eq!(fields("calibration_ff88")[0]["value"], 1.2);
    let change = |kind: &str, key: &str, n: f64| {
        let f = fields(kind).iter().find(|f| f["key"] == key).unwrap();
        json!({"op":f["op"],"faultId":f["faultId"],"key":key,"value":n})
    };
    let baseline = crate::project_schema::compact_project(&service.configuration);
    for (kind, key, n) in [
        ("phase_current_offset", "adcOffsetTolerancePercent", 2.),
        ("timing", "controlIrqIntervalLimitPercent", 140.),
        ("timing", "focMaxOverruns", 5.),
        ("adc", "adcRailPercent", 0.25),
        ("calibration_ff01", "encoderQueryMs", 750.),
        ("calibration_ff86", "zeroStd", 0.014),
        ("calibration_ff47", "frictionResidualA", 0.12),
        (
            "calibration_ff66",
            "harmonicReducerTorqueRippleResidualNm",
            0.2,
        ),
        ("calibration_angle", "calibrationRepeatDeg", 18.),
        ("calibration_ff4e", "frictionBandC", 8.),
    ] {
        service.apply_mutation(&change(kind, key, n)).unwrap();
    }
    let compact = crate::project_schema::compact_project(&service.configuration);
    let mut reopened = crate::project_schema::expand_project(&compact);
    configuration::normalize_project(&mut reopened);
    let view = crate::build_view(&reopened);
    let cfg = &crate::generator::foc::configuration(&view).unwrap()["config"];
    assert_eq!(cfg["control_interval_limit_us"], 70);
    assert_eq!(cfg["foc_max_overruns"], 5);
    assert_eq!(cfg["adc_offset_tolerance"], 0.02);
    assert_eq!(cfg["adc_rail"], 0.0025);
    assert_eq!(cfg["torque"]["zero"]["max_std_nm"], 0.014);
    assert_eq!(cfg["friction_identification"]["residual_a"], 0.12);
    assert_eq!(
        cfg["harmonic_reducer_torque_ripple_identification"]["residual_nm"],
        0.2
    );
    assert_eq!(
        cfg["calibration"]["repeat_tolerance_rad"],
        18f64.to_radians()
    );
    let header = crate::deployment::fault_limits::Overrides::read(&view)
        .unwrap()
        .render(include_str!(
            "../../../../../slave/s4_application/fault/detection_limits.h"
        ))
        .unwrap();
    assert!(header.contains("#define ENCODER_QUERY_US 750000u"));
    assert!(header.contains("#define FRICTION_BAND_C 8.0f"));
    for (kind, key) in [
        ("phase_current_offset", "adcOffsetTolerancePercent"),
        ("timing", "controlIrqIntervalLimitPercent"),
        ("timing", "focMaxOverruns"),
        ("adc", "adcRailPercent"),
        ("calibration_ff01", "encoderQueryMs"),
        ("calibration_ff86", "zeroStd"),
        ("calibration_ff47", "frictionResidualA"),
        ("calibration_ff66", "harmonicReducerTorqueRippleResidualNm"),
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
            == crate::model::canonical(&crate::project_schema::compact_project(
                &service.configuration
            )),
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
