use super::*;
use rtcore::Project;
use std::fs;
#[test]
fn project_roundtrip_keeps_configuration() {
    let path = std::env::temp_dir().join(format!("foc-test-{}.json", std::process::id()));
    let mut p = Project::example();
    p.peripherals.current_count = 2;
    p.peripherals.current_adc[0].sample_cycles = 8.5;
    p.peripherals.uart_parity = "even".into();
    p.peripherals.temperatures.push(rtcore::TemperatureInput {
        location: "motor_uv".into(),
        sensor: "custom".into(),
        pin: "PC2".into(),
        adc: rtcore::AdcInput {
            instance: "ADC2".into(),
            channel: "INP12".into(),
            sample_cycles: 16.5,
        },
    });
    save_project(&path, &p).unwrap();
    assert_eq!(load_project(&path).unwrap(), p);
    let _ = fs::remove_file(path);
}
#[test]
fn original_configuration_roundtrip_preserves_extra_parameters() {
    let path = std::env::temp_dir().join(format!("foc-reference-{}.json", std::process::id()));
    let mut project = Project::reference_example();
    let config = project.configuration.as_mut().unwrap();
    config.set_parameter("alg-filter","children",serde_json::json!([{
            "id":"load_torque_low_pass","type":"load_torque_low_pass","name":"Filter","compiled":true,"enabled":true,"routing":{"source":"sensor.torque"},"parameters":{"cutoffHz":75}
        }]));
    config.0["design"]["retainedContract"] =
        serde_json::json!({"signal":"sensor.output_angle","scale":0.125});
    save_project(&path, &project).unwrap();
    assert_eq!(load_project(&path).unwrap(), project);
    write_atomic(
        &path,
        &serde_json::to_vec(&project.configuration_document()).unwrap(),
    )
    .unwrap();
    let imported = load_project(&path).unwrap();
    assert_eq!(
        imported.configuration_document(),
        project.configuration_document()
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn invalid_numeric_draft_does_not_replace_saved_project() {
    let path = std::env::temp_dir().join(format!("foc-invalid-{}.json", std::process::id()));
    let original = Project::example();
    save_project(&path, &original).unwrap();
    let mut invalid = original.clone();
    invalid.motor.resistance_ohm = f64::NAN;
    assert!(save_project(&path, &invalid).is_err());
    assert_eq!(load_project(&path).unwrap(), original);
    fs::remove_file(path).unwrap();
}

#[test]
fn legacy_project_loads_default_peripherals() {
    let original = Project::example();
    let mut json = serde_json::to_value(&original).unwrap();
    json.as_object_mut().unwrap().remove("peripherals");
    let loaded: Project = serde_json::from_value(json).unwrap();
    assert_eq!(loaded, original);
}

#[test]
fn parallel_saves_use_distinct_temporary_files() {
    let root = std::env::temp_dir().join(format!("foc-parallel-{}", std::process::id()));
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(12));
    let workers: Vec<_> = (0..12)
        .map(|index| {
            let path = root.join(format!("{index}.json"));
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let project = Project::example();
                barrier.wait();
                save_project(&path, &project).unwrap();
                assert_eq!(load_project(&path).unwrap(), project);
                fs::remove_file(path).unwrap();
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    fs::remove_dir(root).unwrap();
}
