use super::mailbox::{feedback_error, update_value, word};
use super::*;

pub(super) const ETHERCAT_PROTOCOL_MAGIC: u32 = 0x4142_4431;
pub(super) const ETHERCAT_RX_BYTES: usize = 244;
pub(super) const ETHERCAT_TX_BYTES: usize = 468;
pub(super) const FSANEO_VENDOR_ID: u32 = 0x4649_4946;
pub(super) const FSANEO_PRODUCT_CODE: u32 = 0x4143_4341;
pub(super) const FSANEO_PROTOCOL_MAGIC: u32 = 0x4142_4432;
pub(super) const FSANEO_RX_BYTES: usize = 28;
pub(super) const FSANEO_TX_BYTES: usize = 64;
pub(super) const FSANEO_COE_PD_KP: u16 = 0x2400;
pub(super) const FSANEO_COE_PD_KD: u16 = 0x2402;
pub(super) const FSANEO_COE_POS_TOR_KP: u16 = 0x2404;
pub(super) const FSANEO_COE_VEL_TOR_KP: u16 = 0x2408;
pub(super) const FSANEO_COE_VEL_TOR_KI: u16 = 0x240C;
pub(super) const FSANEO_COE_POS_CUR_KP: u16 = 0x2410;
pub(super) const FSANEO_COE_VEL_CUR_KP: u16 = 0x2414;
pub(super) const FSANEO_COE_VEL_CUR_KI: u16 = 0x2418;
const ETHERCAT_RESTART_INDEX: u16 = 0x2002;
const ETHERCAT_RESTART_SIGNATURE: u32 = 0x5253_5431;
use super::diagnostics::DIAG_MAGIC;
const ETHERCAT_PULSE_HOLD: Duration = Duration::from_millis(20);
const ETHERCAT_CLAIM_INTERVAL: Duration = Duration::from_millis(10);
const ETHERCAT_CLAIM_FALLBACK_HOLD: Duration = Duration::from_millis(40);
const ETHERCAT_CLAIM_FALLBACK_CYCLES: u16 = 10;
const ETHERCAT_CLAIM_WARN_AFTER: Duration = Duration::from_millis(1500);
const FSANEO_EXT_VALID_BIT: u32 = 0x8000_0000;
const FSANEO_EXT_ERROR_BIT: u32 = 0x0100_0000;

const RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;

pub(super) const RX_PDO_CONTROL: u16 = 0x1600;
pub(super) const RX_PDO_TUNING: u16 = 0x1601;
pub(super) const RX_PDO_MONITOR: u16 = 0x1602;

pub(super) const TX_PDO_FEEDBACK: u16 = 0x1A00;
pub(super) const TX_PDO_ECHO: u16 = 0x1A01;
pub(super) const TX_PDO_DIAGNOSTICS: u16 = 0x1A02;
pub(super) const TX_PDO_MONITOR: u16 = 0x1A03;

fn rx_group_slice(index: u16) -> Option<(usize, usize)> {
    match index {
        RX_PDO_CONTROL => Some((0, 32)),
        RX_PDO_TUNING => Some((32, 36)),
        RX_PDO_MONITOR => Some((68, 176)),
        _ => None,
    }
}

fn tx_group_slice(index: u16) -> Option<(usize, usize)> {
    match index {
        TX_PDO_FEEDBACK => Some((0, 60)),
        TX_PDO_ECHO => Some((60, 72)),
        TX_PDO_DIAGNOSTICS => Some((132, 188)),
        TX_PDO_MONITOR => Some((320, 148)),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EthercatPdoMapping {
    pub(super) rx_groups: Vec<u16>,
    pub(super) tx_groups: Vec<u16>,
    pub(super) rx_bytes: usize,
    pub(super) tx_bytes: usize,
}

impl EthercatPdoMapping {
    pub(super) fn full() -> Self {
        Self::from_assigned(
            &[RX_PDO_CONTROL, RX_PDO_TUNING, RX_PDO_MONITOR],
            &[
                TX_PDO_FEEDBACK,
                TX_PDO_ECHO,
                TX_PDO_DIAGNOSTICS,
                TX_PDO_MONITOR,
            ],
        )
        .expect("built-in full PDO mapping")
    }

    pub(super) fn standard() -> Self {
        Self::from_assigned(
            &[RX_PDO_CONTROL, RX_PDO_TUNING],
            &[TX_PDO_FEEDBACK, TX_PDO_ECHO, TX_PDO_DIAGNOSTICS],
        )
        .expect("built-in standard PDO mapping")
    }

    pub(super) fn compact() -> Self {
        Self::from_assigned(&[RX_PDO_CONTROL], &[TX_PDO_FEEDBACK])
            .expect("built-in compact PDO mapping")
    }

    pub(super) fn from_assigned(rx: &[u16], tx: &[u16]) -> Option<Self> {
        let mut rx_seen = Vec::with_capacity(rx.len());
        let mut rx_bytes = 0usize;
        for &idx in rx {
            let (_, len) = rx_group_slice(idx)?;
            if rx_seen.contains(&idx) {
                return None;
            }
            rx_seen.push(idx);
            rx_bytes += len;
        }
        if !rx_seen.contains(&RX_PDO_CONTROL) {
            return None;
        }

        let mut tx_seen = Vec::with_capacity(tx.len());
        let mut tx_bytes = 0usize;
        for &idx in tx {
            let (_, len) = tx_group_slice(idx)?;
            if tx_seen.contains(&idx) {
                return None;
            }
            tx_seen.push(idx);
            tx_bytes += len;
        }
        if !tx_seen.contains(&TX_PDO_FEEDBACK) {
            return None;
        }

        Some(Self {
            rx_groups: rx_seen,
            tx_groups: tx_seen,
            rx_bytes,
            tx_bytes,
        })
    }

    pub(super) fn resolve(
        rx_read: Option<&[u16]>,
        tx_read: Option<&[u16]>,
        out_bytes: usize,
        in_bytes: usize,
    ) -> Option<Self> {
        if let (Some(rx), Some(tx)) = (rx_read, tx_read)
            && let Some(mapped) = Self::from_assigned(rx, tx)
            && mapped.rx_bytes == out_bytes
            && mapped.tx_bytes == in_bytes
        {
            return Some(mapped);
        }
        if out_bytes == ETHERCAT_RX_BYTES && in_bytes == ETHERCAT_TX_BYTES {
            return Some(Self::full());
        }
        None
    }

    pub(super) fn for_profile(profile: &str) -> Option<Self> {
        match profile {
            "compact" => Some(Self::compact()),
            "full" => Some(Self::full()),
            "slave" => None,
            _ => Some(Self::standard()),
        }
    }

    pub(super) fn has_rx_tuning(&self) -> bool {
        self.rx_groups.contains(&RX_PDO_TUNING)
    }

    pub(super) fn has_tx_echo(&self) -> bool {
        self.tx_groups.contains(&TX_PDO_ECHO)
    }

    pub(super) fn has_tx_diagnostics(&self) -> bool {
        self.tx_groups.contains(&TX_PDO_DIAGNOSTICS)
    }

    pub(super) fn pack_rx_into<'a>(
        &self,
        full: &[u8; ETHERCAT_RX_BYTES],
        out: &'a mut [u8; ETHERCAT_RX_BYTES],
    ) -> &'a [u8] {
        let mut cursor = 0usize;
        for &idx in &self.rx_groups {
            if let Some((off, len)) = rx_group_slice(idx) {
                out[cursor..cursor + len].copy_from_slice(&full[off..off + len]);
                cursor += len;
            }
        }
        &out[..cursor]
    }

    pub(super) fn pack_rx(&self, full: &[u8; ETHERCAT_RX_BYTES]) -> Vec<u8> {
        let mut buf = [0u8; ETHERCAT_RX_BYTES];
        self.pack_rx_into(full, &mut buf).to_vec()
    }

    pub(super) fn unpack_tx(&self, wire: &[u8]) -> Option<[u8; ETHERCAT_TX_BYTES]> {
        if wire.len() < self.tx_bytes {
            return None;
        }
        let mut full = [0u8; ETHERCAT_TX_BYTES];
        let mut cursor = 0usize;
        for &idx in &self.tx_groups {
            let (off, len) = tx_group_slice(idx)?;
            full[off..off + len].copy_from_slice(&wire[cursor..cursor + len]);
            cursor += len;
        }
        Some(full)
    }
}

fn read_pdo_assign(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
) -> Option<Vec<u16>> {
    let count = *master.sdo_read(slave, assign_index, 0).ok()?.first()? as usize;
    if count == 0 || count > 16 {
        return None;
    }
    let mut groups = Vec::with_capacity(count);
    for sub in 1..=count {
        let bytes = master.sdo_read(slave, assign_index, sub as u8).ok()?;
        let pdo = u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?);
        groups.push(pdo);
    }
    Some(groups)
}

