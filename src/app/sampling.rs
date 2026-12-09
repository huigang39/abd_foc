use super::Workbench;
use crate::gui;
use crate::theme::*;
use abd_core::{AppCommand, Sample};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct SampleRateMeter {
    session: Option<u64>,
    times: VecDeque<f64>,
    received_at: Option<Instant>,
}

impl SampleRateMeter {
    pub fn observe(&mut self, samples: &[Sample], now: Instant) {
        for sample in samples {
            if !sample.time.is_finite() || sample.time < 0.0 {
                continue;
            }
            if self.session != Some(sample.session)
                || self.times.back().is_some_and(|last| sample.time < *last)
            {
                self.times.clear();
                self.session = Some(sample.session);
            }
            if self.times.back() == Some(&sample.time) {
                continue;
            }
            self.times.push_back(sample.time);
            self.received_at = Some(now);
            while self.times.len() > 2
                && (sample.time - self.times[0] > 2.0
                    || self.times.len() > abd_core::MAX_SAMPLE_RATE_HZ as usize * 2 + 2)
            {
                self.times.pop_front();
            }
        }
    }

    pub fn hz(&self, now: Instant) -> Option<f64> {
        if now.saturating_duration_since(self.received_at?) > Duration::from_secs(2)
            || self.times.len() < 2
        {
            return None;
        }
        let elapsed = self.times.back()? - self.times.front()?;
        (elapsed > 0.0).then(|| (self.times.len() - 1) as f64 / elapsed)
    }
}

impl Workbench {
    pub(crate) fn sampling_frequency_control(&mut self, ui: &mut gui::Ui) {
        let ethercat = self.runtime.transport == rtlink::TransportKind::Ethercat;
        let mut hz = if ethercat {
            self.ethercat_frequency_hz()
        } else {
            self.runtime.sample_rate_hz as f64
        };
        let actual = self
            .sampling()
            .then(|| self.runtime.sample_rate_meter.hz(Instant::now()))
            .flatten();
        let display = actual.map_or_else(
            || "—".to_owned(),
            |hz| format!("{hz:.0}"),
        );
        let editable = !ethercat || (!self.runtime.ethercat.snapshot.running && !self.busy());
        let response = ui
            .native
            .number_input(
                &mut hz,
                if ethercat {
                    10.0..=10_000.0
                } else {
                    1.0..=abd_core::MAX_SAMPLE_RATE_HZ as f64
                },
            )
            .w(84)
            .h(CONTROL_HEIGHT)
            .decimals(1)
            .trim_zeros()
            .steppers_hidden()
            .idle_text(display)
            .commit_on_enter()
            .aria_label("采样频率")
            .disabled(!editable)
            .tooltip(if editable {
                "输入目标采样频率，按 Enter 确认；确认后显示实际采样频率。"
            } else {
                "实际采样频率；停止 EtherCAT 通信后可调整。"
            })
            .response();
        ui.native.text("Hz").text_size(SMALL_SIZE).muted();
        if response.changed() {
            self.runtime.sample_rate_meter = Default::default();
            if ethercat {
                self.set_ethercat_frequency_hz(hz);
            } else {
                self.runtime.sample_rate_hz = hz.round() as u32;
                self.command(AppCommand::SetSampleRate(self.runtime.sample_rate_hz));
                if let Err(error) = crate::store::save_sample_rate_hz(self.runtime.sample_rate_hz) {
                    self.runtime_message(error, true);
                }
            }
        }
    }

    pub(crate) fn sampling_controls(&mut self, ui: &mut gui::Ui) {
        self.sampling_frequency_control(ui);
        let ethercat = self.runtime.transport == rtlink::TransportKind::Ethercat;
        if ethercat {
            let label = self
                .runtime
                .ethercat
                .snapshot
                .cycle_stats
                .feedback_hz
                .map_or_else(|| "反馈 — Hz".to_owned(), |hz| format!("反馈 {hz:.0} Hz"));
            crate::widgets::info(
                ui,
                &format!("{label}\n根据固件反馈序号统计的新反馈频率，重复反馈不计为更新。"),
            );
        } else if self.runtime.transport == rtlink::TransportKind::Jlink {
            let enabled = !self.busy() && !self.runtime.snapshot.parameters.busy;
            let changed = ui.add_enabled_ui(enabled, |ui| {
                crate::widgets::segmented(ui, &mut self.runtime.high_speed_sampling, &[(false, "POLL"), (true, "HSS")])
            }).inner;
            if changed {
                self.command(AppCommand::SetHighSpeedSampling(self.runtime.high_speed_sampling));
                self.runtime.sample_rate_meter = Default::default();
                if let Err(error) = crate::store::save_high_speed_sampling(self.runtime.high_speed_sampling) {
                    self.runtime_message(error, true);
                }
            }
            let status = &self.runtime.snapshot.sampling;
            if let Some(warning) = &status.warning {
                let color = gui::color(warn(ui.ctx()));
                ui.native.icon(crate::toolkit::IconName::Info).text_color(color).tooltip(warning);
            }

        }
    }
}


