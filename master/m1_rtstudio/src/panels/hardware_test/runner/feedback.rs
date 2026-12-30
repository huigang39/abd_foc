use super::*;
use rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS;

fn channel(fast: &Value, name: &str) -> Result<f64, String> {
    fast["txpdoValues"][name]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("缺少有效的遥测通道 {name}"))
}

fn check_frame(fast: &Value, session: i64) -> Result<u16, String> {
    if fast["connected"] != true || fast["deviceSessionId"].as_i64() != Some(session) {
        return Err("测试期间连接已断开或设备会话已切换".into());
    }
    if fast["feedbackFresh"] != true {
        return Err("设备反馈缺失或已过期".into());
    }
    let sw = channel(fast, "statusword")?;
    if !(1.0..=65535.0).contains(&sw) || sw.fract() != 0.0 {
        return Err("CiA 402 状态字无效".into());
    }
    let words = fast["statusSummary"]["faultWords"]
        .as_array()
        .filter(|words| words.len() == FAULT_WORD_SIGNAL_IDS.len())
        .ok_or("设备故障字不完整")?;
    for (word, id) in words.iter().zip(FAULT_WORD_SIGNAL_IDS) {
        let bits = word.as_u64().ok_or("设备故障字无效")?;
        if bits != 0 {
            return Err(format!("设备存在活动故障: {id}=0x{bits:08X}"));
        }
    }
    let sw = sw as u16;
    if sw & 8 != 0 || fast["statusSummary"]["state"] == "fault" {
        return Err(format!("驱动器故障, 状态字 0x{sw:04X}"));
    }
    if fast["enabled"].as_bool() != Some(sw & 4 != 0) {
        return Err("使能反馈与状态字不一致".into());
    }
    Ok(sw)
}

fn position(fast: &Value) -> Result<f64, String> {
    if fast["txpdoValues"].get("valid_flags").is_some() {
        let flags = channel(fast, "valid_flags")?;
        if flags.fract() != 0.0 || !(0.0..=255.0).contains(&flags) || flags as u8 & 18 != 2 {
            return Err("输出轴位置反馈无效或设备正在校准".into());
        }
    }
    channel(fast, "output_position_rad")
}

pub(super) struct Drive<'a> {
    orch: &'a SharedOrchestrator,
    cancel: &'a AtomicBool,
    session: i64,
    mode: Option<i64>,
    max_current: f64,
    armed: bool,
}

impl<'a> Drive<'a> {
    pub(super) fn idle(
        orch: &'a SharedOrchestrator,
        cancel: &'a AtomicBool,
    ) -> Result<Self, String> {
        check_cancelled(cancel)?;
        let session = ensure_connected(orch)?["deviceSessionId"]
            .as_i64()
            .ok_or("缺少设备会话")?;
        let mut drive = Self {
            orch,
            cancel,
            session,
            mode: None,
            max_current: 0.0,
            armed: false,
        };
        drive.disable()?;
        let _ = call_ok(orch, "rtlink", "pdo.set_shaft", json!({"shaft": "output"}));
        Ok(drive)
    }

    fn read(&self) -> Result<Value, String> {
        let fast = call_ok(
            self.orch,
            "rtlink",
            "device.query",
            json!({"view": "feedback"}),
        )?;
        check_frame(&fast, self.session)?;
        Ok(fast)
    }

