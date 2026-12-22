use super::RtscopeDaemonState;
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::PathBuf,
};

impl RtscopeDaemonState {
    pub fn export_csv(&mut self, path: Option<&str>) -> Result<PathBuf, String> {
        let out_path = match path {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => std::env::temp_dir().join("rtscope").join("capture.csv"),
        };
        let save = || -> io::Result<()> {
            if let Some(parent) = out_path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            if self.channels.iter().any(|name| name.contains(['\r', '\n'])) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "通道名不能含换行符",
                ));
            }
            let mut csv = BufWriter::new(File::create(&out_path)?);
            write!(csv, "time_s")?;
            for name in &self.channels {
                if name.contains([',', '"']) {
                    write!(csv, ",\"{}\"", name.replace('"', "\"\""))?;
                } else {
                    write!(csv, ",{name}")?;
                }
            }
            writeln!(csv)?;
            for row_i in 0..self.samples.len() {
                write!(csv, "{:.6}", self.samples.time_at(row_i))?;
                for col in 0..self.channels.len() {
                    if let Some(value) = self.samples.value_at(row_i, col).filter(|v| v.is_finite())
                    {
                        write!(csv, ",{value:.6}")?;
                    } else {
                        csv.write_all(b",")?;
                    }
                }
                writeln!(csv)?;
            }
            csv.flush()
        };
        save().map_err(|e| format!("导出 CSV 失败: {e}"))?;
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
