use crate::ui::data_bind::DataContext;
use serde_json::Value;

pub(super) struct TimingPaths {
    pwm: String,
    divider: String,
    deadtime: String,
    mcu: String,
    adc_bits: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TriggerMode {
    Stm32Hrtim,
    HpmPwmv2,
    Psc3Tcpwm,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Timing {
    pub(super) pwm_hz: f64,
    pub(super) divider: u32,
    pub(super) deadtime_ns: f64,
    pub(super) trigger_mode: TriggerMode,
    pub(super) adc_trigger_offset_ns: f64,
    pub(super) adc_conversion_us: f64,
}

fn format_freq(hz: f64) -> String {
    if hz >= 1e6 {
        format!("{:.2} MHz", hz / 1e6)
    } else if hz >= 1e3 {
        format!("{:.1} kHz", hz / 1e3)
    } else {
        format!("{hz:.0} Hz")
    }
}

impl Timing {
    pub(super) fn trigger_summary(self) -> String {
        match self.trigger_mode {
            TriggerMode::Stm32Hrtim => {
                format!("谷底 V₀+{:.0} ns 触发 (HRTIM)", self.adc_trigger_offset_ns)
            }
            TriggerMode::HpmPwmv2 => {
                format!("谷底 V₀+{:.0} ns 触发 (PWMV2)", self.adc_trigger_offset_ns)
            }
            TriggerMode::Psc3Tcpwm => "谷底 V₀ 触发 (TCPWM)".into(),
        }
    }

    pub(super) fn summary_text(self, isr_name: &str) -> String {
        let t_pwm_us = 1_000_000.0 / self.pwm_hz;
        let foc_hz = self.pwm_hz / f64::from(self.divider);
        format!(
            "PWM {} ({t_pwm_us:.1} μs) · {isr_name} {} ({}分频) · 死区 {:.0} ns · {}",
            format_freq(self.pwm_hz),
            format_freq(foc_hz),
            self.divider,
            self.deadtime_ns,
            self.trigger_summary()
        )
    }

    pub(super) fn carrier_at(self, u: f32) -> f32 {
        1.0 - (1.0 - 2.0 * u.rem_euclid(1.0)).abs()
    }

    pub(super) fn carrier_v0_level(self) -> f32 {
        0.0
    }

    pub(super) fn compare_level(self, duty: f32) -> f32 {
        1.0 - duty
    }
}

fn phase_sample_cycles(dc: &DataContext<'_>) -> f64 {
    dc.resolve_ref("$code/configuration/instances/hw-peripherals/parameters/resources")
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["preset"].as_str() == Some("phase-current"))
                .and_then(|r| r["settings"]["sampleCycles"].as_f64())
        })
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.5)
}

impl TimingPaths {
    pub(super) fn new(block: &Value) -> Self {
        let path = |key: &str, default: &str| block[key].as_str().unwrap_or(default).to_owned();
        Self {
            pwm: path("pwmHzPath", "$code/project/board/power/pwmHz"),
            divider: path(
                "dividerPath",
                "$code/configuration/instances/hw-peripherals/parameters/currentLoopDivider",
            ),
            deadtime: path("deadtimePath", "$code/project/board/power/deadtimeNs"),
            mcu: path("mcuPath", "$code/configuration/target/mcu"),
            adc_bits: path("adcBitsPath", "$code/project/board/power/adcBits"),
        }
    }

