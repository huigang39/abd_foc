//! The timing diagram reads project settings once per snapshot change.

use rtstudio_ui::data_bind::DataContext;
use serde_json::Value;

pub(super) struct TimingPaths {
    pwm: String,
    divider: String,
    deadtime: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Timing {
    pub(super) pwm_hz: f64,
    pub(super) divider: u32,
    pub(super) deadtime_ns: f64,
}

impl TimingPaths {
    pub(super) fn new(block: &Value) -> Self {
        let path = |key: &str, default: &str| block[key].as_str().unwrap_or(default).to_owned();
        Self {
            pwm: path("pwmHzPath", "$code/v3/board/power/pwmHz"),
            divider: path(
                "dividerPath",
                "$code/configuration/instances/hw-peripherals/parameters/currentLoopDivider",
            ),
            deadtime: path("deadtimePath", "$code/v3/board/power/deadtimeNs"),
        }
    }

    pub(super) fn read(&self, dc: &DataContext<'_>) -> Timing {
        let field = |key: &str| dc.resolve_ref(key).as_f64().filter(|v| v.is_finite());
        Timing {
            pwm_hz: field(&self.pwm).filter(|&v| v >= 100.).unwrap_or(20_000.),
            divider: field(&self.divider)
                .unwrap_or(1.)
                .round()
                .clamp(1., 65_536.) as u32,
            deadtime_ns: field(&self.deadtime).filter(|&v| v >= 0.).unwrap_or(500.),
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
            "v3": {"board":{"power":{"pwmHz":100_000,"deadtimeNs":300}}},
            "configuration": {"instances":{"hw-peripherals":{"parameters":{"currentLoopDivider":5}}}},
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
        let paths = TimingPaths::new(&json!({
            "pwmHzPath": "$code/custom/pwm", "dividerPath": "$code/custom/div",
            "deadtimePath": "$code/custom/dt"
        }));
        assert_eq!(
            paths.read(&dc),
            Timing {
                pwm_hz: 50_000.,
                divider: 3,
                deadtime_ns: 250.
            }
        );
        dc.code = &Value::Null;
        assert_eq!(
            paths.read(&dc),
            Timing {
                pwm_hz: 20_000.,
                divider: 1,
                deadtime_ns: 500.
            }
        );
    }
}
