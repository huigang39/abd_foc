use super::*;

fn setup() -> (tempfile::TempDir, RtlinkDaemonState) {
    let dir = tempfile::tempdir().unwrap();
    let source = include_bytes!("../../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let raw = serde_json::from_slice(source).unwrap();
    let project = rtcode::build_view(&rtcode::project_schema::expand_project(&raw));
    let mut profile = rtcode::rtlink_profile::build_rtlink_profile(&project, None);
    profile["baseDir"] = json!(dir.path());
    let mut state = RtlinkDaemonState::initialize(None, None);
    state.apply_profile(serde_json::from_value(profile).unwrap(), None);
    state.begin_records(&json!("2")).unwrap();
    state.connected = true;
    state.mark_connected();
    (dir, state)
}

fn sample(s: &mut RtlinkDaemonState, t: f64, active: bool, stage: f64, progress: f64) {
    s.txpdo_values
        .insert("valid_flags".into(), if active { 16. } else { 0. });
    s.txpdo_values
        .insert("pending_calibration_confirm".into(), stage);
    s.txpdo_values
        .insert("calibration_progress".into(), progress);
    s.txpdo_values.insert("electrical_angle_rad".into(), t / 2.);
    s.queue_scope_sample(t);
    s.poll_workflows();
}

fn exports(root: &Path, s: &mut RtlinkDaemonState) -> Vec<PathBuf> {
    s.finish_records();
    let db_path = root
        .join(rt_shared::device_sn::DATA_DIR)
        .join(rt_shared::device_sn::DB_FILE);
    let model = s.device_model_key();
    let listing = recordings(&db_path, &model, "2", None, None).unwrap();
    listing["calibrations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|run| {
            let exported = recordings(&db_path, &model, "2", None, run["id"].as_i64()).unwrap();
            PathBuf::from(exported["exportedPath"].as_str().unwrap())
        })
        .collect()
}

#[test]
fn exported_custom_workflow_uses_the_recorded_profile_after_a_profile_change() {
    let (root, mut s) = setup();
    let id = "thermal";
    s.profile.workflows.push(json!({
        "id": id, "title": "A < B & C",
        "archive": { "name":"../thermal", "channels":["sensor,a", "b", "c", "d", "e", "f", "b"], "scatter":true },
        "poll":{"requireFeedback":true, "readyValue":9, "alternateReadyValue":7}
    }));
    s.profile.pdo.txpdo.push(
        serde_json::from_value(json!({
            "id":"sensor,a", "name":"temperature", "label":"Probe <A> & B", "unit":"K"
        }))
        .unwrap(),
    );
    s.start_workflow(id, None).unwrap();
    for (index, name) in ["sensor,a", "b", "c", "d", "e", "f"].iter().enumerate() {
        s.txpdo_values.insert((*name).into(), index as f64);
    }
    sample(&mut s, 0., false, 9., 100.);
    assert!(matches!(
        s.workflow_states[id],
        WorkflowPhase::Running { .. }
    ));
    sample(&mut s, 1., true, 9., 100.);
    assert!(matches!(
        s.workflow_states[id],
        WorkflowPhase::Running { .. }
    ));
    s.txpdo_values.remove("d");
    sample(&mut s, 2., false, 7., 100.);
    assert_eq!(s.workflow_states[id], WorkflowPhase::Committed);
    s.profile.workflows.clear();
    s.profile.pdo.txpdo.clear();
    let saved = exports(root.path(), &mut s).pop().unwrap();
    let db_path = root
        .path()
        .join(rt_shared::device_sn::DATA_DIR)
        .join(rt_shared::device_sn::DB_FILE);
    let list = recordings(&db_path, &s.device_model_key(), "2", None, None).unwrap();
    assert_eq!(list["calibrations"][0]["title"], "A < B & C");
    assert_eq!(
        saved.parent().unwrap(),
        root.path().join(rt_shared::device_sn::DATA_DIR)
    );
    let data = fs::read_to_string(saved.join("samples.csv")).unwrap();
    assert_eq!(data.lines().next(), Some("time_s,\"sensor,a\",b,c,d,e,f"));
    assert_eq!(data.lines().last(), Some("2.000000000,0,1,2,,4,5"));
    let svg = fs::read_to_string(saved.join("curve.svg")).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert!(
        doc.descendants()
            .any(|n| n.text() == Some("Probe <A> & B (K)"))
    );
    assert!(
        doc.descendants()
            .any(|n| n.text() == Some("校准特性曲线 · A < B & C"))
    );
    assert_eq!(
        doc.descendants()
            .filter(|n| n.has_tag_name("circle"))
            .count(),
        3
    );
}

