use super::*;
use std::fs;

#[test]
fn ragged_columns_keep_the_original_timeline_and_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.json");
    fs::write(&path, json!({"columns":{"time_ms":[0,1,2],"angle_deg":[10],"position_mm":[1,2,3],"current_mode":[1,2],"optical [mW]":[3,4,5]}}).to_string()).unwrap();
    let args = [
        "analyze".into(),
        "--input".into(),
        path.display().to_string(),
    ];
    let doc = run(&args).unwrap();
    assert_eq!(doc["windowSamples"], 3);
    assert_eq!(doc["rateHz"], 1000.);
    assert_eq!(doc["channels"]["angle_deg"]["unit"], "deg");
    assert_eq!(doc["channels"]["angle_deg"]["count"], 1);
    assert_eq!(doc["channels"]["position_mm"]["unit"], "mm");
    assert_eq!(doc["channels"]["current_mode"]["unit"], "");
    assert_eq!(doc["channels"]["optical [mW]"]["unit"], "mW");
    assert!(doc["channels"].get("time_ms").is_none());
}

#[test]
fn fft_plot_and_analysis_use_the_same_peaks_and_clean_ascii_range_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.json");
    let svg_path = dir.path().join("chart.svg");
    let y: Vec<f64> = (0..128)
        .map(|i| (std::f64::consts::TAU * i as f64 / 16.).sin())
        .collect();
    fs::write(&path, json!({"columns":{"iq_a":y}}).to_string()).unwrap();
    let mut args = vec![
        "analyze".into(),
        "--input".into(),
        path.display().to_string(),
        "--rate-hz=128".into(),
        "--fft".into(),
    ];
    let report = run(&args).unwrap();
    let peaks = &report["channels"]["iq_a"]["fftPeaks"];
    assert_eq!(peaks[0]["freqHz"], 8.);
    args[0] = "plot".into();
    args.extend([
        "--output".into(),
        svg_path.display().to_string(),
        "--panel=iq_a".into(),
        "--fft-panel=iq_a".into(),
    ]);
    let plot = run(&args).unwrap();
    let spectrum = plot["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "fft")
        .unwrap();
    assert_eq!(spectrum["dominantPeaks"]["iq_a"], *peaks);
    let svg_text = fs::read_to_string(&svg_path).unwrap();
    assert!(!svg_text.contains('\u{2013}') && !svg_text.contains('\u{2014}'));
    assert!(svg_text.contains(" s ~ "));
    assert!(svg_text.contains(" A | "));
}

#[test]
fn removed_fault_and_warning_commands_report_spaced_unknown_command_error() {
    for cmd in ["fault", "warning"] {
        let err = run(&[cmd.into()]).unwrap_err();
        assert!(
            err.contains(&format!("\"{cmd}\"")),
            "expected quoted token in {err}"
        );
        assert!(
            err.contains(&format!(" \"{cmd}\"")),
            "expected space before quoted token in {err}"
        );
    }
    let cmds = schema()["commands"].as_array().unwrap().clone();
    assert!(
        !cmds
            .iter()
            .any(|c| c["name"] == "fault" || c["name"] == "warning")
    );
}
