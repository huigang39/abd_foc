use super::*;

pub(in crate::daemon) const CONTROLWORD_TUNING_WRITE: u16 = 0x1000;
pub(in crate::daemon) const CANFD_TUNING_COB_BASE: u16 = 0x240;
pub(in crate::daemon) const SLOT_COUNT: usize = 9;
pub(in crate::daemon) const TUNING_TORQUE_LIMIT: u32 = 1 << 8;
pub(in crate::daemon) const FSANEO_TUNING_MASK: u32 =
    (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::daemon) struct SlotSpec {
    pub slot: usize,
    pub bit: u32,
    pub pdo_key: &'static str,
    pub sdo_keys: &'static [&'static str],
    pub min: f64,
    pub max: f64,
}

pub(in crate::daemon) const SLOTS: [SlotSpec; SLOT_COUNT] = [
    SlotSpec {
        slot: 0,
        bit: 1 << 0,
        pdo_key: "pd_kp",
        sdo_keys: &["sdo.4302", "sdo.4304"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 1,
        bit: 1 << 1,
        pdo_key: "pd_kd",
        sdo_keys: &["sdo.4303", "sdo.4305"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 2,
        bit: 1 << 2,
        pdo_key: "velocity_kp",
        sdo_keys: &["sdo.4402", "sdo.4404"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 3,
        bit: 1 << 3,
        pdo_key: "velocity_ki",
        sdo_keys: &["sdo.4403", "sdo.4405"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 4,
        bit: 1 << 4,
        pdo_key: "position_kp",
        sdo_keys: &["sdo.4503"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 5,
        bit: 1 << 5,
        pdo_key: "torque_kt",
        sdo_keys: &["sdo.4203"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 6,
        bit: 1 << 6,
        pdo_key: "torque_ks",
        sdo_keys: &["sdo.4204"],
        min: 0.0,
        max: 100.0,
    },
    SlotSpec {
        slot: 7,
        bit: 1 << 7,
        pdo_key: "torque_kv",
        sdo_keys: &["sdo.4205"],
        min: 0.0,
        max: 1000.0,
    },
    SlotSpec {
        slot: 8,
        bit: TUNING_TORQUE_LIMIT,
        pdo_key: "torque_limit",
        sdo_keys: &["sdo.420C"],
        min: 0.0,
        max: 1e6,
    },
];

pub(in crate::daemon) fn find_slot(key: &str) -> Option<&'static SlotSpec> {
    let bare = key.strip_prefix("rxpdo.").unwrap_or(key);
    SLOTS
        .iter()
        .find(|spec| spec.pdo_key == bare || spec.sdo_keys.contains(&key))
}

pub(in crate::daemon) fn encode_canfd_tuning_frame(
    mask: u32,
    values: &[f32; SLOT_COUNT],
) -> [u8; 48] {
    let mut payload = [0u8; 48];
    payload[0..4].copy_from_slice(&mask.to_le_bytes());
    for (i, &val) in values.iter().enumerate() {
        let off = 4 + i * 4;
        payload[off..off + 4].copy_from_slice(&val.to_le_bytes());
    }
    payload
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn pdo_tuning_supported(&self) -> bool {
        if !self.connected {
            return false;
        }
        if let Some(tchl) = &self.tchl_active {
            return self.ethercat_pdo_active && tchl.mit_mapped && self.motion_mode() == -6;
        }
        if self.fsa_active.is_some() {
            return true;
        }
        if self.has_seqlock_mailbox() || self.has_canfd_pdo() {
            return true;
        }
        if self.has_ethercat_pdo() {
            return self.ethercat_pdo_active
                && (self.ethercat_has_rx_tuning || self.ethercat_fsaneo_tuning);
        }
        false
    }

    pub(in crate::daemon) fn stage_pdo_tuning_entry(
        &mut self,
        spec: &SlotSpec,
        raw: f64,
    ) -> Result<(), String> {
        let mut value = raw as f32;
        if !raw.is_finite() || !value.is_finite() {
            return Err(format!("参数 {} 数值无效", spec.pdo_key));
        }
        let fsaneo_coe_only =
            self.ethercat_pdo_active && self.ethercat_fsaneo_tuning && !self.ethercat_has_rx_tuning;
        if fsaneo_coe_only && (spec.bit & !FSANEO_TUNING_MASK) != 0 {
            return Err(format!(
                "FSANeo CoE (0x2400..0x2418) 不支持在线修改参数 {}",
                spec.pdo_key
            ));
        }
        let mut min = spec.min;
        let mut max = spec.max;
        if let Some(entries) = self.sdo.entries.as_deref()
            && let Some(entry) = entries.iter().find(|e| {
                e["id"]
                    .as_str()
                    .is_some_and(|id| spec.sdo_keys.contains(&id))
            })
        {
            if entry["writable"] != true {
                return Err(format!("参数 {} 当前不可写", spec.pdo_key));
            }
            if entry["requiresDisabled"] == true && self.is_drive_enabled() {
                return Err(format!("参数 {} 需要先失能再修改", spec.pdo_key));
            }
            if let Some(lo) = entry["min"].as_f64() {
                min = min.max(lo);
            }
            if let Some(hi) = entry["max"].as_f64() {
                max = max.min(hi);
            }
        }
        let val64 = f64::from(value);
        if !(min..=max).contains(&val64) {
            return Err(format!("参数 {} 超出范围 [{min}, {max}]", spec.pdo_key));
        }
        if fsaneo_coe_only && spec.slot <= 1 {
            value = crate::ethercat::float16::decode(crate::ethercat::float16::encode(value));
        }
        let val64 = f64::from(value);
        self.pending_tuning_mask |= spec.bit;
        self.pending_tuning_values[spec.slot] = value;
        self.rxpdo_values
            .insert(spec.pdo_key.to_owned(), json!(value));
        self.rxpdo_actual_values
            .insert(format!("rx_{}", spec.pdo_key), val64);
        for &sdo_key in spec.sdo_keys {
            self.sdo_values.insert(sdo_key.to_owned(), json!(value));
        }
        if let Some(entries) = self.sdo.entries.as_mut() {
            let mut updated = false;
            for entry in entries.iter_mut() {
                if entry["id"]
                    .as_str()
                    .is_some_and(|id| spec.sdo_keys.contains(&id))
                {
                    entry["activeValue"] = json!(value);
                    updated = true;
                }
            }
            if updated {
                self.sdo.generation = self.sdo.generation.wrapping_add(1);
            }
        }
        if let Some(tchl) = self.tchl_active.as_mut()
            && matches!(spec.pdo_key, "pd_kp" | "pd_kd")
        {
            let kp = self
                .rxpdo_values
                .get("pd_kp")
                .and_then(as_f64)
                .unwrap_or(50.0);
            let kd = self
                .rxpdo_values
                .get("pd_kd")
                .and_then(as_f64)
                .unwrap_or(1.0);
            tchl.sdo.sync_mit_gains(kp, kd);
        }
        Ok(())
    }

    pub(in crate::daemon) fn sync_tuning_pdo_from_sdo(&mut self) {
        for spec in SLOTS {
            let live = self
                .sdo
                .entries
                .as_deref()
                .and_then(|entries| {
                    entries.iter().find_map(|entry| {
                        entry["id"]
                            .as_str()
                            .filter(|id| spec.sdo_keys.contains(id))
                            .and_then(|_| {
                                entry["activeValue"]
                                    .as_f64()
                                    .or_else(|| entry["value"].as_f64())
                            })
                    })
                })
                .or_else(|| {
                    spec.sdo_keys
                        .iter()
                        .find_map(|key| self.sdo_values.get(*key).and_then(as_f64))
                });
            if let Some(val) = live.filter(|v| v.is_finite()) {
                let v = val as f32;
                self.rxpdo_values.insert(spec.pdo_key.to_owned(), json!(v));
                self.rxpdo_actual_values
                    .insert(format!("rx_{}", spec.pdo_key), f64::from(v));
            }
        }
    }

    pub(in crate::daemon) fn apply_pdo_tuning(&mut self, params: &Value) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接设备, 无法动态修改调参 PDO".into());
        }
        if self.tchl_active.is_some() {
            return self.apply_tchl_pdo_tuning(params);
        }
        if self.fsa_active.is_some() {
            let values = params["values"]
                .as_object()
                .filter(|m| !m.is_empty())
                .ok_or("缺少调参参数 values")?;
            let summary = self
                .fsa_active
                .as_mut()
                .unwrap()
                .apply_live_tuning(values)?;
            self.revision += 1;
            self.push_log(
                "info",
                LogSource::Control,
                format!("FSA 以太网在线调参: {summary}"),
            );
            return Ok(());
        }
        if !self.pdo_tuning_supported() {
            if self.transport == "ethernet"
                && self.ethernet_protocol == "ethercat"
                && self.ethercat_pdo_active
                && !self.ethercat_has_rx_tuning
            {
                return Err(
                    "当前 EtherCAT \"精简\" PDO 档位未启用 RxPdoTuning, 请切换为\"自动\"或\"完整\"档位"
                        .into(),
                );
            }
            return Err("当前连接方式不支持 PDO 动态调参".into());
        }
        if let Some(expected) = params["expectedSessionId"].as_i64()
            && self.device_session.as_ref().map(|s| s.id) != Some(expected)
        {
            return Err("设备会话已变化, 未下发调参".into());
        }
        if let Some(expected) = params["expectedMode"].as_i64()
            && self.motion_mode() != expected
        {
            return Err("控制模式已切换, 未下发调参".into());
        }
        let values = params["values"]
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or("缺少调参参数 values")?;

        let fsaneo_coe_only =
            self.ethercat_pdo_active && self.ethercat_fsaneo_tuning && !self.ethercat_has_rx_tuning;
        let mut parsed: Vec<(&'static SlotSpec, f64)> = Vec::with_capacity(values.len());
        for (key, val) in values {
            let spec =
                find_slot(key).ok_or_else(|| format!("不支持通过 PDO 动态修改参数 {key}"))?;
            if fsaneo_coe_only && (spec.bit & !FSANEO_TUNING_MASK) != 0 {
                return Err(format!(
                    "FSANeo CoE (0x2400..0x2418) 不支持在线修改参数 {key}"
                ));
            }
            let num = as_f64(val).ok_or_else(|| format!("参数 {key} 必须是有效数值"))?;
            let value = num as f32;
            if !num.is_finite() || !value.is_finite() {
                return Err(format!("参数 {key} 数值无效"));
            }
            let val64 = f64::from(value);
            if !(spec.min..=spec.max).contains(&val64) {
                return Err(format!("参数 {key} 超出范围 [{}, {}]", spec.min, spec.max));
            }
            parsed.push((spec, num));
        }

        let mut summary_parts = Vec::with_capacity(parsed.len());
        for (spec, num) in parsed {
            self.stage_pdo_tuning_entry(spec, num)?;
            summary_parts.push(format!("{} = {}", spec.pdo_key, num as f32));
        }
        self.last_cmd_write_at = None;
        self.revision += 1;
        self.push_log(
            "info",
            LogSource::Control,
            format!("PDO 动态调参: {}", summary_parts.join(", ")),
        );
        Ok(())
    }

    fn apply_tchl_pdo_tuning(&mut self, params: &Value) -> Result<(), String> {
        if !self.pdo_tuning_supported() {
            return Err("请先切换至 MIT (-6) 模式后再实时调节 Kp / Kd".into());
        }
        if let Some(expected) = params["expectedSessionId"].as_i64()
            && self.device_session.as_ref().map(|s| s.id) != Some(expected)
        {
            return Err("设备会话已变化, 未下发调参".into());
        }
        if let Some(expected) = params["expectedMode"].as_i64()
            && self.motion_mode() != expected
        {
            return Err("控制模式已切换, 未下发调参".into());
        }
        let values = params["values"]
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or("缺少调参参数 values")?;
        let mut parsed: Vec<(&'static str, f32)> = Vec::with_capacity(values.len());
        for (key, val) in values {
            let bare = key
                .strip_prefix("rxpdo.")
                .or_else(|| key.strip_prefix("sdo."))
                .unwrap_or(key);
            let (pdo_key, max_val) = match bare {
                "pd_kp" | "tchl.4003" => ("pd_kp", 1000.0),
                "pd_kd" | "tchl.4004" => ("pd_kd", 100.0),
                _ => return Err(format!("TCHL 不支持通过 PDO 动态修改参数 {key}")),
            };
            let num = as_f64(val).ok_or_else(|| format!("参数 {key} 必须是有效数值"))?;
            let v = num as f32;
            if !num.is_finite() || !v.is_finite() || !(0.0..=max_val).contains(&f64::from(v)) {
                return Err(format!("参数 {key} 超出范围 [0, {max_val}]"));
            }
            parsed.push((pdo_key, v));
        }
        let mut summary_parts = Vec::with_capacity(parsed.len());
        for (pdo_key, v) in parsed {
            self.rxpdo_values.insert(pdo_key.to_owned(), json!(v));
            self.rxpdo_actual_values
                .insert(format!("rx_{pdo_key}"), f64::from(v));
            summary_parts.push(format!("{pdo_key} = {v}"));
        }
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .unwrap_or(1.0);
        if let Some(tchl) = self.tchl_active.as_mut() {
            tchl.sdo.sync_mit_gains(kp, kd);
        }
        self.revision += 1;
        self.push_log(
            "info",
            LogSource::Control,
            format!("MIT PDO 动态调参: {}", summary_parts.join(", ")),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_lookup_matches_pdo_and_sdo_keys() {
        assert_eq!(find_slot("pd_kp").unwrap().slot, 0);
        assert_eq!(find_slot("sdo.4302").unwrap().slot, 0);
        assert_eq!(find_slot("sdo.4304").unwrap().slot, 0);
        assert_eq!(find_slot("velocity_kp").unwrap().slot, 2);
        assert_eq!(find_slot("rxpdo.velocity_ki").unwrap().slot, 3);
        assert_eq!(find_slot("sdo.4405").unwrap().slot, 3);
        assert_eq!(find_slot("sdo.4503").unwrap().slot, 4);
        assert_eq!(find_slot("torque_kt").unwrap().slot, 5);
        assert_eq!(find_slot("sdo.4204").unwrap().slot, 6);
        assert_eq!(find_slot("torque_kv").unwrap().slot, 7);
        assert_eq!(find_slot("torque_limit").unwrap().slot, 8);
        assert_eq!(find_slot("sdo.420C").unwrap().bit, TUNING_TORQUE_LIMIT);
        assert!(find_slot("velocity_kd").is_none());
        assert!(find_slot("position_ki").is_none());
        assert!(find_slot("position_kd").is_none());
    }

    #[test]
    fn canfd_tuning_frame_packs_mask_and_nine_floats() {
        let vals = [1.0f32, 0.2, 5.0, 10.0, 20.0, 1.5, 0.01, 30.0, 15.0];
        let buf = encode_canfd_tuning_frame(0xA5 | TUNING_TORQUE_LIMIT, &vals);
        assert_eq!(
            u32::from_le_bytes(buf[0..4].try_into().unwrap()),
            0xA5 | TUNING_TORQUE_LIMIT
        );
        for (i, expected) in vals.iter().enumerate() {
            let off = 4 + i * 4;
            assert_eq!(
                f32::from_le_bytes(buf[off..off + 4].try_into().unwrap()),
                *expected
            );
        }
    }

    #[test]
    fn live_tuning_updates_pending_mask_rxpdo_and_sdo_entries() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.transport = "ethernet".into();
        s.ethernet_protocol = "ethercat".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_pdo_active = true;
        s.ethercat_has_rx_tuning = true;
        s.profile.connection.mailbox = Some(MailboxProtocolSpec::default());
        s.sdo.entries = Some(vec![json!({
            "id": "sdo.4404",
            "type": "f32",
            "min": 0.0,
            "max": 1000.0,
            "value": 5.0,
            "savedValue": 5.0,
            "modified": false,
            "writable": true,
            "requiresDisabled": false
        })]);

        assert!(
            s.apply_pdo_tuning(&json!({"values": {"sdo.4404": 9.25, "torque_ks": 0.015}}))
                .is_ok()
        );
        assert_eq!(s.pending_tuning_mask, (1 << 2) | (1 << 6));
        assert_eq!(s.pending_tuning_values[2], 9.25);
        assert_eq!(s.pending_tuning_values[6], 0.015);
        assert_eq!(s.rxpdo_values["velocity_kp"], json!(9.25));
        assert_eq!(s.sdo_values["sdo.4404"], json!(9.25));
        let entry = &s.sdo.entries.as_ref().unwrap()[0];
        assert_eq!(entry["activeValue"], json!(9.25));
        assert_eq!(entry["value"], json!(5.0));
        assert_eq!(entry["modified"], json!(false));

        s.ethercat_has_rx_tuning = false;
        assert!(
            s.apply_pdo_tuning(&json!({"values": {"velocity_kp": 6.0}}))
                .is_err()
        );

        s.ethercat_has_rx_tuning = true;
        assert!(
            s.apply_pdo_tuning(&json!({"values": {"torque_ks": 120.0}}))
                .is_err()
        );
    }
}