#[test]
fn workflows_only_archive_declared_channels_and_ignore_invalid_samples() {
    let root = tempfile::tempdir().unwrap();
    let profile = DeviceProfile::default();
    let mut wf = json!({"id":"custom","poll":{"captureScatter":{"xChannel":"a","yChannel":"b"}}});
    assert!(Descriptor::resolve(&profile, &wf, None).is_none());
    wf["archive"] = json!({"channels":["txpdo.x","y"],"scatter":true});
    let spec = Descriptor::resolve(&profile, &wf, None).unwrap();
    let mut curve = Capture::new(root.path(), spec).unwrap();
    let keys = vec!["y".to_owned(), "x".to_owned()];
    curve.add_block(&keys, &[]);
    curve.add_block(&keys, &[2., f64::NAN]);
    curve.add_block(&keys, &[3., 4., 8.]);
    assert_eq!(curve.data, [3., 8., 4.]);
    assert!(curve.spec.scatter);
}

#[test]
fn only_the_completed_run_is_exported_once_even_before_confirmation() {
    let (root, mut s) = setup();
    sample(&mut s, 3., false, 0., 0.);
    for n in 1..=2 {
        s.start_workflow("electrical_zero", None).unwrap();
        sample(&mut s, 10., true, 1., 0.);
        sample(&mut s, 10.5, false, 5., 100.);
        sample(&mut s, 11., false, 5., 100.);
        assert_eq!(
            s.workflow_states["electrical_zero"],
            WorkflowPhase::PendingConfirm
        );
        s.confirm_workflow("electrical_zero").unwrap();
        s.poll_workflows();
        if n == 1 {
            assert!(s.archive.active.is_none());
            continue;
        }
        let folders = exports(root.path(), &mut s);
        assert_eq!(folders.len(), n);
        for folder in folders {
            let csv = fs::read_to_string(folder.join("samples.csv")).unwrap();
            assert!(csv.starts_with("time_s,electrical_angle_rad,motor_position_rad,"));
            assert_eq!(csv.lines().count(), 3);
            assert!(csv.contains("\n0.000000000,5,"));
            assert!(csv.contains("\n0.500000000,5.25,"));
            let svg = fs::read_to_string(folder.join("curve.svg")).unwrap();
            assert!(!svg.contains("NaN"));
            let doc = roxmltree::Document::parse(&svg).unwrap();
            assert!(doc.descendants().any(|n| n.has_tag_name("polyline")));
        }
    }
}

#[test]
fn friction_failure_quotes_the_title_and_explains_the_device_code() {
    let (root, mut s) = setup();
    s.start_workflow("friction_id", None).unwrap();
    sample(&mut s, 1., true, 81., 20.);
    s.txpdo_values.insert("error_code".into(), 0xff43 as f64);
    sample(&mut s, 2., false, 0., 0.);
    let failure = s
        .logs
        .iter()
        .find(|row| row.source == "calibration" && row.level == "error")
        .unwrap();
    assert_eq!(
        failure.message,
        "\"摩擦与齿槽辨识\"失败, 故障码 0xFF43, 电流或速度超过辨识限制."
    );
    assert!(exports(root.path(), &mut s).is_empty());
}

#[test]
fn failed_aborted_or_switched_projects_do_not_export() {
    let (root, mut s) = setup();
    for cause in ["fault", "discard", "switch", "disconnect", "timeout"] {
        s.txpdo_values.insert("fault_bits".into(), 0.);
        s.start_workflow("electrical_zero", None).unwrap();
        sample(&mut s, 1., true, 1., 20.);
        match cause {
            "fault" => {
                s.txpdo_values.insert("fault_bits".into(), 0x0810 as f64);
                sample(&mut s, 2., false, 5., 100.);
            }
            "discard" => s.discard_workflow("electrical_zero"),
            "switch" => {
                let mut other = s.profile.clone();
                other.name = "other-project".into();
                s.apply_profile(other, None);
            }
            "disconnect" => {
                let _ = execute_state_action(&mut s, "device.disconnect", &Value::Null);
            }
            _ => {
                let Some(WorkflowPhase::Running { started, .. }) =
                    s.workflow_states.get_mut("electrical_zero")
                else {
                    panic!()
                };
                *started -= Duration::from_secs(500);
                s.poll_workflows();
            }
        }
        assert!(s.archive.active.is_none(), "{cause}");
        if s.device_session.is_none() {
            s.begin_records(&json!("2")).unwrap();
            s.mark_connected();
        }
        s.txpdo_values.insert("valid_flags".into(), 0.);
        s.connected = true;
    }
    assert!(exports(root.path(), &mut s).is_empty());
}