fn write_pdo_assign(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
    groups: &[u16],
) -> Result<(), String> {
    master.sdo_write(slave, assign_index, 0, &[0u8])?;
    for (i, &pdo) in groups.iter().enumerate() {
        master.sdo_write(slave, assign_index, (i + 1) as u8, &pdo.to_le_bytes())?;
    }
    master.sdo_write(slave, assign_index, 0, &[groups.len() as u8])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EthercatProtocol {
    AbdFoc(EthercatPdoMapping),
    Fsaneo,
    Tchl(Box<ethercat_tchl::TchlSession>),
    Huayan(Box<ethercat_huayan::HuayanSession>),
    Yita(Box<ethercat_yita::YitaSession>),
}

impl EthercatProtocol {
    pub(super) fn has_rx_tuning(&self) -> bool {
        match self {
            Self::AbdFoc(mapping) => mapping.has_rx_tuning(),
            Self::Fsaneo | Self::Tchl(_) | Self::Huayan(_) | Self::Yita(_) => false,
        }
    }

    pub(super) fn has_tx_echo(&self) -> bool {
        match self {
            Self::AbdFoc(mapping) => mapping.has_tx_echo(),
            Self::Fsaneo => true,
            Self::Tchl(_) | Self::Huayan(_) | Self::Yita(_) => false,
        }
    }

    pub(super) fn uses_pdo_profile(&self) -> bool {
        matches!(self, Self::AbdFoc(_))
    }

    pub(super) fn sizes(&self) -> (usize, usize) {
        match self {
            Self::AbdFoc(mapping) => (mapping.rx_bytes, mapping.tx_bytes),
            Self::Fsaneo => (FSANEO_RX_BYTES, FSANEO_TX_BYTES),
            Self::Tchl(session) => (session.layout.rx_bytes, session.layout.tx_bytes),
            Self::Huayan(session) => (session.layout.rx_bytes, session.layout.tx_bytes),
            Self::Yita(session) => (session.layout.rx_bytes, session.layout.tx_bytes),
        }
    }
}

fn fsaneo_special_cmd(flags: u8) -> u8 {
    match flags {
        0 => 0,
        1 => 21,
        2 => 0,
        8 => 22,
        16 => 5,
        24 => 24,
        32 => 7,
        128 => 10,
        129 => 11,
        130 => 12,
        131 => 13,
        132 => 14,
        136 => 23,
        144 => 15,
        145 => 16,
        146 => 17,
        147 => 18,
        _ => 0,
    }
}

fn fsaneo_is_calibration_flag(flags: u8) -> bool {
    matches!(flags, 1 | 8 | 24 | 32 | 128 | 129 | 136 | 144..=147)
}

pub(super) fn fsaneo_tuning_slot_coe(slot: usize, torque_bank: bool) -> Option<(u16, bool)> {
    match slot {
        0 => Some((FSANEO_COE_PD_KP, true)),
        1 => Some((FSANEO_COE_PD_KD, true)),
        2 => Some((
            if torque_bank {
                FSANEO_COE_VEL_TOR_KP
            } else {
                FSANEO_COE_VEL_CUR_KP
            },
            false,
        )),
        3 => Some((
            if torque_bank {
                FSANEO_COE_VEL_TOR_KI
            } else {
                FSANEO_COE_VEL_CUR_KI
            },
            false,
        )),
        4 => Some((
            if torque_bank {
                FSANEO_COE_POS_TOR_KP
            } else {
                FSANEO_COE_POS_CUR_KP
            },
            false,
        )),
        _ => None,
    }
}

pub(super) fn encode_fsaneo_tuning_value(val: f32, is_f16: bool) -> Vec<u8> {
    if is_f16 {
        ethercat::float16::encode(val).to_le_bytes().to_vec()
    } else {
        val.to_le_bytes().to_vec()
    }
}

pub(super) fn decode_fsaneo_tuning_value(bytes: &[u8], is_f16: bool) -> Option<f32> {
    let val = if is_f16 {
        if bytes.len() < 2 {
            return None;
        }
        ethercat::float16::decode(u16::from_le_bytes([bytes[0], bytes[1]]))
    } else {
        if bytes.len() < 4 {
            return None;
        }
        f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    };
    val.is_finite().then_some(val)
}

pub(in crate::daemon) fn fsaneo_tuning_groups() -> Vec<Value> {
    vec![
        json!({
            "label": "位置环",
            "modes": [1, 8],
            "keys": ["sdo.4503"],
            "anchors": {
                "sdo.4503": 50.0
            }
        }),
        json!({
            "label": "速度环",
            "modes": [1, 8, 3, 9],
            "keys": ["sdo.4402", "sdo.4403", "sdo.4404", "sdo.4405"],
            "anchors": {
                "sdo.4403": 20.0,
                "sdo.4405": 20.0
            }
        }),
        json!({
            "label": "PD 环",
            "modes": [-128],
            "keys": ["sdo.4302", "sdo.4303", "sdo.4304", "sdo.4305"],
            "anchors": {
                "sdo.4302": 50.0,
                "sdo.4304": 50.0
            }
        }),
    ]
}

pub(in crate::daemon) fn build_fsaneo_scope_profile() -> Value {
    json!({
        "schema": "rtscope-profile/v1",
        "name": "FSANeo",
        "axisGroups": {
            "current": { "title": "电流 (A)" },
            "velocity": { "title": "速度 (rad/s)" },
            "angle": { "title": "角度 (rad)" },
            "torque": { "title": "力矩 (N·m)" },
            "voltage": { "title": "母线电压 (V)" },
            "power": { "title": "功率 (W)" },
            "temp": { "title": "温度 (°C)" },
            "percent": { "title": "进度 (%)" }
        },
        "channels": [
            { "id": "output_position_rad", "label": "Tx 输出轴位置", "group": "TxPDO · 输出轴", "unit": "rad", "axisGroup": "angle", "color": "#8B5CF6", "defaultVisible": false, "dashed": false },
            { "id": "output_velocity_rad_s", "label": "Tx 输出轴速度", "group": "TxPDO · 输出轴", "unit": "rad/s", "axisGroup": "velocity", "color": "#10B981", "defaultVisible": false, "dashed": false },
            { "id": "load_torque_nm", "label": "Tx 负载力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#EF4444", "defaultVisible": false, "dashed": false },
            { "id": "em_torque_nm", "label": "Tx 电磁力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#D946EF", "defaultVisible": false, "dashed": false },
            { "id": "iq_a", "label": "Tx q 轴电流", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#0EA5E9", "defaultVisible": false, "dashed": false },
            { "id": "bus_voltage_v", "label": "Tx 母线电压", "group": "TxPDO · 电流电压", "unit": "V", "axisGroup": "voltage", "color": "#EAB308", "defaultVisible": false, "dashed": false },
            { "id": "input_power_w", "label": "Tx 输入功率", "group": "TxPDO · 功率", "unit": "W", "axisGroup": "power", "color": "#F59E0B", "defaultVisible": false, "dashed": false },
            { "id": "output_power_w", "label": "Tx 输出功率", "group": "TxPDO · 功率", "unit": "W", "axisGroup": "power", "color": "#22C55E", "defaultVisible": false, "dashed": false },
            { "id": "loss_power_w", "label": "Tx 损耗功率", "group": "TxPDO · 功率", "unit": "W", "axisGroup": "power", "color": "#EF4444", "defaultVisible": false, "dashed": false },
            { "id": "inverter_temp_c", "label": "Tx 驱动板温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#94A3B8", "defaultVisible": false, "dashed": false },
            { "id": "motor_temp_c", "label": "Tx 电机温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#FB7185", "defaultVisible": false, "dashed": false },
            { "id": "rx_output_position_rad", "label": "Rx 输出轴位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#A78BFA", "defaultVisible": false, "dashed": true },
            { "id": "rx_output_velocity_rad_s", "label": "Rx 输出轴速度", "group": "RxPDO · 实际接收", "unit": "rad/s", "axisGroup": "velocity", "color": "#34D399", "defaultVisible": false, "dashed": true },
            { "id": "rx_torque_nm", "label": "Rx 输出轴力矩", "group": "RxPDO · 实际接收", "unit": "N·m", "axisGroup": "torque", "color": "#F97316", "defaultVisible": false, "dashed": true },
            { "id": "rx_iq_a", "label": "Rx q 轴电流", "group": "RxPDO · 实际接收", "unit": "A", "axisGroup": "current", "color": "#F59E0B", "defaultVisible": false, "dashed": true },
            { "id": "cmd_output_position_rad", "label": "下发 输出轴位置", "group": "工作台 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#C084FC", "defaultVisible": false, "dashed": true },
            { "id": "cmd_output_velocity_rad_s", "label": "下发 输出轴速度", "group": "工作台 · 下发指令", "unit": "rad/s", "axisGroup": "velocity", "color": "#6EE7B7", "defaultVisible": false, "dashed": true },
            { "id": "cmd_torque_nm", "label": "下发 输出轴力矩", "group": "工作台 · 下发指令", "unit": "N·m", "axisGroup": "torque", "color": "#FB923C", "defaultVisible": false, "dashed": true },
            { "id": "cmd_iq_a", "label": "下发 q 轴电流", "group": "工作台 · 下发指令", "unit": "A", "axisGroup": "current", "color": "#38BDF8", "defaultVisible": false, "dashed": true },
            { "id": "valid_flags", "label": "有效标志", "unit": "", "hidden": true },
            { "id": "feedback_mode", "label": "控制模式", "unit": "", "hidden": true },
            { "id": "statusword", "label": "状态字", "unit": "", "hidden": true },
            { "id": "error_code", "label": "故障码", "unit": "", "hidden": true },
            { "id": "fault_bits", "label": "故障字 · 执行器", "unit": "", "hidden": true },
            { "id": "fault_bits_1", "label": "故障字 · 驱动板", "unit": "", "hidden": true },
            { "id": "fault_bits_2", "label": "故障字 · 软件", "unit": "", "hidden": true },
            { "id": "fault_bits_3", "label": "故障字 · 校准 · 编码器", "unit": "", "hidden": true },
            { "id": "fault_bits_4", "label": "故障字 · 校准 · 力矩传感器", "unit": "", "hidden": true },
            { "id": "fault_bits_5", "label": "故障字 · 校准 · 摩擦与齿槽", "unit": "", "hidden": true },
            { "id": "calibration_progress", "label": "校准进度", "unit": "%", "axisGroup": "percent", "hidden": true },
            { "id": "pending_calibration_confirm", "label": "待确认校准结果", "unit": "", "hidden": true },
            { "id": "completed_calibrations", "label": "已校准掩码", "unit": "", "hidden": true },
            { "id": "rx_mode", "label": "Rx 控制模式", "unit": "", "hidden": true, "dashed": true },
            { "id": "rx_controlword", "label": "Rx 控制字", "unit": "", "hidden": true, "dashed": true },
            { "id": "cmd_mode", "label": "下发控制模式", "unit": "", "hidden": true, "dashed": true },
            { "id": "cmd_controlword", "label": "下发控制字", "unit": "", "hidden": true, "dashed": true },
            { "id": "controlword", "label": "控制字", "unit": "", "hidden": true, "dashed": true },
            { "id": "mode", "label": "控制模式", "unit": "", "hidden": true, "dashed": true },
            { "id": "target", "label": "目标给定", "unit": "", "hidden": true, "dashed": true },
            { "id": "velocity_ff", "label": "前馈速度", "unit": "rad/s", "hidden": true, "dashed": true },
            { "id": "torque_ff", "label": "前馈电流", "unit": "A", "hidden": true, "dashed": true },
            { "id": "cal_command", "label": "校准指令", "unit": "", "hidden": true, "dashed": true },
            { "id": "cal_confirm", "label": "校准确认字", "unit": "", "hidden": true, "dashed": true }
        ],
        "presetTabs": [
            {
                "id": "main",
                "title": "实时示波器",
                "kind": "time",
                "removable": false,
                "windowSeconds": 2.0,
                "scaleMode": "dual",
                "trigger": { "mode": "auto", "channel": "iq_a", "edge": "rising", "level": 0.0 }
            },
            {
                "id": "fft",
                "title": "FFT 频谱",
                "kind": "fft",
                "removable": false
            }
        ]
    })
}

pub(in crate::daemon) fn ensure_fsaneo_tuning_entries(
    entries: &mut Vec<Value>,
    torque_bank: bool,
    sdo_values: &BTreeMap<String, Value>,
) {
    let has_any = |list: &[Value], keys: &[&str]| {
        list.iter().any(|e| {
            e["hidden"] != true
                && e["type"] == "f32"
                && e["id"].as_str().is_some_and(|id| keys.contains(&id))
        })
    };
    let push_fallback = |list: &mut Vec<Value>, id: &str, label: &str, unit: &str, coe_idx: u16| {
        let val = sdo_values.get(id).cloned().unwrap_or_else(|| json!(0.0));
        list.push(json!({
            "id": id,
            "name": id,
            "label": label,
            "group": "增益",
            "layer": "应用",
            "section": "",
            "type": "f32",
            "unit": unit,
            "min": 0.0,
            "exclusiveMin": false,
            "max": 1000.0,
            "preview": true,
            "hidden": false,
            "writable": false,
            "options": Value::Null,
            "binding": format!("0x{coe_idx:04X}:00"),
            "index": format!("0x{coe_idx:04X}"),
            "value": val
        }));
    };
    let effort_unit = if torque_bank { "N·m" } else { "A" };
    if !has_any(entries, &["sdo.4503"]) {
        let idx = if torque_bank {
            FSANEO_COE_POS_TOR_KP
        } else {
            FSANEO_COE_POS_CUR_KP
        };
        push_fallback(entries, "sdo.4503", "Kp", "(rad/s)/rad", idx);
    }
    if !has_any(entries, &["sdo.4402", "sdo.4404"]) {
        let (id, idx) = if torque_bank {
            ("sdo.4402", FSANEO_COE_VEL_TOR_KP)
        } else {
            ("sdo.4404", FSANEO_COE_VEL_CUR_KP)
        };
        push_fallback(entries, id, "Kp", &format!("{effort_unit}/(rad/s)"), idx);
    }
    if !has_any(entries, &["sdo.4403", "sdo.4405"]) {
        let (id, idx) = if torque_bank {
            ("sdo.4403", FSANEO_COE_VEL_TOR_KI)
        } else {
            ("sdo.4405", FSANEO_COE_VEL_CUR_KI)
        };
        push_fallback(entries, id, "Ki", &format!("{effort_unit}/rad"), idx);
    }
    if !has_any(entries, &["sdo.4302", "sdo.4304"]) {
        let id = if torque_bank { "sdo.4302" } else { "sdo.4304" };
        push_fallback(
            entries,
            id,
            "Kp",
            &format!("{effort_unit}/rad"),
            FSANEO_COE_PD_KP,
        );
    }
    if !has_any(entries, &["sdo.4303", "sdo.4305"]) {
        let id = if torque_bank { "sdo.4303" } else { "sdo.4305" };
        push_fallback(
            entries,
            id,
            "Kd",
            &format!("{effort_unit}/(rad/s)"),
            FSANEO_COE_PD_KD,
        );
    }
}

pub(super) fn pack_fsaneo_rx(
    eff_ctrl: u16,
    desired_mode: i8,
    eff_flags: u8,
    sequence: u32,
    eff_target: f32,
    vel_ff: f32,
    trq_ff: f32,
) -> [u8; FSANEO_RX_BYTES] {
    let seq = sequence.max(1);
    let special = fsaneo_special_cmd(eff_flags);
    let is_pd_mode = desired_mode == -128;
    let is_pos_mode = matches!(desired_mode, 1 | 8);
    let is_trq_mode = matches!(desired_mode, 4 | 10 | -124);
    let is_ff_mode = matches!(desired_mode, 1 | 3 | 8 | 9 | -128);

    let pos = if (is_pos_mode || is_pd_mode) && eff_target.is_finite() {
        eff_target
    } else {
        0.0
    };
    let vel = if is_pd_mode && vel_ff.is_finite() {
        vel_ff
    } else if !is_pos_mode && !is_pd_mode && !is_trq_mode && eff_target.is_finite() {
        eff_target
    } else {
        0.0
    };
    let ff_effort = if is_ff_mode && trq_ff.is_finite() {
        trq_ff
    } else {
        0.0
    };
    let trq_target = if is_trq_mode && eff_target.is_finite() {
        eff_target
    } else {
        0.0
    };
    let v_ff_val = if is_pos_mode && vel_ff.is_finite() {
        vel_ff
    } else {
        0.0
    };

    let mut values = [0u8; 16];
    values[0..4].copy_from_slice(&pos.to_le_bytes());
    values[4..6].copy_from_slice(&ethercat::float16::encode(vel).to_le_bytes());
    values[6..8].copy_from_slice(&ethercat::float16::encode(ff_effort).to_le_bytes());
    values[8..10].copy_from_slice(&ethercat::float16::encode(trq_target).to_le_bytes());
    values[10..12].copy_from_slice(&ethercat::float16::encode(trq_target).to_le_bytes());
    values[12..14].copy_from_slice(&ethercat::float16::encode(v_ff_val).to_le_bytes());
    values[14..16].copy_from_slice(&ethercat::float16::encode(ff_effort).to_le_bytes());

    let mut payload = [0u8; 24];
    payload[0..4].copy_from_slice(&seq.to_le_bytes());
    payload[4..6].copy_from_slice(&eff_ctrl.to_le_bytes());
    payload[6] = desired_mode as u8;
    payload[7..23].copy_from_slice(&values);
    payload[23] = special;
    let checksum = crc32fast::hash(&payload);

    let mut wire = [0u8; FSANEO_RX_BYTES];
    wire[0..2].copy_from_slice(&eff_ctrl.to_le_bytes());
    wire[2..6].copy_from_slice(&checksum.to_le_bytes());
    wire[6..10].copy_from_slice(&seq.to_le_bytes());
    wire[10] = desired_mode as u8;
    wire[11..27].copy_from_slice(&values);
    wire[27] = special;
    wire
}

pub struct LiveEthercatSession {
    pub(super) master: ethercat::Master,
    pub(super) nic: String,
    pub(super) slave: u16,
    pub(super) pdo_profile: String,
    pub(super) protocol: EthercatProtocol,
}

impl LiveEthercatSession {
    pub(super) fn stop_safely(mut self, sequence: u32) {
        let wire = match &self.protocol {
            EthercatProtocol::AbdFoc(mapping) => {
                let mut safe = [0u8; ETHERCAT_RX_BYTES];
                safe[4..8].copy_from_slice(&sequence.to_le_bytes());
                mapping.pack_rx(&safe)
            }
            EthercatProtocol::Fsaneo => pack_fsaneo_rx(0, 9, 0, sequence, 0.0, 0.0, 0.0).to_vec(),
            EthercatProtocol::Tchl(session) => {
                let safe = ethercat_tchl::TchlRxCommand {
                    controlword: 6,
                    mode: 8,
                    ..Default::default()
                };
                session.layout.pack_rx(&safe)
            }
            EthercatProtocol::Huayan(session) => {
                let safe = ethercat_huayan::HuayanRxCommand {
                    controlword: 6,
                    mode: 8,
                    ..Default::default()
                };
                session.layout.pack_rx(&safe)
            }
            EthercatProtocol::Yita(session) => {
                let safe = ethercat_yita::YitaRxCommand {
                    controlword: 0,
                    mode: 8,
                    ..Default::default()
                };
                session.layout.pack_rx(&safe)
            }
        };
        let _ = self.master.write_outputs(self.slave, &wire);
        let _ = self.master.exchange_cycle(2_000);
        let _ = self.master.enter_preop();
    }
}

impl RtlinkDaemonState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_ethercat_command(
        &self,
        eff_ctrl: u16,
        desired_mode: i8,
        eff_flags: u8,
        sequence: u32,
        eff_target: f32,
        vel_ff: f32,
        trq_ff: f32,
        sound: Option<[f32; 5]>,
        pcm_pdo: Option<[u32; 9]>,
        tuning: Option<(u32, [f32; motion::tuning::SLOT_COUNT])>,
    ) -> [u8; ETHERCAT_RX_BYTES] {
        let mut cmd = [0u8; ETHERCAT_RX_BYTES];
        let eff_ctrl = if eff_flags == 0 && tuning.is_some_and(|(m, _)| m != 0) {
            eff_ctrl | motion::tuning::CONTROLWORD_TUNING_WRITE
        } else {
            eff_ctrl
        };
        cmd[0..2].copy_from_slice(&eff_ctrl.to_le_bytes());
        cmd[2] = desired_mode as u8;
        cmd[3] = eff_flags;
        cmd[4..8].copy_from_slice(&sequence.to_le_bytes());

        let routed_off = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .and_then(|spec| {
                spec.target_routing
                    .iter()
                    .find(|r| r.modes.contains(&i64::from(desired_mode)))
                    .map(|r| r.offset.saturating_sub(32))
            })
            .unwrap_or(match desired_mode {
                1 | 8 | -128 => 8,
                10 | -124 => 16,
                _ => 12,
            });
        if (8..=64).contains(&routed_off) && eff_target.is_finite() {
            cmd[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
        }
        if routed_off != 12 && vel_ff.is_finite() {
            cmd[12..16].copy_from_slice(&vel_ff.to_le_bytes());
        }
        let eff_trq_ff = trq_ff;
        if routed_off != 16 && eff_trq_ff.is_finite() {
            cmd[16..20].copy_from_slice(&eff_trq_ff.to_le_bytes());
        }
        if let Some(kp) = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
        {
            cmd[24..28].copy_from_slice(&(kp as f32).to_le_bytes());
        }
        if let Some(kd) = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
        {
            cmd[28..32].copy_from_slice(&(kd as f32).to_le_bytes());
        }
        if eff_flags == 0
            && let Some((mask, values)) = tuning.filter(|(m, _)| *m != 0)
        {
            for (i, &val) in values.iter().enumerate() {
                if i < 8 {
                    let off = 24 + i * 4;
                    cmd[off..off + 4].copy_from_slice(&val.to_le_bytes());
                } else if (mask & motion::tuning::TUNING_TORQUE_LIMIT) != 0 {
                    cmd[60..64].copy_from_slice(&val.to_le_bytes());
                }
            }
            cmd[56..60].copy_from_slice(&mask.to_le_bytes());
        } else if eff_flags == 0
            && let Some(words) = pcm_pdo
        {
            for (i, &w) in words.iter().enumerate() {
                let off = 32 + i * 4;
                cmd[off..off + 4].copy_from_slice(&w.to_le_bytes());
            }
        } else if eff_flags == 0
            && let Some(snd) = sound
        {
            for (i, &val) in snd.iter().enumerate() {
                let off = 48 + i * 4;
                cmd[off..off + 4].copy_from_slice(&val.to_le_bytes());
            }
        }
        cmd
    }

    #[cfg(test)]
    pub(super) fn decode_ethercat_feedback(&mut self, inputs: &[u8]) -> bool {
        self.decode_ethercat_feedback_mapped(inputs, &EthercatPdoMapping::full())
            .is_some()
    }

    pub(super) fn decode_ethercat_feedback_mapped(
        &mut self,
        inputs: &[u8],
        mapping: &EthercatPdoMapping,
    ) -> Option<(u16, u32, Option<bool>)> {
        let full = mapping.unpack_tx(inputs)?;
        let has_echo = mapping.has_tx_echo();

        let mut buf = [0u8; 256];
        buf[32..100].copy_from_slice(&self.ethercat_last_cmd[0..68]);
        buf[124..256].copy_from_slice(&full[0..132]);

        update_value(&mut self.txpdo_values, "valid_flags", f64::from(buf[127]));
        let mut got_any = false;
        for entry in &self.profile.pdo.txpdo {
            if has_echo && word(&buf, 184) != 0 && entry.key() == "completed_calibrations" {
                continue;
            }
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if !has_echo && off_usize >= 184 {
                    continue;
                }
                if off_usize < buf.len()
                    && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                {
                    update_value(&mut self.txpdo_values, entry.key(), val);
                    got_any = true;
                } else {
                    self.txpdo_values.remove(entry.key());
                }
            }
        }
        let mut echo_fault_words = false;
        let echo_owned = if has_echo {
            update_value(
                &mut self.txpdo_values,
                "rx_controlword",
                f64::from(u16::from_le_bytes([buf[248], buf[249]])),
            );
            update_value(
                &mut self.txpdo_values,
                "error_code",
                f64::from(feedback_error(&buf)),
            );
            got_any |= self.decode_mailbox_readback(&buf, true);
            if word(&buf, 184) == 0 {
                for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..]
                    .iter()
                    .enumerate()
                {
                    update_value(
                        &mut self.txpdo_values,
                        id,
                        f64::from(word(&buf, 192 + i * 4)),
                    );
                }
                echo_fault_words = true;
                let angle = f32::from_bits(word(&buf, 212));
                if angle.is_finite() {
                    update_value(
                        &mut self.txpdo_values,
                        "electrical_angle_rad",
                        f64::from(angle),
                    );
                }
            }
            Some((word(&buf, 236) & 2) != 0)
        } else {
            None
        };
        if mapping.has_tx_diagnostics()
            && u32::from_le_bytes(full[132..136].try_into().unwrap()) == DIAG_MAGIC
        {
            self.diagnostics.receive_ethercat(&full[132..320]);
            if !echo_fault_words {
                let (diag_faults, _) = self.diagnostics.active_masks();
                for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..]
                    .iter()
                    .enumerate()
                {
                    update_value(&mut self.txpdo_values, id, f64::from(diag_faults[i + 1]));
                }
            }
        }
        let fw_power = if has_echo {
            mailbox::decode_echo_input_power_w(&buf)
        } else {
            None
        };
        got_any |= self.update_derived_power_channels(fw_power);
        if got_any {
            let statusword = u16::from_le_bytes([full[0], full[1]]);
            let fb_seq = u32::from_le_bytes([full[8], full[9], full[10], full[11]]);
            Some((statusword, fb_seq, echo_owned))
        } else {
            None
        }
    }

    fn infer_fsaneo_legacy_stage(&self, valid: u8, raw_progress: u32) -> u32 {
        let active = (valid & 16) != 0;
        let Some((wf_id, phase)) = self
            .workflow_states
            .iter()
            .find(|(_, p)| matches!(p, WorkflowPhase::Running { .. }))
        else {
            return 0;
        };
        let feedback_seen = matches!(
            phase,
            WorkflowPhase::Running {
                feedback_seen: true,
                ..
            }
        );
        if !active && feedback_seen && raw_progress == 1000 {
            return self
                .profile
                .workflows
                .iter()
                .find(|w| w["id"].as_str() == Some(wf_id.as_str()))
                .and_then(|w| w["poll"].get("readyValue"))
                .and_then(as_f64)
                .map_or(0, |v| v.round().clamp(0.0, 255.0) as u32);
        }
        if active && wf_id == "electrical_zero" {
            return if raw_progress < 30 {
                1
            } else if raw_progress < 500 {
                2
            } else if raw_progress < 975 {
                3
            } else {
                4
            };
        }
        0
    }

    pub(super) fn decode_fsaneo_feedback(
        &mut self,
        inputs: &[u8],
    ) -> Option<(u16, u32, Option<bool>)> {
        if inputs.len() < FSANEO_TX_BYTES {
            return None;
        }
        let u16_at = |off: usize| u16::from_le_bytes([inputs[off], inputs[off + 1]]);
        let u32_at = |off: usize| u32::from_le_bytes(inputs[off..off + 4].try_into().unwrap());
        let f16_at = |off: usize| ethercat::float16::decode(u16_at(off));

        let statusword = u16_at(0);
        let mode = inputs[10];
        let pos = f32::from_le_bytes(inputs[11..15].try_into().unwrap());
        let vel = f16_at(15);
        let iq = f16_at(17);
        let load_torque = f16_at(19);
        let em_torque = f16_at(21);
        let inv_temp = f16_at(23);
        let mot_temp = f16_at(25);
        let vbus = f16_at(27);
        let faults = u32_at(29);
        let echo_word = u32_at(33);
        let valid_and_progress = u32_at(37);
        let capabilities = u32_at(41);
        let protocol_magic = u32_at(45);
        let fb_seq = u32_at(49);
        let sample_us = u32_at(53);
        let ext_word = u32_at(57);
        let is_abd2 = protocol_magic == FSANEO_PROTOCOL_MAGIC;
        self.ethercat_has_tx_echo = is_abd2;
        let valid = if is_abd2 {
            (valid_and_progress & 0xFF) as u8
        } else {
            0x02 | 0x20 | 0x40
        };
        let raw_progress = if is_abd2 {
            (valid_and_progress >> 8) & 0xFFFF
        } else {
            0
        };
        let has_ext = is_abd2 && (ext_word & FSANEO_EXT_VALID_BIT) != 0;
        let (cal_stage, ext_error_code, ext_completed, ext_features) = if has_ext {
            let stage = ext_word & 0xFF;
            let has_err = (ext_word & FSANEO_EXT_ERROR_BIT) != 0;
            let payload16 = ((ext_word >> 8) & 0xFFFF) as u16;
            let feats = ((ext_word >> 25) & 0x3F) as u8;
            if has_err {
                (stage, payload16, None, feats)
            } else {
                (stage, 0u16, Some(payload16), feats)
            }
        } else if is_abd2 {
            let stage = self.infer_fsaneo_legacy_stage(valid, raw_progress);
            let closed_loop = matches!(mode as i8, 1 | 3 | 4 | 8 | 9 | 10 | -128);
            let sensorless = (((echo_word & 0xFFFF) as u16) & 0x0800) != 0;
            let aligned = (valid & 8) != 0 && closed_loop && !sensorless;
            (stage, 0u16, Some(u16::from(aligned)), 0u8)
        } else {
            (0, 0u16, None, 0u8)
        };
        let cal_progress = raw_progress | ((cal_stage & 0xFF) << 16);

        let mut buf = [0u8; 256];
        buf[32..100].copy_from_slice(&self.ethercat_last_cmd[0..68]);
        buf[124..126].copy_from_slice(&statusword.to_le_bytes());
        buf[126] = mode;
        buf[127] = valid;
        buf[128..132].copy_from_slice(&faults.to_le_bytes());
        buf[132..136].copy_from_slice(&fb_seq.to_le_bytes());
        buf[136..140].copy_from_slice(&sample_us.to_le_bytes());
        buf[140..144].copy_from_slice(&f32::NAN.to_le_bytes());
        buf[144..148].copy_from_slice(&f32::NAN.to_le_bytes());
        buf[148..152].copy_from_slice(&pos.to_le_bytes());
        buf[152..156].copy_from_slice(&vel.to_le_bytes());
        buf[156..160].copy_from_slice(&iq.to_le_bytes());
        buf[160..164].copy_from_slice(&em_torque.to_le_bytes());
        buf[164..168].copy_from_slice(&load_torque.to_le_bytes());
        buf[168..172].copy_from_slice(&vbus.to_le_bytes());
        buf[172..176].copy_from_slice(&inv_temp.to_le_bytes());
        buf[176..180].copy_from_slice(&mot_temp.to_le_bytes());
        buf[180..184].copy_from_slice(&cal_progress.to_le_bytes());
        buf[190..192].copy_from_slice(&ext_error_code.to_le_bytes());
        buf[212..216].copy_from_slice(&f32::NAN.to_le_bytes());
        if let Some(mask) = ext_completed {
            buf[216..220].copy_from_slice(&f32::from(mask).to_le_bytes());
        } else {
            buf[216..220].copy_from_slice(&f32::NAN.to_le_bytes());
        }
        buf[220..224].copy_from_slice(&f32::NAN.to_le_bytes());
        buf[240..244].copy_from_slice(&self.ethercat_last_cmd[12..16]);
        let raw_effort = f32::from_le_bytes(self.ethercat_last_cmd[16..20].try_into().unwrap());
        let echo_iq_a = if self.effort_is_torque_nm() {
            self.output_torque_nm_to_current_a(f64::from(raw_effort)) as f32
        } else {
            raw_effort
        };
        buf[244..248].copy_from_slice(&echo_iq_a.to_le_bytes());
        let echo_owned = if is_abd2 {
            let echo_cw = (echo_word & 0xFFFF) as u16;
            let echo_flags = ((echo_word >> 24) & 0xFF) as u8;
            buf[236..240].copy_from_slice(&u32::from(echo_flags).to_le_bytes());
            buf[248..250].copy_from_slice(&echo_cw.to_le_bytes());
            buf[250] = ((echo_word >> 16) & 0xFF) as u8;
            buf[251] = ext_features;
            buf[252..256].copy_from_slice(&capabilities.to_le_bytes());
            if self.ethercat_fsaneo_tuning && (capabilities & 0xff00_0000) == 0x4300_0000 {
                let live_torque_bank = (capabilities & (1 << 11)) != 0;
                if self.ethercat_fsaneo_torque_bank != live_torque_bank {
                    self.ethercat_fsaneo_torque_bank = live_torque_bank;
                    self.ethercat_fsaneo_tuning_refresh = true;
                    self.revision += 1;
                }
            }
            update_value(&mut self.txpdo_values, "rx_controlword", f64::from(echo_cw));
            update_value(
                &mut self.txpdo_values,
                "error_code",
                f64::from(ext_error_code),
            );
            Some((echo_flags & 2) != 0)
        } else {
            buf[248..250].copy_from_slice(&self.ethercat_last_cmd[0..2]);
            buf[250] = self.ethercat_last_cmd[2];
            None
        };

        update_value(&mut self.txpdo_values, "valid_flags", f64::from(buf[127]));
        let mut got_any = false;
        for entry in &self.profile.pdo.txpdo {
            if ext_completed.is_none() && entry.key() == "completed_calibrations" {
                continue;
            }
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if off_usize < buf.len()
                    && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                {
                    update_value(&mut self.txpdo_values, entry.key(), val);
                    got_any = true;
                } else {
                    self.txpdo_values.remove(entry.key());
                }
            }
        }
        got_any |= self.decode_mailbox_readback(&buf, true);
        got_any |= self.update_derived_power_channels(None);
        got_any.then_some((statusword, fb_seq, echo_owned))
    }

    pub(super) fn close_ethercat_session(&mut self, live: &mut Option<LiveEthercatSession>) {
        if let Some(session) = live.take() {
            self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
            session.stop_safely(self.mbox_sequence);
        }
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = None;
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_fsaneo_tuning = false;
        self.ethercat_fsaneo_torque_bank = false;
        self.ethercat_fsaneo_tuning_refresh = false;
        self.ethercat_last_cmd = [0u8; ETHERCAT_RX_BYTES];
        if let Some(mut tchl) = self.tchl_active.take() {
            tchl.sdo.fail_all("EtherCAT 会话已关闭");
        }
        if let Some(mut huayan) = self.huayan_active.take() {
            huayan.sdo.fail_all("EtherCAT 会话已关闭");
        }
        if let Some(mut yita) = self.yita_active.take() {
            yita.sdo.fail_all("EtherCAT 会话已关闭");
        }
    }

    pub(super) fn reboot_ethercat_slave(&mut self, live: &mut Option<LiveEthercatSession>) {
        self.reboot_requested = false;
        self.sdo.reset();
        self.pending_flag_pulses.clear();
        self.pending_ctrl_pulses.clear();
        let is_fsaneo = live
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, EthercatProtocol::Fsaneo));
        let is_huayan = live
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, EthercatProtocol::Huayan(_)))
            || self.huayan_active.is_some();
        let is_yita = live
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, EthercatProtocol::Yita(_)))
            || self.yita_active.is_some();
        let is_tchl = live
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, EthercatProtocol::Tchl(_)))
            || self.tchl_active.is_some();
        let slave = live
            .as_ref()
            .map(|s| s.slave)
            .unwrap_or_else(|| self.ethercat_slave.max(1));
        let mut master_opt = live.take().map(|mut s| {
            let _ = s.master.stop();
            s.master
        });
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = None;
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_fsaneo_tuning = false;
        self.ethercat_fsaneo_torque_bank = false;
        self.ethercat_fsaneo_tuning_refresh = false;
        self.ethercat_last_cmd = [0u8; ETHERCAT_RX_BYTES];
        if let Some(mut tchl) = self.tchl_active.take() {
            tchl.sdo.fail_all("设备正在重启");
        }
        if let Some(mut huayan) = self.huayan_active.take() {
            huayan.sdo.fail_all("设备正在重启");
        }
        if let Some(mut yita) = self.yita_active.take() {
            yita.sdo.fail_all("设备正在重启");
        }

        if is_fsaneo {
            drop(master_opt);
            self.push_log(
                "warn",
                LogSource::Connect,
                "FSANeo 外部 CM4 固件不支持 EtherCAT 远程重启",
            );
            self.revision += 1;
            return;
        }
        if is_huayan {
            drop(master_opt);
            self.push_log(
                "warn",
                LogSource::Connect,
                "华沿关节模组不支持 EtherCAT 远程软重启, 请直接对模组重新上下电",
            );
            self.revision += 1;
            return;
        }
        let (idx, payload): (u16, Vec<u8>) = if is_tchl {
            (
                ethercat_tchl::sdo::PR8_00_SOFTWARE_RESET_INDEX,
                1u16.to_le_bytes().to_vec(),
            )
        } else if is_yita {
            (
                ethercat_yita::APP_CMD_INDEX,
                ethercat_yita::APP_CMD_RESET_MCU.to_le_bytes().to_vec(),
            )
        } else {
            (
                ETHERCAT_RESTART_INDEX,
                ETHERCAT_RESTART_SIGNATURE.to_le_bytes().to_vec(),
            )
        };
        let reboot_res = if let Some(master) = master_opt.as_mut() {
            master.sdo_write(slave, idx, 0, &payload)
        } else if !self.ethercat_nic.trim().is_empty() {
            ethercat::Master::open(&self.ethercat_nic)
                .and_then(|mut master| master.sdo_write(slave, idx, 0, &payload))
        } else {
            Err("未选择 EtherCAT 网卡".into())
        };
        drop(master_opt);
        match reboot_res {
            Ok(()) => self.push_log("info", LogSource::Connect, "已通过 EtherCAT 重启目标设备"),
            Err(e) => self.push_log(
                "warn",
                LogSource::Connect,
                format!("EtherCAT 重启命令失败: {e}"),
            ),
        }
        self.revision += 1;
        self.reboot_cooldown_until = Some(Instant::now() + Duration::from_millis(120));
    }

    pub(super) fn open_ethercat_session(&mut self) -> Result<Option<LiveEthercatSession>, String> {
        self.open_ethercat_session_with_identity(&Value::Null, None, false)
    }

    pub(super) fn open_ethercat_session_with_identity(
        &mut self,
        sn_param: &Value,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) -> Result<Option<LiveEthercatSession>, String> {
        if crate::session_share::find_ethercat_session_any(Some(&self.ethercat_nic))
            .ok()
            .flatten()
            .is_some()
        {
            self.ethercat_pdo_unsupported = true;
            let (root, model, target_name, _) = self.active_device_target();
            self.ensure_records_for(sn_param, &root, &model, &target_name)?;
            self.push_log(
                "info",
                LogSource::Connect,
                "检测到外部共享 EtherCAT 会话, 保持 SDO 兼容模式",
            );
            return Ok(None);
        }
        let mut master = match ethercat::Master::open(&self.ethercat_nic) {
            Ok(master) => master,
            Err(e) => {
                if !self.connected {
                    self.scanned_slaves.clear();
                    self.ethercat_slave = 0;
                }
                return Err(e);
            }
        };
        let backend = ethercat::backend_label();
        if !backend.is_empty() {
            self.push_log(
                "info",
                LogSource::Connect,
                format!("EtherCAT 传输层已启用: {backend}"),
            );
        }
        for hint in ethercat::inspect_nic_realtime(&self.ethercat_nic).warnings {
            self.push_log("warn", LogSource::Connect, hint);
        }
        self.scanned_slaves = Self::format_ethercat_slaves(&master.slaves);
        let slave = if self.ethercat_slave > 0
            && master
                .slaves
                .iter()
                .any(|s| s.position == self.ethercat_slave)
        {
            self.ethercat_slave
        } else if let Some(first) = master.slaves.first() {
            self.ethercat_slave = first.position;
            first.position
        } else {
            return Err("未检测到任何 EtherCAT 从站".into());
        };
        let Some(slave_info) = master.slaves.iter().find(|s| s.position == slave).cloned() else {
            return Err("未检测到任何 EtherCAT 从站".into());
        };
        if slave_info.vendor == ethercat_tchl::TCHL_VENDOR_ID {
            return self.open_tchl_session(
                master,
                slave,
                &slave_info,
                sn_param,
                explicit_label,
                use_uid_identity,
            );
        }
        if ethercat_huayan::is_huayan_slave_info(&slave_info) {
            return self.open_huayan_session(
                master,
                slave,
                &slave_info,
                sn_param,
                explicit_label,
                use_uid_identity,
            );
        }
        if ethercat_yita::is_yita_slave_info(&slave_info)
            && !ethercat_yita::is_abdfoc_magic_present(&mut master, slave)
        {
            return self.open_yita_session(
                master,
                slave,
                &slave_info,
                sn_param,
                explicit_label,
                use_uid_identity,
            );
        }
        let is_fsaneo =
            slave_info.vendor == FSANEO_VENDOR_ID && slave_info.product == FSANEO_PRODUCT_CODE;
        let probed_uid = if is_fsaneo {
            None
        } else {
            Self::read_ethercat_uid_from_master(&mut master, slave, &slave_info)
        };

        let (rx_read, tx_read) = if is_fsaneo {
            (None, None)
        } else {
            if let Ok(magic) = master.sdo_read(slave, 0x2000, 0)
                && magic.len() >= 4
                && u32::from_le_bytes(magic[..4].try_into().unwrap()) != ETHERCAT_PROTOCOL_MAGIC
            {
                if slave_info.coe()
                    && ethercat_huayan::probe_huayan_coe_signature(&mut master, slave)
                {
                    return self.open_huayan_session(
                        master,
                        slave,
                        &slave_info,
                        sn_param,
                        explicit_label,
                        use_uid_identity,
                    );
                }
                if slave_info.coe() && ethercat_yita::probe_yita_coe_signature(&mut master, slave) {
                    return self.open_yita_session(
                        master,
                        slave,
                        &slave_info,
                        sn_param,
                        explicit_label,
                        use_uid_identity,
                    );
                }
                self.ethercat_pdo_unsupported = true;
                let ext_root = self.external_devices_base().join("ethercat");
                let ext_name = if slave_info.name.trim().is_empty() {
                    "EtherCAT 从站"
                } else {
                    slave_info.name.trim()
                };
                self.ensure_records_for(sn_param, &ext_root, "ethercat", ext_name)?;
                self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
                self.push_log(
                    "info",
                    LogSource::Connect,
                    "该 EtherCAT 从站未使用 ABD-FOC 周期协议, 保持 SDO 模式",
                );
                return Ok(None);
            }
            if let Some(desired) = EthercatPdoMapping::for_profile(&self.ethercat_pdo_profile) {
                let _ =
                    write_pdo_assign(&mut master, slave, RX_PDO_ASSIGN_INDEX, &desired.rx_groups);
                let _ =
                    write_pdo_assign(&mut master, slave, TX_PDO_ASSIGN_INDEX, &desired.tx_groups);
            }
            (
                read_pdo_assign(&mut master, slave, RX_PDO_ASSIGN_INDEX),
                read_pdo_assign(&mut master, slave, TX_PDO_ASSIGN_INDEX),
            )
        };

        master.map()?;
        let Some(info) = master.slaves.iter().find(|s| s.position == slave) else {
            return Err("EtherCAT 从站映射后丢失".into());
        };
        let out_bytes = info.output_bits.div_ceil(8);
        let in_bytes = info.input_bits.div_ceil(8);
        let protocol = if is_fsaneo {
            if out_bytes == FSANEO_RX_BYTES && in_bytes == FSANEO_TX_BYTES {
                EthercatProtocol::Fsaneo
            } else {
                self.ethercat_pdo_unsupported = true;
                let fsaneo_root = self.external_devices_base().join("FSANeo");
                self.ensure_records_for(sn_param, &fsaneo_root, "FSANeo", "FSANeo")?;
                self.push_log(
                    "info",
                    LogSource::Connect,
                    format!(
                        "FSANeo 从站 PDO 长度 ({out_bytes}/{in_bytes} B) 与预期 ({FSANEO_RX_BYTES}/{FSANEO_TX_BYTES} B) 不符, 保持 SDO 模式"
                    ),
                );
                return Ok(None);
            }
        } else if let Some(mapping) =
            EthercatPdoMapping::resolve(rx_read.as_deref(), tx_read.as_deref(), out_bytes, in_bytes)
        {
            EthercatProtocol::AbdFoc(mapping)
        } else {
            if slave_info.coe() && ethercat_huayan::probe_huayan_coe_signature(&mut master, slave) {
                return self.open_huayan_session(
                    master,
                    slave,
                    &slave_info,
                    sn_param,
                    explicit_label,
                    use_uid_identity,
                );
            }
            if slave_info.coe() && ethercat_yita::probe_yita_coe_signature(&mut master, slave) {
                return self.open_yita_session(
                    master,
                    slave,
                    &slave_info,
                    sn_param,
                    explicit_label,
                    use_uid_identity,
                );
            }
            self.ethercat_pdo_unsupported = true;
            let ext_root = self.external_devices_base().join("ethercat");
            let ext_name = if slave_info.name.trim().is_empty() {
                "EtherCAT 从站"
            } else {
                slave_info.name.trim()
            };
            self.ensure_records_for(sn_param, &ext_root, "ethercat", ext_name)?;
            self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
            self.push_log(
                "info",
                LogSource::Connect,
                format!(
                    "EtherCAT 从站 PDO 长度 ({out_bytes}/{in_bytes} B) 非 ABD-FOC 协议, 保持 SDO 模式"
                ),
            );
            return Ok(None);
        };

        let mut fsaneo_tuning_ok = false;
        let mut fsaneo_torque_bank = false;
        if matches!(protocol, EthercatProtocol::Fsaneo) {
            let fsaneo_root = self.external_devices_base().join("FSANeo");
            self.ensure_records_for(sn_param, &fsaneo_root, "FSANeo", "FSANeo")?;
            if let Some(torque_bank) = self.probe_and_seed_fsaneo_tuning(&mut master, slave) {
                fsaneo_tuning_ok = true;
                fsaneo_torque_bank = torque_bank;
            }
        } else {
            if self.active_device_model_override.is_none() {
                let db_path = self.records_db_path();
                let (detected_model, _) = Self::probe_ethercat_slave_model(
                    &mut master,
                    slave,
                    &slave_info,
                    probed_uid.as_deref(),
                    &db_path,
                );
                self.active_device_model_override = detected_model;
            }
            let (root, model, target_name, _) = self.active_device_target();
            self.ensure_records_for(sn_param, &root, &model, &target_name)?;
            self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
        }

        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        let init_cmd = self.build_ethercat_command(
            0,
            desired_mode,
            0,
            self.mbox_sequence,
            0.0,
            0.0,
            0.0,
            None,
            None,
            None,
        );
        let init_wire = match &protocol {
            EthercatProtocol::AbdFoc(mapping) => mapping.pack_rx(&init_cmd),
            EthercatProtocol::Fsaneo => {
                pack_fsaneo_rx(0, desired_mode, 0, self.mbox_sequence, 0.0, 0.0, 0.0).to_vec()
            }
            EthercatProtocol::Tchl(_) | EthercatProtocol::Huayan(_) | EthercatProtocol::Yita(_) => {
                unreachable!()
            }
        };
        let _ = master.set_watchdog(slave, ethercat_tchl::SM_WATCHDOG_TIMEOUT_MS);
        master.write_outputs(slave, &init_wire)?;
        self.ethercat_last_cmd = init_cmd;
        master.safe_op()?;
        master.start()?;
        let _ = master.exchange_cycle(2_000);

        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = protocol.has_rx_tuning();
        self.ethercat_has_tx_echo = protocol.has_tx_echo();
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = Some(Instant::now());
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_fsaneo_tuning = fsaneo_tuning_ok;
        self.ethercat_fsaneo_torque_bank = fsaneo_torque_bank;
        self.ethercat_fsaneo_tuning_refresh = fsaneo_tuning_ok;
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        let (rx_bytes, tx_bytes) = protocol.sizes();
        let nic_lbl = self
            .network_adapters
            .iter()
            .find(|a| a["value"].as_str() == Some(self.ethercat_nic.as_str()))
            .and_then(|a| a["label"].as_str())
            .unwrap_or(self.ethercat_nic.as_str());
        let mode_tag = match &protocol {
            EthercatProtocol::AbdFoc(_) => "ABD-FOC",
            EthercatProtocol::Fsaneo => "FSANeo 外部 CM4",
            EthercatProtocol::Tchl(_) | EthercatProtocol::Huayan(_) | EthercatProtocol::Yita(_) => {
                unreachable!()
            }
        };
        self.push_log(
            "info",
            LogSource::Connect,
            format!(
                "EtherCAT 周期 PDO 已就绪 ({mode_tag} · {nic_lbl} · 从站 #{slave} · Rx {rx_bytes}B / Tx {tx_bytes}B)"
            ),
        );
        self.revision += 1;
        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            protocol,
        }))
    }

    pub(super) fn has_active_or_pending_workflow(&self) -> bool {
        self.feedback_calibrating()
            || self.workflow_states.values().any(|phase| {
                matches!(
                    phase,
                    WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm
                )
            })
    }

    pub(super) fn observe_ethercat_ownership(&mut self, echo_owned: Option<bool>, now: Instant) {
        match echo_owned {
            Some(true) => {
                if !self.ethercat_session_claimed {
                    if self.comm_timeout_count > 0 {
                        self.comm_reclaim_count = self.comm_reclaim_count.saturating_add(1);
                    }
                    self.ethercat_session_claimed = true;
                    self.ethercat_claim_warned = false;
                }
            }
            Some(false) => {
                if self.ethercat_session_claimed {
                    self.comm_timeout_count = self.comm_timeout_count.saturating_add(1);
                    self.last_comm_fault_status = Some(4);
                    self.ethercat_session_claimed = false;
                    self.ethercat_claim_started = Some(now);
                    self.ethercat_claim_cycles = 0;
                    self.ethercat_claim_warned = false;
                    if !self.can_auto_reclaim_idle() {
                        self.reset_motion_commands();
                        self.workflow_states.clear();
                        self.archive.cancel();
                        if self
                            .last_session_loss_log_at
                            .is_none_or(|t| t.elapsed() >= Duration::from_millis(1500))
                        {
                            self.last_session_loss_log_at = Some(Instant::now());
                            self.push_log(
                                "error",
                                LogSource::Connect,
                                "EtherCAT 控制会话已超时, 已撤销使能并保持在线自动重握",
                            );
                        }
                        self.revision += 1;
                    }
                } else if self.ethercat_claim_started.is_none() {
                    self.ethercat_claim_started = Some(now);
                }
            }
            None => {
                self.ethercat_claim_cycles = self.ethercat_claim_cycles.saturating_add(1);
                let started = *self.ethercat_claim_started.get_or_insert(now);
                if !self.ethercat_session_claimed
                    && self.ethercat_claim_cycles >= ETHERCAT_CLAIM_FALLBACK_CYCLES
                    && now.saturating_duration_since(started) >= ETHERCAT_CLAIM_FALLBACK_HOLD
                {
                    self.ethercat_session_claimed = true;
                    self.ethercat_claim_warned = false;
                }
            }
        }
    }

    pub(super) fn step_ethercat_tx(
        &mut self,
        protocol: &EthercatProtocol,
        now: Instant,
        now_s: f64,
        write_outputs: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        if let EthercatProtocol::Tchl(session) = protocol {
            return self.step_tchl_tx(session, now, now_s, write_outputs);
        }
        if let EthercatProtocol::Huayan(session) = protocol {
            return self.step_huayan_tx(session, now, now_s, write_outputs);
        }
        if let EthercatProtocol::Yita(session) = protocol {
            return self.step_yita_tx(session, now, now_s, write_outputs);
        }
        self.step_midi();
        let is_fsaneo = matches!(protocol, EthercatProtocol::Fsaneo);
        let cur_statusword = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;

        let last_cw = u16::from_le_bytes([self.ethercat_last_cmd[0], self.ethercat_last_cmd[1]]);
        let last_flags = self.ethercat_last_cmd[3];
        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| now.saturating_duration_since(t) >= ETHERCAT_PULSE_HOLD);
        if pulse_ready && self.pending_ctrl_pulses.is_empty() && self.pending_flag_pulses.is_empty()
        {
            self.last_pulse_step_at = None;
        }
        let waiting_echo = self.can_waiting_for_echo();
        let holding_pulse = self.last_pulse_step_at.is_some() && !pulse_ready;
        let unclaimed = !self.ethercat_session_claimed;

        if unclaimed
            && !self.ethercat_claim_warned
            && self
                .ethercat_claim_started
                .is_some_and(|t| now.saturating_duration_since(t) >= ETHERCAT_CLAIM_WARN_AFTER)
        {
            self.ethercat_claim_warned = true;
            self.push_log(
                "warn",
                LogSource::Connect,
                "EtherCAT 尚未获得设备控制权, 请确认未同时占用 J-Link 或 CAN-FD 会话",
            );
            self.revision += 1;
        }

        let (raw_t, eff_v, eff_q) = if unclaimed {
            (0.0, 0.0, 0.0)
        } else {
            self.compute_effective_motion_commands(cur_statusword, now_s)
        };
        let eff_id = if unclaimed {
            0.0
        } else {
            self.sysid_id_command(now_s)
        };
        let (eff_ctrl, eff_flags, force_tx, eff_t, next_pp) = if unclaimed {
            (0u16, 0u8, false, raw_t, None)
        } else if waiting_echo || holding_pulse {
            (last_cw, last_flags, false, raw_t, None)
        } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
            (pulse_cw, 0u8, true, raw_t, None)
        } else {
            if is_fsaneo && self.ethercat_fsaneo_cal_flags.is_some() {
                while self.pending_flag_pulses.front() == Some(&0) {
                    self.pending_flag_pulses.pop_front();
                }
            }
            if let Some(&pulse_fl) = self.pending_flag_pulses.front() {
                (6u16, pulse_fl, true, raw_t, None)
            } else {
                if is_fsaneo
                    && self.ethercat_fsaneo_cal_flags.is_some()
                    && !self.has_active_or_pending_workflow()
                {
                    self.ethercat_fsaneo_cal_flags = None;
                }
                if is_fsaneo && let Some(held) = self.ethercat_fsaneo_cal_flags {
                    (6u16, held, false, raw_t, None)
                } else {
                    let enable_seq = self
                        .profile
                        .connection
                        .mailbox
                        .as_ref()
                        .map(|m| m.enable_sequence.as_slice())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&[6, 7, 15]);
                    let want_cw = self.desired_controlword();
                    let stepped_cw = step_cia402_enable(want_cw, cur_statusword, enable_seq);
                    let (pp_cw, pp_target, next_pp) = self.plan_pp_command(
                        stepped_cw,
                        cur_statusword,
                        desired_mode,
                        raw_t as f32,
                        now,
                    );
                    let eff_t = if desired_mode == 1 {
                        f64::from(pp_target)
                    } else {
                        raw_t
                    };
                    (pp_cw, 0u8, false, eff_t, Some(next_pp))
                }
            }
        };

        let mut sig_h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        eff_ctrl.hash(&mut sig_h);
        desired_mode.hash(&mut sig_h);
        eff_flags.hash(&mut sig_h);
        eff_t.to_bits().hash(&mut sig_h);
        eff_v.to_bits().hash(&mut sig_h);
        eff_q.to_bits().hash(&mut sig_h);
        eff_id.to_bits().hash(&mut sig_h);
        if desired_mode == -128 {
            if let Some(kp) = self.rxpdo_values.get("pd_kp").and_then(as_f64) {
                kp.to_bits().hash(&mut sig_h);
            }
            if let Some(kd) = self.rxpdo_values.get("pd_kd").and_then(as_f64) {
                kd.to_bits().hash(&mut sig_h);
            }
        }
        if !unclaimed
            && eff_flags == 0
            && let Some(snd) = self.pending_sound_frame
        {
            for v in snd {
                v.to_bits().hash(&mut sig_h);
            }
        }
        let cmd_sig = sig_h.finish();

        let keepalive_interval = if unclaimed {
            ETHERCAT_CLAIM_INTERVAL
        } else {
            self.profile
                .connection
                .mailbox
                .as_ref()
                .map(mailbox::command_refresh_interval)
                .unwrap_or(Duration::from_millis(16))
        };
        let keepalive_due = self
            .last_cmd_write_at
            .is_none_or(|t| now.saturating_duration_since(t) >= keepalive_interval);
        let send_tuning = !unclaimed
            && !holding_pulse
            && eff_flags == 0
            && self.pending_tuning_mask != 0
            && protocol.has_rx_tuning();
        let pcm_pdo_arg = if !unclaimed
            && !holding_pulse
            && !waiting_echo
            && eff_flags == 0
            && !send_tuning
            && protocol.has_rx_tuning()
            && self.audio.has_pdo_stream_work()
        {
            let amp_a = self.midi.amplitude_a * self.midi.volume * self.system_volume.gain();
            let axis_mode = self.midi.axis_mode;
            let loop_en = if self.band.playing {
                self.band.loop_enabled
            } else {
                self.midi.loop_enabled
            };
            let curr_lim = self.midi_current_limit_a();
            let drive_en = (cur_statusword & 0x0004) != 0 && (cur_statusword & 0x0008) == 0;
            let pkt = self
                .audio
                .pull_pcm_pdo_packet(now, drive_en, amp_a, axis_mode, loop_en, curr_lim);
            if pkt.is_some() {
                self.sync_band_runtime_from_audio();
            }
            pkt
        } else {
            None
        };
        let due_tx = if self.keepalive_paused() {
            false
        } else if waiting_echo {
            keepalive_due
        } else {
            force_tx
                || send_tuning
                || pcm_pdo_arg.is_some()
                || (!unclaimed && !holding_pulse && self.sound_frame_dirty)
                || cmd_sig != self.last_cmd_signature
                || keepalive_due
        };

        if !due_tx {
            return Ok(false);
        }

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        let tuning_arg =
            send_tuning.then_some((self.pending_tuning_mask, self.pending_tuning_values));
        let sound_arg = (!unclaimed && !holding_pulse && pcm_pdo_arg.is_none())
            .then_some(self.pending_sound_frame)
            .flatten();
        let mut cmd = self.build_ethercat_command(
            eff_ctrl,
            desired_mode,
            eff_flags,
            self.mbox_sequence,
            eff_t as f32,
            eff_v as f32,
            eff_q as f32,
            sound_arg,
            pcm_pdo_arg,
            tuning_arg,
        );
        if self.mode_supports_id_target(i64::from(desired_mode))
            && eff_id.is_finite()
            && eff_id != 0.0
        {
            cmd[20..24].copy_from_slice(&(eff_id as f32).to_le_bytes());
        }
        let mut rx_buf = [0u8; ETHERCAT_RX_BYTES];
        let fsa_buf: [u8; FSANEO_RX_BYTES];
        let wire: &[u8] = match protocol {
            EthercatProtocol::AbdFoc(mapping) => mapping.pack_rx_into(&cmd, &mut rx_buf),
            EthercatProtocol::Fsaneo => {
                fsa_buf = pack_fsaneo_rx(
                    eff_ctrl,
                    desired_mode,
                    eff_flags,
                    self.mbox_sequence,
                    eff_t as f32,
                    eff_v as f32,
                    eff_q as f32,
                );
                &fsa_buf
            }
            EthercatProtocol::Tchl(_) | EthercatProtocol::Huayan(_) | EthercatProtocol::Yita(_) => {
                unreachable!()
            }
        };
        write_outputs(wire)?;
        self.ethercat_last_cmd = cmd;
        if !unclaimed && let Some(next_pp) = next_pp {
            self.pp_setpoint = next_pp;
        }
        if force_tx {
            let was_ctrl = !self.pending_ctrl_pulses.is_empty();
            self.can_pulse_sent(now);
            if is_fsaneo {
                if was_ctrl {
                    self.ethercat_fsaneo_cal_flags = None;
                } else if fsaneo_is_calibration_flag(eff_flags) {
                    self.ethercat_fsaneo_cal_flags = Some(eff_flags);
                } else if matches!(eff_flags, 2 | 130 | 131) {
                    self.ethercat_fsaneo_cal_flags = None;
                }
            }
        }
        if send_tuning {
            self.pending_tuning_mask = 0;
        } else if !unclaimed
            && !holding_pulse
            && eff_flags == 0
            && self.pending_sound_frame.is_some()
        {
            self.sound_frame_dirty = false;
            if (!self.midi.playing || self.midi.paused) && !self.midi.is_live_active() {
                self.pending_sound_frame = None;
            }
        }
        self.last_cmd_signature = cmd_sig;
        self.last_cmd_write_at = Some(now);
        Ok(true)
    }

    pub(super) fn ingest_ethercat_rx(
        &mut self,
        protocol: &EthercatProtocol,
        inputs: &[u8],
        now: Instant,
        now_s: f64,
    ) -> bool {
        let decoded = match protocol {
            EthercatProtocol::AbdFoc(mapping) => {
                self.decode_ethercat_feedback_mapped(inputs, mapping)
            }
            EthercatProtocol::Fsaneo => self.decode_fsaneo_feedback(inputs),
            EthercatProtocol::Tchl(session) => self.decode_tchl_feedback(session, inputs),
            EthercatProtocol::Huayan(session) => self.decode_huayan_feedback(session, inputs),
            EthercatProtocol::Yita(session) => self.decode_yita_feedback(session, inputs),
        };
        if let Some((statusword, fb_seq, echo_owned)) = decoded {
            let (fb_mode, echo_cw) = match protocol {
                EthercatProtocol::AbdFoc(mapping) => mapping
                    .unpack_tx(inputs)
                    .map(|full| {
                        let echo = mapping
                            .has_tx_echo()
                            .then(|| u16::from_le_bytes([full[124], full[125]]));
                        (Some(full[2] as i8), echo)
                    })
                    .unwrap_or((None, None)),
                EthercatProtocol::Fsaneo => {
                    let mode = inputs.get(10).map(|&b| b as i8);
                    let echo = (self.ethercat_has_tx_echo && inputs.len() >= 35)
                        .then(|| u16::from_le_bytes([inputs[33], inputs[34]]));
                    (mode, echo)
                }
                EthercatProtocol::Tchl(_)
                | EthercatProtocol::Huayan(_)
                | EthercatProtocol::Yita(_) => (
                    self.txpdo_values
                        .get("feedback_mode")
                        .copied()
                        .filter(|v| v.is_finite())
                        .map(|v| v.round() as i8),
                    None,
                ),
            };
            self.observe_ethercat_ownership(echo_owned, now);
            self.observe_pp_feedback(statusword, fb_mode, echo_cw, now);
            self.revoke_faulted_enable(statusword);
            self.can_echo_received();
            self.record_hardware_sample();
            self.observe_motion_feedback(now, Some(fb_seq));
            let sample_t = self.clamp_monotonic_scope_time(now_s, now_s, 1e-6);
            self.queue_scope_sample(sample_t);
            true
        } else {
            false
        }
    }

    pub(super) fn tick_ethercat_session(&mut self, live: &mut Option<LiveEthercatSession>) {
        if let Some(session) = live.as_ref()
            && (session.nic != self.ethercat_nic
                || (self.ethercat_slave > 0 && session.slave != self.ethercat_slave)
                || (session.protocol.uses_pdo_profile()
                    && session.pdo_profile != self.ethercat_pdo_profile))
        {
            self.close_ethercat_session(live);
        }
        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if backed_off {
            return;
        }
        if live.is_none() {
            match self.open_ethercat_session() {
                Ok(Some(session)) => *live = Some(session),
                Ok(None) => return,
                Err(e) => {
                    if self.last_hw_error_at.is_none() {
                        self.push_log(
                            "warn",
                            LogSource::Connect,
                            format!("启动 EtherCAT 周期 PDO 失败: {e}"),
                        );
                    }
                    self.last_hw_error_at = Some(Instant::now());
                    return;
                }
            }
        }

        let Some(mut session) = live.take() else {
            return;
        };
        if matches!(session.protocol, EthercatProtocol::Tchl(_)) {
            let need_remap = self.tchl_active.as_ref().and_then(|tchl| {
                let want_mit = self.motion_mode() == -6 && tchl.info.mit_supported;
                let sensor_changed =
                    !want_mit && tchl.info.torque_sensor_enabled != tchl.mapped_torque_sensor;
                ((want_mit != tchl.mit_mapped || sensor_changed)
                    && !self.is_drive_enabled()
                    && tchl.homing.is_none()
                    && !tchl.sdo.busy())
                .then_some(want_mit)
            });
            if let Some(want_mit) = need_remap
                && let Err(e) = self.remap_tchl_pdo(&mut session, want_mit)
            {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        }
        let now = Instant::now();
        let now_s = self.started.elapsed().as_secs_f64();

        {
            let protocol = &session.protocol;
            let master = &mut session.master;
            let slave = session.slave;
            if let Err(e) = self.step_ethercat_tx(protocol, now, now_s, |wire| {
                master.write_outputs(slave, wire)
            }) {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        }

        let cycle_us = match &session.protocol {
            EthercatProtocol::Tchl(tchl_sess) => {
                if tchl_sess.dc_enabled && tchl_sess.dc_period_us > 0 {
                    tchl_sess.dc_period_us.clamp(1_000, 3_000)
                } else {
                    (1_000_000.0 / self.configured_sample_hz.clamp(100.0, 1_000.0)).round() as u32
                }
            }
            EthercatProtocol::Huayan(huayan_sess) => {
                if huayan_sess.dc_enabled && huayan_sess.dc_period_us > 0 {
                    huayan_sess.dc_period_us.clamp(1_000, 4_000)
                } else {
                    (1_000_000.0 / self.configured_sample_hz.clamp(100.0, 1_000.0)).round() as u32
                }
            }
            EthercatProtocol::Yita(yita_sess) => {
                if yita_sess.dc_enabled && yita_sess.dc_period_us > 0 {
                    yita_sess.dc_period_us.clamp(1_000, 4_000)
                } else {
                    (1_000_000.0 / self.configured_sample_hz.clamp(100.0, 1_000.0)).round() as u32
                }
            }
            _ => (1_000_000.0 / self.configured_sample_hz.clamp(50.0, 10_000.0))
                .round()
                .clamp(
                    f64::from(ethercat::MIN_CYCLE_US),
                    f64::from(ethercat::MAX_CYCLE_US),
                ) as u32,
        };
        match session.master.exchange_periodic(cycle_us) {
            Ok(true) => {}
            Ok(false) => {
                *live = Some(session);
                return;
            }
            Err(e) => {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        }
        let mut rx_stack = [0u8; 512];
        let rx_heap;
        let inputs: &[u8] = match session.master.inputs_slice(session.slave, &mut rx_stack) {
            Ok(Some(slice)) => slice,
            Ok(None) => match session.master.inputs(session.slave) {
                Ok(data) => {
                    rx_heap = data;
                    &rx_heap
                }
                Err(e) => {
                    *live = Some(session);
                    self.lost_ethercat(live, e);
                    return;
                }
            },
            Err(e) => {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        };
        self.ingest_ethercat_rx(&session.protocol, inputs, Instant::now(), now_s);
        if matches!(session.protocol, EthercatProtocol::Fsaneo) {
            self.tick_fsaneo_tuning(&mut session);
        } else if matches!(session.protocol, EthercatProtocol::Tchl(_)) {
            self.tick_tchl_sdo(&mut session);
        } else if matches!(session.protocol, EthercatProtocol::Huayan(_)) {
            self.tick_huayan_sdo(&mut session);
        } else if matches!(session.protocol, EthercatProtocol::Yita(_)) {
            self.tick_yita_sdo(&mut session);
        }
        *live = Some(session);
    }

    fn profile_uses_torque_tuning_bank(&self) -> bool {
        if let Some(caps) = self.host_capabilities {
            return (caps & (1 << 11)) != 0;
        }
        if !self.profile.pdo.torque_calibration.is_empty() || self.effort_is_torque_nm() {
            return true;
        }
        let has_tor = self
            .profile
            .find_sdo("sdo.4402")
            .is_some_and(|e| !e.hidden && e.writable);
        let has_cur = self
            .profile
            .find_sdo("sdo.4404")
            .is_some_and(|e| !e.hidden && e.writable);
        has_tor && !has_cur
    }

    pub(super) fn apply_fsaneo_tuning_slot_readback(&mut self, slot: usize, val: f32) {
        if !val.is_finite() || slot >= motion::tuning::SLOT_COUNT {
            return;
        }
        let spec = &motion::tuning::SLOTS[slot];
        let val = val.clamp(spec.min as f32, spec.max as f32);
        self.rxpdo_values
            .insert(spec.pdo_key.to_owned(), json!(val));
        self.rxpdo_actual_values
            .insert(format!("rx_{}", spec.pdo_key), f64::from(val));
        for &sdo_key in spec.sdo_keys {
            self.sdo_values.insert(sdo_key.to_owned(), json!(val));
        }
    }

    fn probe_and_seed_fsaneo_tuning(
        &mut self,
        master: &mut ethercat::Master,
        slave: u16,
    ) -> Option<bool> {
        let read_opt = |m: &mut ethercat::Master, idx: u16, is_f16: bool| -> Option<f32> {
            let bytes = m.sdo_read(slave, idx, 0).ok()?;
            decode_fsaneo_tuning_value(&bytes, is_f16)
        };
        let pd_kp = read_opt(master, FSANEO_COE_PD_KP, true)?;
        let pd_kd = read_opt(master, FSANEO_COE_PD_KD, true)?;
        let tor = [
            read_opt(master, FSANEO_COE_POS_TOR_KP, false),
            read_opt(master, FSANEO_COE_VEL_TOR_KP, false),
            read_opt(master, FSANEO_COE_VEL_TOR_KI, false),
        ];
        let cur = [
            read_opt(master, FSANEO_COE_POS_CUR_KP, false),
            read_opt(master, FSANEO_COE_VEL_CUR_KP, false),
            read_opt(master, FSANEO_COE_VEL_CUR_KI, false),
        ];
        if tor.iter().all(Option::is_none) && cur.iter().all(Option::is_none) {
            return None;
        }
        let tor_nonzero = tor.iter().flatten().any(|&v| v.abs() > 0.0);
        let cur_nonzero = cur.iter().flatten().any(|&v| v.abs() > 0.0);
        let torque_bank = if tor_nonzero && !cur_nonzero {
            true
        } else if cur_nonzero && !tor_nonzero {
            false
        } else if tor.iter().all(Option::is_some) && cur.iter().all(Option::is_none) {
            true
        } else if cur.iter().all(Option::is_some) && tor.iter().all(Option::is_none) {
            false
        } else {
            self.profile_uses_torque_tuning_bank()
        };
        let active = if torque_bank { tor } else { cur };
        self.apply_fsaneo_tuning_slot_readback(0, pd_kp);
        self.apply_fsaneo_tuning_slot_readback(1, pd_kd);
        if let Some(pos_kp) = active[0] {
            self.apply_fsaneo_tuning_slot_readback(4, pos_kp);
        }
        if let Some(vel_kp) = active[1] {
            self.apply_fsaneo_tuning_slot_readback(2, vel_kp);
        }
        if let Some(vel_ki) = active[2] {
            self.apply_fsaneo_tuning_slot_readback(3, vel_ki);
        }
        Some(torque_bank)
    }

    fn tick_fsaneo_tuning(&mut self, session: &mut LiveEthercatSession) {
        if !self.ethercat_fsaneo_tuning || !self.ethercat_session_claimed {
            return;
        }
        let mask = self.pending_tuning_mask & motion::tuning::FSANEO_TUNING_MASK;
        let torque_bank = self.ethercat_fsaneo_torque_bank;
        let mut changed = false;
        if mask != 0 {
            let slot = mask.trailing_zeros() as usize;
            self.pending_tuning_mask &= !(1u32 << slot);
            if let Some((idx, is_f16)) = fsaneo_tuning_slot_coe(slot, torque_bank) {
                let payload = encode_fsaneo_tuning_value(self.pending_tuning_values[slot], is_f16);
                let started = Instant::now();
                match session
                    .master
                    .sdo_write_live(session.slave, idx, 0, &payload)
                {
                    Ok(()) => {
                        if let Ok(rb) = session.master.sdo_read_live(session.slave, idx, 0)
                            && let Some(actual) = decode_fsaneo_tuning_value(&rb, is_f16)
                        {
                            self.apply_fsaneo_tuning_slot_readback(slot, actual);
                        }
                    }
                    Err(err) => {
                        self.push_log(
                            "warn",
                            LogSource::Control,
                            format!("FSANeo CoE 在线调参写入 0x{idx:04X} 失败: {err}"),
                        );
                    }
                }
                if started.elapsed() >= Duration::from_millis(4) {
                    let _ = session.master.exchange_cycle(2_000);
                }
            }
            changed = true;
        } else if self.ethercat_fsaneo_tuning_refresh {
            let slot = usize::from(self.ethercat_fsaneo_tuning_refresh_cursor);
            if slot <= 4 {
                if let Some((idx, is_f16)) = fsaneo_tuning_slot_coe(slot, torque_bank) {
                    let started = Instant::now();
                    if let Ok(rb) = session.master.sdo_read_live(session.slave, idx, 0)
                        && let Some(actual) = decode_fsaneo_tuning_value(&rb, is_f16)
                    {
                        self.apply_fsaneo_tuning_slot_readback(slot, actual);
                        changed = true;
                    }
                    if started.elapsed() >= Duration::from_millis(4) {
                        let _ = session.master.exchange_cycle(2_000);
                    }
                }
                self.ethercat_fsaneo_tuning_refresh_cursor = (slot + 1) as u8;
            }
            if self.ethercat_fsaneo_tuning_refresh_cursor > 4 {
                self.ethercat_fsaneo_tuning_refresh_cursor = 0;
                self.ethercat_fsaneo_tuning_refresh = false;
            }
        }
        if changed {
            self.revision += 1;
        }
    }

    fn open_tchl_session(
        &mut self,
        mut master: ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
        sn_param: &Value,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) -> Result<Option<LiveEthercatSession>, String> {
        if !slave_info.coe() {
            return Err("TCHL EtherCAT 从站不支持 CoE 协议".into());
        }
        let info = ethercat_tchl::TchlDeviceInfo::probe(&mut master, slave, slave_info);
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(1.0);
        self.rxpdo_values.insert("pd_kp".into(), json!(kp));
        self.rxpdo_values.insert("pd_kd".into(), json!(kd));

        let mut sdo = ethercat_tchl::sdo::TchlSdoState::default();
        sdo.read_all_preop(&mut master, slave, info.mit_supported, kp, kd);

        let layout =
            ethercat_tchl::TchlPdoLayout::configure_and_readback(&mut master, slave, &info, false)?;
        master.map()?;
        let Some(mapped) = master.slaves.iter().find(|s| s.position == slave) else {
            return Err("TCHL EtherCAT 从站映射后丢失".into());
        };
        let out_bytes = mapped.output_bits.div_ceil(8);
        let in_bytes = mapped.input_bits.div_ceil(8);
        if out_bytes != layout.rx_bytes || in_bytes != layout.tx_bytes {
            return Err(format!(
                "TCHL PDO 长度不匹配 (映射 {out_bytes}/{in_bytes} B, 预期 {}/{} B)",
                layout.rx_bytes, layout.tx_bytes
            ));
        }

        let sdo_count = sdo.entries.len();
        let mut tchl_state = ethercat_tchl::TchlRuntimeState::new(
            info.clone(),
            layout.clone(),
            false,
            false,
            0,
            sdo,
        );
        let tchl_root = self.external_devices_base().join("TCHL");
        let display_model = info.display_model();
        self.ensure_records_for(sn_param, &tchl_root, "TCHL", &display_model)?;
        self.remember_active_uid(
            identify::normalize_tchl_serial(&info.serial_number),
            explicit_label,
            use_uid_identity,
        );
        self.record_parameter_entries("sdo.read", "coe", &tchl_state.sdo.entries);

        let init_cmd = ethercat_tchl::TchlRxCommand {
            controlword: 6,
            mode: info.initial_mode,
            ..Default::default()
        };
        let init_wire = layout.pack_rx(&init_cmd);
        let (dc_enabled, dc_period_us) = ethercat_tchl::start_with_dc_preference(
            &mut master,
            slave,
            &init_wire,
            self.configured_sample_hz,
            info.dc_sync_configured,
        )?;

        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = true;
        self.ethercat_claim_started = Some(Instant::now());
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_fsaneo_tuning = false;
        self.ethercat_fsaneo_torque_bank = false;
        self.ethercat_fsaneo_tuning_refresh = false;
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        self.txpdo_values.clear();
        self.rxpdo_actual_values.clear();
        self.rxpdo_values.insert("controlword".into(), json!(6));
        self.rxpdo_values
            .insert("mode".into(), json!(info.initial_mode));
        self.rxpdo_values.insert("target".into(), json!(0.0));
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));

        tchl_state.dc_enabled = dc_enabled;
        tchl_state.dc_period_us = dc_period_us;
        tchl_state.last_rx = init_cmd;
        self.gravity.max_effort = tchl_state.motion_catalog.effort_span.clamp(0.5, 500.0);
        self.tchl_active = Some(tchl_state);

        let sync_desc = if dc_enabled {
            format!("DC Sync0 {} ms", dc_period_us / 1_000)
        } else {
            "FreeRun".to_owned()
        };
        let loop_desc = if info.full_closed_loop {
            "全闭环"
        } else {
            "半闭环"
        };
        let torque_desc = if info.torque_sensor_enabled {
            "含力矩传感器"
        } else {
            "无外置力矩传感器"
        };
        self.push_log(
            "info",
            LogSource::Connect,
            format!(
                "TCHL EtherCAT 已就绪 ({display_model} · {}:1 · {loop_desc} · {torque_desc} · {sync_desc} · 从站 #{slave} · Rx {}B / Tx {}B · CoE SDO {sdo_count} 项)",
                info.gear_ratio,
                layout.rx_bytes,
                layout.tx_bytes
            ),
        );
        self.connected = true;
        self.revision += 1;

        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            protocol: EthercatProtocol::Tchl(Box::new(ethercat_tchl::TchlSession {
                layout,
                mit_mapped: false,
                dc_enabled,
                dc_period_us,
            })),
        }))
    }

    fn remap_tchl_pdo(
        &mut self,
        session: &mut LiveEthercatSession,
        want_mit: bool,
    ) -> Result<(), String> {
        let Some(info) = self.tchl_active.as_ref().map(|t| t.info.clone()) else {
            return Ok(());
        };
        let actual_pos = self
            .txpdo_values
            .get("output_position_rad")
            .copied()
            .filter(|v| v.is_finite())
            .or_else(|| self.rxpdo_values.get("target").and_then(as_f64))
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(1.0);
        let cpr_out = info.counts_per_output_rad();
        let pos_counts = (actual_pos * cpr_out)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;

        let build_init_cmd = |mit_mode: bool, fallback_mode: i8| ethercat_tchl::TchlRxCommand {
            controlword: 6,
            mode: if mit_mode { -6 } else { fallback_mode },
            target_pos_counts: pos_counts,
            mit_pos_rad: actual_pos as f32,
            mit_kp: kp as f32,
            mit_kd: kd as f32,
            ..Default::default()
        };

        let apply = |master: &mut ethercat::Master,
                     slave: u16,
                     mit_mode: bool,
                     use_mit_tx_float: bool,
                     fallback_mode: i8,
                     sample_hz: f64,
                     prefer_dc: bool|
         -> Result<
            (
                ethercat_tchl::TchlPdoLayout,
                ethercat_tchl::TchlRxCommand,
                bool,
                u32,
            ),
            String,
        > {
            master.enter_preop()?;
            master.unmap()?;
            let layout = ethercat_tchl::TchlPdoLayout::configure_and_readback_with_opts(
                master,
                slave,
                &info,
                mit_mode,
                use_mit_tx_float,
            )?;
            master.map()?;
            let Some(mapped) = master.slaves.iter().find(|s| s.position == slave) else {
                return Err("TCHL 重映射后从站丢失".into());
            };
            let out_bytes = mapped.output_bits.div_ceil(8);
            let in_bytes = mapped.input_bits.div_ceil(8);
            if out_bytes != layout.rx_bytes || in_bytes != layout.tx_bytes {
                return Err(format!(
                    "TCHL 重映射 PDO 长度不匹配 (映射 {out_bytes}/{in_bytes} B, 预期 {}/{} B)",
                    layout.rx_bytes, layout.tx_bytes
                ));
            }
            let init_cmd = build_init_cmd(mit_mode, fallback_mode);
            let init_wire = layout.pack_rx(&init_cmd);
            let (dc_enabled, dc_period_us) = ethercat_tchl::start_with_dc_preference(
                master, slave, &init_wire, sample_hz, prefer_dc,
            )?;
            Ok((layout, init_cmd, dc_enabled, dc_period_us))
        };

        let summarize_err = |err: &str| -> String {
            let mut lines = err
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && *l != "详情:");
            let first = lines.next().unwrap_or("未知错误");
            if let Some(second) = lines.next() {
                format!("{first} ({second})")
            } else {
                first.to_owned()
            }
        };

        let cur_mode = self.motion_mode().clamp(-128, 127) as i8;
        let non_mit_mode = if cur_mode != -6 && cur_mode != 0 {
            cur_mode
        } else {
            self.tchl_active
                .as_ref()
                .map(|t| t.last_rx.mode)
                .filter(|&m| m != -6 && m != 0)
                .unwrap_or(8)
        };
        let prefer_dc = self
            .tchl_active
            .as_ref()
            .is_some_and(|t| t.dc_enabled || t.info.dc_sync_configured);
        let sample_hz = self.configured_sample_hz;
        let want_tx_float = want_mit && (info.has_mit_tx_4007 || info.has_mit_tx_4008);
        let mut disable_tx_float = false;
        let mut disable_mit_support = false;

        let first_attempt = apply(
            &mut session.master,
            session.slave,
            want_mit,
            want_tx_float,
            non_mit_mode,
            sample_hz,
            prefer_dc,
        );
        let attempt = match first_attempt {
            Ok(ok) => Ok(ok),
            Err(_) if want_mit && want_tx_float => {
                match apply(
                    &mut session.master,
                    session.slave,
                    true,
                    false,
                    non_mit_mode,
                    sample_hz,
                    prefer_dc,
                ) {
                    Ok(ok) => {
                        disable_tx_float = true;
                        Ok(ok)
                    }
                    Err(err) => Err(err),
                }
            }
            Err(err) => Err(err),
        };

        let (layout, init_cmd, actual_mit, dc_enabled, dc_period_us) = match attempt {
            Ok((layout, init_cmd, dc_enabled, dc_period_us)) => {
                (layout, init_cmd, want_mit, dc_enabled, dc_period_us)
            }
            Err(err) if want_mit => {
                let reason = summarize_err(&err);
                self.push_log(
                    "warn",
                    LogSource::Connect,
                    format!(
                        "切换 TCHL MIT PDO 映射失败, 当前固件不支持 MIT 映射, 已回退并隐藏 MIT 选项: {reason}"
                    ),
                );
                self.rxpdo_values.insert("mode".into(), json!(non_mit_mode));
                let (layout, init_cmd, dc_enabled, dc_period_us) = apply(
                    &mut session.master,
                    session.slave,
                    false,
                    false,
                    non_mit_mode,
                    sample_hz,
                    prefer_dc,
                )?;
                disable_mit_support = true;
                (layout, init_cmd, false, dc_enabled, dc_period_us)
            }
            Err(err) => return Err(err),
        };

        if let Some(tchl) = self.tchl_active.as_mut() {
            if disable_tx_float {
                tchl.info.has_mit_tx_4007 = false;
                tchl.info.has_mit_tx_4008 = false;
            }
            if disable_mit_support {
                tchl.info.mit_supported = false;
                tchl.sdo.remove_mit_virtual_entries();
            }
            tchl.layout = layout.clone();
            tchl.mit_mapped = actual_mit;
            tchl.mapped_torque_sensor = info.torque_sensor_enabled;
            tchl.dc_enabled = dc_enabled;
            tchl.dc_period_us = dc_period_us;
            tchl.last_rx = init_cmd;
            tchl.rebuild_metadata();
        }
        session.protocol = EthercatProtocol::Tchl(Box::new(ethercat_tchl::TchlSession {
            layout: layout.clone(),
            mit_mapped: actual_mit,
            dc_enabled,
            dc_period_us,
        }));
        self.sync_scope_profile();
        self.push_log(
            "info",
            LogSource::Connect,
            format!(
                "已切换 TCHL PDO 映射至{} (Rx {}B / Tx {}B)",
                if actual_mit {
                    "MIT 模式"
                } else {
                    "标准 CiA 402 模式"
                },
                layout.rx_bytes,
                layout.tx_bytes
            ),
        );
        self.revision += 1;
        Ok(())
    }

    pub(super) fn step_tchl_tx(
        &mut self,
        session: &ethercat_tchl::TchlSession,
        now: Instant,
        now_s: f64,
        write_outputs: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let cur_mode_disp = self
            .txpdo_values
            .get("feedback_mode")
            .copied()
            .unwrap_or(0.0) as i8;
        let actual_pos = self
            .txpdo_values
            .get("output_position_rad")
            .copied()
            .filter(|v| v.is_finite());
        let is_enabled = (cur_sw & 0x0004) != 0 && (cur_sw & 0x0008) == 0;
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_sw, now_s);
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(1.0);
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        let mut desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(8)
            .clamp(-128, 127) as i8;
        if session.mit_mapped {
            desired_mode = -6;
        } else if desired_mode == -6 {
            desired_mode = 8;
        }

        let mut homing_finished: Option<Result<&'static str, String>> = None;
        let mut cmd = ethercat_tchl::TchlRxCommand::default();
        let mut rx_phys = (0.0, 0.0, 0.0);
        let mut consumed_pulse = false;
        let mut consumed_pp_hold = false;

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| now.saturating_duration_since(t) >= ETHERCAT_PULSE_HOLD);
        if pulse_ready && self.pending_ctrl_pulses.is_empty() {
            self.last_pulse_step_at = None;
        }
        let holding_pulse = self.last_pulse_step_at.is_some() && !pulse_ready;

        {
            let Some(tchl) = self.tchl_active.as_mut() else {
                return Ok(false);
            };
            tchl.observe_enable_transition(is_enabled, now);

            if let Some(homing) = tchl.homing.as_mut() {
                let prev_mode = homing.prev_mode;
                if homing.started.elapsed() > Duration::from_secs(10) {
                    homing_finished = Some(Err("回零模式 35 超时, 已中止".into()));
                    cmd.controlword = 6;
                    cmd.mode = prev_mode;
                } else if (cur_sw & 0x0008) != 0 {
                    homing_finished = Some(Err("驱动器故障, 已中止回零置零".into()));
                    cmd.controlword = 6;
                    cmd.mode = prev_mode;
                } else {
                    match homing.phase {
                        ethercat_tchl::HomingPhase::WaitingMethodWrite => {
                            cmd.controlword = 6;
                            cmd.mode = prev_mode;
                        }
                        ethercat_tchl::HomingPhase::Enabling => {
                            cmd.mode = 6;
                            if (cur_sw & 0x006F) == 0x27 && cur_mode_disp == 6 {
                                homing.phase = ethercat_tchl::HomingPhase::Triggering;
                                cmd.controlword = 0x1F;
                            } else if tchl.brake_cooldown_active(now)
                                || !matches!(cur_sw & 0x006F, 0x21 | 0x23 | 0x27)
                            {
                                cmd.controlword = 6;
                            } else if (cur_sw & 0x006F) == 0x21 {
                                cmd.controlword = 7;
                            } else {
                                cmd.controlword = 15;
                            }
                        }
                        ethercat_tchl::HomingPhase::Triggering => {
                            cmd.mode = 6;
                            if (cur_sw & 0x2000) != 0 {
                                homing_finished =
                                    Some(Err("回零模式 35 报错, 请检查驱动器状态".into()));
                                cmd.controlword = 6;
                                cmd.mode = prev_mode;
                            } else if (cur_sw & 0x1000) != 0 {
                                homing.phase = ethercat_tchl::HomingPhase::Finishing {
                                    started_finish: now,
                                };
                                cmd.controlword = 6;
                                cmd.mode = prev_mode;
                            } else {
                                cmd.controlword = 0x1F;
                            }
                        }
                        ethercat_tchl::HomingPhase::Finishing { started_finish } => {
                            cmd.controlword = 6;
                            cmd.mode = prev_mode;
                            if !is_enabled || started_finish.elapsed() >= Duration::from_millis(300)
                            {
                                homing_finished = Some(Ok("当前位置已通过回零模式 35 置零"));
                            }
                        }
                    }
                }
            } else {
                let eff_cw = if holding_pulse {
                    tchl.last_rx.controlword
                } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
                    consumed_pulse = true;
                    pulse_cw
                } else if want_cw == 15 {
                    if (cur_sw & 0x0008) != 0
                        || tchl.brake_cooldown_active(now)
                        || !matches!(cur_sw & 0x006F, 0x21 | 0x23 | 0x27)
                    {
                        6
                    } else if (cur_sw & 0x006F) == 0x21 {
                        7
                    } else {
                        15
                    }
                } else {
                    want_cw
                };

                let cpr_out = tchl.info.counts_per_output_rad();
                let to_counts = |val: f64| -> i32 {
                    if !val.is_finite() {
                        0
                    } else {
                        (val * cpr_out)
                            .round()
                            .clamp(f64::from(i32::MIN), f64::from(i32::MAX))
                            as i32
                    }
                };
                cmd.mode = desired_mode;
                match desired_mode {
                    1 | 8 => {
                        let pos_rad = if is_enabled {
                            eff_t
                        } else {
                            actual_pos.unwrap_or(eff_t)
                        };
                        cmd.target_pos_counts = to_counts(pos_rad);
                        if desired_mode == 8 {
                            cmd.vel_offset_counts = to_counts(eff_v);
                            cmd.torque_offset_permille = tchl.info.torque_nm_to_permille(eff_q);
                            rx_phys = (pos_rad, eff_v, eff_q);
                        } else {
                            rx_phys = (pos_rad, 0.0, 0.0);
                        }
                    }
                    3 | 9 => {
                        let vel = if is_enabled { eff_t } else { 0.0 };
                        cmd.target_vel_counts = to_counts(vel);
                        if desired_mode == 9 {
                            cmd.torque_offset_permille = tchl.info.torque_nm_to_permille(eff_q);
                            rx_phys = (0.0, vel, eff_q);
                        } else {
                            rx_phys = (0.0, vel, 0.0);
                        }
                    }
                    4 | 10 => {
                        let trq = if is_enabled { eff_t } else { 0.0 };
                        let ff = if is_enabled && desired_mode == 10 {
                            eff_q
                        } else {
                            0.0
                        };
                        if tchl.info.torque_sensor_enabled
                            && tchl.info.mit_torque_closed_loop
                            && session.layout.has_rx(0x3C18, 0)
                        {
                            cmd.mode = -1;
                            cmd.sensor_torque_nm = (trq + ff) as f32;
                            rx_phys = (0.0, 0.0, trq + ff);
                        } else {
                            cmd.target_torque_permille = tchl.info.torque_nm_to_permille(trq);
                            if desired_mode == 10 {
                                cmd.torque_offset_permille = tchl.info.torque_nm_to_permille(ff);
                            }
                            rx_phys = (0.0, 0.0, trq);
                        }
                    }
                    -1 => {
                        let trq = if is_enabled { eff_t } else { 0.0 };
                        cmd.sensor_torque_nm = trq as f32;
                        rx_phys = (0.0, 0.0, trq);
                    }
                    -6 => {
                        let pos_rad = if is_enabled {
                            eff_t
                        } else {
                            actual_pos.unwrap_or(eff_t)
                        };
                        let vel = if is_enabled { eff_v } else { 0.0 };
                        let trq = if is_enabled { eff_q } else { 0.0 };
                        cmd.mit_pos_rad = pos_rad as f32;
                        cmd.mit_vel_rad_s = vel as f32;
                        cmd.mit_torque_nm = trq as f32;
                        cmd.mit_kp = kp as f32;
                        cmd.mit_kd = kd as f32;
                        rx_phys = (pos_rad, vel, trq);
                    }
                    _ => {}
                }
                let tchl_enabled_pp =
                    desired_mode == 1 && eff_cw == 15 && (cur_sw & 0x006F) == 0x27;
                let ext_raise = tchl_enabled_pp
                    && self.pp_setpoint.force_trigger
                    && self.pp_setpoint.phase != motion::PpPhase::Lowering;
                cmd.controlword = tchl.step_pp_controlword(
                    eff_cw,
                    cur_sw,
                    desired_mode,
                    cmd.target_pos_counts,
                    ext_raise,
                );
                consumed_pp_hold = tchl_enabled_pp
                    && (self.pp_setpoint.force_trigger
                        || self.pp_setpoint.phase == motion::PpPhase::Lowering);
            }
            tchl.last_rx = cmd;
            tchl.last_rx_phys = rx_phys;
        }

        if session.layout.rx_bytes <= 64 {
            let mut scratch = [0u8; 64];
            let wire = session.layout.pack_rx_into(&cmd, &mut scratch);
            write_outputs(wire)?;
        } else {
            let wire = session.layout.pack_rx(&cmd);
            write_outputs(&wire)?;
        }

        if consumed_pp_hold {
            let _ = self.pp_setpoint.take_tchl_raise();
        }
        if consumed_pulse {
            self.can_pulse_sent(now);
        }
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_output_position_rad",
            rx_phys.0,
        );
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_output_velocity_rad_s",
            rx_phys.1,
        );
        update_value(&mut self.rxpdo_actual_values, "rx_torque_nm", rx_phys.2);
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_mode",
            f64::from(cmd.mode),
        );
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_controlword",
            f64::from(cmd.controlword),
        );
        if session.mit_mapped {
            update_value(&mut self.rxpdo_actual_values, "rx_pd_kp", kp);
            update_value(&mut self.rxpdo_actual_values, "rx_pd_kd", kd);
        } else {
            self.rxpdo_actual_values.remove("rx_pd_kp");
            self.rxpdo_actual_values.remove("rx_pd_kd");
        }

        if let Some(outcome) = homing_finished {
            if let Some(tchl) = self.tchl_active.as_mut() {
                tchl.homing = None;
            }
            match outcome {
                Ok(msg) => {
                    self.workflow_states
                        .insert("position_zero".into(), WorkflowPhase::Committed);
                    if self
                        .active_motion_catalog()
                        .position_target(self.motion_mode())
                    {
                        self.rxpdo_values.insert("target".into(), json!(0.0));
                    }
                    self.push_log("info", LogSource::Calibration, msg);
                }
                Err(err) => {
                    self.workflow_states
                        .insert("position_zero".into(), WorkflowPhase::Idle);
                    self.push_log("warn", LogSource::Calibration, err);
                }
            }
            self.revision += 1;
        }
        Ok(true)
    }

    pub(super) fn decode_tchl_feedback(
        &mut self,
        session: &ethercat_tchl::TchlSession,
        inputs: &[u8],
    ) -> Option<(u16, u32, Option<bool>)> {
        let (decoded, homing_active) = {
            let tchl = self.tchl_active.as_ref()?;
            (
                session.layout.decode_tx(inputs, &tchl.info)?,
                tchl.homing.is_some(),
            )
        };
        let mut valid: u8 = 0;
        if let Some(v) = decoded.output_position_rad {
            update_value(&mut self.txpdo_values, "output_position_rad", v);
            valid |= 2;
        }
        if let Some(v) = decoded.output_velocity_rad_s {
            update_value(&mut self.txpdo_values, "output_velocity_rad_s", v);
        }
        if let Some(v) = decoded.motor_position_rad {
            update_value(&mut self.txpdo_values, "motor_position_rad", v);
        }
        if let Some(v) = decoded.motor_velocity_rpm {
            update_value(&mut self.txpdo_values, "motor_velocity_rpm", v);
        }
        if let Some(v) = decoded.em_torque_nm {
            update_value(&mut self.txpdo_values, "em_torque_nm", v);
            valid |= 128;
        }
        if let Some(v) = decoded.load_torque_nm {
            update_value(&mut self.txpdo_values, "load_torque_nm", v);
            valid |= 4;
        } else {
            self.txpdo_values.remove("load_torque_nm");
        }
        if let Some(v) = decoded.phase_current_rms_a {
            update_value(&mut self.txpdo_values, "phase_current_rms_a", v);
        }
        if let Some(v) = decoded.bus_voltage_v {
            update_value(&mut self.txpdo_values, "bus_voltage_v", v);
        }
        if let Some(v) = decoded.inverter_temp_c {
            update_value(&mut self.txpdo_values, "inverter_temp_c", v);
            valid |= 32;
        }
        if let Some(v) = decoded.motor_temp_c {
            update_value(&mut self.txpdo_values, "motor_temp_c", v);
            valid |= 64;
        }
        if homing_active {
            valid |= 16;
        }
        update_value(&mut self.txpdo_values, "valid_flags", f64::from(valid));
        update_value(
            &mut self.txpdo_values,
            "feedback_mode",
            f64::from(decoded.mode_display),
        );
        update_value(
            &mut self.txpdo_values,
            "statusword",
            f64::from(decoded.statusword),
        );
        update_value(
            &mut self.txpdo_values,
            "error_code",
            f64::from(decoded.error_code),
        );

        let (faults, warnings) =
            ethercat_tchl::diagnostics::decode_error_code(decoded.error_code, decoded.statusword);
        self.diagnostics.accept_aux_faults(faults, warnings);
        self.update_fault_words_txpdo(&faults);

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        Some((decoded.statusword, self.mbox_sequence, Some(true)))
    }

    fn tick_tchl_sdo(&mut self, session: &mut LiveEthercatSession) {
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
        let event = {
            let Some(tchl) = self.tchl_active.as_mut() else {
                return;
            };
            if let Some(wf) = tchl.sdo_workflow.as_mut() {
                if wf.started.elapsed() > Duration::from_secs(6) {
                    let wf_id = wf.wf_id.clone();
                    tchl.sdo_workflow = None;
                    self.workflow_states.insert(wf_id, WorkflowPhase::Idle);
                    self.push_log(
                        "warn",
                        LogSource::Calibration,
                        "TCHL 校准操作超时, 已自动中止",
                    );
                    self.revision += 1;
                    return;
                }
                if wf.written
                    && wf.command == ethercat_tchl::sdo::PR8_01_TORQUE_SENSOR_ZERO
                    && wf.last_poll.elapsed() >= Duration::from_millis(100)
                {
                    wf.last_poll = Instant::now();
                    tchl.sdo
                        .enqueue_poll_zero_u16(ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX, 0);
                }
            }
            if !tchl.sdo.busy() {
                return;
            }
            let mit_supported = tchl.info.mit_supported;
            let started = Instant::now();
            let ev = tchl
                .sdo
                .step_live(&mut session.master, session.slave, mit_supported, kp, kd);
            if started.elapsed() >= Duration::from_millis(4) {
                let _ = session.master.exchange_cycle(2_000);
            }
            ev
        };
        if let Some(ev) = event {
            self.handle_tchl_sdo_event(ev);
        }
    }

    fn handle_tchl_sdo_event(&mut self, event: ethercat_tchl::sdo::SdoEvent) {
        use ethercat_tchl::sdo::SdoEvent;
        match event {
            SdoEvent::Refreshed | SdoEvent::RestoredDefaults => {
                let mut rebuilt = false;
                if let Some(tchl) = self.tchl_active.as_mut() {
                    let mut changed = false;
                    for id in [
                        "tchl.3D00",
                        "tchl.3D06",
                        "tchl.3C00",
                        "tchl.3C01",
                        "tchl.3136",
                        "tchl.3137",
                    ] {
                        if let Some(val) = tchl.sdo.value_of(id) {
                            changed |= tchl.info.apply_sdo_change(id, val);
                        }
                    }
                    if changed {
                        tchl.rebuild_metadata();
                        rebuilt = true;
                    }
                }
                if rebuilt {
                    self.sync_scope_profile();
                }
                self.revision += 1;
            }
            SdoEvent::Written { id, value } => {
                let mut rebuilt = false;
                if let Some(tchl) = self.tchl_active.as_mut()
                    && tchl.info.apply_sdo_change(&id, value)
                {
                    tchl.rebuild_metadata();
                    rebuilt = true;
                }
                if rebuilt {
                    self.sync_scope_profile();
                }
                self.revision += 1;
            }
            SdoEvent::SavedEeprom => {
                self.push_log(
                    "info",
                    LogSource::Sdo,
                    "已保存 TCHL 参数至 EEPROM (Pr1.61=88)",
                );
                self.revision += 1;
            }
            SdoEvent::RawWritten { index, value } => {
                if index == ethercat_tchl::HOMING_METHOD_INDEX {
                    if let Some(tchl) = self.tchl_active.as_mut()
                        && let Some(homing) = tchl.homing.as_mut()
                        && homing.phase == ethercat_tchl::HomingPhase::WaitingMethodWrite
                    {
                        homing.phase = ethercat_tchl::HomingPhase::Enabling;
                    }
                } else if index == 0x3C01 {
                    let mut rebuilt = false;
                    if let Some(tchl) = self.tchl_active.as_mut() {
                        tchl.info.mit_torque_closed_loop = value != 0;
                        tchl.rebuild_metadata();
                        rebuilt = true;
                    }
                    if rebuilt {
                        self.sync_scope_profile();
                    }
                    self.revision += 1;
                } else if index == ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX {
                    let mut completed: Option<(String, &'static str)> = None;
                    if let Some(tchl) = self.tchl_active.as_mut()
                        && let Some(wf) = tchl.sdo_workflow.as_mut()
                    {
                        if wf.command == ethercat_tchl::sdo::PR8_01_TORQUE_SENSOR_ZERO {
                            wf.written = true;
                            wf.last_poll = Instant::now();
                            tchl.sdo.enqueue_poll_zero_u16(
                                ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX,
                                0,
                            );
                        } else {
                            let msg =
                                if wf.command == ethercat_tchl::sdo::PR8_01_SECOND_ENCODER_ZERO {
                                    "输出编码器零位已清零 (Pr8.01=5), 请断电重启驱动器生效"
                                } else {
                                    "已执行编码器错误复位 (Pr8.01=2)"
                                };
                            completed = Some((wf.wf_id.clone(), msg));
                            tchl.sdo_workflow = None;
                        }
                    }
                    if let Some((wf_id, msg)) = completed {
                        self.workflow_states.insert(wf_id, WorkflowPhase::Committed);
                        self.push_log("info", LogSource::Calibration, msg);
                        self.revision += 1;
                    }
                }
            }
            SdoEvent::RawZeroPolled { index, cleared } => {
                if index == ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX && cleared {
                    let wf_id = self
                        .tchl_active
                        .as_mut()
                        .and_then(|tchl| tchl.sdo_workflow.take())
                        .map(|wf| wf.wf_id);
                    if let Some(id) = wf_id {
                        self.workflow_states.insert(id, WorkflowPhase::Committed);
                        self.push_log(
                            "info",
                            LogSource::Calibration,
                            "内置力矩传感器置零完成 (Pr8.01=10)",
                        );
                        self.revision += 1;
                    }
                }
            }
        }
    }

    fn lost_ethercat(&mut self, live: &mut Option<LiveEthercatSession>, error: String) {
        if let Some(mut session) = live.take() {
            let _ = session.master.stop();
        }
        self.end_link();
        self.sync_scope_profile();
        self.last_hw_error_at = Some(Instant::now());
        self.push_log("error", LogSource::Connect, format!("连接已断开: {error}"));
        self.finish_records();
        self.revision += 1;
    }

    pub(in crate::daemon) fn apply_huayan_virtual_sdo(
        &mut self,
        key: &str,
        value: f64,
        silent: bool,
    ) -> Result<(), String> {
        let (msg, cfg, effort_span) = {
            let Some(huayan) = self.huayan_active.as_mut() else {
                return Err("华沿关节模组未连接".into());
            };
            let msg = huayan.info.apply_virtual_sdo(key, value)?;
            huayan.sdo.sync_virtual_scaling(&huayan.info);
            huayan.rebuild_metadata();
            (
                msg,
                huayan.info.scaling_config(),
                huayan.motion_catalog.effort_span,
            )
        };
        self.huayan_scaling = Some(cfg);
        self.gravity.max_effort = effort_span.clamp(0.5, 500.0);
        self.sync_scope_profile();
        if !silent {
            self.push_log("info", LogSource::Sdo, msg);
        }
        self.revision += 1;
        Ok(())
    }

    fn open_huayan_session(
        &mut self,
        mut master: ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
        sn_param: &Value,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) -> Result<Option<LiveEthercatSession>, String> {
        if !slave_info.coe() {
            return Err("华沿关节模组 EtherCAT 从站不支持 CoE 协议".into());
        }
        let info = ethercat_huayan::HuayanDeviceInfo::probe(
            &mut master,
            slave,
            slave_info,
            self.huayan_scaling,
        );
        self.huayan_scaling = Some(info.scaling_config());

        let mut sdo = ethercat_huayan::sdo::HuayanSdoState::default();
        sdo.read_all_preop(&mut master, slave, &info);

        let layout = ethercat_huayan::HuayanPdoLayout::configure_and_map(&mut master, slave)?;
        let sdo_count = sdo.entries.len().saturating_sub(4);
        let mut huayan_state =
            ethercat_huayan::HuayanRuntimeState::new(info.clone(), layout.clone(), false, 0, sdo);

        let huayan_root = self.external_devices_base().join("Huayan");
        let display_model = info.display_model();
        self.ensure_records_for(sn_param, &huayan_root, "Huayan", &display_model)?;
        let probed_uid = ethercat_huayan::probe_huayan_uid(&mut master, slave, slave_info);
        self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
        self.record_parameter_entries("sdo.read", "coe", &huayan_state.sdo.entries);

        let init_cmd = ethercat_huayan::HuayanRxCommand {
            controlword: 6,
            mode: 8,
            target_pos_counts: info.initial_pos_counts,
            ..Default::default()
        };
        let init_wire = layout.pack_rx(&init_cmd);
        let (dc_enabled, dc_period_us) = ethercat_huayan::start_with_dc_fallback(
            &mut master,
            slave,
            &init_wire,
            self.configured_sample_hz,
        )?;

        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = true;
        self.ethercat_claim_started = Some(Instant::now());
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_fsaneo_tuning = false;
        self.ethercat_fsaneo_torque_bank = false;
        self.ethercat_fsaneo_tuning_refresh = false;
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        self.txpdo_values.clear();
        self.rxpdo_actual_values.clear();
        self.rxpdo_values.insert("controlword".into(), json!(6));
        self.rxpdo_values
            .insert("mode".into(), json!(info.initial_mode));
        let init_target = if info.initial_mode == 8 {
            f64::from(info.initial_pos_counts) / info.counts_per_output_rad()
        } else {
            0.0
        };
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));

        huayan_state.dc_enabled = dc_enabled;
        huayan_state.dc_period_us = dc_period_us;
        huayan_state.last_rx = init_cmd;
        huayan_state.last_rx_phys = (
            f64::from(info.initial_pos_counts) / info.counts_per_output_rad(),
            0.0,
            0.0,
        );
        self.gravity.max_effort = huayan_state.motion_catalog.effort_span.clamp(0.5, 500.0);
        self.huayan_active = Some(huayan_state);
        self.rxpdo_values.insert(
            "target".into(),
            json!(init_target * self.target_shaft_scale(i64::from(info.initial_mode))),
        );

        let sync_desc = if dc_enabled {
            format!("DC Sync0 {} ms", dc_period_us / 1_000)
        } else {
            "FreeRun".to_owned()
        };
        self.push_log(
            "info",
            LogSource::Connect,
            format!(
                "华沿关节模组 EtherCAT 已就绪 ({display_model} · {} · 17-bit 双磁编 · {sync_desc} · 从站 #{slave} · Rx {}B / Tx {}B · CoE SDO {sdo_count} 项)",
                info.gear_ratio_display(),
                layout.rx_bytes,
                layout.tx_bytes
            ),
        );
        self.connected = true;
        self.revision += 1;

        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            protocol: EthercatProtocol::Huayan(Box::new(ethercat_huayan::HuayanSession {
                layout,
                dc_enabled,
                dc_period_us,
            })),
        }))
    }

    pub(super) fn step_huayan_tx(
        &mut self,
        session: &ethercat_huayan::HuayanSession,
        now: Instant,
        now_s: f64,
        write_outputs: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let cur_mode_disp = self
            .txpdo_values
            .get("feedback_mode")
            .copied()
            .unwrap_or(0.0) as i8;
        let actual_pos = self
            .txpdo_values
            .get("output_position_rad")
            .copied()
            .filter(|v| v.is_finite());
        let is_enabled = (cur_sw & 0x0004) != 0 && (cur_sw & 0x0008) == 0;
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_sw, now_s);
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        let desired_mode = match self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(8)
        {
            10 => 10i8,
            11 if session.layout.has_rx(0x3001, 0) => 11i8,
            _ => 8i8,
        };

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| now.saturating_duration_since(t) >= ETHERCAT_PULSE_HOLD);
        if pulse_ready && self.pending_ctrl_pulses.is_empty() {
            self.last_pulse_step_at = None;
        }
        let holding_pulse = self.last_pulse_step_at.is_some() && !pulse_ready;

        let mut cmd = ethercat_huayan::HuayanRxCommand::default();
        let rx_phys;
        let mut consumed_pulse = false;

        {
            let Some(huayan) = self.huayan_active.as_mut() else {
                return Ok(false);
            };
            let cpr_out = huayan.info.counts_per_output_rad();
            let raw_actual_counts = huayan.last_raw_pos_counts.unwrap_or_else(|| {
                actual_pos.map_or(0, |pos| huayan.info.output_rad_to_counts(pos))
            });
            let actual_rad = f64::from(raw_actual_counts) / cpr_out;

            if huayan.zeroing.is_some() {
                huayan.latched_1f = false;
                cmd.controlword = 6;
                cmd.mode = 8;
                cmd.target_pos_counts = raw_actual_counts;
                rx_phys = (actual_rad, 0.0, 0.0);
            } else if holding_pulse {
                huayan.latched_1f = false;
                cmd.controlword = huayan.last_rx.controlword;
                cmd.mode = 8;
                cmd.target_pos_counts = raw_actual_counts;
                rx_phys = (actual_rad, 0.0, 0.0);
            } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
                huayan.latched_1f = false;
                consumed_pulse = true;
                cmd.controlword = pulse_cw;
                cmd.mode = 8;
                cmd.target_pos_counts = raw_actual_counts;
                rx_phys = (actual_rad, 0.0, 0.0);
            } else {
                cmd.controlword = huayan.step_enable_controlword(want_cw, cur_sw);
                if !is_enabled || want_cw != 15 {
                    cmd.mode = 8;
                    cmd.target_pos_counts = raw_actual_counts;
                    rx_phys = (actual_rad, 0.0, 0.0);
                } else {
                    cmd.mode = desired_mode;
                    match desired_mode {
                        8 => {
                            if huayan.latched_1f && (cur_mode_disp == 8 || cur_mode_disp == 0) {
                                cmd.target_pos_counts = huayan.info.output_rad_to_counts(eff_t);
                                cmd.vel_ff_counts =
                                    huayan.info.vel_rad_s_to_feedforward_counts(eff_v);
                                cmd.target_torque_counts =
                                    huayan.info.output_torque_nm_to_raw_current(eff_q);
                                rx_phys = (eff_t, eff_v, eff_q);
                            } else {
                                cmd.target_pos_counts = raw_actual_counts;
                                rx_phys = (actual_rad, 0.0, 0.0);
                            }
                        }
                        10 => {
                            cmd.target_pos_counts = raw_actual_counts;
                            if cur_mode_disp == 10 {
                                let total_trq = eff_t + eff_q;
                                cmd.target_torque_counts =
                                    huayan.info.output_torque_nm_to_raw_current(total_trq);
                                rx_phys = (actual_rad, 0.0, total_trq);
                            } else {
                                rx_phys = (actual_rad, 0.0, 0.0);
                            }
                        }
                        11 => {
                            cmd.target_pos_counts = raw_actual_counts;
                            if cur_mode_disp == 11 && eff_t.is_finite() {
                                let raw_jt = eff_t
                                    .round()
                                    .clamp(f64::from(i32::MIN), f64::from(i32::MAX))
                                    as i32;
                                cmd.target_joint_torque_raw = raw_jt;
                                rx_phys = (actual_rad, 0.0, 0.0);
                            } else {
                                rx_phys = (actual_rad, 0.0, 0.0);
                            }
                        }
                        _ => {
                            cmd.target_pos_counts = raw_actual_counts;
                            rx_phys = (actual_rad, 0.0, 0.0);
                        }
                    }
                }
            }
            huayan.last_rx = cmd;
            huayan.last_rx_phys = rx_phys;
        }

        if session.layout.rx_bytes <= 64 {
            let mut scratch = [0u8; 64];
            let wire = session.layout.pack_rx_into(&cmd, &mut scratch);
            write_outputs(wire)?;
        } else {
            let wire = session.layout.pack_rx(&cmd);
            write_outputs(&wire)?;
        }

        if consumed_pulse {
            self.can_pulse_sent(now);
        }
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_output_position_rad",
            rx_phys.0,
        );
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_output_velocity_rad_s",
            rx_phys.1,
        );
        update_value(&mut self.rxpdo_actual_values, "rx_torque_nm", rx_phys.2);
        if session.layout.has_rx(0x3001, 0) {
            update_value(
                &mut self.rxpdo_actual_values,
                "rx_joint_torque_raw",
                f64::from(cmd.target_joint_torque_raw),
            );
        }
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_mode",
            f64::from(cmd.mode),
        );
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_controlword",
            f64::from(cmd.controlword),
        );
        Ok(true)
    }

    pub(super) fn decode_huayan_feedback(
        &mut self,
        session: &ethercat_huayan::HuayanSession,
        inputs: &[u8],
    ) -> Option<(u16, u32, Option<bool>)> {
        let (decoded, zeroing_active) = {
            let huayan = self.huayan_active.as_mut()?;
            let dec = session.layout.decode_tx(inputs, &huayan.info)?;
            if let Some(raw_pos) = dec.raw_position_counts {
                huayan.last_raw_pos_counts = Some(raw_pos);
            }
            (dec, huayan.zeroing.is_some())
        };
        let mut valid: u8 = 0;
        if let Some(v) = decoded.output_position_rad {
            update_value(&mut self.txpdo_values, "output_position_rad", v);
            valid |= 2;
        }
        if let Some(v) = decoded.output_velocity_rad_s {
            update_value(&mut self.txpdo_values, "output_velocity_rad_s", v);
        }
        if let Some(v) = decoded.motor_position_rad {
            update_value(&mut self.txpdo_values, "motor_position_rad", v);
        }
        if let Some(v) = decoded.motor_velocity_rpm {
            update_value(&mut self.txpdo_values, "motor_velocity_rpm", v);
        }
        if let Some(v) = decoded.em_torque_nm {
            update_value(&mut self.txpdo_values, "em_torque_nm", v);
            valid |= 128;
        }
        if let Some(v) = decoded.iq_a {
            update_value(&mut self.txpdo_values, "iq_a", v);
        }
        if let Some(v) = decoded.raw_position_counts {
            update_value(&mut self.txpdo_values, "position_counts", f64::from(v));
        }
        if let Some(v) = decoded.multi_position_counts {
            update_value(
                &mut self.txpdo_values,
                "multi_position_counts",
                f64::from(v),
            );
        }
        if let Some(v) = decoded.joint_torque_raw {
            update_value(&mut self.txpdo_values, "joint_torque_raw", f64::from(v));
        }
        if let Some(v) = decoded.accelerometer_raw {
            update_value(&mut self.txpdo_values, "accelerometer_raw", f64::from(v));
        }
        if zeroing_active {
            valid |= 16;
        }
        update_value(&mut self.txpdo_values, "valid_flags", f64::from(valid));
        update_value(
            &mut self.txpdo_values,
            "feedback_mode",
            f64::from(decoded.mode_display),
        );
        update_value(
            &mut self.txpdo_values,
            "statusword",
            f64::from(decoded.statusword),
        );
        update_value(
            &mut self.txpdo_values,
            "error_code",
            f64::from(decoded.error_code),
        );

        let (faults, warnings) =
            ethercat_huayan::diagnostics::decode_error_code(decoded.error_code, decoded.statusword);
        self.diagnostics.accept_aux_faults(faults, warnings);
        self.update_fault_words_txpdo(&faults);

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        Some((decoded.statusword, self.mbox_sequence, Some(true)))
    }

    fn tick_huayan_sdo(&mut self, session: &mut LiveEthercatSession) {
        let event = {
            let Some(huayan) = self.huayan_active.as_mut() else {
                return;
            };
            if let Some(wf) = huayan.zeroing.as_mut() {
                if wf.started.elapsed() > Duration::from_secs(6) {
                    huayan.zeroing = None;
                    self.workflow_states
                        .insert("position_zero".into(), WorkflowPhase::Idle);
                    self.push_log(
                        "warn",
                        LogSource::Calibration,
                        "华沿驱动器零点清零超时, 已自动中止",
                    );
                    self.revision += 1;
                    return;
                }
                if wf.written && wf.last_poll.elapsed() >= Duration::from_millis(80) {
                    wf.last_poll = Instant::now();
                    huayan.sdo.enqueue_poll_homing_zero();
                }
            }
            if !huayan.sdo.busy() {
                return;
            }
            let info_snap = huayan.info.clone();
            let started = Instant::now();
            let ev = huayan
                .sdo
                .step_live(&mut session.master, session.slave, &info_snap);
            if started.elapsed() >= Duration::from_millis(4) {
                let _ = session.master.exchange_cycle(2_000);
            }
            ev
        };
        if let Some(ev) = event {
            self.handle_huayan_sdo_event(ev);
        }
    }

    pub(in crate::daemon) fn handle_huayan_sdo_event(
        &mut self,
        event: ethercat_huayan::sdo::SdoEvent,
    ) {
        use ethercat_huayan::sdo::SdoEvent;
        match event {
            SdoEvent::Refreshed => {
                if let Some(huayan) = self.huayan_active.as_mut() {
                    huayan.rebuild_metadata();
                }
                self.sync_scope_profile();
                self.revision += 1;
            }
            SdoEvent::Written => {
                self.revision += 1;
            }
            SdoEvent::SavedFlash => {
                self.push_log(
                    "info",
                    LogSource::Sdo,
                    "已保存华沿关节参数至 Flash (0x1010:01=0x65766173)",
                );
                self.revision += 1;
            }
            SdoEvent::HomingMethodTriggered => {
                if let Some(huayan) = self.huayan_active.as_mut()
                    && let Some(wf) = huayan.zeroing.as_mut()
                {
                    wf.written = true;
                    wf.last_poll = Instant::now();
                    huayan.sdo.enqueue_poll_homing_zero();
                }
            }
            SdoEvent::HomingStatusPolled {
                method,
                home_offset,
            } => {
                let mut completed = false;
                if let Some(huayan) = self.huayan_active.as_mut() {
                    if let Some(m) = method {
                        huayan.sdo.update_cached_coe_entry(
                            ethercat_huayan::HOMING_METHOD_INDEX,
                            0,
                            f64::from(m),
                        );
                    }
                    if let Some(off) = home_offset {
                        huayan.sdo.update_cached_coe_entry(
                            ethercat_huayan::HOME_OFFSET_INDEX,
                            0,
                            f64::from(off),
                        );
                    }
                    if let Some(wf) = &huayan.zeroing {
                        let pos_cleared = huayan.last_raw_pos_counts.is_some_and(|c| c.abs() <= 64)
                            && wf.started.elapsed() >= Duration::from_millis(200);
                        if method == Some(0) || pos_cleared {
                            huayan.zeroing = None;
                            completed = true;
                        }
                    }
                }
                if completed {
                    self.workflow_states
                        .insert("position_zero".into(), WorkflowPhase::Committed);
                    if self
                        .active_motion_catalog()
                        .position_target(self.motion_mode())
                    {
                        self.rxpdo_values.insert("target".into(), json!(0.0));
                    }
                    self.push_log(
                        "info",
                        LogSource::Calibration,
                        "当前位置已清零并保存至 Flash (0x6098=35), 后续需将模组重新上下电才能使能",
                    );
                    self.revision += 1;
                }
            }
        }
    }

    fn open_yita_session(
        &mut self,
        mut master: ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
        sn_param: &Value,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) -> Result<Option<LiveEthercatSession>, String> {
        if !slave_info.coe() {
            return Err("YITA 关节模组 EtherCAT 从站不支持 CoE 协议".into());
        }
        let info = ethercat_yita::YitaDeviceInfo::probe(&mut master, slave, slave_info);
        let mut sdo = ethercat_yita::sdo::YitaSdoState::default();
        sdo.read_all_preop(&mut master, slave);

        let layout = ethercat_yita::YitaPdoLayout::configure_and_map(&mut master, slave)?;
        let sdo_count = sdo.entries.len();
        let mut yita_state =
            ethercat_yita::YitaRuntimeState::new(info.clone(), layout.clone(), false, 0, sdo);

        let yita_root = self.external_devices_base().join("YITA");
        let display_model = info.display_model();
        self.ensure_records_for(sn_param, &yita_root, "YITA", &display_model)?;
        let probed_uid = ethercat_yita::probe_yita_uid(&mut master, slave, slave_info);
        self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
        self.record_parameter_entries("sdo.read", "coe", &yita_state.sdo.entries);

        let init_cmd = ethercat_yita::YitaRxCommand {
            controlword: 0,
            mode: info.initial_mode,
            target_pos_rad: info.initial_pos_rad as f32,
            target_vel_rad_s: 0.0,
            target_torque_nm: 0.0,
        };
        let init_wire = layout.pack_rx(&init_cmd);
        let (dc_enabled, dc_period_us) = ethercat_yita::start_with_dc_fallback(
            &mut master,
            slave,
            &init_wire,
            self.configured_sample_hz,
        )?;

        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = true;
        self.ethercat_claim_started = Some(Instant::now());
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_fsaneo_tuning = false;
        self.ethercat_fsaneo_torque_bank = false;
        self.ethercat_fsaneo_tuning_refresh = false;
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        self.txpdo_values.clear();
        self.rxpdo_actual_values.clear();
        self.rxpdo_values.insert("controlword".into(), json!(0));
        self.rxpdo_values
            .insert("mode".into(), json!(info.initial_mode));
        let init_target = if matches!(info.initial_mode, 1 | 8 | -128) {
            info.initial_pos_rad
        } else {
            0.0
        };
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));

        yita_state.dc_enabled = dc_enabled;
        yita_state.dc_period_us = dc_period_us;
        yita_state.last_rx = init_cmd;
        yita_state.last_rx_phys = (info.initial_pos_rad, 0.0, 0.0);
        self.gravity.max_effort = yita_state.motion_catalog.effort_span.clamp(0.5, 500.0);
        self.yita_active = Some(yita_state);
        self.rxpdo_values.insert(
            "target".into(),
            json!(init_target * self.target_shaft_scale(i64::from(info.initial_mode))),
        );

        let sync_desc = if dc_enabled {
            format!("DC Sync0 {} ms", dc_period_us / 1_000)
        } else {
            "FreeRun".to_owned()
        };
        self.push_log(
            "info",
            LogSource::Connect,
            format!(
                "YITA 关节模组 EtherCAT 已就绪 ({display_model} · {} · {sync_desc} · 从站 #{slave} · Rx {}B / Tx {}B · CoE SDO {sdo_count} 项)",
                info.reduction_ratio_display(),
                layout.rx_bytes,
                layout.tx_bytes
            ),
        );
        self.connected = true;
        self.revision += 1;

        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            protocol: EthercatProtocol::Yita(Box::new(ethercat_yita::YitaSession {
                layout,
                dc_enabled,
                dc_period_us,
            })),
        }))
    }

    pub(super) fn step_yita_tx(
        &mut self,
        session: &ethercat_yita::YitaSession,
        now: Instant,
        now_s: f64,
        write_outputs: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let actual_pos = self
            .txpdo_values
            .get("output_position_rad")
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let is_enabled = (cur_sw & 0x0004) != 0 && (cur_sw & 0x0008) == 0;
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_sw, now_s);
        let want_cw = self.desired_controlword();
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(8)
            .clamp(-128, 127) as i8;

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| now.saturating_duration_since(t) >= ETHERCAT_PULSE_HOLD);
        if pulse_ready && self.pending_ctrl_pulses.is_empty() {
            self.last_pulse_step_at = None;
        }
        let holding_pulse = self.last_pulse_step_at.is_some() && !pulse_ready;

        let mut cmd = ethercat_yita::YitaRxCommand::default();
        let rx_phys;
        let mut consumed_pulse = false;
        let mut next_pp = None;

        let (prev_cw, cal_active) = self.yita_active.as_ref().map_or((0, false), |y| {
            (y.last_rx.controlword, y.active_workflow.is_some())
        });
        if cal_active {
            cmd.controlword = 0;
            cmd.mode = desired_mode;
            cmd.target_pos_rad = actual_pos as f32;
            rx_phys = (actual_pos, 0.0, 0.0);
        } else if holding_pulse {
            cmd.controlword = prev_cw;
            cmd.mode = desired_mode;
            cmd.target_pos_rad = actual_pos as f32;
            rx_phys = (actual_pos, 0.0, 0.0);
        } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
            consumed_pulse = true;
            cmd.controlword = pulse_cw;
            cmd.mode = desired_mode;
            cmd.target_pos_rad = actual_pos as f32;
            rx_phys = (actual_pos, 0.0, 0.0);
        } else if want_cw != 15 || (cur_sw & 0x0008) != 0 {
            let standby_cw = if (want_cw & 0x0080) != 0 { want_cw } else { 0 };
            cmd.controlword = standby_cw;
            cmd.mode = desired_mode;
            cmd.target_pos_rad = actual_pos as f32;
            rx_phys = (actual_pos, 0.0, 0.0);
        } else {
            let stepped_cw = motion::sensorless::step_cia402_enable(15, cur_sw, &[6, 7, 15]);
            cmd.mode = desired_mode;
            if !is_enabled {
                cmd.controlword = stepped_cw;
                cmd.target_pos_rad = actual_pos as f32;
                rx_phys = (actual_pos, 0.0, 0.0);
            } else {
                match desired_mode {
                    1 => {
                        let (pp_cw, pp_target, pp_next) =
                            self.plan_pp_command(stepped_cw, cur_sw, 1, eff_t as f32, now);
                        cmd.controlword = pp_cw;
                        cmd.target_pos_rad = pp_target;
                        next_pp = Some(pp_next);
                        rx_phys = (f64::from(pp_target), 0.0, 0.0);
                    }
                    8 | -128 => {
                        cmd.controlword = stepped_cw;
                        cmd.target_pos_rad = eff_t as f32;
                        cmd.target_vel_rad_s = eff_v as f32;
                        cmd.target_torque_nm = eff_q as f32;
                        rx_phys = (eff_t, eff_v, eff_q);
                    }
                    3 | 9 => {
                        cmd.controlword = stepped_cw;
                        cmd.target_pos_rad = actual_pos as f32;
                        cmd.target_vel_rad_s = eff_t as f32;
                        let ff_trq = if desired_mode == 9 { eff_q } else { 0.0 };
                        cmd.target_torque_nm = ff_trq as f32;
                        rx_phys = (actual_pos, eff_t, ff_trq);
                    }
                    4 | 10 => {
                        cmd.controlword = stepped_cw;
                        cmd.target_pos_rad = actual_pos as f32;
                        let total_trq = if desired_mode == 10 {
                            eff_t + eff_q
                        } else {
                            eff_t
                        };
                        cmd.target_torque_nm = total_trq as f32;
                        rx_phys = (actual_pos, 0.0, total_trq);
                    }
                    _ => {
                        cmd.controlword = stepped_cw;
                        cmd.target_pos_rad = actual_pos as f32;
                        rx_phys = (actual_pos, 0.0, 0.0);
                    }
                }
            }
        }

        if let Some(yita) = self.yita_active.as_mut() {
            yita.last_rx = cmd;
            yita.last_rx_phys = rx_phys;
        } else {
            return Ok(false);
        }

        if session.layout.rx_bytes <= 64 {
            let mut scratch = [0u8; 64];
            let wire = session.layout.pack_rx_into(&cmd, &mut scratch);
            write_outputs(wire)?;
        } else {
            let wire = session.layout.pack_rx(&cmd);
            write_outputs(&wire)?;
        }

        if let Some(pp_next) = next_pp {
            self.pp_setpoint = pp_next;
        }
        if consumed_pulse {
            self.can_pulse_sent(now);
        }
        if session.layout.has_rx(0x607A, 0) {
            update_value(
                &mut self.rxpdo_actual_values,
                "rx_output_position_rad",
                rx_phys.0,
            );
        }
        if session.layout.has_rx(0x60FF, 0) {
            update_value(
                &mut self.rxpdo_actual_values,
                "rx_output_velocity_rad_s",
                rx_phys.1,
            );
        }
        if session.layout.has_rx(0x6071, 0) {
            update_value(&mut self.rxpdo_actual_values, "rx_torque_nm", rx_phys.2);
        }
        if session.layout.has_rx(0x6060, 0) {
            update_value(
                &mut self.rxpdo_actual_values,
                "rx_mode",
                f64::from(cmd.mode),
            );
        }
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_controlword",
            f64::from(cmd.controlword),
        );
        Ok(true)
    }

    pub(super) fn decode_yita_feedback(
        &mut self,
        session: &ethercat_yita::YitaSession,
        inputs: &[u8],
    ) -> Option<(u16, u32, Option<bool>)> {
        let (
            decoded,
            eff_error_code,
            eff_fault_code,
            eff_warn_code,
            completed_calibrations,
            cal_active,
        ) = {
            let yita = self.yita_active.as_mut()?;
            let dec = session.layout.decode_tx(inputs, &yita.info)?;
            let sw_flagged = (dec.statusword & 0x0088) != 0;
            if let Some(pdo_err) = dec.error_code {
                yita.latched_error_code = pdo_err;
            }
            if !sw_flagged {
                if dec.error_code.is_none() {
                    yita.latched_error_code = 0;
                }
                yita.latched_fault_code = 0;
                yita.latched_warning_code = 0;
                yita.last_fault_poll_at = None;
            } else if yita
                .last_fault_poll_at
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(500))
            {
                yita.last_fault_poll_at = Some(Instant::now());
                yita.sdo.enqueue_poll_faults();
            }
            (
                dec,
                yita.latched_error_code,
                yita.latched_fault_code,
                yita.latched_warning_code,
                yita.completed_calibrations,
                yita.active_workflow.is_some(),
            )
        };

        let mut valid: u8 = 0;
        if let Some(v) = decoded.output_position_rad {
            update_value(&mut self.txpdo_values, "output_position_rad", v);
            valid |= 2;
        }
        if let Some(v) = decoded.output_velocity_rad_s {
            update_value(&mut self.txpdo_values, "output_velocity_rad_s", v);
        }
        if let Some(v) = decoded.motor_position_rad {
            update_value(&mut self.txpdo_values, "motor_position_rad", v);
        }
        if let Some(v) = decoded.motor_velocity_rpm {
            update_value(&mut self.txpdo_values, "motor_velocity_rpm", v);
        }
        if let Some(v) = decoded.motor_torque_raw_nm {
            update_value(&mut self.txpdo_values, "motor_torque_nm", f64::from(v));
        }
        if let Some(v) = decoded.em_torque_nm {
            update_value(&mut self.txpdo_values, "em_torque_nm", v);
            valid |= 128;
        }
        if let Some(v) = decoded.iq_a {
            update_value(&mut self.txpdo_values, "iq_a", v);
        }
        if let Some(v) = decoded.bus_voltage_v {
            update_value(&mut self.txpdo_values, "bus_voltage_v", v);
        }
        if let Some(v) = decoded.inverter_temp_c {
            update_value(&mut self.txpdo_values, "inverter_temp_c", v);
            valid |= 32;
        }
        if let Some(v) = decoded.motor_temp_c {
            update_value(&mut self.txpdo_values, "motor_temp_c", v);
            valid |= 64;
        }
        if let Some(v) = decoded.inner_encoder_counts {
            update_value(&mut self.txpdo_values, "inner_encoder_counts", f64::from(v));
        }
        if let Some(v) = decoded.outer_encoder_counts {
            update_value(&mut self.txpdo_values, "outer_encoder_counts", f64::from(v));
        }
        if cal_active {
            valid |= 16;
        }
        update_value(&mut self.txpdo_values, "valid_flags", f64::from(valid));
        update_value(
            &mut self.txpdo_values,
            "completed_calibrations",
            f64::from(completed_calibrations),
        );
        update_value(
            &mut self.txpdo_values,
            "feedback_mode",
            f64::from(decoded.mode_display),
        );
        update_value(
            &mut self.txpdo_values,
            "statusword",
            f64::from(decoded.statusword),
        );
        update_value(
            &mut self.txpdo_values,
            "error_code",
            f64::from(eff_error_code),
        );

        let (faults, warnings) = ethercat_yita::diagnostics::decode_fault_state(
            eff_error_code,
            eff_fault_code,
            eff_warn_code,
            decoded.statusword,
        );
        self.diagnostics.accept_aux_faults(faults, warnings);
        self.update_fault_words_txpdo(&faults);

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        Some((decoded.statusword, self.mbox_sequence, Some(true)))
    }

    fn tick_yita_sdo(&mut self, session: &mut LiveEthercatSession) {
        let mut timed_out_wf: Option<String> = None;
        let event = {
            let Some(yita) = self.yita_active.as_mut() else {
                return;
            };
            if let Some(wf) = yita.active_workflow.as_mut() {
                let limit_s = match wf.kind {
                    ethercat_yita::YitaWorkflowKind::PositionZero => 6,
                    ethercat_yita::YitaWorkflowKind::EncoderCalibration => 240,
                    ethercat_yita::YitaWorkflowKind::ElectricalZero => 180,
                    ethercat_yita::YitaWorkflowKind::FrictionCold => 660,
                    ethercat_yita::YitaWorkflowKind::FrictionHot => 2500,
                };
                if wf.started.elapsed() > Duration::from_secs(limit_s) {
                    let id = wf.wf_id.clone();
                    match wf.kind {
                        ethercat_yita::YitaWorkflowKind::EncoderCalibration => {
                            yita.sdo
                                .enqueue_cal_abort(ethercat_yita::HOST_ENCODER_CAL_INDEX);
                        }
                        ethercat_yita::YitaWorkflowKind::ElectricalZero => {
                            yita.sdo
                                .enqueue_cal_abort(ethercat_yita::HOST_ELECTRICAL_CAL_INDEX);
                        }
                        ethercat_yita::YitaWorkflowKind::FrictionCold
                        | ethercat_yita::YitaWorkflowKind::FrictionHot => {
                            yita.sdo
                                .enqueue_app_command(ethercat_yita::APP_CMD_SERVO_OFF);
                        }
                        ethercat_yita::YitaWorkflowKind::PositionZero => {}
                    }
                    yita.active_workflow = None;
                    timed_out_wf = Some(id);
                } else if wf.command_sent && wf.last_poll.elapsed() >= Duration::from_millis(120) {
                    wf.last_poll = Instant::now();
                    match wf.kind {
                        ethercat_yita::YitaWorkflowKind::EncoderCalibration
                        | ethercat_yita::YitaWorkflowKind::FrictionCold
                        | ethercat_yita::YitaWorkflowKind::FrictionHot => {
                            yita.sdo
                                .enqueue_cal_poll(ethercat_yita::HOST_ENCODER_CAL_INDEX);
                        }
                        ethercat_yita::YitaWorkflowKind::ElectricalZero => {
                            yita.sdo
                                .enqueue_cal_poll(ethercat_yita::HOST_ELECTRICAL_CAL_INDEX);
                        }
                        ethercat_yita::YitaWorkflowKind::PositionZero => {}
                    }
                }
            }
            if !yita.sdo.busy() {
                None
            } else {
                let host_pid_supported = yita.info.host_pid_supported;
                let started = Instant::now();
                let ev = yita
                    .sdo
                    .step_live(&mut session.master, session.slave, host_pid_supported);
                if started.elapsed() >= Duration::from_millis(4) {
                    let _ = session.master.exchange_cycle(2_000);
                }
                ev
            }
        };
        if let Some(wf_id) = timed_out_wf {
            self.workflow_states.insert(wf_id, WorkflowPhase::Idle);
            self.push_log(
                "warn",
                LogSource::Calibration,
                "YITA 关节模组校准流程执行超时, 已自动中止",
            );
            self.revision += 1;
        }
        if let Some(ev) = event {
            self.handle_yita_sdo_event(ev);
        }
    }

    fn handle_yita_sdo_event(&mut self, event: ethercat_yita::sdo::SdoEvent) {
        use ethercat_yita::sdo::SdoEvent;
        match event {
            SdoEvent::Refreshed | SdoEvent::RestoredDefaults => {
                let is_restored = matches!(event, SdoEvent::RestoredDefaults);
                let mut effort_span = None;
                if let Some(yita) = self.yita_active.as_mut() {
                    let mut changed = false;
                    for id in [
                        "yita.29A1",
                        "yita.29A2",
                        "yita.29A4",
                        "yita.29CC",
                        "yita.607D.01",
                        "yita.607D.02",
                    ] {
                        if let Some(val) = yita.sdo.value_of(id) {
                            changed |= yita.info.apply_sdo_change(id, val);
                        }
                    }
                    if changed || is_restored {
                        yita.rebuild_metadata();
                        effort_span = Some(yita.motion_catalog.effort_span);
                    }
                }
                if let Some(span) = effort_span {
                    self.gravity.max_effort = span.clamp(0.5, 500.0);
                    self.sync_scope_profile();
                }
                if is_restored {
                    self.push_log(
                        "info",
                        LogSource::Sdo,
                        "已恢复 YITA 关节模组默认参数 (0x1011:01=0x64616F6C)",
                    );
                }
                self.revision += 1;
            }
            SdoEvent::Written { id, value } => {
                let mut effort_span = None;
                if let Some(yita) = self.yita_active.as_mut()
                    && yita.info.apply_sdo_change(&id, value)
                {
                    yita.rebuild_metadata();
                    effort_span = Some(yita.motion_catalog.effort_span);
                }
                if let Some(span) = effort_span {
                    self.gravity.max_effort = span.clamp(0.5, 500.0);
                    self.sync_scope_profile();
                }
                self.revision += 1;
            }
            SdoEvent::SavedFlash => {
                self.push_log(
                    "info",
                    LogSource::Sdo,
                    "已保存 YITA 关节模组 PID/PD 参数至 Flash (0x2154)",
                );
                self.revision += 1;
            }
            SdoEvent::FaultsPolled {
                error_code,
                fault_code,
                warning_code,
            } => {
                let mut diag_update = None;
                let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
                if let Some(yita) = self.yita_active.as_mut() {
                    if let Some(ec) = error_code {
                        yita.latched_error_code = ec;
                        yita.sdo.update_readonly_cached(
                            ethercat_yita::ERROR_CODE_INDEX,
                            0,
                            f64::from(ec),
                        );
                    }
                    if let Some(fc) = fault_code {
                        yita.latched_fault_code = fc;
                        yita.sdo.update_readonly_cached(
                            ethercat_yita::FAULT_CODE_INDEX,
                            0,
                            f64::from(fc),
                        );
                    }
                    if let Some(wc) = warning_code {
                        yita.latched_warning_code = wc;
                        yita.sdo.update_readonly_cached(
                            ethercat_yita::WARNING_CODE_INDEX,
                            0,
                            f64::from(wc),
                        );
                    }
                    diag_update = Some((
                        yita.latched_error_code,
                        yita.latched_fault_code,
                        yita.latched_warning_code,
                    ));
                }
                if let Some((ec, fc, wc)) = diag_update {
                    update_value(&mut self.txpdo_values, "error_code", f64::from(ec));
                    let (faults, warnings) =
                        ethercat_yita::diagnostics::decode_fault_state(ec, fc, wc, cur_sw);
                    self.diagnostics.accept_aux_faults(faults, warnings);
                    self.update_fault_words_txpdo(&faults);
                    self.revision += 1;
                }
            }
            SdoEvent::CalibrationStarted {
                index,
                baseline_attempt,
            } => {
                if let Some(yita) = self.yita_active.as_mut()
                    && let Some(wf) = yita.active_workflow.as_mut()
                {
                    wf.command_sent = true;
                    wf.baseline_attempt = baseline_attempt;
                    wf.last_poll = Instant::now();
                    yita.sdo.enqueue_cal_poll(index);
                }
            }
            SdoEvent::CalibrationRejected { reason } => {
                let mut wf_id_opt = None;
                if let Some(yita) = self.yita_active.as_mut()
                    && let Some(wf) = yita.active_workflow.take()
                {
                    wf_id_opt = Some(wf.wf_id);
                    yita.sdo.enqueue_poll_faults();
                }
                if let Some(wf_id) = wf_id_opt {
                    self.workflow_states.insert(wf_id, WorkflowPhase::Idle);
                    self.push_log("error", LogSource::Calibration, reason);
                    self.revision += 1;
                }
            }
            SdoEvent::CalibrationPolled { index, snapshot } => {
                let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
                let cur_temp = self
                    .txpdo_values
                    .get("motor_temp_c")
                    .copied()
                    .filter(|v| v.is_finite())
                    .unwrap_or(25.0);
                let mut transition: Option<(String, WorkflowPhase, &'static str, String)> = None;
                let mut progress_update: Option<(String, Instant, u16)> = None;
                if let Some(yita) = self.yita_active.as_mut() {
                    if index == ethercat_yita::HOST_ENCODER_CAL_INDEX {
                        if snapshot.calibrated {
                            yita.completed_calibrations |= ethercat_yita::CAL_MASK_ENCODER;
                        } else {
                            yita.completed_calibrations &= !ethercat_yita::CAL_MASK_ENCODER;
                        }
                    } else if index == ethercat_yita::HOST_ELECTRICAL_CAL_INDEX {
                        if snapshot.calibrated {
                            yita.completed_calibrations |= ethercat_yita::CAL_MASK_ELECTRICAL_ZERO;
                        } else {
                            yita.completed_calibrations &= !ethercat_yita::CAL_MASK_ELECTRICAL_ZERO;
                        }
                    }
                    if let Some(wf) = yita.active_workflow.as_mut() {
                        match wf.kind {
                            ethercat_yita::YitaWorkflowKind::EncoderCalibration
                            | ethercat_yita::YitaWorkflowKind::ElectricalZero => {
                                let is_enc = matches!(
                                    wf.kind,
                                    ethercat_yita::YitaWorkflowKind::EncoderCalibration
                                );
                                let attempt_advanced =
                                    wf.baseline_attempt.is_none_or(|b| snapshot.attempt != b);
                                if attempt_advanced {
                                    if snapshot.phase == ethercat_yita::USER_CALI_COMPLETED {
                                        let id = wf.wf_id.clone();
                                        if is_enc {
                                            yita.completed_calibrations |=
                                                ethercat_yita::CAL_MASK_ENCODER;
                                            yita.completed_calibrations &=
                                                !ethercat_yita::CAL_MASK_ELECTRICAL_ZERO;
                                            transition = Some((
                                                id,
                                                WorkflowPhase::Committed,
                                                "info",
                                                "\"编码器校准\"已完成并保存至 Flash, 请继续执行\"电角度零位校准\"".into(),
                                            ));
                                        } else {
                                            yita.completed_calibrations |=
                                                ethercat_yita::CAL_MASK_ELECTRICAL_ZERO;
                                            transition = Some((
                                                id,
                                                WorkflowPhase::Committed,
                                                "info",
                                                "\"电角度零位校准\"已完成并保存至 Flash".into(),
                                            ));
                                        }
                                        yita.active_workflow = None;
                                        yita.sdo.enqueue_poll_faults();
                                    } else if snapshot.phase == ethercat_yita::USER_CALI_FAILED {
                                        let id = wf.wf_id.clone();
                                        let detail = ethercat_yita::describe_calibration_fault(
                                            snapshot.fault_code,
                                        );
                                        let title = if is_enc {
                                            "编码器校准"
                                        } else {
                                            "电角度零位校准"
                                        };
                                        yita.active_workflow = None;
                                        yita.sdo.enqueue_poll_faults();
                                        transition = Some((
                                            id,
                                            WorkflowPhase::Idle,
                                            "error",
                                            format!("\"{title}\"失败: {detail}"),
                                        ));
                                    } else if snapshot.phase == ethercat_yita::USER_CALI_ABORTED {
                                        let id = wf.wf_id.clone();
                                        let title = if is_enc {
                                            "编码器校准"
                                        } else {
                                            "电角度零位校准"
                                        };
                                        yita.active_workflow = None;
                                        yita.sdo.enqueue_poll_faults();
                                        transition = Some((
                                            id,
                                            WorkflowPhase::Idle,
                                            "warn",
                                            format!("\"{title}\"已中止"),
                                        ));
                                    } else if matches!(
                                        snapshot.phase,
                                        ethercat_yita::USER_CALI_PREPARING
                                            | ethercat_yita::USER_CALI_RUNNING
                                    ) {
                                        wf.observed_busy = true;
                                        let tenths = if is_enc {
                                            match snapshot.step {
                                                1 => 150,
                                                2 => 280,
                                                3 => {
                                                    (300 + (snapshot.elapsed_ms / 80).min(580))
                                                        as u16
                                                }
                                                4 => 930,
                                                7 => 980,
                                                _ => 80,
                                            }
                                        } else {
                                            let total = (yita.info.pole_pairs.max(1) * 2).max(2);
                                            match snapshot.step {
                                                5 => {
                                                    (100 + (snapshot.sample_count.min(total) * 800)
                                                        / total)
                                                        as u16
                                                }
                                                6 => 940,
                                                7 => 980,
                                                _ => 80,
                                            }
                                        };
                                        progress_update =
                                            Some((wf.wf_id.clone(), wf.started, tenths));
                                    }
                                } else if wf.started.elapsed() >= Duration::from_secs(3)
                                    && !snapshot.enabled
                                {
                                    let id = wf.wf_id.clone();
                                    yita.active_workflow = None;
                                    yita.sdo.enqueue_poll_faults();
                                    transition = Some((
                                        id,
                                        WorkflowPhase::Idle,
                                        "warn",
                                        "设备未进入校准状态, 请确认已失能且无活动故障".into(),
                                    ));
                                }
                            }
                            ethercat_yita::YitaWorkflowKind::FrictionCold
                            | ethercat_yita::YitaWorkflowKind::FrictionHot => {
                                let is_hot =
                                    matches!(wf.kind, ethercat_yita::YitaWorkflowKind::FrictionHot);
                                let busy_now = snapshot.enabled || (cur_sw & 0x006F) != 0x0040;
                                if busy_now {
                                    wf.observed_busy = true;
                                    let tenths = if is_hot {
                                        if cur_temp < 84.5 {
                                            let span = (85.0 - wf.start_temp_c).max(1.0);
                                            let frac = ((cur_temp - wf.start_temp_c) / span)
                                                .clamp(0.0, 1.0);
                                            (50.0 + frac * 500.0).round() as u16
                                        } else {
                                            (560 + (wf.started.elapsed().as_secs() * 5).min(410))
                                                as u16
                                        }
                                    } else {
                                        (60 + (wf.started.elapsed().as_secs() * 14).min(910)) as u16
                                    };
                                    progress_update = Some((wf.wf_id.clone(), wf.started, tenths));
                                } else if wf.observed_busy {
                                    let id = wf.wf_id.clone();
                                    let faulted = (cur_sw & 0x0008) != 0;
                                    if !faulted {
                                        yita.completed_calibrations |= if is_hot {
                                            ethercat_yita::CAL_MASK_FRICTION_HOT
                                        } else {
                                            ethercat_yita::CAL_MASK_FRICTION_COLD
                                        };
                                    }
                                    yita.active_workflow = None;
                                    yita.sdo.enqueue_poll_faults();
                                    transition = Some(if faulted {
                                        (
                                            id,
                                            WorkflowPhase::Idle,
                                            "error",
                                            "摩擦辨识因驱动器故障中止, 请查看故障状态".into(),
                                        )
                                    } else {
                                        (
                                            id,
                                            WorkflowPhase::Committed,
                                            "info",
                                            format!(
                                                "{}摩擦辨识已完成并保存至 Flash",
                                                if is_hot { "高温" } else { "常温" }
                                            ),
                                        )
                                    });
                                } else if wf.started.elapsed() >= Duration::from_millis(1600) {
                                    let id = wf.wf_id.clone();
                                    yita.active_workflow = None;
                                    yita.sdo.enqueue_poll_faults();
                                    transition = Some((
                                        id,
                                        WorkflowPhase::Idle,
                                        "warn",
                                        "设备拒绝启动摩擦辨识, 请确认已完成编码器与电角度校准且常温辨识绕组温度低于 45 °C".into(),
                                    ));
                                }
                            }
                            ethercat_yita::YitaWorkflowKind::PositionZero => {}
                        }
                    }
                }
                if let Some((wf_id, started, tenths)) = progress_update {
                    self.workflow_states.insert(
                        wf_id,
                        WorkflowPhase::Running {
                            started,
                            progress_tenths: tenths,
                            feedback_seen: true,
                            prior_error: 0,
                        },
                    );
                    self.revision += 1;
                }
                if let Some((wf_id, phase, level, msg)) = transition {
                    self.workflow_states.insert(wf_id, phase);
                    self.push_log(level, LogSource::Calibration, msg);
                    self.revision += 1;
                }
            }
            SdoEvent::PositionZeroFinished { result } => {
                if let Some(yita) = self.yita_active.as_mut() {
                    yita.active_workflow = None;
                    if result.is_ok() {
                        yita.completed_calibrations |= ethercat_yita::CAL_MASK_POSITION_ZERO;
                    }
                }
                match result {
                    Ok(()) => {
                        self.workflow_states
                            .insert("position_zero".into(), WorkflowPhase::Committed);
                        if self
                            .active_motion_catalog()
                            .position_target(self.motion_mode())
                        {
                            self.rxpdo_values.insert("target".into(), json!(0.0));
                        }
                        self.push_log(
                            "info",
                            LogSource::Calibration,
                            "当前输出轴位置已记为零点并保存至 Flash (0x2157=1)",
                        );
                    }
                    Err(err) => {
                        self.workflow_states
                            .insert("position_zero".into(), WorkflowPhase::Idle);
                        self.push_log("error", LogSource::Calibration, err);
                    }
                }
                self.revision += 1;
            }
            SdoEvent::AppCommandSent { command, result } => {
                if command == ethercat_yita::APP_CMD_SERVO_OFF {
                    return;
                }
                match result {
                    Ok(()) => {
                        if let Some(yita) = self.yita_active.as_mut()
                            && let Some(wf) = yita.active_workflow.as_mut()
                        {
                            wf.command_sent = true;
                            wf.last_poll = Instant::now();
                        }
                    }
                    Err(e) => {
                        let mut wf_id_opt = None;
                        if let Some(yita) = self.yita_active.as_mut()
                            && let Some(wf) = yita.active_workflow.take()
                        {
                            wf_id_opt = Some(wf.wf_id);
                        }
                        if let Some(wf_id) = wf_id_opt {
                            self.workflow_states.insert(wf_id, WorkflowPhase::Idle);
                            self.push_log(
                                "error",
                                LogSource::Calibration,
                                format!("下发应用命令 0x{command:04X} 失败: {e}"),
                            );
                            self.revision += 1;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ethercat_test_state() -> RtlinkDaemonState {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.transport = "ethernet".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.profile.connection.mailbox = Some(MailboxProtocolSpec::default());
        s
    }

    #[test]
    fn ethercat_command_encodes_sound_frame_at_values_10_to_14_only_when_flags_zero() {
        let s = ethercat_test_state();
        let snd = [7.0_f32, 14_000_018.0, 440.0, 0.6, 80_000.0];
        let cmd = s.build_ethercat_command(15, 9, 0, 42, 1.5, 0.2, 0.3, Some(snd), None, None);
        assert_eq!(u16::from_le_bytes([cmd[0], cmd[1]]), 15);
        assert_eq!(cmd[2] as i8, 9);
        assert_eq!(cmd[3], 0);
        assert_eq!(u32::from_le_bytes(cmd[4..8].try_into().unwrap()), 42);
        assert_eq!(f32::from_le_bytes(cmd[12..16].try_into().unwrap()), 1.5);
        assert_eq!(f32::from_le_bytes(cmd[16..20].try_into().unwrap()), 0.3);
        assert_eq!(f32::from_le_bytes(cmd[20..24].try_into().unwrap()), 0.0);
        for (i, expected) in snd.iter().enumerate() {
            let off = 48 + i * 4;
            assert_eq!(
                f32::from_le_bytes(cmd[off..off + 4].try_into().unwrap()),
                *expected
            );
        }

        let flagged = s.build_ethercat_command(6, 9, 1, 43, 0.0, 0.0, 0.0, Some(snd), None, None);
        assert_eq!(&flagged[48..68], &[0u8; 20]);
    }

    #[test]
    fn ethercat_feedback_decodes_host_feedback_echo_and_diagnostics() {
        let mut s = ethercat_test_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}}
        ]))
        .unwrap();
        s.profile.pdo.rxpdo = serde_json::from_value(json!([
            {"id":"rx_controlword","name":"rx_controlword","type":"u16","binding":{"mailboxOffset":248}}
        ]))
        .unwrap();

        let mut inputs = [0u8; ETHERCAT_TX_BYTES];
        inputs[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        inputs[3] = 0x0f;
        inputs[32..36].copy_from_slice(&1.25_f32.to_le_bytes());
        inputs[44..48].copy_from_slice(&48.5_f32.to_le_bytes());
        inputs[124..126].copy_from_slice(&15u16.to_le_bytes());
        inputs[127] = 3;
        inputs[132..136].copy_from_slice(&DIAG_MAGIC.to_le_bytes());
        inputs[140..144].copy_from_slice(&0x0004u32.to_le_bytes());

        assert!(s.decode_ethercat_feedback(&inputs));
        assert_eq!(s.txpdo_values["statusword"], 0x27 as f64);
        assert_eq!(s.txpdo_values["iq_a"], 1.25);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 48.5);
        assert_eq!(s.rxpdo_actual_values["rx_controlword"], 15.0);
        assert_eq!(s.diagnostics.active_masks().0, [0x0004, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn dynamic_pdo_mapping_supports_compact_standard_reordered_and_legacy_fallback() {
        let compact = EthercatPdoMapping::compact();
        assert_eq!((compact.rx_bytes, compact.tx_bytes), (32, 60));

        let standard = EthercatPdoMapping::standard();
        assert_eq!((standard.rx_bytes, standard.tx_bytes), (68, 320));

        let legacy = EthercatPdoMapping::resolve(
            Some(&[RX_PDO_CONTROL]),
            Some(&[TX_PDO_FEEDBACK]),
            ETHERCAT_RX_BYTES,
            ETHERCAT_TX_BYTES,
        )
        .unwrap();
        assert_eq!(legacy, EthercatPdoMapping::full());

        assert!(EthercatPdoMapping::from_assigned(&[RX_PDO_TUNING], &[TX_PDO_FEEDBACK]).is_none());
        assert!(EthercatPdoMapping::from_assigned(&[RX_PDO_CONTROL], &[TX_PDO_ECHO]).is_none());
        assert!(
            EthercatPdoMapping::from_assigned(
                &[RX_PDO_CONTROL, RX_PDO_CONTROL],
                &[TX_PDO_FEEDBACK]
            )
            .is_none()
        );

        let mut s = ethercat_test_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}}
        ]))
        .unwrap();
        let cmd = s.build_ethercat_command(15, 9, 0, 77, 2.5, 0.0, 0.0, None, None, None);
        let wire_rx = compact.pack_rx(&cmd);
        assert_eq!(wire_rx.len(), 32);
        assert_eq!(u32::from_le_bytes(wire_rx[4..8].try_into().unwrap()), 77);

        let mut wire_tx = [0u8; 60];
        wire_tx[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        wire_tx[8..12].copy_from_slice(&99u32.to_le_bytes());
        wire_tx[32..36].copy_from_slice(&3.5_f32.to_le_bytes());
        wire_tx[44..48].copy_from_slice(&50.0_f32.to_le_bytes());
        assert_eq!(
            s.decode_ethercat_feedback_mapped(&wire_tx, &compact),
            Some((0x0027, 99, None))
        );
        assert_eq!(s.txpdo_values["iq_a"], 3.5);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 50.0);

        let reordered = EthercatPdoMapping::from_assigned(
            &[RX_PDO_CONTROL],
            &[TX_PDO_DIAGNOSTICS, TX_PDO_FEEDBACK],
        )
        .unwrap();
        assert_eq!(reordered.tx_bytes, 248);
        let mut reordered_wire = vec![0u8; 248];
        reordered_wire[0..4].copy_from_slice(&DIAG_MAGIC.to_le_bytes());
        reordered_wire[8..12].copy_from_slice(&0x0010u32.to_le_bytes());
        reordered_wire[188..190].copy_from_slice(&0x0021u16.to_le_bytes());
        reordered_wire[196..200].copy_from_slice(&123u32.to_le_bytes());
        reordered_wire[220..224].copy_from_slice(&(-1.75_f32).to_le_bytes());
        assert_eq!(
            s.decode_ethercat_feedback_mapped(&reordered_wire, &reordered),
            Some((0x0021, 123, None))
        );
        assert_eq!(s.txpdo_values["iq_a"], -1.75);
        assert_eq!(s.diagnostics.active_masks().0, [0x0010, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn ethercat_command_packs_tuning_mask_and_gains_with_controlword_bit() {
        let s = ethercat_test_state();
        let snd = [7.0_f32, 14_000_018.0, 440.0, 0.6, 80_000.0];
        let vals = [12.0_f32, 0.5, 8.0, 16.0, 25.0, 2.0, 0.02, 35.0, 18.5];
        let mask = 0x55u32;
        let cmd = s.build_ethercat_command(
            15,
            9,
            0,
            88,
            1.0,
            0.0,
            0.0,
            Some(snd),
            None,
            Some((mask, vals)),
        );
        assert_eq!(
            u16::from_le_bytes([cmd[0], cmd[1]]),
            15 | motion::tuning::CONTROLWORD_TUNING_WRITE
        );
        for (i, expected) in vals[..8].iter().enumerate() {
            let off = 24 + i * 4;
            assert_eq!(
                f32::from_le_bytes(cmd[off..off + 4].try_into().unwrap()),
                *expected
            );
        }
        assert_eq!(u32::from_le_bytes(cmd[56..60].try_into().unwrap()), mask);
        assert_eq!(&cmd[60..68], &[0u8; 8]);

        let mask_lim = mask | motion::tuning::TUNING_TORQUE_LIMIT;
        let cmd_lim = s.build_ethercat_command(
            15,
            9,
            0,
            89,
            1.0,
            0.0,
            0.0,
            Some(snd),
            None,
            Some((mask_lim, vals)),
        );
        assert_eq!(
            u32::from_le_bytes(cmd_lim[56..60].try_into().unwrap()),
            mask_lim
        );
        assert_eq!(
            f32::from_le_bytes(cmd_lim[60..64].try_into().unwrap()),
            18.5
        );
        assert_eq!(&cmd_lim[64..68], &[0u8; 4]);
    }

    #[test]
    fn ethercat_abdfoc_streams_band_pcm_over_rx_pdo_tuning_and_stops_cleanly() {
        let mut s = ethercat_test_state();
        s.transport = "ethernet".into();
        s.ethercat_pdo_active = true;
        s.ethercat_has_rx_tuning = true;
        s.ethercat_session_claimed = true;
        s.txpdo_values
            .insert("statusword".into(), f64::from(0x0027u16));
        s.rxpdo_values.insert("controlword".into(), json!(15));
        let proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::standard());
        execute_state_action(&mut s, "band.toggle_play", &Value::Null).unwrap();
        assert!(s.band.playing);

        let t0 = Instant::now();
        let mut captured = Vec::new();
        for ms in 0..8u64 {
            let now = t0 + Duration::from_millis(ms);
            assert!(
                s.step_ethercat_tx(&proto, now, ms as f64 * 0.001, |wire| {
                    captured.push(wire.to_vec());
                    Ok(())
                })
                .unwrap()
            );
        }
        assert_eq!(captured.len(), 8);
        for wire in &captured {
            assert_eq!(wire.len(), 68);
            let magic = f32::from_le_bytes(wire[52..56].try_into().unwrap());
            assert!(
                (rt_shared::sound::SOUND_PCM_PDO_MAGIC_BASE
                    ..=rt_shared::sound::SOUND_PCM_PDO_MAGIC_BASE + 7.0)
                    .contains(&magic),
                "unexpected PCM magic: {magic}"
            );
            let hdr = u32::from_le_bytes(wire[56..60].try_into().unwrap());
            assert_eq!((hdr >> 5) & 1, 1);
            assert!((hdr & 0x1f) > 0);
        }

        execute_state_action(&mut s, "band.stop", &Value::Null).unwrap();
        let mut stop_wire = Vec::new();
        assert!(
            s.step_ethercat_tx(&proto, t0 + Duration::from_millis(9), 0.009, |wire| {
                stop_wire = wire.to_vec();
                Ok(())
            })
            .unwrap()
        );
        let stop_hdr = u32::from_le_bytes(stop_wire[56..60].try_into().unwrap());
        assert_eq!((stop_hdr >> 5) & 1, 0);
    }

    #[test]
    fn fsaneo_rx_pdo_packs_28_bytes_with_valid_shared_memory_crc32() {
        let wire = pack_fsaneo_rx(15, 9, 16, 42, 3.5, 0.0, 1.25);
        assert_eq!(wire.len(), FSANEO_RX_BYTES);
        assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 15);
        assert_eq!(u32::from_le_bytes(wire[6..10].try_into().unwrap()), 42);
        assert_eq!(wire[10] as i8, 9);
        assert_eq!(wire[27], 5);
        assert_eq!(
            ethercat::float16::decode(u16::from_le_bytes([wire[15], wire[16]])),
            3.5
        );
        assert_eq!(
            ethercat::float16::decode(u16::from_le_bytes([wire[17], wire[18]])),
            1.25
        );
        assert_eq!(
            ethercat::float16::decode(u16::from_le_bytes([wire[25], wire[26]])),
            1.25
        );

        let mut payload = [0u8; 24];
        payload[0..4].copy_from_slice(&42u32.to_le_bytes());
        payload[4..6].copy_from_slice(&15u16.to_le_bytes());
        payload[6] = 9;
        payload[7..23].copy_from_slice(&wire[11..27]);
        payload[23] = wire[27];
        assert_eq!(
            u32::from_le_bytes(wire[2..6].try_into().unwrap()),
            crc32fast::hash(&payload)
        );
    }

    #[test]
    fn fsaneo_tx_pdo_decodes_telemetry_echo_and_capabilities() {
        let mut s = ethercat_test_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"feedback_mode","name":"feedback_mode","type":"i8","binding":{"mailboxOffset":126}},
            {"id":"fault_bits","name":"fault_bits","type":"u32","binding":{"mailboxOffset":128}},
            {"id":"motor_position_rad","name":"motor_position_rad","type":"f32","binding":{"mailboxOffset":140}},
            {"id":"output_position_rad","name":"output_position_rad","type":"f32","binding":{"mailboxOffset":148}},
            {"id":"output_velocity_rad_s","name":"output_velocity_rad_s","type":"f32","binding":{"mailboxOffset":152}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"em_torque_nm","name":"em_torque_nm","type":"f32","binding":{"mailboxOffset":160}},
            {"id":"load_torque_nm","name":"load_torque_nm","type":"f32","binding":{"mailboxOffset":164}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}},
            {"id":"inverter_temp_c","name":"inverter_temp_c","type":"f32","binding":{"mailboxOffset":172}},
            {"id":"motor_temp_c","name":"motor_temp_c","type":"f32","binding":{"mailboxOffset":176}}
        ]))
        .unwrap();
        s.profile.pdo.rxpdo = serde_json::from_value(json!([
            {"id":"rx_controlword","name":"rx_controlword","type":"u16","binding":{"mailboxOffset":248}},
            {"id":"rx_mode","name":"rx_mode","type":"i8","binding":{"mailboxOffset":250}}
        ]))
        .unwrap();

        let mut tx = [0u8; FSANEO_TX_BYTES];
        tx[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        tx[10] = 9;
        tx[11..15].copy_from_slice(&1.234_f32.to_le_bytes());
        tx[15..17].copy_from_slice(&ethercat::float16::encode(2.5).to_le_bytes());
        tx[17..19].copy_from_slice(&ethercat::float16::encode(-1.5).to_le_bytes());
        tx[19..21].copy_from_slice(&ethercat::float16::encode(4.0).to_le_bytes());
        tx[21..23].copy_from_slice(&ethercat::float16::encode(4.5).to_le_bytes());
        tx[23..25].copy_from_slice(&ethercat::float16::encode(36.0).to_le_bytes());
        tx[25..27].copy_from_slice(&ethercat::float16::encode(41.0).to_le_bytes());
        tx[27..29].copy_from_slice(&ethercat::float16::encode(48.0).to_le_bytes());
        tx[29..33].copy_from_slice(&0x0002u32.to_le_bytes());
        let echo_word = 15u32 | (9u32 << 16) | (3u32 << 24);
        tx[33..37].copy_from_slice(&echo_word.to_le_bytes());
        let valid_prog = 0xE7u32 | (250u32 << 8);
        tx[37..41].copy_from_slice(&valid_prog.to_le_bytes());
        tx[41..45].copy_from_slice(&0x4300_0001u32.to_le_bytes());
        tx[45..49].copy_from_slice(&FSANEO_PROTOCOL_MAGIC.to_le_bytes());
        tx[49..53].copy_from_slice(&99u32.to_le_bytes());
        tx[53..57].copy_from_slice(&123_456u32.to_le_bytes());

        assert_eq!(
            s.decode_fsaneo_feedback(&tx),
            Some((0x0027, 99, Some(true)))
        );
        assert_eq!(s.txpdo_values["statusword"], 0x27 as f64);
        assert_eq!(s.txpdo_values["feedback_mode"], 9.0);
        assert_eq!(s.txpdo_values["fault_bits"], 2.0);
        assert!((s.txpdo_values["output_position_rad"] - 1.234).abs() < 1e-4);
        assert_eq!(s.txpdo_values["output_velocity_rad_s"], 2.5);
        assert_eq!(s.txpdo_values["iq_a"], -1.5);
        assert_eq!(s.txpdo_values["load_torque_nm"], 4.0);
        assert_eq!(s.txpdo_values["em_torque_nm"], 4.5);
        assert_eq!(s.txpdo_values["inverter_temp_c"], 36.0);
        assert_eq!(s.txpdo_values["motor_temp_c"], 41.0);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 48.0);
        assert!(!s.txpdo_values.contains_key("motor_position_rad"));
        assert_eq!(s.rxpdo_actual_values["rx_controlword"], 15.0);
        assert_eq!(s.rxpdo_actual_values["rx_mode"], 9.0);
        assert_eq!(s.host_capabilities, Some(0x4300_0001));
        assert_eq!(s.host_features, Some(0));
    }

    #[allow(clippy::too_many_arguments)]
    fn make_fsaneo_tx(
        statusword: u16,
        mode: i8,
        faults: u32,
        echo_cw: u16,
        echo_mode: i8,
        echo_flags: u8,
        valid: u8,
        progress_tenths: u16,
        seq: u32,
        ext_word: u32,
    ) -> [u8; FSANEO_TX_BYTES] {
        let mut tx = [0u8; FSANEO_TX_BYTES];
        tx[0..2].copy_from_slice(&statusword.to_le_bytes());
        tx[10] = mode as u8;
        tx[27..29].copy_from_slice(&ethercat::float16::encode(48.0).to_le_bytes());
        tx[29..33].copy_from_slice(&faults.to_le_bytes());
        let echo_word =
            u32::from(echo_cw) | (u32::from(echo_mode as u8) << 16) | (u32::from(echo_flags) << 24);
        tx[33..37].copy_from_slice(&echo_word.to_le_bytes());
        let valid_prog = u32::from(valid) | (u32::from(progress_tenths) << 8);
        tx[37..41].copy_from_slice(&valid_prog.to_le_bytes());
        tx[41..45].copy_from_slice(&0x4700_0003u32.to_le_bytes());
        tx[45..49].copy_from_slice(&FSANEO_PROTOCOL_MAGIC.to_le_bytes());
        tx[49..53].copy_from_slice(&seq.to_le_bytes());
        tx[53..57].copy_from_slice(&(seq * 1000).to_le_bytes());
        tx[57..61].copy_from_slice(&ext_word.to_le_bytes());
        tx
    }

    fn fsaneo_workflow_state() -> RtlinkDaemonState {
        let path = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
        let mut s = RtlinkDaemonState::initialize(Some(&path), None);
        s.transport = "ethernet".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.ethercat_pdo_active = true;
        s.ethercat_has_tx_echo = true;
        s.ethercat_session_claimed = false;
        s.ethercat_claim_started = Some(Instant::now());
        s
    }

    #[test]
    fn fsaneo_claims_ownership_and_runs_electrical_zero_end_to_end_legacy_and_extended() {
        for use_extended in [false, true] {
            let mut s = fsaneo_workflow_state();
            let proto = EthercatProtocol::Fsaneo;
            let t0 = Instant::now();
            s.ethercat_claim_started = Some(t0);

            let mut sent: Vec<(u16, u8)> = Vec::new();
            let step = |s: &mut RtlinkDaemonState,
                        sent: &mut Vec<(u16, u8)>,
                        ms: u64,
                        tx: &[u8; FSANEO_TX_BYTES]| {
                let now = t0 + Duration::from_millis(ms);
                let now_s = ms as f64 * 1e-3;
                let mut wire_opt: Option<Vec<u8>> = None;
                let wrote = s
                    .step_ethercat_tx(&proto, now, now_s, |w| {
                        wire_opt = Some(w.to_vec());
                        Ok(())
                    })
                    .unwrap();
                if wrote && let Some(w) = wire_opt {
                    let cw = u16::from_le_bytes([w[0], w[1]]);
                    sent.push((cw, w[27]));
                }
                assert!(s.ingest_ethercat_rx(&proto, tx, now, now_s));
                s.poll_workflows();
            };

            let unclaimed_tx = make_fsaneo_tx(0x0008, 10, 0, 0, 10, 0, 0x63, 0, 1, 0);
            step(&mut s, &mut sent, 0, &unclaimed_tx);
            step(&mut s, &mut sent, 1, &unclaimed_tx);
            step(&mut s, &mut sent, 10, &unclaimed_tx);
            assert!(!s.ethercat_session_claimed);
            assert!(sent.iter().all(|&(cw, sp)| cw == 0 && sp == 0));

            let claimed_tx = make_fsaneo_tx(0x0008, 9, 0, 0, 9, 3, 0x63, 0, 2, 0);
            step(&mut s, &mut sent, 12, &claimed_tx);
            assert!(s.ethercat_session_claimed);
            sent.clear();

            step(&mut s, &mut sent, 13, &claimed_tx);
            assert_eq!(sent.last().copied(), Some((6, 0)));

            s.start_workflow("electrical_zero", None).unwrap();
            sent.clear();

            let idle_tx = make_fsaneo_tx(0x0008, 9, 0, 6, 9, 3, 0x63, 0, 3, 0);
            step(&mut s, &mut sent, 20, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 0)));

            step(&mut s, &mut sent, 21, &idle_tx);
            assert_eq!(sent.len(), 1);

            step(&mut s, &mut sent, 40, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 14)));
            step(&mut s, &mut sent, 41, &idle_tx);
            step(&mut s, &mut sent, 55, &idle_tx);
            assert_eq!(sent.len(), 2);

            step(&mut s, &mut sent, 60, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 0)));

            step(&mut s, &mut sent, 80, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 21)));
            assert_eq!(s.ethercat_fsaneo_cal_flags, Some(1));

            let cal_mid_ext = if use_extended {
                FSANEO_EXT_VALID_BIT | 2u32
            } else {
                0
            };
            let cal_mid_tx = make_fsaneo_tx(0x0040, 9, 0, 6, 9, 3, 0x73, 420, 4, cal_mid_ext);
            step(&mut s, &mut sent, 81, &cal_mid_tx);
            step(&mut s, &mut sent, 100, &cal_mid_tx);
            step(&mut s, &mut sent, 120, &cal_mid_tx);
            assert!(
                sent.iter().skip(4).all(|&(_, sp)| sp == 21),
                "FSANeo-Ext must keep special=21 held while calibrating, got {sent:?}"
            );
            assert_eq!(s.txpdo_values["pending_calibration_confirm"], 2.0);
            assert!(matches!(
                s.workflow_states.get("electrical_zero"),
                Some(WorkflowPhase::Running {
                    feedback_seen: true,
                    ..
                })
            ));

            let cal_done_ext = if use_extended {
                FSANEO_EXT_VALID_BIT | (1u32 << 8) | 5u32
            } else {
                0
            };
            let cal_done_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 1000, 5, cal_done_ext);
            step(&mut s, &mut sent, 140, &cal_done_tx);
            assert_eq!(
                s.workflow_states.get("electrical_zero"),
                Some(&WorkflowPhase::PendingConfirm)
            );
            assert_eq!(s.ethercat_fsaneo_cal_flags, Some(1));

            sent.clear();
            step(&mut s, &mut sent, 160, &cal_done_tx);
            assert!(sent.iter().all(|&(_, sp)| sp == 21));

            s.confirm_workflow("electrical_zero").unwrap();
            sent.clear();
            let committed_ext = if use_extended {
                FSANEO_EXT_VALID_BIT | (1u32 << 8)
            } else {
                0
            };
            let committed_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 0, 6, committed_ext);
            step(&mut s, &mut sent, 180, &committed_tx);
            assert_eq!(sent, vec![(6, 12)]);
            assert_eq!(s.ethercat_fsaneo_cal_flags, None);

            step(&mut s, &mut sent, 185, &committed_tx);
            assert_eq!(sent.len(), 1);

            step(&mut s, &mut sent, 200, &committed_tx);
            assert_eq!(sent, vec![(6, 12), (6, 0)]);

            let wf = s
                .serialize_workflows()
                .into_iter()
                .find(|w| w["id"] == "electrical_zero")
                .unwrap();
            assert_eq!(wf["phase"], "committed");
            assert_eq!(wf["calibrated"], true);
        }
    }

    #[test]
    fn fsaneo_discard_and_encoder_abort_transition_cleanly_without_spurious_zero() {
        let mut s = fsaneo_workflow_state();
        let proto = EthercatProtocol::Fsaneo;
        let t0 = Instant::now();
        s.ethercat_session_claimed = true;

        let mut sent: Vec<u8> = Vec::new();
        let tick =
            |s: &mut RtlinkDaemonState, sent: &mut Vec<u8>, ms: u64, tx: &[u8; FSANEO_TX_BYTES]| {
                let now = t0 + Duration::from_millis(ms);
                let mut sp_opt = None;
                let wrote = s
                    .step_ethercat_tx(&proto, now, ms as f64 * 1e-3, |w| {
                        sp_opt = Some(w[27]);
                        Ok(())
                    })
                    .unwrap();
                if wrote && let Some(sp) = sp_opt {
                    sent.push(sp);
                }
                s.ingest_ethercat_rx(&proto, tx, now, ms as f64 * 1e-3);
                s.poll_workflows();
            };

        let idle_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 0, 1, 0);
        s.start_workflow("electrical_zero", None).unwrap();
        tick(&mut s, &mut sent, 0, &idle_tx);
        tick(&mut s, &mut sent, 20, &idle_tx);
        tick(&mut s, &mut sent, 40, &idle_tx);
        tick(&mut s, &mut sent, 60, &idle_tx);
        assert_eq!(sent, vec![0, 14, 0, 21]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, Some(1));

        s.discard_workflow("electrical_zero");
        sent.clear();
        tick(&mut s, &mut sent, 80, &idle_tx);
        assert_eq!(sent, vec![13]);
        tick(&mut s, &mut sent, 100, &idle_tx);
        assert_eq!(sent, vec![13, 0]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, None);

        s.start_workflow("encoder_joint", Some("motor")).unwrap();
        sent.clear();
        tick(&mut s, &mut sent, 120, &idle_tx);
        tick(&mut s, &mut sent, 140, &idle_tx);
        assert_eq!(sent, vec![0, 23]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, Some(136));

        s.discard_workflow("encoder_joint");
        sent.clear();
        tick(&mut s, &mut sent, 160, &idle_tx);
        assert_eq!(sent, vec![0]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, None);

        for (raw, expected) in [(144u8, 15u8), (145, 16), (146, 17), (147, 18)] {
            assert_eq!(fsaneo_special_cmd(raw), expected);
            assert!(fsaneo_is_calibration_flag(raw));
        }
    }

    #[test]
    fn fsaneo_extended_word_decodes_error_code_features_and_preserves_completed_mask() {
        let mut s = fsaneo_workflow_state();
        let ok_ext = FSANEO_EXT_VALID_BIT | (0x0Au32 << 25) | (0x0007u32 << 8) | 5u32;
        let ok_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 1000, 10, ok_ext);
        assert_eq!(
            s.decode_fsaneo_feedback(&ok_tx),
            Some((0x0021, 10, Some(true)))
        );
        assert_eq!(s.txpdo_values["pending_calibration_confirm"], 5.0);
        assert_eq!(s.txpdo_values["completed_calibrations"], 7.0);
        assert_eq!(s.txpdo_values["error_code"], 0.0);
        assert_eq!(s.host_features, Some(0x0A));

        let err_ext = FSANEO_EXT_VALID_BIT
            | (0x0Au32 << 25)
            | FSANEO_EXT_ERROR_BIT
            | (0x060Eu32 << 8)
            | 95u32;
        let err_tx = make_fsaneo_tx(0x0008, 9, 0, 6, 9, 3, 0x6B, 0, 11, err_ext);
        assert_eq!(
            s.decode_fsaneo_feedback(&err_tx),
            Some((0x0008, 11, Some(true)))
        );
        assert_eq!(s.txpdo_values["pending_calibration_confirm"], 95.0);
        assert_eq!(s.txpdo_values["error_code"], 0x060E as f64);
        assert_eq!(s.txpdo_values["completed_calibrations"], 7.0);
    }

    #[test]
    fn ethercat_holds_pulses_reclaims_ownership_and_supports_compact_reset_and_reboot() {
        let path = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
        let mut s = RtlinkDaemonState::initialize(Some(&path), None);
        s.transport = "ethernet".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.ethercat_pdo_active = true;

        let std_proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::standard());
        s.ethercat_has_tx_echo = std_proto.has_tx_echo();
        let t0 = Instant::now();
        s.ethercat_claim_started = Some(t0);

        let std_tx = |owned: bool, seq: u32| {
            let mut full = [0u8; ETHERCAT_TX_BYTES];
            full[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
            full[3] = 0x6B;
            full[8..12].copy_from_slice(&seq.to_le_bytes());
            if owned {
                full[112..116].copy_from_slice(&3u32.to_le_bytes());
            }
            full[124..126].copy_from_slice(&6u16.to_le_bytes());
            full[0..320].to_vec()
        };

        let mut sent_std: Vec<(u16, u8)> = Vec::new();
        let run_std = |s: &mut RtlinkDaemonState,
                       sent_std: &mut Vec<(u16, u8)>,
                       ms: u64,
                       owned: bool,
                       seq: u32| {
            let now = t0 + Duration::from_millis(ms);
            let mut out = None;
            if s.step_ethercat_tx(&std_proto, now, ms as f64 * 1e-3, |w| {
                out = Some((u16::from_le_bytes([w[0], w[1]]), w[3]));
                Ok(())
            })
            .unwrap()
                && let Some(v) = out
            {
                sent_std.push(v);
            }
            let wire = std_tx(owned, seq);
            s.ingest_ethercat_rx(&std_proto, &wire, now, ms as f64 * 1e-3);
        };

        run_std(&mut s, &mut sent_std, 0, false, 1);
        run_std(&mut s, &mut sent_std, 5, false, 2);
        assert!(!s.ethercat_session_claimed);
        assert_eq!(sent_std, vec![(0, 0)]);

        run_std(&mut s, &mut sent_std, 10, true, 3);
        assert!(s.ethercat_session_claimed);
        sent_std.clear();

        s.start_workflow("electrical_zero", None).unwrap();
        run_std(&mut s, &mut sent_std, 12, true, 4);
        run_std(&mut s, &mut sent_std, 13, true, 5);
        run_std(&mut s, &mut sent_std, 32, true, 6);
        run_std(&mut s, &mut sent_std, 33, true, 7);
        run_std(&mut s, &mut sent_std, 52, true, 8);
        run_std(&mut s, &mut sent_std, 72, true, 9);
        run_std(&mut s, &mut sent_std, 73, true, 10);
        run_std(&mut s, &mut sent_std, 92, true, 11);
        assert_eq!(sent_std, vec![(6, 0), (6, 132), (6, 0), (6, 1), (6, 0)]);

        run_std(&mut s, &mut sent_std, 120, false, 12);
        assert!(!s.ethercat_session_claimed);
        sent_std.clear();
        run_std(&mut s, &mut sent_std, 121, true, 13);
        assert_eq!(sent_std, vec![(0, 0)]);
        assert!(s.ethercat_session_claimed);

        let compact_proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::compact());
        s.ethercat_has_tx_echo = compact_proto.has_tx_echo();
        s.ethercat_session_claimed = false;
        s.ethercat_claim_started = Some(t0);
        s.ethercat_claim_cycles = 0;
        let mut compact_wire = [0u8; 60];
        compact_wire[0..2].copy_from_slice(&0x0008u16.to_le_bytes());
        for i in 0..10u64 {
            let now = t0 + Duration::from_millis(i * 5);
            compact_wire[8..12].copy_from_slice(&((i + 1) as u32).to_le_bytes());
            s.ingest_ethercat_rx(&compact_proto, &compact_wire, now, i as f64 * 0.005);
        }
        assert!(s.ethercat_session_claimed);

        s.begin_fault_reset(None).unwrap();
        assert!(!s.can_waiting_for_echo());
        for step_idx in 0..4u64 {
            let now = t0 + Duration::from_millis(100 + step_idx * 25);
            s.step_ethercat_tx(&compact_proto, now, 0.1 + step_idx as f64 * 0.025, |_| {
                Ok(())
            })
            .unwrap();
            assert!(!s.can_waiting_for_echo());
        }
        assert!(s.pending_ctrl_pulses.is_empty());
        compact_wire[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
        compact_wire[4..8].copy_from_slice(&0u32.to_le_bytes());
        compact_wire[8..12].copy_from_slice(&20u32.to_le_bytes());
        s.ingest_ethercat_rx(
            &compact_proto,
            &compact_wire,
            t0 + Duration::from_millis(200),
            0.2,
        );
        s.observe_fault_reset(t0 + Duration::from_millis(200));
        s.observe_fault_reset(t0 + Duration::from_millis(250));
        assert!(s.fault_reset.is_none());

        execute_state_action(&mut s, "device.reboot", &Value::Null).unwrap();
        assert!(s.reboot_requested);

        let mut reset_state = RtlinkDaemonState::initialize(None, None);
        reset_state.connected = true;
        reset_state.transport = "ethernet".into();
        reset_state.ethercat_pdo_active = true;
        reset_state.ethercat_session_claimed = true;
        reset_state.ethercat_has_tx_echo = true;
        reset_state.txpdo_values.insert("statusword".into(), 8.0);
        reset_state.txpdo_values.insert("fault_bits".into(), 8.0);
        reset_state.begin_fault_reset(None).unwrap();
        let mut sent_reset = Vec::new();
        let t_reset = Instant::now();
        assert!(
            reset_state
                .step_ethercat_tx(&std_proto, t_reset, 0.0, |w| {
                    sent_reset.push(u16::from_le_bytes([w[0], w[1]]));
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(sent_reset, vec![0]);
        assert!(reset_state.can_waiting_for_echo());
        assert_eq!(reset_state.pending_ctrl_pulses, [6, 128, 6]);
        assert!(
            !reset_state
                .step_ethercat_tx(&std_proto, t_reset + Duration::from_millis(8), 0.008, |w| {
                    sent_reset.push(u16::from_le_bytes([w[0], w[1]]));
                    Ok(())
                })
                .unwrap()
        );
        assert!(
            reset_state
                .step_ethercat_tx(&std_proto, t_reset + Duration::from_millis(20), 0.02, |w| {
                    sent_reset.push(u16::from_le_bytes([w[0], w[1]]));
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(sent_reset, vec![0, 0]);
        assert_eq!(reset_state.pending_ctrl_pulses, [6, 128, 6]);
    }

    #[test]
    fn ethercat_abdfoc_pp_handshake_raises_and_clears_on_feedback_ack() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.transport = "ethernet".into();
        s.ethercat_pdo_active = true;
        s.ethercat_session_claimed = true;
        s.ethercat_has_tx_echo = true;
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"feedback_mode","name":"feedback_mode","type":"i8","binding":{"mailboxOffset":126}}
        ]))
        .unwrap();
        s.rxpdo_values.insert("mode".into(), json!(1));
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("target".into(), json!(0.0));
        let proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::standard());
        let make_tx = |sw: u16, mode: i8, echo_cw: u16, seq: u32| -> Vec<u8> {
            let mut full = [0u8; ETHERCAT_TX_BYTES];
            full[0..2].copy_from_slice(&sw.to_le_bytes());
            full[2] = mode as u8;
            full[3] = 0x0f;
            full[8..12].copy_from_slice(&seq.to_le_bytes());
            full[100..104].copy_from_slice(&0x3144_4D43u32.to_le_bytes());
            full[112..116].copy_from_slice(&3u32.to_le_bytes());
            full[124..126].copy_from_slice(&echo_cw.to_le_bytes());
            full[126] = mode as u8;
            full[..EthercatPdoMapping::standard().tx_bytes].to_vec()
        };
        let t0 = Instant::now();
        assert!(s.ingest_ethercat_rx(&proto, &make_tx(0x0027, 1, 0x000f, 1), t0, 0.0));
        let mut last = Vec::new();
        assert!(
            s.step_ethercat_tx(&proto, t0, 0.0, |w| {
                last = w.to_vec();
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(u16::from_le_bytes([last[0], last[1]]), 0x000f);

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":0.75}}),
        )
        .unwrap();
        assert!(
            s.step_ethercat_tx(&proto, t0 + Duration::from_millis(2), 0.002, |w| {
                last = w.to_vec();
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(u16::from_le_bytes([last[0], last[1]]), 0x003f);
        assert_eq!(f32::from_le_bytes(last[8..12].try_into().unwrap()), 0.75);

        assert!(s.ingest_ethercat_rx(
            &proto,
            &make_tx(0x1027, 1, 0x003f, 2),
            t0 + Duration::from_millis(4),
            0.004
        ));
        assert!(
            s.step_ethercat_tx(&proto, t0 + Duration::from_millis(4), 0.004, |w| {
                last = w.to_vec();
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(u16::from_le_bytes([last[0], last[1]]), 0x000f);

        assert!(s.ingest_ethercat_rx(
            &proto,
            &make_tx(0x0027, 1, 0x000f, 3),
            t0 + Duration::from_millis(6),
            0.006
        ));
        assert!(
            !s.step_ethercat_tx(&proto, t0 + Duration::from_millis(6), 0.006, |_| Ok(()))
                .unwrap()
        );
    }

    #[test]
    fn fsaneo_coe_tuning_maps_banks_quantizes_f16_and_exposes_groups() {
        assert_eq!(fsaneo_tuning_slot_coe(0, false), Some((0x2400, true)));
        assert_eq!(fsaneo_tuning_slot_coe(1, true), Some((0x2402, true)));
        assert_eq!(fsaneo_tuning_slot_coe(2, false), Some((0x2414, false)));
        assert_eq!(fsaneo_tuning_slot_coe(3, false), Some((0x2418, false)));
        assert_eq!(fsaneo_tuning_slot_coe(4, false), Some((0x2410, false)));
        assert_eq!(fsaneo_tuning_slot_coe(2, true), Some((0x2408, false)));
        assert_eq!(fsaneo_tuning_slot_coe(3, true), Some((0x240C, false)));
        assert_eq!(fsaneo_tuning_slot_coe(4, true), Some((0x2404, false)));
        assert_eq!(fsaneo_tuning_slot_coe(5, false), None);

        let f16_bytes = encode_fsaneo_tuning_value(50.0, true);
        assert_eq!(f16_bytes.len(), 2);
        assert_eq!(decode_fsaneo_tuning_value(&f16_bytes, true), Some(50.0));
        let f32_bytes = encode_fsaneo_tuning_value(9.25, false);
        assert_eq!(f32_bytes.len(), 4);
        assert_eq!(decode_fsaneo_tuning_value(&f32_bytes, false), Some(9.25));

        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.transport = "ethernet".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_pdo_active = true;
        s.ethercat_has_rx_tuning = false;
        s.ethercat_fsaneo_tuning = true;
        s.ethercat_fsaneo_torque_bank = false;
        assert!(s.pdo_tuning_supported());

        s.apply_fsaneo_tuning_slot_readback(2, 6.5);
        assert_eq!(s.rxpdo_values["velocity_kp"], json!(6.5));
        assert_eq!(s.sdo_values["sdo.4404"], json!(6.5));

        assert!(
            s.apply_pdo_tuning(&json!({
                "values": {
                    "sdo.4503": 32.0,
                    "sdo.4404": 8.75,
                    "sdo.4304": 45.0
                }
            }))
            .is_ok()
        );
        assert_eq!(s.pending_tuning_mask, (1 << 0) | (1 << 2) | (1 << 4));
        assert_eq!(s.pending_tuning_values[0], 45.0);
        assert_eq!(s.pending_tuning_values[2], 8.75);
        assert_eq!(s.pending_tuning_values[4], 32.0);

        assert!(
            s.apply_pdo_tuning(&json!({"values": {"sdo.4203": 1.5}}))
                .is_err()
        );

        let full = s.build_full_state();
        let groups = full["tuningGroups"].as_array().unwrap();
        assert_eq!(groups.len(), 3);
        let labels: Vec<&str> = groups.iter().filter_map(|g| g["label"].as_str()).collect();
        assert_eq!(labels, vec!["位置环", "速度环", "PD 环"]);
        let sdo_ids: Vec<&str> = full["sdoEntries"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["id"].as_str())
            .collect();
        assert!(sdo_ids.contains(&"sdo.4503"));
        assert!(sdo_ids.contains(&"sdo.4404"));
        assert!(sdo_ids.contains(&"sdo.4405"));
        assert!(sdo_ids.contains(&"sdo.4304"));
        assert!(sdo_ids.contains(&"sdo.4305"));

        let mut live = fsaneo_workflow_state();
        live.ethercat_fsaneo_tuning = true;
        live.ethercat_fsaneo_torque_bank = false;
        let mut tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x63, 0, 1, 0);
        tx[41..45].copy_from_slice(&(0x4300_0000u32 | (1 << 11)).to_le_bytes());
        assert!(live.decode_fsaneo_feedback(&tx).is_some());
        assert!(live.ethercat_fsaneo_torque_bank);
        assert!(live.ethercat_fsaneo_tuning_refresh);

        live.ethercat_fsaneo_tuning_refresh = false;
        execute_state_action(&mut live, "device.query", &json!({ "refreshTuning": true })).unwrap();
        assert!(live.ethercat_fsaneo_tuning_refresh);

        live.ethercat_fsaneo_tuning_refresh = false;
        execute_state_action(&mut live, "sdo.read", &json!({})).unwrap();
        assert!(live.ethercat_fsaneo_tuning_refresh);
    }

    #[test]
    #[ignore = "live FSANeo hardware check (safe disabled cw=0)"]
    fn live_fsaneo_pdo_smoke() {
        let nics = ethercat::adapters().expect("list adapters");
        let nic = nics.first().expect("wired ethercat nic");
        let mut master = ethercat::Master::open(&nic.name).expect("open master");
        let slave = master.slaves.first().expect("slave").clone();
        assert_eq!(slave.vendor, FSANEO_VENDOR_ID);
        assert_eq!(slave.product, FSANEO_PRODUCT_CODE);
        master.map().expect("map pdo");
        let mapped = master.slaves.first().unwrap();
        assert_eq!(mapped.output_bits.div_ceil(8), FSANEO_RX_BYTES);
        assert_eq!(mapped.input_bits.div_ceil(8), FSANEO_TX_BYTES);
        let init = pack_fsaneo_rx(0, 9, 0, 1, 0.0, 0.0, 0.0);
        master
            .write_outputs(slave.position, &init)
            .expect("write init");
        master.safe_op().expect("enter SAFEOP");
        master.start().expect("enter OP");
        let mut last = Vec::new();
        for seq in 2..=8u32 {
            let wire = pack_fsaneo_rx(0, 9, 0, seq, 0.0, 0.0, 0.0);
            master.write_outputs(slave.position, &wire).expect("write");
            master.exchange_cycle(2_000).expect("exchange");
            last = master.inputs(slave.position).expect("inputs");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = master.stop();
        assert_eq!(last.len(), FSANEO_TX_BYTES);
        let statusword = u16::from_le_bytes([last[0], last[1]]);
        let pos = f32::from_le_bytes(last[11..15].try_into().unwrap());
        let vel = ethercat::float16::decode(u16::from_le_bytes([last[15], last[16]]));
        let iq = ethercat::float16::decode(u16::from_le_bytes([last[17], last[18]]));
        let load_t = ethercat::float16::decode(u16::from_le_bytes([last[19], last[20]]));
        let em_t = ethercat::float16::decode(u16::from_le_bytes([last[21], last[22]]));
        let mos = ethercat::float16::decode(u16::from_le_bytes([last[23], last[24]]));
        let coil = ethercat::float16::decode(u16::from_le_bytes([last[25], last[26]]));
        let vbus = ethercat::float16::decode(u16::from_le_bytes([last[27], last[28]]));
        let magic = u32::from_le_bytes(last[45..49].try_into().unwrap());
        let seq = u32::from_le_bytes(last[49..53].try_into().unwrap());
        let caps = u32::from_le_bytes(last[41..45].try_into().unwrap());
        eprintln!(
            "LIVE FSANeo TX: sw=0x{statusword:04X} pos={pos:.4} vel={vel:.3} iq={iq:.3} load_t={load_t:.3} em_t={em_t:.3} mos={mos:.1}C coil={coil:.1}C vbus={vbus:.2}V magic=0x{magic:08X} seq={seq} caps=0x{caps:08X}"
        );
        assert_eq!(magic, FSANEO_PROTOCOL_MAGIC);
        assert!(vbus > 5.0);
    }
}
