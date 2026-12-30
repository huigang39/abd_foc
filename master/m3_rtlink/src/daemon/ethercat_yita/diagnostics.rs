use super::YitaDeviceInfo;
use rt_shared::drive_error::{FAULT_WORD_COUNT, FaultWords, words_set_slot};
use serde_json::{Value, json};

pub(in crate::daemon) struct YitaFaultBitDef {
    pub(in crate::daemon) bit: u32,
    pub(in crate::daemon) slot: usize,
    pub(in crate::daemon) category: &'static str,
    pub(in crate::daemon) id: &'static str,
    pub(in crate::daemon) title: &'static str,
}

pub(in crate::daemon) const FAULT_BITS_2130: &[YitaFaultBitDef] = &[
    YitaFaultBitDef {
        bit: 1 << 0,
        slot: 0,
        category: "硬件",
        id: "yita_adc_cal_fault",
        title: "ADC 电流偏置校准故障 (0x2130.0)",
    },
    YitaFaultBitDef {
        bit: 1 << 1,
        slot: 1,
        category: "电流",
        id: "yita_over_current",
        title: "电机相电流过流保护 (0x2130.1)",
    },
    YitaFaultBitDef {
        bit: 1 << 2,
        slot: 2,
        category: "电源",
        id: "yita_over_vbus",
        title: "直流母线过压保护 (0x2130.2)",
    },
    YitaFaultBitDef {
        bit: 1 << 3,
        slot: 3,
        category: "电源",
        id: "yita_under_vbus",
        title: "直流母线欠压保护 (0x2130.3)",
    },
    YitaFaultBitDef {
        bit: 1 << 4,
        slot: 4,
        category: "传感器",
        id: "yita_encoder_not_cali",
        title: "编码器/电角度尚未完成校准 (0x2130.4, 请先执行校准)",
    },
    YitaFaultBitDef {
        bit: 1 << 5,
        slot: 5,
        category: "传感器",
        id: "yita_encoder_cali_failed",
        title: "编码器校准失败 (0x2130.5)",
    },
    YitaFaultBitDef {
        bit: 1 << 6,
        slot: 6,
        category: "传感器",
        id: "yita_encoder_timeout",
        title: "编码器位置反馈通信超时 (0x2130.6)",
    },
    YitaFaultBitDef {
        bit: 1 << 7,
        slot: 7,
        category: "温度",
        id: "yita_motor_overload_temp",
        title: "电机过载过温保护 (0x2130.7)",
    },
    YitaFaultBitDef {
        bit: 1 << 8,
        slot: 8,
        category: "硬件",
        id: "yita_mosfet_err",
        title: "功率桥 MOS 自检故障 (0x2130.8)",
    },
    YitaFaultBitDef {
        bit: 1 << 9,
        slot: 9,
        category: "温度",
        id: "yita_over_temp_coil",
        title: "电机绕组过温保护 (0x2130.9)",
    },
    YitaFaultBitDef {
        bit: 1 << 10,
        slot: 10,
        category: "温度",
        id: "yita_over_temp_mos",
        title: "驱动板 MOS 过温保护 (0x2130.10)",
    },
    YitaFaultBitDef {
        bit: 1 << 11,
        slot: 11,
        category: "温度",
        id: "yita_over_temp_chip",
        title: "主控芯片过温保护 (0x2130.11)",
    },
    YitaFaultBitDef {
        bit: 1 << 12,
        slot: 12,
        category: "传感器",
        id: "yita_gw_self_cali_not_done",
        title: "编码器内部自校准未完成 (0x2130.12)",
    },
    YitaFaultBitDef {
        bit: 1 << 13,
        slot: 13,
        category: "传感器",
        id: "yita_elec_zero_not_done",
        title: "电角度零位校准未完成 (0x2130.13)",
    },
];

pub(in crate::daemon) const WARNING_BITS_2132: &[YitaFaultBitDef] = &[
    YitaFaultBitDef {
        bit: 1 << 0,
        slot: 16,
        category: "温度",
        id: "yita_mos_temp_warn",
        title: "驱动板 MOS 过温警告 (0x2132.0)",
    },
    YitaFaultBitDef {
        bit: 1 << 1,
        slot: 17,
        category: "温度",
        id: "yita_coil_temp_warn",
        title: "电机绕组过温警告 (0x2132.1)",
    },
    YitaFaultBitDef {
        bit: 1 << 2,
        slot: 18,
        category: "传感器",
        id: "yita_ntc_warn",
        title: "温度传感器 NTC 异常警告 (0x2132.2)",
    },
    YitaFaultBitDef {
        bit: 1 << 3,
        slot: 19,
        category: "传感器",
        id: "yita_dual_encoder_warn",
        title: "双编码器偏差警告 (0x2132.3)",
    },
    YitaFaultBitDef {
        bit: 1 << 4,
        slot: 20,
        category: "控制",
        id: "yita_comm_timeout_warn",
        title: "通信超时警告 (0x2132.4)",
    },
];

pub(in crate::daemon) struct YitaFaultClassDef {
    pub(in crate::daemon) high_nibble: u16,
    pub(in crate::daemon) slot: usize,
    pub(in crate::daemon) category: &'static str,
    pub(in crate::daemon) id: &'static str,
    pub(in crate::daemon) title: &'static str,
}

