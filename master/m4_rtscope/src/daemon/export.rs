use super::{RtscopeDaemonState, SampleRing};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::PathBuf,
};

const CSV_BUF_BYTES: usize = 64 * 1024;

pub(super) fn write_csv_snapshot(
    samples: &SampleRing,
    channels: &[String],
    path: Option<&str>,
) -> Result<PathBuf, String> {
    let out_path = match path {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => std::env::temp_dir().join("rtscope").join("capture.csv"),
    };
    let save = || -> io::Result<()> {
        if let Some(parent) = out_path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        if channels.iter().any(|name| name.contains(['\r', '\n'])) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "通道名不能含换行符",
            ));
        }
        let mut csv = BufWriter::with_capacity(CSV_BUF_BYTES, File::create(&out_path)?);
        csv.write_all(b"time_s")?;
        for name in channels {
            if name.contains([',', '"']) {
                write!(csv, ",\"{}\"", name.replace('"', "\"\""))?;
            } else {
                write!(csv, ",{name}")?;
            }
        }
        csv.write_all(b"\n")?;
        let nrows = samples.len();
        let ncols = channels.len();
        for row_i in 0..nrows {
            write!(csv, "{:.6}", samples.time_at(row_i))?;
            for col in 0..ncols {
                if let Some(value) = samples.value_at(row_i, col).filter(|v| v.is_finite()) {
                    write!(csv, ",{value:.6}")?;
                } else {
                    csv.write_all(b",")?;
                }
            }
            csv.write_all(b"\n")?;
        }
        csv.flush()
    };
    save().map_err(|e| format!("导出 CSV 失败: {e}"))?;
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
