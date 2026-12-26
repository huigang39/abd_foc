use serde_json::Value;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pendulum {
    pub axis: &'static str,
    pub position_rad: Option<f64>,
    pub zero_rad: f64,
    pub zero_label: &'static str,
    pub angle_rad: Option<f64>,
    pub velocity_rad_s: Option<f64>,
}

impl Pendulum {
    pub fn from_link(link: &Value) -> Self {
        let gravity = &link["gravity"];
        let finite = |v: &Value| v.as_f64().filter(|n| n.is_finite());
        let (zero_rad, zero_label) = if let Some(zero) = finite(&gravity["zeroAngleRad"]) {
            (
                zero,
                if gravity["phase"] == "pending_confirm" {
                    "预览下垂零位"
                } else {
                    "模型下垂零位"
                },
            )
        } else if let Some(reference) = finite(&gravity["referenceRad"]) {
            (reference, "采集基准")
        } else {
            (0., "编码器零位")
        };
        let tx = &link["txpdoValues"];
        let output = tx.get("output_position_rad").is_some()
            || tx.get("output_velocity_rad_s").is_some()
            || tx.get("motor_position_rad").is_none();
        let (axis, key, mask) = if output {
            ("输出轴", "output_position_rad", 2)
        } else {
            ("电机轴", "motor_position_rad", 1)
        };
        let valid = finite(&tx["valid_flags"]).is_none_or(|flags| flags as u8 & mask != 0);
        let position_rad = if link["connected"] == true && valid {
            finite(&tx[key])
        } else {
            None
        };
        let angle_rad = position_rad.map(|p| (p - zero_rad + PI).rem_euclid(TAU) - PI);
        let velocity_rad_s = position_rad.and_then(|_| {
            if output {
                finite(&tx["output_velocity_rad_s"])
            } else {
                finite(&tx["motor_velocity_rad_s"])
                    .or_else(|| finite(&tx["motor_velocity_rpm"]).map(|rpm| rpm * TAU / 60.))
            }
        });
        Self {
            axis,
            position_rad,
            zero_rad,
            zero_label,
            angle_rad,
            velocity_rad_s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn actual_position_is_independent_of_commands_and_wraps_across_turns() {
        let mut link = json!({
            "connected":true, "gravity":{"referenceRad":TAU - 0.1},
            "txpdoValues":{"output_position_rad":0.1,"motor_position_rad":2.0,"output_velocity_rad_s":-0.5,"valid_flags":3},
            "rxpdoValues":{"target":8.0}, "hostCommandValues":{"cmd_output_position_rad":3.0}
        });
        let frame = Pendulum::from_link(&link);
        assert!((frame.angle_rad.unwrap() - 0.2).abs() < 1e-9);
        assert_eq!(frame.velocity_rad_s, Some(-0.5));
        link["gravity"]["zeroAngleRad"] = json!(0.55);
        link["gravity"]["phase"] = json!("compensating");
        link["txpdoValues"]["output_position_rad"] = json!(0.1 - 3. * TAU);
        let frame = Pendulum::from_link(&link);
        assert!((frame.angle_rad.unwrap() + 0.45).abs() < 1e-9);
        assert_eq!(frame.zero_label, "模型下垂零位");
    }

    #[test]
    fn disconnected_or_invalid_samples_do_not_draw_a_phantom_arm() {
        let mut link = json!({"connected":false, "txpdoValues":{"output_position_rad":2.,"motor_position_rad":1.,"valid_flags":3.}});
        assert_eq!(Pendulum::from_link(&link).angle_rad, None);
        link["connected"] = json!(true);
        link["txpdoValues"]["valid_flags"] = json!(1.);
        assert_eq!(Pendulum::from_link(&link).position_rad, None);
        link["txpdoValues"]["output_position_rad"] = Value::Null;
        assert_eq!(Pendulum::from_link(&link).angle_rad, None);
        link["txpdoValues"] = json!({"motor_position_rad":-1., "output_velocity_rad_s":0.});
        assert_eq!(Pendulum::from_link(&link).angle_rad, None);
        link["txpdoValues"] = json!({"motor_position_rad":-1., "motor_velocity_rpm":30.});
        let frame = Pendulum::from_link(&link);
        assert_eq!(frame.axis, "电机轴");
        assert_eq!(frame.angle_rad, Some(-1.));
        assert!((frame.velocity_rad_s.unwrap() - PI).abs() < 1e-9);
    }
}
