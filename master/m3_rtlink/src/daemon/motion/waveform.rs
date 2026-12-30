use super::{catalog::MotionQuantity, *};
use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub struct ParametricWaveChannel {
    pub shape: String,
    pub amplitude: f64,
    pub offset: f64,
    pub frequency_hz: f64,
    pub duty_pct: f64,
    pub phase_deg: f64,
}

impl Default for ParametricWaveChannel {
    fn default() -> Self {
        Self {
            shape: "sine".into(),
            amplitude: 0.0,
            offset: 0.0,
            frequency_hz: 1.0,
            duty_pct: 50.0,
            phase_deg: 0.0,
        }
    }
}

impl ParametricWaveChannel {
    pub fn normalize_shape(raw: &str) -> &'static str {
        match raw.trim().to_ascii_lowercase().as_str() {
            "square" | "rect" => "square",
            "triangle" | "tri" => "triangle",
            _ => "sine",
        }
    }

    pub fn update_from_json(&mut self, patch: &serde_json::Map<String, Value>) {
        if let Some(s) = patch.get("shape").and_then(Value::as_str) {
            self.shape = Self::normalize_shape(s).to_owned();
        }
        if let Some(v) = patch.get("amplitude").and_then(as_f64) {
            self.amplitude = v.max(0.0);
        }
        if let Some(v) = patch.get("offset").and_then(as_f64) {
            self.offset = v;
        }
        if let Some(v) = patch.get("frequencyHz").and_then(as_f64) {
            self.frequency_hz = v.clamp(0.01, 500.0);
        }
        if let Some(v) = patch.get("dutyPct").and_then(as_f64) {
            self.duty_pct = v.clamp(0.0, 100.0);
        }
        if let Some(v) = patch.get("phaseDeg").and_then(as_f64) {
            self.phase_deg = v.clamp(-360.0, 360.0);
        }
    }

    pub fn eval_at(&self, t_s: f64) -> Option<f64> {
        if self.shape == "none" {
            return None;
        }
        let t = t_s.max(0.0);
        let phase0 = self.phase_deg.to_radians() / std::f64::consts::TAU;
        let val = match self.shape.as_str() {
            "sine" => {
                let f0 = self.frequency_hz.max(0.01);
                self.offset + self.amplitude * (std::f64::consts::TAU * (f0 * t + phase0)).sin()
            }
            "square" => {
                let u = (self.frequency_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let duty = (self.duty_pct / 100.0).clamp(0.01, 0.99);
                self.offset
                    + if u < duty {
                        self.amplitude
                    } else {
                        -self.amplitude
                    }
            }
            "triangle" => {
                let u = (self.frequency_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let rise = (self.duty_pct / 100.0).clamp(0.0, 1.0);
                let tri = if rise <= 1e-4 {
                    1.0 - 2.0 * u
                } else if rise >= 0.9999 {
                    -1.0 + 2.0 * u
                } else if u < rise {
                    -1.0 + 2.0 * (u / rise)
                } else {
                    1.0 - 2.0 * ((u - rise) / (1.0 - rise))
                };
                self.offset + self.amplitude * tri
            }
            _ => return None,
        };
        Some(val)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "shape": self.shape,
            "amplitude": self.amplitude,
            "offset": self.offset,
            "frequencyHz": self.frequency_hz,
            "dutyPct": self.duty_pct,
            "phaseDeg": self.phase_deg
        })
    }

    pub fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.shape.hash(h);
        self.amplitude.to_bits().hash(h);
        self.offset.to_bits().hash(h);
        self.frequency_hz.to_bits().hash(h);
        self.duty_pct.to_bits().hash(h);
        self.phase_deg.to_bits().hash(h);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaveChannel {
    Target,
    VelocityFf,
    TorqueFf,
}

impl WaveChannel {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "target" => Ok(Self::Target),
            "velocityFf" | "velocity_ff" => Ok(Self::VelocityFf),
            "torqueFf" | "torque_ff" => Ok(Self::TorqueFf),
            other => Err(format!("未知波形通道: {other}")),
        }
    }

    const fn canonical_key(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::VelocityFf => "velocityFf",
            Self::TorqueFf => "torqueFf",
        }
    }
}