#[test]
fn encoder_variant_is_preserved_and_save_errors_do_not_change_calibration() {
    let (root, mut s) = setup();
    s.start_workflow("encoder_joint", Some("output")).unwrap();
    sample(&mut s, 0., true, 9., 10.);
    sample(&mut s, 1., false, 17., 100.);
    let saved = exports(root.path(), &mut s).pop().unwrap();
    assert!(
        saved
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with("encoder_output")
    );
    let data = fs::read_to_string(saved.join("samples.csv")).unwrap();
    assert_eq!(data.lines().next(), Some("time_s,output_position_rad"));
    s.profile.base_dir = Some(saved.join("samples.csv"));
    assert!(s.begin_records(&json!("2")).is_err());
    s.start_workflow("encoder_joint", Some("motor")).unwrap();
    sample(&mut s, 2., true, 1., 1.);
    sample(&mut s, 3., false, 17., 100.);
    assert_eq!(s.workflow_states["encoder_joint"], WorkflowPhase::Committed);
    assert!(s.archive.active.is_none());
}

#[test]
fn observer_handoff_timeout_is_logged_and_does_not_save_a_curve() {
    let (root, mut s) = setup();
    s.start_workflow("encoder_joint", Some("all")).unwrap();
    sample(&mut s, 0., true, 0., 0.);
    s.txpdo_values.insert("error_code".into(), 0x6201 as f64);
    s.txpdo_values.insert(
        rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[ELECTRICAL_OFFSET_SLOT / 32].into(),
        (1u32 << (ELECTRICAL_OFFSET_SLOT % 32)) as f64,
    );
    sample(&mut s, 9.2, false, 0., 0.);
    assert_eq!(s.workflow_states["encoder_joint"], WorkflowPhase::Idle);
    let message = &s.logs.back().unwrap().message;
    assert!(message.contains("0x6201") && message.contains("无感控制锁定超时"));
    assert!(exports(root.path(), &mut s).is_empty());
}

#[test]
fn encoder_failure_stage_identifies_axis_independently_of_reason() {
    for (stage, axis) in [(0x36, "输出轴"), (0x3f, "电机轴")] {
        let (root, mut s) = setup();
        s.start_workflow("encoder_joint", Some("all")).unwrap();
        sample(&mut s, 0., true, 0., 0.);
        s.txpdo_values.insert("error_code".into(), 0xff04 as f64);
        sample(&mut s, 9.2, false, stage as f64, 0.);
        let message = &s.logs.back().unwrap().message;
        assert!(
            message.contains(axis)
                && message.contains("0xFF04")
                && message.contains("校准应答异常"),
            "{message}"
        );
        assert!(exports(root.path(), &mut s).is_empty());
    }
}

#[test]
fn torque_workflows_record_their_own_channels() {
    for (id, expected) in [
        (
            "harmonic_reducer_torque_ripple",
            "time_s,motor_position_rad,output_position_rad,load_torque_nm",
        ),
        (
            "load_torque_zero",
            "time_s,load_torque_nm,output_position_rad",
        ),
    ] {
        let (root, mut s) = setup();
        s.start_workflow(id, None).unwrap();
        sample(&mut s, 0., false, 5., 100.);
        assert!(matches!(
            s.workflow_states[id],
            WorkflowPhase::Running { .. }
        ));
        sample(&mut s, 1., true, 1., 1.);
        let Some(WorkflowPhase::Running { started, .. }) = s.workflow_states.get_mut(id) else {
            panic!("operation ended before a result")
        };
        *started -= Duration::from_secs(150);
        sample(
            &mut s,
            2.,
            false,
            if id == "load_torque_zero" { 0. } else { 5. },
            100.,
        );
        let saved = exports(root.path(), &mut s).pop().unwrap();
        let data = fs::read_to_string(saved.join("samples.csv")).unwrap();
        assert_eq!(data.lines().next(), Some(expected));
        let svg = fs::read_to_string(saved.join("curve.svg")).unwrap();
        assert!(roxmltree::Document::parse(&svg).is_ok());
    }
}