pub(in crate::daemon) const CIA402_FALLBACK_CLASSES: &[YitaFaultClassDef] = &[
    YitaFaultClassDef {
        high_nibble: 0x2000,
        slot: 24,
        category: "电流",
        id: "yita_cia402_current",
        title: "电流保护故障 (CiA 402 0x2xxx)",
    },
    YitaFaultClassDef {
        high_nibble: 0x3000,
        slot: 25,
        category: "电源",
        id: "yita_cia402_voltage",
        title: "母线电压故障 (CiA 402 0x3xxx)",
    },
    YitaFaultClassDef {
        high_nibble: 0x4000,
        slot: 26,
        category: "温度",
        id: "yita_cia402_temperature",
        title: "温度保护故障 (CiA 402 0x4xxx)",
    },
    YitaFaultClassDef {
        high_nibble: 0x5000,
        slot: 27,
        category: "硬件",
        id: "yita_cia402_hardware",
        title: "驱动器硬件故障 (CiA 402 0x5xxx)",
    },
    YitaFaultClassDef {
        high_nibble: 0x6000,
        slot: 28,
        category: "软件",
        id: "yita_cia402_software",
        title: "固件或参数故障 (CiA 402 0x6xxx)",
    },
    YitaFaultClassDef {
        high_nibble: 0x7000,
        slot: 29,
        category: "传感器",
        id: "yita_cia402_sensor",
        title: "编码器或传感器故障 (CiA 402 0x7xxx)",
    },
    YitaFaultClassDef {
        high_nibble: 0x8000,
        slot: 30,
        category: "控制",
        id: "yita_cia402_control",
        title: "通信或跟踪监控故障 (CiA 402 0x8xxx)",
    },
];

const UNKNOWN_FAULT_SLOT: usize = 63;

pub(in crate::daemon) fn decode_fault_state(
    error_code: u16,
    fault_code_2130: u32,
    warning_code_2132: u32,
    statusword: u16,
) -> (FaultWords, FaultWords) {
    let mut faults = [0u32; FAULT_WORD_COUNT];
    let mut warnings = [0u32; FAULT_WORD_COUNT];
    let mut matched = false;

    for wdef in WARNING_BITS_2132 {
        if (warning_code_2132 & wdef.bit) != 0 {
            words_set_slot(&mut warnings, wdef.slot);
        }
    }

    let is_bitmask_error = fault_code_2130 != 0 || (error_code != 0 && (error_code & !0x3FFF) == 0);
    if is_bitmask_error {
        let mask = fault_code_2130
            | if (error_code & !0x3FFF) == 0 {
                u32::from(error_code)
            } else {
                0
            };
        for def in FAULT_BITS_2130 {
            if (mask & def.bit) != 0 {
                words_set_slot(&mut faults, def.slot);
                matched = true;
            }
        }
        if mask != 0 && !matched {
            words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
            matched = true;
        }
    } else if error_code != 0 {
        let group = error_code & 0xF000;
        if let Some(def) = CIA402_FALLBACK_CLASSES
            .iter()
            .find(|d| d.high_nibble == group)
        {
            words_set_slot(&mut faults, def.slot);
            matched = true;
        } else {
            words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
            matched = true;
        }
    }

    if (statusword & 0x0008) != 0 && !matched {
        words_set_slot(&mut faults, UNKNOWN_FAULT_SLOT);
    }
    (faults, warnings)
}

pub(in crate::daemon) fn build_profile(info: &YitaDeviceInfo) -> Value {
    let mut fault_defs: Vec<Value> = Vec::with_capacity(
        FAULT_BITS_2130.len() + WARNING_BITS_2132.len() + CIA402_FALLBACK_CLASSES.len() + 1,
    );
    for def in FAULT_BITS_2130.iter().chain(WARNING_BITS_2132.iter()) {
        let word = def.slot / 32;
        let bit_idx = def.slot % 32;
        fault_defs.push(json!({
            "word": word,
            "bitIndex": bit_idx,
            "bit": 1u32 << bit_idx,
            "slot": def.slot,
            "id": def.id,
            "title": def.title,
            "category": def.category
        }));
    }
    for def in CIA402_FALLBACK_CLASSES {
        let word = def.slot / 32;
        let bit_idx = def.slot % 32;
        fault_defs.push(json!({
            "word": word,
            "bitIndex": bit_idx,
            "bit": 1u32 << bit_idx,
            "slot": def.slot,
            "id": def.id,
            "title": def.title,
            "category": def.category
        }));
    }
    fault_defs.push(json!({
        "word": UNKNOWN_FAULT_SLOT / 32,
        "bitIndex": UNKNOWN_FAULT_SLOT % 32,
        "bit": 1u32 << (UNKNOWN_FAULT_SLOT % 32),
        "slot": UNKNOWN_FAULT_SLOT,
        "id": "yita_unknown_fault",
        "title": "驱动器故障 (请查看 0x603F 错误码与 0x2130..0x2132 故障寄存器)",
        "category": "状态"
    }));

    let mut note = format!(
        "{} · 减速比 {} · 限流 {:.1} A · 限速 {:.2} rad/s",
        info.display_model(),
        info.reduction_ratio_display(),
        info.current_limit_a,
        info.max_output_vel_rad_s
    );
    if let Some(fw) = info.firmware_version {
        note.push_str(&format!(" · FW 0x{fw:04X}"));
    } else if !info.sw_version.is_empty() {
        note.push_str(&format!(" · SW {}", info.sw_version));
    }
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