pub(super) fn round_captured_offset(value: f64) -> f64 {
    let rounded = if value.abs() < 1e11 {
        (value * 10_000.0).round() / 10_000.0
    } else {
        value
    };
    if rounded.abs() < 1e-12 { 0.0 } else { rounded }
}

pub(super) fn format_offset_number(value: f64) -> String {
    if !value.is_finite() || value.abs() < 1e-12 {
        return "0".into();
    }
    let mut s = format!("{value:.4}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" { "0".into() } else { s }
}

impl RtlinkDaemonState {
    pub(super) fn read_live_quantity_feedback(
        &self,
        quantity: MotionQuantity,
        unit: &str,
    ) -> Result<(f64, &'static str, &'static str), String> {
        let tx = &self.txpdo_values;
        match quantity {
            MotionQuantity::Position => {
                if tx
                    .get("valid_flags")
                    .is_some_and(|v| !v.is_finite() || (*v as u32 & 2) == 0)
                    && !self.sensorless_active()
                {
                    return Err("输出轴位置反馈无效, 无法设为偏置".into());
                }
                let pos_rad = tx
                    .get("output_position_rad")
                    .copied()
                    .filter(|v| v.is_finite())
                    .ok_or("未读取到输出轴位置反馈, 无法设为偏置")?;
                let val = match unit {
                    "rad" | "" => pos_rad,
                    "deg" => pos_rad.to_degrees(),
                    _ => return Err(format!("位置单位 ({unit}) 与输出轴位置反馈不匹配")),
                };
                Ok((val, "output_position_rad", "当前位置"))
            }
            MotionQuantity::Velocity => {
                let vel_rad_s = tx
                    .get("output_velocity_rad_s")
                    .copied()
                    .filter(|v| v.is_finite())
                    .ok_or("未读取到输出轴速度反馈, 无法设为偏置")?;
                let val = match unit {
                    "rad/s" | "" => vel_rad_s,
                    "rpm" => vel_rad_s * (60.0 / std::f64::consts::TAU),
                    "deg/s" => vel_rad_s.to_degrees(),
                    _ => return Err(format!("速度单位 ({unit}) 与输出轴速度反馈不匹配")),
                };
                Ok((val, "output_velocity_rad_s", "当前速度"))
            }
            MotionQuantity::Effort => match unit {
                "A" | "mA" => {
                    let iq_a = tx
                        .get("iq_a")
                        .copied()
                        .filter(|v| v.is_finite())
                        .ok_or("未读取到 q 轴电流反馈, 无法设为偏置")?;
                    let val = if unit == "mA" { iq_a * 1000.0 } else { iq_a };
                    Ok((val, "iq_a", "当前电流"))
                }
                "N·m" | "Nm" | "N.m" => {
                    let valid_flags = tx
                        .get("valid_flags")
                        .copied()
                        .filter(|v| v.is_finite())
                        .map(|v| v as u32);
                    let load_ok = valid_flags.is_none_or(|f| (f & 4) != 0);
                    let em_ok = valid_flags.is_none_or(|f| (f & 128) != 0);
                    if load_ok
                        && let Some(v) = tx.get("load_torque_nm").copied().filter(|v| v.is_finite())
                    {
                        return Ok((v, "load_torque_nm", "当前力矩"));
                    }
                    if em_ok
                        && let Some(v) = tx.get("em_torque_nm").copied().filter(|v| v.is_finite())
                    {
                        return Ok((v, "em_torque_nm", "当前力矩"));
                    }
                    Err("当前力矩反馈无效, 无法设为偏置".into())
                }
                _ => Err(format!("力矩/电流单位 ({unit}) 与当前反馈不匹配")),
            },
            MotionQuantity::Other => Err("当前控制模式无对应实时反馈量, 无法设为偏置".into()),
        }
    }

    pub(super) fn read_live_command_feedback(
        &self,
        quantity: MotionQuantity,
        unit: &str,
    ) -> Result<(f64, &'static str, &'static str), String> {
        let (raw, source, base_label) = self.read_live_quantity_feedback(quantity, unit)?;
        let factor = self.quantity_shaft_scale(quantity, unit);
        let label = if self.command_shaft == CommandShaft::Motor {
            match quantity {
                MotionQuantity::Position => "当前电机轴位置",
                MotionQuantity::Velocity => "当前电机轴速度",
                MotionQuantity::Effort if Self::is_torque_unit(unit) => "当前电机轴力矩",
                _ => base_label,
            }
        } else {
            base_label
        };
        Ok((raw * factor, source, label))
    }

    pub(in crate::daemon) fn capture_waveform_offset(
        &mut self,
        params: &Value,
    ) -> Result<Value, String> {
        if !self.connected {
            return Err("尚未连接设备, 无法读取当前值".into());
        }
        if self.external_device.is_some() {
            return Err("当前设备不支持波形激励".into());
        }
        if let Some(req_sid) = params.get("deviceSessionId").filter(|v| !v.is_null())
            && *req_sid != json!(self.device_session.as_ref().map(|s| s.id))
        {
            return Err("设备会话已切换, 未修改偏置".into());
        }
        if let Some(req_mode) = params.get("expectedMode").filter(|v| !v.is_null())
            && as_f64(req_mode) != Some(self.motion_mode() as f64)
        {
            return Err("控制模式已切换, 未修改偏置".into());
        }
        if !self.fresh_feedback(Instant::now()) {
            return Err("当前反馈缺失或已超时, 未修改偏置".into());
        }
        if self.feedback_calibrating() {
            return Err("设备正在校准, 当前反馈无效, 未修改偏置".into());
        }

        let channel = WaveChannel::parse(params["channel"].as_str().unwrap_or("target"))?;
        let mode = self.motion_mode();
        let catalog = self.active_motion_catalog();
        let (has_vel_ff, has_trq_ff) = catalog.feedforward(mode);
        let (quantity, unit, channel_label) = match channel {
            WaveChannel::Target => {
                let (raw_unit, _) = catalog.target(mode);
                let quantity = catalog.target_quantity(mode);
                let unit = if !raw_unit.is_empty() {
                    raw_unit.to_owned()
                } else {
                    match quantity {
                        MotionQuantity::Position => "rad".to_owned(),
                        MotionQuantity::Velocity => "rad/s".to_owned(),
                        MotionQuantity::Effort => catalog.effort_unit.clone(),
                        MotionQuantity::Other => String::new(),
                    }
                };
                let label = match (quantity, unit.as_str()) {
                    (MotionQuantity::Position, _) => "目标位置",
                    (MotionQuantity::Velocity, _) => "目标速度",
                    (MotionQuantity::Effort, "N·m" | "Nm" | "N.m") => "目标力矩",
                    (MotionQuantity::Effort, "A" | "mA") => "目标电流",
                    _ => "目标值",
                };
                (quantity, unit, label)
            }
            WaveChannel::VelocityFf => {
                if !has_vel_ff {
                    return Err("当前控制模式不支持速度前馈通道".into());
                }
                (MotionQuantity::Velocity, "rad/s".to_owned(), "前馈速度")
            }
            WaveChannel::TorqueFf => {
                if !has_trq_ff {
                    return Err("当前控制模式不支持力矩/电流前馈通道".into());
                }
                let unit = catalog.effort_unit.clone();
                let label = if matches!(unit.as_str(), "N·m" | "Nm" | "N.m") {
                    "前馈力矩"
                } else {
                    "前馈电流"
                };
                (MotionQuantity::Effort, unit, label)
            }
        };

        let (raw_value, source, value_label) = self.read_live_command_feedback(quantity, &unit)?;
        if !(raw_value as f32).is_finite() {
            return Err("当前反馈数值无效, 未修改偏置".into());
        }
        let offset = round_captured_offset(raw_value);
        let formatted = format_offset_number(offset);
        let value_text = if unit.is_empty() {
            formatted
        } else {
            format!("{formatted} {unit}")
        };
        if params["dryRun"] == true {
            return Ok(json!({
                "ok": true,
                "dryRun": true,
                "channel": channel.canonical_key(),
                "offset": offset,
                "unit": unit,
                "source": source,
                "message": format!("{channel_label} {value_text}")
            }));
        }
        match channel {
            WaveChannel::Target => self.wave_target.offset = offset,
            WaveChannel::VelocityFf => self.wave_vel_ff.offset = offset,
            WaveChannel::TorqueFf => self.wave_trq_ff.offset = offset,
        }
        self.record_waveform_prefs();

        self.push_log(
            "info",
            LogSource::Control,
            format!("{channel_label}波形偏置已设为{value_label}: {value_text}"),
        );
        self.revision += 1;
        Ok(json!({
            "ok": true,
            "channel": channel.canonical_key(),
            "offset": offset,
            "unit": unit,
            "source": source,
            "message": format!("{channel_label} {value_text}"),
            "state": self.build_full_state()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave_fixture(mode: i64, effort_unit: &str) -> RtlinkDaemonState {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
            {"value":8,"quantity":"position","unit":"rad","velocityFeedforward":true,"effortFeedforward":true},
            {"value":9,"quantity":"velocity","unit":"rad/s","velocityFeedforward":false,"effortFeedforward":true},
            {"value":10,"quantity":"effort","unit":effort_unit,"velocityFeedforward":false,"effortFeedforward":false},
            {"value":-1,"quantity":"effort","unit":"N·m","velocityFeedforward":false,"effortFeedforward":false},
            {"value":6,"quantity":"","unit":""},
            {"value":72,"quantity":"position","unit":"deg"},
            {"value":73,"quantity":"velocity","unit":"rpm"},
            {"value":74,"quantity":"effort","unit":"mA"},
            {"value":75,"quantity":"position","unit":"mm"}
        ]}]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state.rxpdo_values.insert("mode".into(), json!(mode));
        state
            .txpdo_values
            .insert("output_position_rad".into(), 1.23456);
        state
            .txpdo_values
            .insert("output_velocity_rad_s".into(), -2.5);
        state.txpdo_values.insert("iq_a".into(), 3.75);
        state.txpdo_values.insert("load_torque_nm".into(), 8.42);
        state.txpdo_values.insert("em_torque_nm".into(), 6.15);
        state.txpdo_values.insert("valid_flags".into(), 239.);
        state.observe_motion_feedback(Instant::now(), Some(1));
        state
    }

    #[test]
    fn captures_position_velocity_current_and_torque_across_channels() {
        let mut s = wave_fixture(8, "A");
        let res = execute_state_action(
            &mut s,
            "waveform.capture_offset",
            &json!({"channel":"target","expectedMode":8}),
        )
        .unwrap();
        assert_eq!(res["offset"], 1.2346);
        assert_eq!(res["source"], "output_position_rad");
        assert_eq!(s.wave_target.offset, 1.2346);

        let res = execute_state_action(
            &mut s,
            "waveform.capture_offset",
            &json!({"channel":"velocityFf","expectedMode":8}),
        )
        .unwrap();
        assert_eq!(res["offset"], -2.5);
        assert_eq!(res["source"], "output_velocity_rad_s");
        assert_eq!(s.wave_vel_ff.offset, -2.5);

        let res = execute_state_action(
            &mut s,
            "waveform.capture_offset",
            &json!({"channel":"torqueFf","expectedMode":8}),
        )
        .unwrap();
        assert_eq!(res["offset"], 3.75);
        assert_eq!(res["source"], "iq_a");
        assert_eq!(s.wave_trq_ff.offset, 3.75);

        let mut s_vel = wave_fixture(9, "N·m");
        execute_state_action(
            &mut s_vel,
            "waveform.capture_offset",
            &json!({"channel":"target","expectedMode":9}),
        )
        .unwrap();
        assert_eq!(s_vel.wave_target.offset, -2.5);

        let res = execute_state_action(
            &mut s_vel,
            "waveform.capture_offset",
            &json!({"channel":"torqueFf","expectedMode":9}),
        )
        .unwrap();
        assert_eq!(res["source"], "load_torque_nm");
        assert_eq!(s_vel.wave_trq_ff.offset, 8.42);

        let mut s_trq = wave_fixture(10, "N·m");
        s_trq.txpdo_values.insert("valid_flags".into(), 131.);
        let res = execute_state_action(
            &mut s_trq,
            "waveform.capture_offset",
            &json!({"channel":"target","expectedMode":10}),
        )
        .unwrap();
        assert_eq!(res["source"], "em_torque_nm");
        assert_eq!(s_trq.wave_target.offset, 6.15);

        let mut s_curr = wave_fixture(10, "A");
        let dry = execute_state_action(
            &mut s_curr,
            "waveform.capture_offset",
            &json!({"channel":"target","expectedMode":10,"dryRun":true}),
        )
        .unwrap();
        assert_eq!(dry["offset"], 3.75);
        assert_eq!(s_curr.wave_target.offset, 0.0);
        let res = execute_state_action(
            &mut s_curr,
            "waveform.capture_offset",
            &json!({"channel":"target","expectedMode":10}),
        )
        .unwrap();
        assert_eq!(res["source"], "iq_a");
        assert_eq!(s_curr.wave_target.offset, 3.75);
    }

    #[test]
    fn converts_units_snaps_noise_and_rejects_invalid_or_stale_feedback() {
        let mut s_deg = wave_fixture(72, "A");
        s_deg
            .txpdo_values
            .insert("output_position_rad".into(), std::f64::consts::FRAC_PI_2);
        execute_state_action(
            &mut s_deg,
            "waveform.capture_offset",
            &json!({"channel":"target"}),
        )
        .unwrap();
        assert_eq!(s_deg.wave_target.offset, 90.0);

        let mut s_rpm = wave_fixture(73, "A");
        s_rpm
            .txpdo_values
            .insert("output_velocity_rad_s".into(), std::f64::consts::TAU);
        execute_state_action(
            &mut s_rpm,
            "waveform.capture_offset",
            &json!({"channel":"target"}),
        )
        .unwrap();
        assert_eq!(s_rpm.wave_target.offset, 60.0);

        let mut s_ma = wave_fixture(74, "A");
        s_ma.txpdo_values.insert("iq_a".into(), -0.125);
        execute_state_action(
            &mut s_ma,
            "waveform.capture_offset",
            &json!({"channel":"target"}),
        )
        .unwrap();
        assert_eq!(s_ma.wave_target.offset, -125.0);

        let mut s_noise = wave_fixture(9, "A");
        s_noise
            .txpdo_values
            .insert("output_velocity_rad_s".into(), -1e-6);
        execute_state_action(
            &mut s_noise,
            "waveform.capture_offset",
            &json!({"channel":"target"}),
        )
        .unwrap();
        assert_eq!(s_noise.wave_target.offset, 0.0);

        let mut s_bad = wave_fixture(8, "A");
        s_bad.wave_target.offset = 4.2;
        s_bad.txpdo_values.insert("valid_flags".into(), 237.);
        assert!(
            s_bad
                .capture_waveform_offset(&json!({"channel":"target"}))
                .is_err()
        );
        assert_eq!(s_bad.wave_target.offset, 4.2);

        s_bad.txpdo_values.insert("valid_flags".into(), 239.);
        assert!(
            s_bad
                .capture_waveform_offset(&json!({"channel":"target","expectedMode":9}))
                .is_err()
        );
        assert!(
            s_bad
                .capture_waveform_offset(&json!({"channel":"target","deviceSessionId":999}))
                .is_err()
        );
        s_bad.observe_motion_feedback(Instant::now() - Duration::from_secs(2), Some(2));
        assert!(
            s_bad
                .capture_waveform_offset(&json!({"channel":"target"}))
                .is_err()
        );

        let mut s_hm = wave_fixture(6, "A");
        assert!(
            s_hm.capture_waveform_offset(&json!({"channel":"target"}))
                .is_err()
        );

        let mut s_mm = wave_fixture(75, "A");
        assert!(
            s_mm.capture_waveform_offset(&json!({"channel":"target"}))
                .is_err()
        );
    }
}