#[test]
fn friction_waits_for_the_device_report_and_exports_fit_and_measurements() {
    let (root, mut s) = setup();
    let stage = s
        .profile
        .workflows
        .iter()
        .find(|w| w["id"] == "friction_id")
        .unwrap()["poll"]["readyValue"]
        .as_f64()
        .unwrap();
    s.start_workflow("friction_id", None).unwrap();
    sample(&mut s, 0., true, 1., 1.);
    sample(&mut s, 1., false, stage, 100.);
    assert!(s.archive.active.is_some());
    s.sdo.friction = json!({"coulomb":0.2,"viscous":0.02,"positive":0.35,"negative":0.31,"bias":0.012,"width":0.3,"samples":[[6,0.34],[-6,-0.30]]});
    sample(&mut s, 2., false, stage, 100.);
    let saved = exports(root.path(), &mut s).pop().unwrap();
    let data = fs::read_to_string(saved.join("friction.csv")).unwrap();
    assert_eq!(
        data.lines().filter(|l| l.starts_with("fitted,")).count(),
        768
    );
    assert!(data.contains("measured,-6,-0.3\n"));
    let raw = fs::read_to_string(saved.join("samples.csv")).unwrap();
    assert_eq!(raw.lines().count(), 3);
    let svg = fs::read_to_string(saved.join("curve.svg")).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert_eq!(
        doc.descendants()
            .filter(|n| n.has_tag_name("circle"))
            .count(),
        2
    );
}

#[test]
fn friction_temperature_buttons_match_individual_device_bits() {
    let (_root, mut state) = setup();
    for mask in 0..=7u32 {
        state
            .txpdo_values
            .insert("completed_calibrations".into(), f64::from(16 | (mask << 8)));
        let row = state
            .serialize_workflows()
            .into_iter()
            .find(|w| w["id"] == "friction_id")
            .unwrap();
        assert_eq!(row["hasResult"], true);
        assert_eq!(row["calibrated"], mask == 7);
        assert_eq!(row["variants"][0]["calibrated"], mask == 7);
        if mask == 0 {
            assert_eq!(row["completedLabel"], "普通模型 · 0/3");
        } else {
            assert_eq!(
                row["completedLabel"],
                format!("已辨识 {}/3", mask.count_ones())
            );
        }
    }
    state
        .txpdo_values
        .insert("completed_calibrations".into(), 1040.);
    let row = state
        .serialize_workflows()
        .into_iter()
        .find(|w| w["id"] == "friction_id")
        .unwrap();
    assert_eq!(row["completedLabel"], "已辨识 1/3");
    assert_eq!(row["variants"].as_array().unwrap().len(), 4);
    for v in row["variants"].as_array().unwrap() {
        assert_eq!(v["calibrated"], v["id"] == "70");
    }
    state.start_workflow("friction_id", Some("70")).unwrap();
    assert_eq!(state.rxpdo_values.get("cal_command"), Some(&json!(147)));
}

#[test]
fn friction_start_checks_the_winding_before_sending_any_pulses() {
    for (point, high) in [("all", 40.), ("30", 40.), ("50", 60.), ("70", 80.)] {
        let (_root, mut s) = setup();
        s.txpdo_values.insert("valid_flags".into(), 239.);
        s.txpdo_values.insert("statusword".into(), 33.);
        let before = s.rxpdo_values.clone();
        for extra in [0.222263, 0.323233] {
            s.txpdo_values.insert("motor_temp_c".into(), high + extra);
            let err = s.start_workflow("friction_id", Some(point)).unwrap_err();
            assert!(err.contains("绕组温度") && err.contains(&format!("~{high} °C")));
            assert!(s.pending_flag_pulses.is_empty());
            assert!(s.archive.active.is_none());
            assert_eq!(s.rxpdo_values, before);
            assert!(s.running_calibration().is_none());
        }
        s.txpdo_values.insert("motor_temp_c".into(), high);
        s.start_workflow("friction_id", Some(point)).unwrap();
        assert!(!s.pending_flag_pulses.is_empty());
    }
}

#[test]
fn friction_early_rejection_distinguishes_stale_and_fresh_codes() {
    let (root, mut s) = setup();
    s.txpdo_values.insert("valid_flags".into(), 239.);
    s.txpdo_values.insert("motor_temp_c".into(), 39.98);
    s.txpdo_values.insert("error_code".into(), 0xff4e as f64);
    s.start_workflow("friction_id", Some("30")).unwrap();
    sample(&mut s, 1., false, 95., 0.);
    assert_eq!(s.running_calibration(), Some("friction_id"));
    s.txpdo_values.insert("error_code".into(), 0.);
    sample(&mut s, 2., false, 0., 0.);
    s.txpdo_values.insert("motor_temp_c".into(), 40.222263);
    s.txpdo_values.insert("error_code".into(), 0xff4e as f64);
    sample(&mut s, 3., false, 95., 0.);
    assert!(s.running_calibration().is_none());
    assert_eq!(s.rxpdo_values["cal_command"], 0x83);
    assert!(s.logs.iter().any(|row| row.message.contains("0xFF4E")
        && row.message.contains("40.22")
        && row.message.contains("冷却")));
    assert!(!s.logs.iter().any(|row| row.message.contains("超时")));
    assert!(exports(root.path(), &mut s).is_empty());
}
