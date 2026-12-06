#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
}
pub const CHANNELS: [Channel; 37] = [
    Channel {
        key: "output_position_rad",
        label: "输出位置",
        unit: "rad",
    },
    Channel {
        key: "output_speed_rpm",
        label: "输出速度",
        unit: "rpm",
    },
    Channel {
        key: "motor_position_rad",
        label: "电机机械角",
        unit: "rad",
    },
    Channel {
        key: "motor_speed_rpm",
        label: "电机速度",
        unit: "rpm",
    },
    Channel {
        key: "electrical_angle_rad",
        label: "电气角",
        unit: "rad",
    },
    Channel {
        key: "id_a",
        label: "Id",
        unit: "A",
    },
    Channel {
        key: "iq_a",
        label: "Iq",
        unit: "A",
    },
    Channel {
        key: "iq_target_a",
        label: "Iq 指令",
        unit: "A",
    },
    Channel {
        key: "electromagnetic_torque_nm",
        label: "电磁转矩",
        unit: "N·m",
    },
    Channel {
        key: "transmission_torque_nm",
        label: "传动输出转矩",
        unit: "N·m",
    },
    Channel {
        key: "load_torque_nm",
        label: "外部负载转矩",
        unit: "N·m",
    },
    Channel {
        key: "gear_deflection_rad",
        label: "传动扭转角",
        unit: "rad",
    },
    Channel {
        key: "phase_a_current_a",
        label: "Ia",
        unit: "A",
    },
    Channel {
        key: "phase_b_current_a",
        label: "Ib",
        unit: "A",
    },
    Channel {
        key: "phase_c_current_a",
        label: "Ic",
        unit: "A",
    },
    Channel {
        key: "phase_a_voltage_v",
        label: "Ua（相对中性点）",
        unit: "V",
    },
    Channel {
        key: "phase_b_voltage_v",
        label: "Ub（相对中性点）",
        unit: "V",
    },
    Channel {
        key: "phase_c_voltage_v",
        label: "Uc（相对中性点）",
        unit: "V",
    },
    Channel {
        key: "duty_a",
        label: "A 相占空比",
        unit: "",
    },
    Channel {
        key: "duty_b",
        label: "B 相占空比",
        unit: "",
    },
    Channel {
        key: "duty_c",
        label: "C 相占空比",
        unit: "",
    },
    Channel {
        key: "gate_a_high",
        label: "A 上桥臂",
        unit: "",
    },
    Channel {
        key: "gate_a_low",
        label: "A 下桥臂",
        unit: "",
    },
    Channel {
        key: "bus_current_a",
        label: "母线电流",
        unit: "A",
    },
    Channel {
        key: "conduction_loss_w",
        label: "逆变器导通损耗",
        unit: "W",
    },
    Channel {
        key: "position_target_rad",
        label: "输出位置指令",
        unit: "rad",
    },
    Channel {
        key: "speed_target_rpm",
        label: "输出速度指令",
        unit: "rpm",
    },
    Channel {
        key: "bus_voltage_v",
        label: "母线电压",
        unit: "V",
    },
    Channel {
        key: "firmware_faults",
        label: "固件故障位",
        unit: "",
    },
    Channel {
        key: "firmware_warnings",
        label: "固件警告位",
        unit: "",
    },
    Channel {
        key: "gate_enabled",
        label: "固件输出使能",
        unit: "",
    },
    Channel {
        key: "firmware_id_a",
        label: "固件 Id",
        unit: "A",
    },
    Channel {
        key: "firmware_iq_a",
        label: "固件 Iq",
        unit: "A",
    },
    Channel {
        key: "firmware_speed_rpm",
        label: "固件速度反馈",
        unit: "rpm",
    },
    Channel {
        key: "alignment_ready",
        label: "电角度已校准",
        unit: "",
    },
    Channel {
        key: "offset_ready",
        label: "电流零偏已校准",
        unit: "",
    },
    Channel {
        key: "calibrating",
        label: "固件校准中",
        unit: "",
    },
];
