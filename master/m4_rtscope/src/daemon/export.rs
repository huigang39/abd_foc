use super::{RtscopeDaemonState, SampleRing};
use std::path::PathBuf;

pub(super) fn write_csv_snapshot(
    samples: &SampleRing,
    channels: &[String],
    path: Option<&str>,
) -> Result<PathBuf, String> {
    let out_path = match path {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => std::env::temp_dir().join("rtscope").join("capture.csv"),
    };
    samples.write_csv(channels, &out_path)?;
    Ok(out_path)
}

impl RtscopeDaemonState {
    pub fn export_csv(&mut self, path: Option<&str>) -> Result<PathBuf, String> {
        let out_path = write_csv_snapshot(&self.samples, &self.channels, path)?;
        self.last_export_path = Some(out_path.display().to_string());
        Ok(out_path)
    }
}

#[test]
fn exported_channel_names_roundtrip_through_inspect() {
    let mut state = RtscopeDaemonState::default();
    let name = "level, \"A\"";
    state.ingest(0., &[name.into()], &[1.]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/data.csv");
    state.export_csv(path.to_str()).unwrap();
    let doc = crate::cli::run(&[
        "inspect".into(),
        "--input".into(),
        path.display().to_string(),
    ])
    .unwrap();
    assert_eq!(doc["channels"][name]["mean"], 1.);
}