    pub(super) fn read(&self, dc: &DataContext<'_>) -> Timing {
        let field = |key: &str| dc.resolve_ref(key).as_f64().filter(|v| v.is_finite());
        let pwm_hz = field(&self.pwm).filter(|&v| v >= 100.).unwrap_or(20_000.);
        let divider = field(&self.divider)
            .unwrap_or(1.)
            .round()
            .clamp(1., 65_536.) as u32;
        let deadtime_ns = field(&self.deadtime).filter(|&v| v >= 0.).unwrap_or(500.);
        let mcu = dc
            .resolve_ref(&self.mcu)
            .as_str()
            .unwrap_or("")
            .to_ascii_uppercase();
        let trigger_mode = if mcu.starts_with("HPM5E") {
            TriggerMode::HpmPwmv2
        } else if mcu.starts_with("PSC3") {
            TriggerMode::Psc3Tcpwm
        } else {
            TriggerMode::Stm32Hrtim
        };
        let adc_bits = field(&self.adc_bits)
            .filter(|&v| (8.0..=16.0).contains(&v))
            .unwrap_or(14.0);
        let (adc_trigger_offset_ns, adc_conversion_us) = match trigger_mode {
            TriggerMode::Stm32Hrtim => {
                let offset_ns = ((deadtime_ns + 200.0) / 5.0).floor() * 5.0;
                let sample_cyc = phase_sample_cycles(dc);
                let conv_us = ((sample_cyc + 0.5 * adc_bits + 0.5) * 2.0) * 0.04;
                (offset_ns, conv_us.clamp(0.4, 8.0))
            }
            TriggerMode::HpmPwmv2 => (5.0, 2.2),
            TriggerMode::Psc3Tcpwm => (0.0, 0.8),
        };
        Timing {
            pwm_hz,
            divider,
            deadtime_ns,
            trigger_mode,
            adc_trigger_offset_ns,
            adc_conversion_us,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn divided_carrier_and_custom_paths_follow_project_changes() {
        let code = json!({
            "project": {"board":{"power":{"pwmHz":100_000,"deadtimeNs":300,"adcBits":14}}},
            "configuration": {
                "target": {"mcu": "STM32H745"},
                "instances":{"hw-peripherals":{"parameters":{"currentLoopDivider":5}}}
            },
            "custom": {"pwm":50000,"div":3.0,"dt":250}
        });
        let mut dc = DataContext {
            code: &code,
            scope: &Value::Null,
            ui: &Value::Null,
            link_fast: &Value::Null,
            link_full: &Value::Null,
            aliases: &Value::Null,
        };
        let defaults = TimingPaths::new(&Value::Null);
        let timing = defaults.read(&dc);
        assert_eq!(timing.pwm_hz / f64::from(timing.divider), 20_000.);
        assert_eq!(timing.deadtime_ns, 300.);
        assert_eq!(timing.trigger_mode, TriggerMode::Stm32Hrtim);
        assert_eq!(timing.adc_trigger_offset_ns, 500.);
        assert!((timing.adc_conversion_us - 0.72).abs() < 1e-6);

        let paths = TimingPaths::new(&json!({
            "pwmHzPath": "$code/custom/pwm", "dividerPath": "$code/custom/div",
            "deadtimePath": "$code/custom/dt"
        }));
        let custom = paths.read(&dc);
        assert_eq!(custom.pwm_hz, 50_000.);
        assert_eq!(custom.divider, 3);
        assert_eq!(custom.deadtime_ns, 250.);
        assert_eq!(custom.adc_trigger_offset_ns, 450.);

        let hpm_code = json!({
            "project": {"board":{"power":{"pwmHz":20_000,"deadtimeNs":400}}},
            "configuration": {"target": {"mcu": "HPM5E31"}}
        });
        dc.code = &hpm_code;
        let hpm = defaults.read(&dc);
        assert_eq!(hpm.trigger_mode, TriggerMode::HpmPwmv2);
        assert_eq!(hpm.adc_trigger_offset_ns, 5.0);

        let psc_code = json!({
            "project": {"board":{"power":{"pwmHz":50_000,"deadtimeNs":80}}},
            "configuration": {"target": {"mcu": "PSC3M5"}}
        });
        dc.code = &psc_code;
        let psc = defaults.read(&dc);
        assert_eq!(psc.trigger_mode, TriggerMode::Psc3Tcpwm);
        assert_eq!(psc.adc_trigger_offset_ns, 0.0);
        assert_eq!(psc.carrier_v0_level(), 0.0);
        for mode_timing in [timing, hpm, psc] {
            let d = 0.72_f32;
            let u_rise = 0.5 * (1.0 - d);
            let u_fall = 0.5 * (1.0 + d);
            assert_eq!(mode_timing.carrier_v0_level(), 0.0);
            assert_eq!(mode_timing.carrier_at(0.0), 0.0);
            assert_eq!(mode_timing.carrier_at(0.5), 1.0);
            assert!((mode_timing.carrier_at(u_rise) - mode_timing.compare_level(d)).abs() < 1e-6);
            assert!((mode_timing.carrier_at(u_fall) - mode_timing.compare_level(d)).abs() < 1e-6);
        }

        dc.code = &Value::Null;
        let fallback = defaults.read(&dc);
        assert_eq!(fallback.pwm_hz, 20_000.);
        assert_eq!(fallback.divider, 1);
        assert_eq!(fallback.deadtime_ns, 500.);
        assert_eq!(fallback.adc_trigger_offset_ns, 700.);
        assert_eq!(
            fallback.summary_text("FOC 中断"),
            "PWM 20.0 kHz (50.0 μs) · FOC 中断 20.0 kHz (1分频) · 死区 500 ns · 谷底 V₀+700 ns 触发 (HRTIM)"
        );
        assert_eq!(
            timing.summary_text("FOC 中断"),
            "PWM 100.0 kHz (10.0 μs) · FOC 中断 20.0 kHz (5分频) · 死区 300 ns · 谷底 V₀+500 ns 触发 (HRTIM)"
        );
    }
}