    pub(super) fn disable(&mut self) -> Result<(), String> {
        if let Err(err) = call_ok(
            self.orch,
            "rtlink",
            "device.disable",
            json!({"expectedSessionId":self.session}),
        ) {
            let _ = self.orch.call("rtlink", "device.disable", json!({}));
            return Err(err);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let fast = call_ok(
                self.orch,
                "rtlink",
                "device.query",
                json!({"view": "feedback"}),
            )?;
            if fast["connected"] != true || fast["deviceSessionId"].as_i64() != Some(self.session) {
                return Err("测试期间连接已断开或设备会话已切换".into());
            }
            if fast["feedbackFresh"] == true && fast["enabled"] == false {
                let sw = channel(&fast, "statusword")?;
                if (1.0..=65535.0).contains(&sw) && sw.fract() == 0.0 && (sw as u16) & 4 == 0 {
                    self.armed = false;
                    self.mode = None;
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err("等待驱动失能确认超时".into())
    }

    pub(super) fn statusword(&self) -> Result<u16, String> {
        let fast = self.feedback()?;
        Ok(channel(&fast, "statusword")? as u16)
    }

    pub(super) fn session_id(&self) -> i64 {
        self.session
    }

    pub(super) fn raw_feedback(&self) -> Result<Value, String> {
        self.feedback()
    }

    pub(super) fn set_id_target(&self, value: f64) -> Result<(), String> {
        let mode = self.mode.ok_or("驱动尚未使能")?;
        if matches!(mode, -124 | 6) {
            return Err("当前模式不支持 d 轴电流给定".into());
        }
        let _ = self.feedback()?;
        if !(value as f32).is_finite() {
            return Err("d 轴电流目标无效".into());
        }
        call_ok(
            self.orch,
            "rtlink",
            "pdo.write",
            json!({
                "expectedConnected": true,
                "expectedSessionId": self.session,
                "expectedMode": mode,
                "expectedEnabled": true,
                "writes": {"rxpdo.id_target": value}
            }),
        )?;
        Ok(())
    }

    pub(super) fn position(&self) -> Result<f64, String> {
        position(&self.feedback()?)
    }

    pub(super) fn enable(&mut self, mode: i64, max_current: f64) -> Result<(), String> {
        check_cancelled(self.cancel)?;
        if !max_current.is_finite() || max_current <= 0.0 {
            return Err("电流上限必须是有限正数".into());
        }
        let idle = self.feedback()?;
        if matches!(mode, 1 | 8 | -128) {
            position(&idle)?;
        }
        channel(&idle, "iq_a")?;
        call_ok(
            self.orch,
            "rtlink",
            "pdo.write",
            json!({
                "expectedSessionId": self.session, "writes": {"rxpdo.mode": mode}
            }),
        )?;
        check_cancelled(self.cancel)?;
        self.armed = true;
        self.max_current = max_current;
        call_ok(
            self.orch,
            "rtlink",
            "pdo.enable_neutral",
            json!({
                "expectedSessionId":self.session, "expectedMode":mode
            }),
        )?;
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            check_cancelled(self.cancel)?;
            let fast = self.read()?;
            self.check_current(&fast)?;
            if fast["enabled"] == true && channel(&fast, "feedback_mode")? == mode as f64 {
                self.mode = Some(mode);
                return Ok(());
            }
            sleep_cancellable(Duration::from_millis(25), self.cancel)?;
        }
        Err(format!("驱动未按时使能或未回显控制模式 {mode}"))
    }

    fn check_current(&self, fast: &Value) -> Result<(), String> {
        check_active_safety(fast, self.max_current)
    }

    fn feedback(&self) -> Result<Value, String> {
        check_cancelled(self.cancel)?;
        let fast = self.read()?;
        if fast["enabled"] != self.mode.is_some() {
            return Err("测试期间驱动使能状态已改变".into());
        }
        if let Some(mode) = self.mode {
            if channel(&fast, "feedback_mode")? != mode as f64 {
                return Err(format!("测试期间控制模式已改变, 期望 {mode}"));
            }
            self.check_current(&fast)?;
        }
        Ok(fast)
    }

    pub(super) fn target(&self, value: f64) -> Result<(), String> {
        let mode = self.mode.ok_or("驱动尚未使能")?;
        let fast = self.feedback()?;
        if matches!(mode, 1 | 8 | -128) {
            position(&fast)?;
        }
        if !(value as f32).is_finite() {
            return Err("控制目标无效".into());
        }
        call_ok(
            self.orch,
            "rtlink",
            "pdo.write",
            json!({
                "expectedConnected":true, "expectedSessionId":self.session,
                "expectedMode":mode, "expectedEnabled":true, "writes":{"rxpdo.target":value}
            }),
        )?;
        Ok(())
    }

    pub(super) fn sample<const N: usize>(
        &self,
        duration: Duration,
        min_samples: usize,
        names: [&str; N],
    ) -> Result<[Vec<f64>; N], String> {
        let mut columns = std::array::from_fn(|_| Vec::with_capacity(min_samples));
        let mut previous = None;
        let mut count = 0;
        let interval = (duration / (min_samples as u32 + 2))
            .clamp(Duration::from_millis(2), Duration::from_millis(30));
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            let fast = self.feedback()?;
            let sequence = fast["feedbackSequence"]
                .as_u64()
                .ok_or("缺少设备反馈序号")?;
            if previous != Some(sequence) {
                for (column, name) in columns.iter_mut().zip(names) {
                    let value = if name == "output_position_rad" {
                        position(&fast)?
                    } else {
                        channel(&fast, name)?
                    };
                    column.push(value);
                }
                count += 1;
                previous = Some(sequence);
            }
            sleep_cancellable(
                interval.min(deadline.saturating_duration_since(Instant::now())),
                self.cancel,
            )?;
        }
        if count < min_samples {
            return Err(format!("独立遥测帧不足: {count}/{min_samples}"));
        }
        Ok(columns)
    }
}

impl Drop for Drive<'_> {
    fn drop(&mut self) {
        if self.armed
            && self
                .orch
                .call(
                    "rtlink",
                    "device.disable",
                    json!({"expectedSessionId":self.session}),
                )
                .is_err()
        {
            let _ = self.orch.call("rtlink", "device.disable", json!({}));
        }
    }
}

