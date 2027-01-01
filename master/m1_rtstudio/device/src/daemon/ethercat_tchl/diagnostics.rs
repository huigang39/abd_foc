use super::TchlDeviceInfo;
use rt_shared::drive_error::{FAULT_WORD_COUNT, FaultWords, words_set_slot};
use serde_json::{Value, json};

pub(in crate::daemon) struct TchlAlarmDef {
    pub(in crate::daemon) code: u16,
    pub(in crate::daemon) slot: usize,
    pub(in crate::daemon) is_warning: bool,
    pub(in crate::daemon) category: &'static str,
    pub(in crate::daemon) id: &'static str,
    pub(in crate::daemon) title: &'static str,
}

pub(in crate::daemon) const ALARMS: &[TchlAlarmDef] = &[
    TchlAlarmDef {
        code: 0x0001,
        slot: 0,
        is_warning: false,
        category: "硬件",
        id: "tchl_short_circuit",
        title: "硬件短路保护 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0002,
        slot: 1,
        is_warning: false,
        category: "电流",
        id: "tchl_soft_overcurrent",
        title: "软件过流 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0003,
        slot: 2,
        is_warning: false,
        category: "存储",
        id: "tchl_eeprom_read",
        title: "EEPROM 读取异常 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0004,
        slot: 3,
        is_warning: false,
        category: "存储",
        id: "tchl_eeprom_write",
        title: "EEPROM 写入异常 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0005,
        slot: 4,
        is_warning: false,
        category: "存储",
        id: "tchl_eeprom_init",
        title: "EEPROM 初始化故障或系统参数异常 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0006,
        slot: 5,
        is_warning: false,
        category: "硬件",
        id: "tchl_adc_fault",
        title: "AD 采样故障 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0007,
        slot: 6,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc1_disconnect",
        title: "第一编码器断线",
    },
    TchlAlarmDef {
        code: 0x0008,
        slot: 7,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc1_crc",
        title: "第一编码器 CRC 校验错误",
    },
    TchlAlarmDef {
        code: 0x0009,
        slot: 8,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc1_count",
        title: "第一编码器内部计数错误",
    },
    TchlAlarmDef {
        code: 0x000A,
        slot: 9,
        is_warning: false,
        category: "电源",
        id: "tchl_bus_undervoltage",
        title: "母线欠电压 (< 36 V)",
    },
    TchlAlarmDef {
        code: 0x000B,
        slot: 10,
        is_warning: false,
        category: "电源",
        id: "tchl_bus_overvoltage",
        title: "母线过压故障",
    },
    TchlAlarmDef {
        code: 0x000C,
        slot: 11,
        is_warning: false,
        category: "电流",
        id: "tchl_current_sample",
        title: "电机 U/V/W 电流采样故障 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x000D,
        slot: 12,
        is_warning: false,
        category: "保护",
        id: "tchl_motor_overload",
        title: "电机过载",
    },
    TchlAlarmDef {
        code: 0x000E,
        slot: 13,
        is_warning: false,
        category: "保护",
        id: "tchl_drive_overload",
        title: "驱动器过载",
    },
    TchlAlarmDef {
        code: 0x000F,
        slot: 14,
        is_warning: false,
        category: "温度",
        id: "tchl_motor_overtemp",
        title: "电机过热",
    },
    TchlAlarmDef {
        code: 0x0010,
        slot: 15,
        is_warning: false,
        category: "温度",
        id: "tchl_drive_overtemp",
        title: "驱动器过热",
    },
    TchlAlarmDef {
        code: 0x0012,
        slot: 16,
        is_warning: false,
        category: "保护",
        id: "tchl_overvelocity",
        title: "驱动器过速",
    },
    TchlAlarmDef {
        code: 0x0013,
        slot: 17,
        is_warning: false,
        category: "控制",
        id: "tchl_following_error",
        title: "位置偏差过大",
    },
    TchlAlarmDef {
        code: 0x0015,
        slot: 18,
        is_warning: false,
        category: "硬件",
        id: "tchl_phase_sequence",
        title: "相序错误 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0018,
        slot: 19,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc_overtemp",
        title: "编码器过热",
    },
    TchlAlarmDef {
        code: 0x0019,
        slot: 20,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc_batt_warn",
        title: "编码器电池电压低 (< 3.1 V)",
    },
    TchlAlarmDef {
        code: 0x001A,
        slot: 21,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc_batt_alarm",
        title: "编码器电池电压低报警 (< 2.5 V)",
    },
    TchlAlarmDef {
        code: 0x001B,
        slot: 22,
        is_warning: false,
        category: "硬件",
        id: "tchl_motor_mismatch",
        title: "驱动器和电机不匹配 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x001E,
        slot: 23,
        is_warning: false,
        category: "保护",
        id: "tchl_motor_stall",
        title: "电机堵转",
    },
    TchlAlarmDef {
        code: 0x001F,
        slot: 24,
        is_warning: false,
        category: "状态",
        id: "tchl_autotune_done",
        title: "电机自学习结束",
    },
    TchlAlarmDef {
        code: 0x0020,
        slot: 25,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_ecat_init",
        title: "ECAT 初始化从站 ESC 错误 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0021,
        slot: 26,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_dc_sync_lost",
        title: "DC 丢步",
    },
    TchlAlarmDef {
        code: 0x0022,
        slot: 27,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_ecat_link_lost",
        title: "ECAT 网线通讯中断",
    },
    TchlAlarmDef {
        code: 0x0023,
        slot: 28,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_pdo_readonly",
        title: "PDO 参数只读 (使能时修改)",
    },
    TchlAlarmDef {
        code: 0x0024,
        slot: 29,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_illegal_index",
        title: "非法索引或子索引",
    },
    TchlAlarmDef {
        code: 0x0025,
        slot: 30,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_sync_cycle_range",
        title: "同步时间超范围 (应为 1-10 ms)",
    },
    TchlAlarmDef {
        code: 0x0026,
        slot: 31,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_comm_data_range",
        title: "通信数据超范围",
    },
    TchlAlarmDef {
        code: 0x0027,
        slot: 32,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_ecat_watchdog",
        title: "ECAT 看门狗超时",
    },
    TchlAlarmDef {
        code: 0x0028,
        slot: 33,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_ecat_watchdog_invalid",
        title: "ECAT 看门狗无效",
    },
    TchlAlarmDef {
        code: 0x0029,
        slot: 34,
        is_warning: false,
        category: "EtherCAT",
        id: "tchl_target_step_too_large",
        title: "ECAT 目标增量过大",
    },
    TchlAlarmDef {
        code: 0x002A,
        slot: 35,
        is_warning: false,
        category: "限位",
        id: "tchl_ecat_pos_limit_pos",
        title: "ECAT 位置正向极限",
    },
    TchlAlarmDef {
        code: 0x002B,
        slot: 36,
        is_warning: false,
        category: "限位",
        id: "tchl_ecat_pos_limit_neg",
        title: "ECAT 位置负向极限",
    },
    TchlAlarmDef {
        code: 0x002C,
        slot: 37,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc2_disconnect",
        title: "第二编码器断线",
    },
    TchlAlarmDef {
        code: 0x002D,
        slot: 38,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc2_internal",
        title: "第二编码器内部故障",
    },
    TchlAlarmDef {
        code: 0x002E,
        slot: 39,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc2_crc",
        title: "第二编码器 CRC 故障",
    },
    TchlAlarmDef {
        code: 0x002F,
        slot: 40,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc2_config",
        title: "第二编码器配置错误 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0030,
        slot: 41,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc2_batt_alarm",
        title: "第二编码器电压低报警",
    },
    TchlAlarmDef {
        code: 0x0031,
        slot: 42,
        is_warning: false,
        category: "编码器",
        id: "tchl_enc2_batt_warn",
        title: "第二编码器电压低警告",
    },
    TchlAlarmDef {
        code: 0x0032,
        slot: 43,
        is_warning: false,
        category: "控制",
        id: "tchl_velocity_cmd_limit",
        title: "速度指令超限",
    },
    TchlAlarmDef {
        code: 0x0033,
        slot: 44,
        is_warning: false,
        category: "力矩传感器",
        id: "tchl_torque_error_limit",
        title: "力矩偏差过大",
    },
    TchlAlarmDef {
        code: 0x0034,
        slot: 45,
        is_warning: false,
        category: "力矩传感器",
        id: "tchl_torque_sensor_disconnect",
        title: "内置力矩传感器断线",
    },
    TchlAlarmDef {
        code: 0x0035,
        slot: 46,
        is_warning: false,
        category: "存储",
        id: "tchl_eeprom_crc",
        title: "EEPROM 参数校验失败 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0036,
        slot: 47,
        is_warning: false,
        category: "控制",
        id: "tchl_velocity_abnormal",
        title: "速度控制异常 (不可复位)",
    },
    TchlAlarmDef {
        code: 0x0081,
        slot: 48,
        is_warning: true,
        category: "温度",
        id: "tchl_warn_motor_overtemp",
        title: "电机过热警告",
    },
    TchlAlarmDef {
        code: 0x0082,
        slot: 49,
        is_warning: true,
        category: "温度",
        id: "tchl_warn_drive_overtemp",
        title: "驱动器温度过高警告",
    },
    TchlAlarmDef {
        code: 0x0083,
        slot: 50,
        is_warning: true,
        category: "保护",
        id: "tchl_warn_motor_overload",
        title: "电机过载警告",
    },
    TchlAlarmDef {
        code: 0x0084,
        slot: 51,
        is_warning: true,
        category: "保护",
        id: "tchl_warn_drive_overload",
        title: "驱动器过载警告",
    },
    TchlAlarmDef {
        code: 0x0086,
        slot: 52,
        is_warning: true,
        category: "保护",
        id: "tchl_warn_brake_overload",
        title: "制动过载警告",
    },
    TchlAlarmDef {
        code: 0x0087,
        slot: 53,
        is_warning: true,
        category: "限位",
        id: "tchl_warn_pos_overtravel",
        title: "正向超程警告",
    },
    TchlAlarmDef {
        code: 0x0088,
        slot: 54,
        is_warning: true,
        category: "限位",
        id: "tchl_warn_neg_overtravel",
        title: "反向超程警告",
    },
];

