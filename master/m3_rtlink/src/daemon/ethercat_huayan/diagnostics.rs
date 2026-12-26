use super::HuayanDeviceInfo;
use rt_shared::drive_error::{FAULT_WORD_COUNT, FaultWords, words_set_slot};
use serde_json::{Value, json};

pub(in crate::daemon) struct HuayanAlarmDef {
    pub(in crate::daemon) mask: u16,
    pub(in crate::daemon) slot: usize,
    pub(in crate::daemon) category: &'static str,
    pub(in crate::daemon) id: &'static str,
    pub(in crate::daemon) title: &'static str,
}

pub(in crate::daemon) const ALARMS: &[HuayanAlarmDef] = &[
    HuayanAlarmDef {
        mask: 0x0020,
        slot: 0,
        category: "电流",
        id: "huayan_rms_overcurrent",
        title: "RMS 过流错误 (检查最大重力矩是否大于关节额定扭矩)",
    },
    HuayanAlarmDef {
        mask: 0x0080,
        slot: 1,
        category: "控制",
        id: "huayan_following_error",
        title: "位置跟随错误 (检查速度前馈是否下发及数值单位是否正确)",
    },
    HuayanAlarmDef {
        mask: 0x0400,
        slot: 2,
        category: "温度",
        id: "huayan_motor_overtemp",
        title: "电机过温错误 (电机绕组温度 > 115 °C)",
    },
    HuayanAlarmDef {
        mask: 0x0800,
        slot: 3,
        category: "温度",
        id: "huayan_drive_overtemp",
        title: "驱动过温错误 (驱动板温度 > 90 °C)",
    },
    HuayanAlarmDef {
        mask: 0x1000,
        slot: 4,
        category: "电流",
        id: "huayan_peak_overcurrent",
        title: "峰值电流错误 (检查碰撞, 轨迹规划突变或驱动参数为空)",
    },
    HuayanAlarmDef {
        mask: 0x2000,
        slot: 5,
        category: "电源",
        id: "huayan_bus_voltage_fault",
        title: "过压/欠压错误 (带载运动请检查是否接能量泄放板)",
    },
];

const KNOWN_ERROR_MASK: u16 = 0x0020 | 0x0080 | 0x0400 | 0x0800 | 0x1000 | 0x2000;
const UNKNOWN_FAULT_SLOT: usize = 63;

pub(in crate::daemon) fn decode_error_code(
    error_code: u16,
    statusword: u16,
) -> (FaultWords, FaultWords) {
    let mut faults = [0u32; FAULT_WORD_COUNT];
    let warnings = [0u32; FAULT_WORD_COUNT];
    let mut matched_any = false;

    for def in ALARMS {
        if (error_code & def.mask) != 0 {
            words_set_slot(&mut faults, def.slot);
            matched_any = true;
        }
    }
    if (error_code & !KNOWN_ERROR_MASK) != 0 || ((statusword & 0x0008) != 0 && !matched_any) {
        words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
    }
    (faults, warnings)
}

pub(in crate::daemon) fn build_profile(info: &HuayanDeviceInfo) -> Value {
    let mut fault_defs: Vec<Value> = ALARMS
        .iter()
        .map(|def| {
            let word = def.slot / 32;
            let bit_idx = def.slot % 32;
            json!({
                "word": word,
                "bitIndex": bit_idx,
                "bit": 1u32 << bit_idx,
                "slot": def.slot,
                "id": def.id,
                "title": format!("0x{:04X} {}", def.mask, def.title),
                "category": def.category
            })
        })
        .collect();
    fault_defs.push(json!({
        "word": UNKNOWN_FAULT_SLOT / 32,
        "bitIndex": UNKNOWN_FAULT_SLOT % 32,
        "bit": 1u32 << (UNKNOWN_FAULT_SLOT % 32),
        "slot": UNKNOWN_FAULT_SLOT,
        "id": "huayan_unknown_fault",
        "title": "驱动器故障 (请查看 0x603F 故障码)",
        "category": "状态"
    }));
    let mut note = format!(
        "{} · 减速比 {} · 17-bit 双磁编 · Kt {:.3} N·m/A · Scale {:.1}",
        info.display_model(),
        info.gear_ratio_display(),
        info.torque_constant,
        info.current_scale
    );
    if !info.serial_number.is_empty() {
        note.push_str(&format!(" · SN {}", info.serial_number));
    }
    json!({
        "modalTitle": "状态",
        "note": note,
        "timing": Value::Null,
        "drivers": [],
        "faults": fault_defs
    })
}
