use super::Workbench;
use crate::theme::*;
use eframe::egui::{self, RichText};
use rtcore::{AppCommand, Sample};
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
                && (sample.time - self.times[0] > 2.0 || self.times.len() > 8192)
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
    pub(crate) fn sampling_controls(&mut self, ui: &mut egui::Ui) {
        let ethercat = self.transport == rtlink::TransportKind::Ethercat;
        let mut hz = if ethercat {
            1_000_000.0 / self.ethercat.cycle_us as f64
        } else {
            self.sample_rate_hz as f64
        };
        let editable = !ethercat || (!self.ethercat.snapshot.running && !self.busy());
        let response = ui
            .add_enabled_ui(editable, |ui| {
                ui.add_sized(
                    [88.0, CONTROL_HEIGHT],
                    egui::DragValue::new(&mut hz)
                        .speed(1.0)
                        .range(if ethercat {
                            10.0..=4000.0
                        } else {
                            1.0..=rtcore::MAX_SAMPLE_RATE_HZ as f64
                        })
                        .max_decimals(1)
                        .suffix(" Hz"),
                )
            })
            .inner;
        let changed = response.changed();
        response
            .on_hover_text(if ethercat {
                "采样频率：每个 EtherCAT 通信周期采集一次；停止通信后可调整，设置与通信周期同步。"
            } else {
                "采样频率：上位机反馈采集的目标频率；实际速度取决于设备与连接，通信保活单独维持。"
            })
            .on_disabled_hover_text("停止 EtherCAT 通信后可调整采样频率。");
        if changed {
            self.sample_rate_meter = Default::default();
            if ethercat {
                self.ethercat.cycle_us = (1_000_000.0 / hz).round().clamp(250.0, 100_000.0) as u32;
                self.save_ethercat_preferences();
            } else {
                self.sample_rate_hz = hz.round() as u32;
                self.command(AppCommand::SetSampleRate(self.sample_rate_hz));
                if let Err(error) = rtstore::save_sample_rate_hz(self.sample_rate_hz) {
                    self.runtime_message(error, true);
                }
            }
        }
        let actual = self
            .sampling()
            .then(|| self.sample_rate_meter.hz(Instant::now()))
            .flatten();
        ui.label(
            RichText::new(actual.map_or_else(|| "— Hz".to_owned(), |hz| format!("{hz:.1} Hz")))
                .size(SMALL_SIZE)
                .color(muted(ui.ctx())),
        )
        .on_hover_text(
            "实际采样频率：最近两秒收到的采样点计算出的平均频率；无数据时不显示估算值。",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_frequency_uses_received_timestamps_and_expires() {
        let now = Instant::now();
        let mut meter = SampleRateMeter::default();
        assert_eq!(meter.hz(now), None);
        let samples: Vec<_> = (0..101)
            .map(|i| Sample {
                session: 1,
                time: i as f64 * 0.02,
                ..Default::default()
            })
            .collect();
        meter.observe(&samples, now);
        assert_eq!(meter.hz(now), Some(50.0));
        meter.observe(&samples[100..], now + Duration::from_secs(1));
        assert_eq!(meter.hz(now + Duration::from_secs(3)), None);
        meter.observe(
            &[Sample {
                session: 2,
                time: 0.0,
                ..Default::default()
            }],
            now,
        );
        assert_eq!(meter.hz(now), None);
    }

    #[test]
    fn invalid_and_repeated_samples_do_not_inflate_the_rate() {
        let now = Instant::now();
        let mut meter = SampleRateMeter::default();
        for time in [0.0, 0.0, f64::NAN, -1.0, 0.5, 1.0] {
            meter.observe(
                &[Sample {
                    time,
                    ..Default::default()
                }],
                now,
            );
        }
        assert_eq!(meter.hz(now), Some(2.0));
    }
}