const UNKNOWN_FAULT_SLOT: usize = 63;

fn normalize_code(code: u16) -> u16 {
    match code {
        0x0107 => 0x0087,
        0x0108 => 0x0088,
        other => other,
    }
}

pub(in crate::daemon) fn decode_error_code(
    error_code: u16,
    statusword: u16,
) -> (FaultWords, FaultWords) {
    let mut faults = [0u32; FAULT_WORD_COUNT];
    let mut warnings = [0u32; FAULT_WORD_COUNT];
    let normalized = normalize_code(error_code);
    if normalized != 0 {
        if let Some(def) = ALARMS.iter().find(|item| item.code == normalized) {
            if def.is_warning && (statusword & 0x0008) == 0 {
                words_set_slot(&mut warnings, def.slot);
            } else if def.is_warning {
                words_set_slot(&mut warnings, def.slot);
                words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
            } else {
                words_set_slot(&mut faults, def.slot);
            }
            return (faults, warnings);
        }
        if normalized >= 0x0080 && (statusword & 0x0008) == 0 {
            return (faults, warnings);
        }
        words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
        return (faults, warnings);
    }
    if (statusword & 0x0008) != 0 {
        words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
    }
    (faults, warnings)
}

pub(in crate::daemon) fn build_profile(info: &TchlDeviceInfo) -> Value {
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
                "title": format!("Er.{:03X} {}", def.code, def.title),
                "category": def.category
            })
        })
        .collect();
    fault_defs.push(json!({
        "word": UNKNOWN_FAULT_SLOT / 32,
        "bitIndex": UNKNOWN_FAULT_SLOT % 32,
        "bit": 1u32 << (UNKNOWN_FAULT_SLOT % 32),
        "slot": UNKNOWN_FAULT_SLOT,
        "id": "tchl_unknown_fault",
        "title": "驱动器故障 (请查看 0x603F 故障码)",
        "category": "状态"
    }));
    let loop_desc = if info.full_closed_loop {
        "全闭环 (输出端 19-bit)"
    } else {
        "半闭环 (电机端 17-bit)"
    };
    let torque_desc = if info.torque_sensor_enabled {
        "内置力矩传感器"
    } else {
        "无外置力矩传感器"
    };
    let mut note = format!(
        "{} · 减速比 {}:1 · {} · {}",
        info.display_model(),
        info.gear_ratio,
        loop_desc,
        torque_desc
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
