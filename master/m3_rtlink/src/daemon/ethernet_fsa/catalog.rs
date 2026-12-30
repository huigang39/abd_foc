use crate::{
    daemon::motion::catalog::Catalog, profile::DeviceProfile,
    transport::ethernet::FsaDiscoveredDevice,
};
use rt_shared::contracts::DeviceCapabilities;
use serde_json::{Map, Value, json};

pub(in crate::daemon) fn fsa_device_capabilities() -> DeviceCapabilities {
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: true,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: true,
        can_sdo_restore: false,
        can_update_transfer: true,
        is_external: true,
    }
}

pub(in crate::daemon) fn fsa_capabilities_json(is_v3: bool) -> Value {
    let caps = fsa_device_capabilities();
    json!({
        "kind": "actuator",
        "deviceId": if is_v3 { "fsa_v3_ethernet" } else { "fsa_v2_ethernet" },
        "label": if is_v3 { "FSA v3 以太网执行器" } else { "FSA v2 以太网执行器" },
        "isJoint": true,
        "isExternal": true,
        "canEnable": true,
        "canMotion": true,
        "canCalibrate": false,
        "canGravity": true,
        "canMidi": false,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}

pub(in crate::daemon) fn build_motion_catalog(
    max_vel_rad_s: f64,
    max_torque_nm: f64,
    max_current_a: f64,
) -> (Map<String, Value>, Catalog) {
    let vel_span = (max_vel_rad_s.clamp(1.0, 120.0) * 100.0).round() / 100.0;
    let trq_span = (max_torque_nm.clamp(1.0, 500.0) * 100.0).round() / 100.0;
    let cur_span = (max_current_a.clamp(1.0, 150.0) * 100.0).round() / 100.0;
    let pos_span = (std::f64::consts::TAU * 1000.0).round() / 1000.0;

    let options = vec![
        json!({
            "value": 8,
            "label": "CSP",
            "note": "周期位置控制",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": true,
            "effortFeedforward": true
        }),
        json!({
            "value": 9,
            "label": "CSV",
            "note": "周期速度控制",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
            "effortFeedforward": true
        }),
        json!({
            "value": 10,
            "label": "CST",
            "note": "周期力矩控制",
            "unit": "N·m",
            "defaultSpan": trq_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": true
        }),
        json!({
            "value": -1,
            "label": "CUR",
            "note": "闭环电流控制",
            "unit": "A",
            "defaultSpan": cur_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
        json!({
            "value": -128,
            "label": "PD",
            "note": "PD 阻抗控制",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": true,
            "effortFeedforward": true
        }),
    ];

    let mut labels = Map::new();
    labels.insert("-128".into(), json!("PD"));
    labels.insert("-1".into(), json!("CUR"));
    labels.insert("0".into(), json!("未设置"));
    labels.insert("1".into(), json!("PP"));
    labels.insert("3".into(), json!("PV"));
    labels.insert("4".into(), json!("PT"));
    labels.insert("8".into(), json!("CSP"));
    labels.insert("9".into(), json!("CSV"));
    labels.insert("10".into(), json!("CST"));

    let mut synth = DeviceProfile::default();
    synth.panels.push(json!({
        "widgets": [
            { "bind": "rxpdo.mode", "options": options },
            { "bind": "rxpdo.target", "max": trq_span.max(vel_span) }
        ]
    }));
    let mut catalog = Catalog::from_profile(&synth);
    catalog.velocity_span = vel_span;
    catalog.effort_span = trq_span;
    catalog.effort_unit = "N·m".into();
    (labels, catalog)
}

pub(in crate::daemon) fn build_txpdo_entries(
    mode_labels: &Map<String, Value>,
    is_v3: bool,
) -> Vec<Value> {
    let bind_tag = if is_v3 { "RMA:1049" } else { "FAST/SUBS" };
    vec![
        json!({
            "id": "output_position_rad",
            "label": "输出轴位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": bind_tag
        }),
        json!({
            "id": "output_velocity_rad_s",
            "label": "输出轴速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": bind_tag
        }),
        json!({
            "id": "load_torque_nm",
            "label": "输出轴力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": bind_tag
        }),
        json!({
            "id": "em_torque_nm",
            "label": "电磁力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": bind_tag
        }),
        json!({
            "id": "iq_a",
            "label": "Q 轴电流",
            "group": "电流电压",
            "type": "f32",
            "unit": "A",
            "binding": bind_tag
        }),
        json!({
            "id": "bus_voltage_v",
            "label": "母线电压",
            "group": "电流电压",
            "type": "f32",
            "unit": "V",
            "binding": if is_v3 { "RMA:1084" } else { "FAST:0x23" }
        }),
        json!({
            "id": "inverter_temp_c",
            "label": "驱动板 MOS 温度",
            "group": "温度",
            "type": "f32",
            "unit": "°C",
            "binding": if is_v3 { "RMA:1082" } else { "FAST:0x22" }
        }),
        json!({
            "id": "motor_temp_c",
            "label": "电机绕组温度",
            "group": "温度",
            "type": "f32",
            "unit": "°C",
            "binding": if is_v3 { "RMA:1083" } else { "FAST:0x22" }
        }),
        json!({
            "id": "feedback_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": if is_v3 { "RMA:1026" } else { "CTRL" }
        }),
        json!({
            "id": "statusword",
            "label": "状态字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "FSA-State"
        }),
        json!({
            "id": "error_code",
            "label": "故障码",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": if is_v3 { "RMA:1074" } else { "FAST:0x1B" }
        }),
    ]
}

pub(in crate::daemon) fn build_rxpdo_entries(mode_labels: &Map<String, Value>) -> Vec<Value> {
    vec![
        json!({
            "id": "rx_output_position_rad",
            "label": "输出轴目标位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "rx_output_velocity_rad_s",
            "label": "输出轴目标速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "rx_torque_nm",
            "label": "输出轴目标力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "rx_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "rx_controlword",
            "label": "控制字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "FSA-Cmd"
        }),
    ]
}

pub(in crate::daemon) fn build_host_command_entries(
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    vec![
        json!({
            "id": "cmd_output_position_rad",
            "label": "输出轴目标位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "cmd_output_velocity_rad_s",
            "label": "输出轴目标速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "cmd_torque_nm",
            "label": "输出轴目标力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "cmd_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "FSA-Cmd"
        }),
        json!({
            "id": "cmd_controlword",
            "label": "控制字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "FSA-Cmd"
        }),
    ]
}

pub(in crate::daemon) fn build_tuning_groups(is_v3: bool) -> Vec<Value> {
    if is_v3 {
        vec![
            json!({
                "label": "位置环",
                "modes": [1, 8],
                "keys": ["fsa3.rt_cur_pos_kp"],
                "anchors": { "fsa3.rt_cur_pos_kp": 10.0 }
            }),
            json!({
                "label": "速度环",
                "modes": [1, 3, 8, 9],
                "keys": ["fsa3.rt_cur_vel_kp", "fsa3.rt_cur_vel_ki"],
                "anchors": { "fsa3.rt_cur_vel_kp": 0.05, "fsa3.rt_cur_vel_ki": 1.0 }
            }),
            json!({
                "label": "PD 环",
                "modes": [-128],
                "keys": ["fsa3.rt_pd_kp", "fsa3.rt_pd_kd"],
                "anchors": { "fsa3.rt_pd_kp": 30.0, "fsa3.rt_pd_kd": 0.8 }
            }),
        ]
    } else {
        vec![
            json!({
                "label": "位置环",
                "modes": [1, 8],
                "keys": ["fsa2.pos_kp"],
                "anchors": { "fsa2.pos_kp": 20.0 }
            }),
            json!({
                "label": "速度环",
                "modes": [1, 3, 8, 9],
                "keys": ["fsa2.vel_kp", "fsa2.vel_ki"],
                "anchors": { "fsa2.vel_kp": 0.5, "fsa2.vel_ki": 0.01 }
            }),
            json!({
                "label": "PD 环",
                "modes": [-128],
                "keys": ["fsa2.pd_kp", "fsa2.pd_kd"],
                "anchors": { "fsa2.pd_kp": 20.0, "fsa2.pd_kd": 0.5 }
            }),
        ]
    }
}

fn fault_def(word: usize, bit_index: usize, id: &str, category: &str, title: &str) -> Value {
    json!({
        "word": word,
        "bitIndex": bit_index,
        "bit": 1u32 << bit_index,
        "slot": word * 32 + bit_index,
        "id": id,
        "category": category,
        "title": title
    })
}

pub(in crate::daemon) fn build_diagnostic_profile(is_v3: bool, sensor_type: u32) -> Value {
    let mut faults = Vec::new();
    if is_v3 {
        let w0: &[(usize, &str, &str, &str)] = &[
            (0, "adc_cal_fault", "电流", "相电流偏置校准错误"),
            (1, "over_current", "电流", "相电流过流"),
            (2, "over_vbus", "电压", "母线过压"),
            (3, "under_vbus", "电压", "母线欠压"),
            (
                4,
                "encoder_electrical_offset",
                "传感器",
                "FOC 角度传感器未校准",
            ),
            (5, "highspeed_encoder_err", "传感器", "高速编码器错误"),
            (6, "lowspeed_encoder_err", "传感器", "低速编码器错误"),
            (7, "motor_overload_temp", "温度", "电机绕组过载过温"),
            (8, "mosfet_error", "硬件", "MOS 驱动异常"),
            (9, "motor_overtemperature", "温度", "电机绕组温度过高"),
            (
                10,
                "inverter_overtemperature",
                "温度",
                "驱动板 MOS 温度过高",
            ),
            (11, "mcu_overtemperature", "温度", "主控芯片温度过高"),
            (12, "u_phase_loss", "电流", "U 相缺相"),
            (13, "v_phase_loss", "电流", "V 相缺相"),
            (14, "w_phase_loss", "电流", "W 相缺相"),
            (15, "phase_loss_check", "电流", "自检缺相"),
            (16, "motor_runaway", "监控", "飞车保护"),
            (19, "param_list_err", "软件", "获取参数列表错误"),
            (20, "hardware_over_current", "硬件", "硬件过流保护"),
        ];
        for &(bit, id, cat, title) in w0 {
            faults.push(fault_def(0, bit, id, cat, title));
        }

        match sensor_type {
            2 => {
                let hall: &[(usize, &str, &str)] = &[
                    (2, "hall_not_cali", "线性霍尔未校准"),
                    (3, "hall_amp_err", "线性霍尔校准幅值异常"),
                    (4, "hall_med_err", "线性霍尔中值异常"),
                    (5, "hall_min_err", "线性霍尔最小值异常"),
                    (6, "hall_max_err", "线性霍尔最大值异常"),
                    (7, "hall_angle_offset_err", "线性霍尔电角度偏置异常"),
                    (8, "hall_reversal_err", "线性霍尔方向反转错误"),
                    (9, "hall_port_null", "线性霍尔空指针异常"),
                    (10, "hall_amp_array_err", "线性霍尔单电周期幅值异常"),
                    (11, "hall_offset_avg_err", "线性霍尔校准值偏差过大"),
                    (12, "hall_med_avg_err", "线性霍尔中值偏差过大"),
                    (13, "hall_phase_delta_err", "线性霍尔相位差异常"),
                    (14, "hall_comm_err", "线性霍尔通信错误"),
                    (15, "hall_write_err", "线性霍尔写数据错误"),
                ];
                for &(bit, id, title) in hall {
                    faults.push(fault_def(1, bit, id, "传感器", title));
                }
            }
            3 => {
                let enc2: &[(usize, &str, &str)] = &[
                    (2, "enc_not_cali", "磁编码器未校准"),
                    (3, "enc_cali_err", "磁编码器校准错误"),
                    (4, "enc_comm_err", "磁编码器通信错误"),
                    (5, "enc_port_null", "磁编码器空指针异常"),
                    (6, "enc_amp_err", "磁编码器幅值异常"),
                    (7, "enc_full_err", "磁编码器最大值异常"),
                    (8, "enc_reversal_err", "磁编码器方向反转错误"),
                    (9, "enc_over_max_pp", "磁编码器极对数超限"),
                    (10, "enc_eccentric_err", "磁编码器偏心校准数据异常"),
                    (11, "enc_write_err", "磁编码器写数据错误"),
                    (17, "gw_outspeed", "弓望编码器异常导致失速"),
                    (19, "gw_airgap_err", "弓望编码器电机端气隙异常"),
                    (21, "gw_high_temp", "弓望编码器温度过高"),
                ];
                for &(bit, id, title) in enc2 {
                    faults.push(fault_def(1, bit, id, "传感器", title));
                }
            }
            _ => {
                let enc1: &[(usize, &str, &str)] = &[
                    (2, "enc_not_cali", "磁编码器未校准"),
                    (3, "enc_cali_err", "磁编码器校准错误"),
                    (4, "enc_comm_err", "磁编码器通信错误"),
                    (5, "enc_port_null", "磁编码器空指针异常"),
                    (6, "enc_amp_err", "磁编码器幅值异常"),
                    (7, "enc_full_err", "磁编码器最大值异常"),
                    (8, "enc_reversal_err", "磁编码器方向反转错误"),
                    (9, "enc_over_max_pp", "磁编码器极对数超限"),
                    (10, "enc_eccentric_err", "磁编码器偏心校准数据异常"),
                    (11, "enc_write_err", "磁编码器写数据错误"),
                    (17, "enc_inner_near", "金刚编码器内圈转子过近"),
                    (18, "enc_inner_far", "金刚编码器内圈转子过远"),
                    (19, "enc_outer_near", "金刚编码器外圈转子过近"),
                    (20, "enc_outer_far", "金刚编码器外圈转子过远"),
                    (21, "warn_enc_inner_near", "金刚编码器内圈转子较近"),
                    (22, "warn_enc_inner_far", "金刚编码器内圈转子较远"),
                    (23, "warn_enc_outer_near", "金刚编码器外圈转子较近"),
                    (24, "warn_enc_outer_far", "金刚编码器外圈转子较远"),
                    (25, "enc_inner_err", "金刚编码器内圈错误"),
                    (26, "enc_outer_err", "金刚编码器外圈错误"),
                ];
                for &(bit, id, title) in enc1 {
                    faults.push(fault_def(1, bit, id, "传感器", title));
                }
            }
        }

        let w2: &[(usize, &str, &str, &str)] = &[
            (0, "warn_mos_high_tmp", "温度", "驱动板 MOS 高温警告"),
            (1, "warn_coil_high_tmp", "温度", "电机绕组高温警告"),
            (2, "warn_ntc_err", "传感器", "NTC 温度传感器异常"),
            (3, "warn_double_encoder", "传感器", "双编码器偏差警告"),
            (4, "warn_fpu_err", "软件", "FPU 浮点运算警告"),
            (5, "warn_soft_limit", "监控", "软件位置限位警告"),
            (6, "warn_comm_timeout", "监控", "通信超时保护警告"),
            (7, "warn_param_ver", "软件", "参数列表版本警告"),
        ];
        for &(bit, id, cat, title) in w2 {
            faults.push(fault_def(2, bit, id, cat, title));
        }

        let w3: &[(usize, &str, &str, &str)] = &[
            (6, "drv_version_mismatch", "软件", "M7/M4 固件版本不匹配"),
            (8, "warn_spi_flash", "硬件", "SPI Flash 警告"),
            (9, "spi_flash_error", "硬件", "SPI Flash 错误"),
        ];
        for &(bit, id, cat, title) in w3 {
            faults.push(fault_def(3, bit, id, cat, title));
        }
    } else {
        let w0: &[(usize, &str, &str, &str)] = &[
            (0, "adc_cal_fault", "电流", "相电流偏置校准错误"),
            (1, "can_com_timeout", "监控", "内部 CAN 通信超时"),
            (2, "over_current", "电流", "相电流过流"),
            (3, "over_vbus", "电压", "母线过压"),
            (4, "under_vbus", "电压", "母线欠压"),
            (5, "mcu_overtemperature", "温度", "主控芯片过温"),
            (6, "inverter_overtemperature", "温度", "驱动板 MOS 过温"),
            (7, "over_phase_a", "电流", "A 相过流"),
            (8, "over_phase_b", "电流", "B 相过流"),
            (9, "over_phase_c", "电流", "C 相过流"),
            (10, "hard_over_current", "硬件", "硬件过流保护"),
            (11, "phase_loss", "电流", "电机缺相"),
            (12, "encoder_electrical_offset", "传感器", "磁编码器未校准"),
            (13, "encoder_loss", "传感器", "磁编码器信号丢失"),
            (14, "flash_error", "硬件", "Flash 存储错误"),
            (15, "motor_runaway", "监控", "飞车保护"),
            (16, "position_limit", "监控", "位置保护超限"),
            (17, "encoder_reversal", "传感器", "磁编码器方向反转"),
            (18, "motor_type_null", "软件", "电机类型未配置"),
            (19, "hw_type_null", "软件", "硬件类型未配置"),
            (20, "encoder_other_err", "传感器", "编码器状态异常"),
            (21, "motor_overtemperature", "温度", "电机绕组过温"),
            (22, "adc_dma_err", "硬件", "ADC DMA 初始化错误"),
            (23, "double_encoder_err", "传感器", "双编码器偏差过大"),
            (24, "hall_not_cali", "传感器", "线性霍尔未校准"),
            (25, "hall_reversal", "传感器", "线性霍尔方向反转"),
            (26, "hall_loss", "传感器", "线性霍尔信号丢失"),
            (27, "hall_waveform_err", "传感器", "线性霍尔波形异常"),
            (28, "u_phase_loss", "电流", "U 相缺相"),
            (29, "v_phase_loss", "电流", "V 相缺相"),
            (30, "w_phase_loss", "电流", "W 相缺相"),
            (31, "eth_com_timeout", "监控", "以太网通信超时"),
        ];
        for &(bit, id, cat, title) in w0 {
            faults.push(fault_def(0, bit, id, cat, title));
        }
        faults.push(fault_def(2, 0, "overload_tmp", "温度", "电机绕组过载过温"));
        faults.push(fault_def(
            2,
            1,
            "warn_mos_high_tmp",
            "温度",
            "驱动板 MOS 高温警告",
        ));
        faults.push(fault_def(
            2,
            2,
            "warn_coil_high_tmp",
            "温度",
            "电机绕组高温警告",
        ));
        faults.push(fault_def(
            2,
            3,
            "warn_ntc_err",
            "传感器",
            "NTC 温度传感器异常",
        ));
    }
    json!({
        "modalTitle": if is_v3 { "FSA v3 执行器诊断" } else { "FSA v2 执行器诊断" },
        "faults": faults
    })
}

pub(in crate::daemon) fn build_scope_profile(dev: &FsaDiscoveredDevice) -> Value {
    let name = dev
        .effective_model()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("FSA ({})", dev.endpoint));
    json!({
        "schema": "rtscope-profile/v1",
        "name": name,
        "channels": [
            { "id": "output_position_rad", "label": "输出轴位置", "group": "输出轴", "unit": "rad" },
            { "id": "rx_output_position_rad", "label": "目标位置", "group": "输出轴", "unit": "rad" },
            { "id": "output_velocity_rad_s", "label": "输出轴速度", "group": "输出轴", "unit": "rad/s" },
            { "id": "rx_output_velocity_rad_s", "label": "目标速度", "group": "输出轴", "unit": "rad/s" },
            { "id": "load_torque_nm", "label": "输出轴力矩", "group": "输出轴", "unit": "N·m" },
            { "id": "em_torque_nm", "label": "电磁力矩", "group": "输出轴", "unit": "N·m" },
            { "id": "rx_torque_nm", "label": "目标力矩", "group": "输出轴", "unit": "N·m" },
            { "id": "iq_a", "label": "Q 轴电流", "group": "电流电压", "unit": "A" },
            { "id": "bus_voltage_v", "label": "母线电压", "group": "电流电压", "unit": "V" },
            { "id": "inverter_temp_c", "label": "MOS 温度", "group": "温度", "unit": "°C" },
            { "id": "motor_temp_c", "label": "绕组温度", "group": "温度", "unit": "°C" }
        ],
        "presetTabs": [
            {
                "id": "motion",
                "title": "运动跟踪",
                "channels": [
                    "output_position_rad",
                    "rx_output_position_rad",
                    "output_velocity_rad_s",
                    "load_torque_nm",
                    "iq_a"
                ]
            },
            {
                "id": "power",
                "title": "功率与温度",
                "channels": [
                    "iq_a",
                    "bus_voltage_v",
                    "inverter_temp_c",
                    "motor_temp_c"
                ]
            }
        ]
    })
}
