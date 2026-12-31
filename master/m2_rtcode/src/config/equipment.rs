pub mod actuator {
    use serde::{Deserialize, Serialize};
    use serde_json::Value;

    pub const MAX_TORQUE_POINTS: usize = 32;
    pub const MAX_STALL_POINTS: usize = 32;

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct TorquePoint {
        pub current_a: f32,
        pub torque_nm: f32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct StallPoint {
        pub current_a: f32,
        pub duration_s: f32,
    }

    pub fn stall_curve(actuator: &Value) -> Result<Vec<StallPoint>, String> {
        let table = &actuator["stallCurve"];
        if table.is_null() {
            return Ok(Vec::new());
        }
        let points = table.as_array().ok_or("堵转数据必须是电流—时间表")?;
        if points.is_empty() {
            return Ok(Vec::new());
        }
        if points.len() > MAX_STALL_POINTS {
            return Err(format!("最多填写 {MAX_STALL_POINTS} 组堵转数据"));
        }
        let points: Vec<StallPoint> =
            serde_json::from_value(table.clone()).map_err(|_| "请填写有效的堵转电流和时间")?;
        if points.iter().any(|p| {
            !p.current_a.is_finite()
                || p.current_a <= 0.0
                || !p.duration_s.is_finite()
                || p.duration_s <= 0.0
        }) {
            return Err("堵转电流与允许时间须为大于 0 的有限值".into());
        }
        if points.windows(2).any(|p| p[0].current_a >= p[1].current_a) {
            return Err("堵转数据请按电流严格升序填写".into());
        }
        if points.windows(2).any(|p| p[0].duration_s < p[1].duration_s) {
            return Err("电流越大, 允许堵转时间不能更长".into());
        }
        Ok(points)
    }

    pub fn torque_calibration_enabled(actuator: &Value) -> bool {
        actuator["torqueCalibration"]
            .as_array()
            .is_some_and(|points| !points.is_empty())
    }

    pub fn initialize(project: &mut Value) {
        for actuator in project["catalog"]["actuators"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            let enabled = torque_calibration_enabled(actuator);
            if let Some(object) = actuator.as_object_mut() {
                object.insert("torqueCalibrationEnabled".into(), Value::Bool(enabled));
                object
                    .entry("stallCurve")
                    .or_insert_with(|| Value::Array(Vec::new()));
            }
        }
    }

    pub fn enabled_torque_curve(actuator: &Value) -> Result<Vec<TorquePoint>, String> {
        torque_curve(actuator)
    }

    pub fn torque_curve(actuator: &Value) -> Result<Vec<TorquePoint>, String> {
        let table = &actuator["torqueCalibration"];
        if table.is_null() {
            return Ok(Vec::new());
        }
        let points = table.as_array().ok_or("力矩标定必须是电流—输出轴力矩表")?;
        if points.is_empty() {
            return Ok(Vec::new());
        }
        if points.len() > MAX_TORQUE_POINTS {
            return Err(format!("最多填写 {MAX_TORQUE_POINTS} 个测量点"));
        }
        let points: Vec<TorquePoint> =
            serde_json::from_value(table.clone()).map_err(|_| "请填写有效的电流和力矩")?;
        if points.iter().any(|p| {
            !p.current_a.is_finite()
                || !p.torque_nm.is_finite()
                || (p.current_a == 0.0) != (p.torque_nm == 0.0)
                || (p.current_a < 0.0) != (p.torque_nm < 0.0)
        }) {
            return Err("电流与力矩须同号, 零点须同时为 0".into());
        }
        if points
            .windows(2)
            .any(|p| p[0].current_a >= p[1].current_a || p[0].torque_nm >= p[1].torque_nm)
        {
            return Err("按电流升序填写, 力矩须递增".into());
        }
        if points.iter().all(|p| p.current_a == 0.0) {
            return Err("至少填写一个非零测量点".into());
        }
        Ok(points)
    }

    pub fn torque_at_current(points: &[TorquePoint], current: f64) -> f64 {
        let nonzero: Vec<_> = points.iter().filter(|p| p.current_a != 0.0).collect();
        if nonzero.is_empty() {
            return current;
        }
        if nonzero.len() == 1 {
            return current * f64::from(nonzero[0].torque_nm) / f64::from(nonzero[0].current_a);
        }
        let mirrored = (current < 0.0 && nonzero[0].current_a > 0.0)
            || (current > 0.0 && nonzero.last().unwrap().current_a < 0.0);
        let value = if mirrored { -current } else { current };
        let mut branch: Vec<_> = nonzero
            .into_iter()
            .filter(|p| (p.current_a > 0.0) == (value > 0.0))
            .collect();
        if value < 0.0 {
            branch.reverse();
        }
        let (mut x, mut y) = (0.0_f64, 0.0_f64);
        let mut result = 0.0;
        for point in branch {
            let (next_x, next_y) = (f64::from(point.current_a), f64::from(point.torque_nm));
            result = next_y;
            if value.abs() <= next_x.abs() {
                result = y + (value - x) / (next_x - x) * (next_y - y);
                break;
            }
            (x, y) = (next_x, next_y);
        }
        if mirrored { -result } else { result }
    }

    pub fn current_at_torque(points: &[TorquePoint], torque: f64) -> f64 {
        let nonzero: Vec<_> = points.iter().filter(|p| p.torque_nm != 0.0).collect();
        if nonzero.is_empty() {
            return torque;
        }
        if nonzero.len() == 1 {
            return torque * f64::from(nonzero[0].current_a) / f64::from(nonzero[0].torque_nm);
        }
        let mirrored = (torque < 0.0 && nonzero[0].torque_nm > 0.0)
            || (torque > 0.0 && nonzero.last().unwrap().torque_nm < 0.0);
        let value = if mirrored { -torque } else { torque };
        let mut branch: Vec<_> = nonzero
            .into_iter()
            .filter(|p| (p.torque_nm > 0.0) == (value > 0.0))
            .collect();
        if value < 0.0 {
            branch.reverse();
        }
        let (mut x, mut y) = (0.0_f64, 0.0_f64);
        let mut result = 0.0;
        for point in branch {
            let (next_x, next_y) = (f64::from(point.torque_nm), f64::from(point.current_a));
            result = next_y;
            if value.abs() <= next_x.abs() {
                result = y + (value - x) / (next_x - x) * (next_y - y);
                break;
            }
            (x, y) = (next_x, next_y);
        }
        if mirrored { -result } else { result }
    }

    pub fn output_torque_per_amp(actuator: &Value) -> Option<f64> {
        if let Ok(points) = torque_curve(actuator)
            && let Some(first) = points
                .iter()
                .find(|p| p.current_a != 0.0 && p.torque_nm != 0.0)
        {
            let ratio = f64::from(first.torque_nm) / f64::from(first.current_a);
            if ratio.is_finite() && ratio > 0.0 {
                return Some(ratio);
            }
        }
        let motor = &actuator["motor"];
        let kt_motor = motor["torqueConstantNmA"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .or_else(|| {
                let poles = motor["polePairs"].as_f64()?;
                let flux = motor["fluxWb"].as_f64()?;
                (poles.is_finite() && poles > 0.0 && flux.is_finite() && flux > 0.0)
                    .then_some(1.5 * poles * flux)
            })?;
        let gear = actuator["reducer"]["ratio"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1.0);
        let kt_out = kt_motor * gear;
        (kt_out.is_finite() && kt_out > 0.0).then_some(kt_out)
    }

    pub fn selected(project: &Value) -> &Value {
        project["catalog"]["actuators"]
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|a| a["id"] == project["catalog"]["activeActuatorId"])
            })
            .unwrap_or(&Value::Null)
    }

    pub fn torque_calibrated(project: &Value) -> bool {
        enabled_torque_curve(selected(project)).is_ok_and(|points| !points.is_empty())
    }

    pub fn control_fields(project: &Value, fields: &Value) -> Value {
        let mut fields = fields.clone();
        let unit = if torque_calibrated(project) {
            "N·m"
        } else {
            "A"
        };
        for field in fields.as_array_mut().into_iter().flatten() {
            field["unit"] = match field["key"].as_str().unwrap_or("") {
                "velocityKp" | "pdKd" => format!("{unit}/(rad/s)"),
                "velocityKi" | "pdKp" => format!("{unit}/rad"),
                "profileTorqueSlopeNmS" => format!("{unit}/s"),
                "profileTorqueWindowNm" => unit.to_owned(),
                _ => continue,
            }
            .into();
        }
        fields
    }
}
