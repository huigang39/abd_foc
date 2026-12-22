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
fn fft_plot_and_analysis_use_the_same_peaks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.json");
    let y: Vec<f64> = (0..128)
        .map(|i| (std::f64::consts::TAU * i as f64 / 16.).sin())
        .collect();
    fs::write(&path, json!({"columns":{"level":y}}).to_string()).unwrap();
    let mut args = vec![
        "analyze".into(),
        "--input".into(),
        path.display().to_string(),
        "--rate-hz=128".into(),
        "--fft".into(),
    ];
    let report = run(&args).unwrap();
    let peaks = &report["channels"]["level"]["fftPeaks"];
    assert_eq!(peaks[0]["freqHz"], 8.);
    args[0] = "plot".into();
    args.extend([
        "--output".into(),
        dir.path().join("chart.svg").display().to_string(),
        "--fft-panel=level".into(),
    ]);
    let plot = run(&args).unwrap();
    let spectrum = plot["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "fft")
        .unwrap();
    assert_eq!(spectrum["dominantPeaks"]["level"], *peaks);
}
