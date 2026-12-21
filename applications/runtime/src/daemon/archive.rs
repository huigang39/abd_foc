use super::*;
use crate::friction_curve;
use std::io::{self, BufWriter};

mod chart;
mod spec;
pub(super) use spec::Descriptor;

#[derive(Default)]
pub(super) struct Archive {
    active: Option<Run>,
}

struct Run {
    id: String,
    variant: Option<String>,
    first: i64,
    end: Option<i64>,
}

impl Archive {
    pub(super) fn start(&mut self, id: &str, variant: Option<&str>, first: i64) {
        self.active = Some(Run {
            id: id.to_owned(),
            variant: variant.map(str::to_owned),
            first,
            end: None,
        });
    }

    pub(super) fn cancel(&mut self) {
        self.active = None;
    }
}

pub(super) struct Capture {
    root: PathBuf,
    spec: Descriptor,
    indices: Vec<Option<usize>>,
    layout: Vec<String>,
    data: Vec<f64>,
}

impl Capture {
    pub(super) fn new(root: &Path, spec: Descriptor) -> Option<Self> {
        if spec.columns.is_empty() {
            return None;
        }
        Some(Self {
            root: root.to_owned(),
            spec,
            indices: Vec::new(),
            layout: Vec::new(),
            data: Vec::new(),
        })
    }

    fn rows(&self) -> std::slice::ChunksExact<'_, f64> {
        self.data.chunks_exact(self.spec.columns.len() + 1)
    }

    pub(super) fn add_block(&mut self, channels: &[String], block: &[f64]) {
        if channels != self.layout {
            self.layout = channels.to_owned();
            self.indices = self
                .spec
                .columns
                .iter()
                .map(|c| channels.iter().position(|id| id == &c.id).map(|i| i + 1))
                .collect();
        }
        for row in block.chunks_exact(channels.len() + 1) {
            if !row[0].is_finite() {
                continue;
            }
            let start = self.data.len();
            self.data.push(row[0]);
            self.data.extend(
                self.indices
                    .iter()
                    .map(|idx| idx.map_or(f64::NAN, |i| row[i])),
            );
            if !self.data[start + 1..].iter().any(|v| v.is_finite()) {
                self.data.truncate(start);
            }
        }
    }
}

impl RtlinkDaemonState {
    pub(super) fn finish_calibration_capture(&mut self) {
        let Some(run) = &mut self.archive.active else {
            return;
        };
        match self.workflow_states.get(&run.id) {
            Some(WorkflowPhase::Running { .. }) => return,
            Some(WorkflowPhase::PendingConfirm | WorkflowPhase::Committed) => {}
            _ => return self.archive.cancel(),
        }
        let Some(session) = &mut self.device_session else {
            return self.archive.cancel();
        };
        let end = *run.end.get_or_insert(session.count);
        let Some(wf) = self.profile.workflows.iter().find(|wf| wf["id"] == run.id) else {
            return self.archive.cancel();
        };
        let friction = workflow::friction_report(wf);
        if friction && self.parameters.friction.is_null() && self.parameters.running() {
            return;
        }
        let report = (friction && !self.parameters.friction.is_null())
            .then(|| self.parameters.friction.clone());
        let run = self.archive.active.take().unwrap();
        if let Some(spec) = Descriptor::resolve(&self.profile, wf, run.variant.as_deref()) {
            session.save_curve(run.id, run.variant, run.first, end, report, spec);
        }
    }
}

impl Capture {
    fn result_directory(&self) -> io::Result<PathBuf> {
        let root = &self.root;
        fs::create_dir_all(root)?;
        let (date, time) = format_local_wall_clock();
        let stamp = if date.is_empty() {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
                .to_string()
        } else {
            format!("{date}_{}", time.replace(':', "-"))
        };
        let folder = format!("{stamp}_{}", self.spec.folder_name());
        let mut path = root.join(&folder);
        let mut number = 1;
        loop {
            match fs::create_dir(&path) {
                Ok(()) => return Ok(path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    number += 1;
                    path = root.join(format!("{folder}_{number}"));
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub(super) fn save(mut self, report: Option<&Value>) -> io::Result<PathBuf> {
        let fit = report.and_then(friction_curve::fit);
        if self.data.is_empty() && fit.is_none() {
            return Err(io::Error::other("本次校准未采集到有效数据"));
        }
        let path = self.result_directory()?;
        if let Some(&start) = self.data.first() {
            let mut file = BufWriter::new(fs::File::create(path.join("samples.csv"))?);
            write!(file, "time_s")?;
            for col in &self.spec.columns {
                write_key(&mut file, &col.id)?;
            }
            writeln!(file)?;
            for row in self.data.chunks_exact_mut(self.spec.columns.len() + 1) {
                row[0] -= start;
                write!(file, "{:.9}", row[0])?;
                for value in &row[1..] {
                    write!(file, ",")?;
                    if value.is_finite() {
                        write!(file, "{value}")?;
                    }
                }
                writeln!(file)?;
            }
            file.flush()?;
        }
        if let Some(models) = report.and_then(|v| v["temperatures"].as_array()) {
            let mut file = BufWriter::new(fs::File::create(path.join("friction.csv"))?);
            writeln!(file, "series,output_speed_rad_s,iq_a,target_c,mean_c")?;
            for model in models {
                let Some(curve) = friction_curve::fit(model) else {
                    continue;
                };
                let target = &model["targetC"];
                let mean = &model["meanC"];
                for (name, points) in [("measured", &curve.samples), ("fitted", &curve.model)] {
                    for [x, y] in points {
                        writeln!(file, "{name},{x},{y},{target},{mean}")?;
                    }
                }
                chart::write_svg(
                    &path.join(format!("curve-{target}C.svg")),
                    &self,
                    Some(&curve),
                )?;
            }
            file.flush()?;
        } else if let Some(curve) = &fit {
            let mut file = BufWriter::new(fs::File::create(path.join("friction.csv"))?);
            write!(file, "series")?;
            for col in self.spec.columns.iter().take(2) {
                write_key(&mut file, &col.id)?;
            }
            writeln!(file)?;
            for (name, points) in [("measured", &curve.samples), ("fitted", &curve.model)] {
                for [x, y] in points {
                    writeln!(file, "{name},{x},{y}")?;
                }
            }
            file.flush()?;
        }
        chart::write_svg(&path.join("curve.svg"), &self, fit.as_ref())?;
        Ok(path)
    }
}

pub(super) fn write_key(out: &mut impl Write, key: &str) -> io::Result<()> {
    if key.contains([',', '"', '\r', '\n']) {
        write!(out, ",\"{}\"", key.replace('"', "\"\""))
    } else {
        write!(out, ",{key}")
    }
}

#[cfg(test)]
mod tests;