fn check_active_safety(fast: &Value, max_current: f64) -> Result<(), String> {
    let iq = channel(fast, "iq_a")?.abs();
    if iq > max_current {
        return Err(format!("峰值 Iq 超限: {iq:.3} A > {max_current:.3} A"));
    }
    if fast["txpdoValues"].get("id_a").is_some() {
        let id = channel(fast, "id_a")?.abs();
        let limit = max_current * 1.25;
        if id > limit {
            return Err(format!("峰值 Id 超限: {id:.3} A > {limit:.3} A"));
        }
    }
    if fast["txpdoValues"].get("bus_voltage_v").is_some() {
        let vbus = channel(fast, "bus_voltage_v")?;
        if vbus <= 0.0 {
            return Err(format!("母线电压异常: {vbus:.2} V"));
        }
    }
    for key in ["motor_temp_c", "inverter_temp_c"] {
        if fast["txpdoValues"].get(key).is_some() {
            let temp = channel(fast, key)?;
            if temp > 125.0 {
                return Err(format!("{key} 温度超限: {temp:.1} °C"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Value {
        json!({"connected":true,"enabled":false,"deviceSessionId":7,"feedbackFresh":true,
            "statusSummary":{"faultWords":[0,0,0,0,0,0]},"txpdoValues":{"statusword":33,"valid_flags":2,"output_position_rad":5.5}})
    }

    #[test]
    fn rejects_missing_position_and_invalid_feedback_instead_of_commanding_zero() {
        let mut fast = frame();
        assert_eq!(position(&fast), Ok(5.5));
        fast["txpdoValues"]["valid_flags"] = json!(0);
        assert!(position(&fast).is_err());
        fast["txpdoValues"]["valid_flags"] = json!(18);
        assert!(position(&fast).is_err());
        fast["txpdoValues"]["valid_flags"] = json!(2);
        fast["txpdoValues"]["output_position_rad"] = Value::Null;
        assert!(position(&fast).is_err());
        assert!(channel(&fast, "iq_a").is_err());
    }

    #[test]
    fn rejects_stale_session_partial_feedback_and_each_active_fault_word() {
        let mut fast = frame();
        assert_eq!(check_frame(&fast, 7), Ok(33));
        assert!(check_frame(&fast, 8).is_err());
        for i in 0..FAULT_WORD_SIGNAL_IDS.len() {
            fast["statusSummary"]["faultWords"][i] = json!(0x8000_0000u32);
            assert!(check_frame(&fast, 7).is_err());
            fast["statusSummary"]["faultWords"][i] = json!(0);
        }
        fast["feedbackFresh"] = json!(false);
        assert!(check_frame(&fast, 7).is_err());
        fast["feedbackFresh"] = json!(true);
        fast["txpdoValues"]["statusword"] = json!(8);
        assert!(check_frame(&fast, 7).is_err());
        fast["txpdoValues"]["statusword"] = json!(33);
        fast["statusSummary"]["faultWords"] = json!([0]);
        assert!(check_frame(&fast, 7).is_err());
    }

    #[test]
    fn active_safety_supervises_iq_id_bus_voltage_and_temperature() {
        let mut fast = frame();
        fast["txpdoValues"]["iq_a"] = json!(1.2);
        fast["txpdoValues"]["id_a"] = json!(0.3);
        fast["txpdoValues"]["bus_voltage_v"] = json!(48.0);
        fast["txpdoValues"]["motor_temp_c"] = json!(45.0);
        fast["txpdoValues"]["inverter_temp_c"] = json!(42.0);
        assert!(check_active_safety(&fast, 5.0).is_ok());

        fast["txpdoValues"]["iq_a"] = json!(-5.5);
        assert!(check_active_safety(&fast, 5.0).is_err());
        fast["txpdoValues"]["iq_a"] = json!(1.0);

        fast["txpdoValues"]["id_a"] = json!(7.0);
        assert!(check_active_safety(&fast, 5.0).is_err());
        fast["txpdoValues"]["id_a"] = json!(0.2);

        fast["txpdoValues"]["bus_voltage_v"] = json!(0.0);
        assert!(check_active_safety(&fast, 5.0).is_err());
        fast["txpdoValues"]["bus_voltage_v"] = Value::Null;
        assert!(check_active_safety(&fast, 5.0).is_err());
        fast["txpdoValues"]["bus_voltage_v"] = json!(48.0);

        fast["txpdoValues"]["motor_temp_c"] = json!(130.0);
        assert!(check_active_safety(&fast, 5.0).is_err());
    }
}
