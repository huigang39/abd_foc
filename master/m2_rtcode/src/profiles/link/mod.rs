mod diagnostics;
mod modes;
mod preview;
mod workflows;
pub(crate) use preview::runtime_preview;
mod sdo;
use diagnostics::*;
mod notify;
mod output;
pub use notify::notify_local_daemons;
pub(crate) use notify::sync_running_daemons;
pub use output::{CompanionProfiles, write_companion_profiles};

use serde_json::{Value, json};

pub const SCHEMA_RTLINK_V1: &str = "rtlink-profile/v1";

pub fn build_rtlink_profile(project: &Value, elf_relative: Option<&str>) -> Value {
    let name = project["name"].as_str().unwrap_or("untitled");
    let safe_name = crate::rtscope_profile::safe_stem_name(name);
    let mcu = project["target"]["mcu"].as_str().unwrap_or("");
    let platform_arc = crate::platforms::for_project(project);
    let platform = platform_arc.as_deref();

    let (device, interface, mailbox, parameters, image_addr, identity_addr, uid_addr, uid_bytes) =
        if let Some(p) = platform {
            let (host, params) = p.mailbox_addresses(project);
            (
                p.debug.device.clone(),
                p.debug.interface.slug().to_owned(),
                format!("0x{host:08X}"),
                format!("0x{params:08X}"),
                format!(
                    "0x{:08X}",
                    crate::deployment::primary_entry_address(project)
                        .unwrap_or(u64::from(p.debug.image_address))
                ),
                format!("0x{:08X}", p.debug.identity_address),
                format!("0x{:08X}", p.debug.uid_address),
                p.debug.uid_bytes,
            )
        } else {
            (
                mcu.to_owned(),
                "swd".to_owned(),
                "0x20000000".to_owned(),
                "0x20000200".to_owned(),
                "0x08000000".to_owned(),
                "0x00000000".to_owned(),
                "0x00000000".to_owned(),
                12usize,
            )
        };

    let ethercat_enabled = crate::communication::enabled(project, "ethercat")
        || crate::communication::enabled(project, "shared_memory");
    let canfd_enabled = crate::communication::enabled(project, "canfd");
    let canfd_node_id = project["design"]["protocol"]["nodeId"]
        .as_u64()
        .filter(|n| (1..=31).contains(n))
        .unwrap_or(1);
    let canfd_nominal_bps = project["design"]["protocol"]["bitrate"]
        .as_u64()
        .filter(|b| matches!(*b, 500_000 | 1_000_000))
        .unwrap_or(1_000_000);
    let canfd_data_bps = project["design"]["protocol"]["dataBitrate"]
        .as_u64()
        .filter(|b| matches!(*b, 1_000_000 | 2_000_000 | 4_000_000 | 5_000_000))
        .unwrap_or(4_000_000);
    let default_elf = match platform.map(|p| p.backend) {
        Some(crate::platforms::Backend::Hpm5e) => "build/rv32.elf",
        Some(crate::platforms::Backend::Stm32h7) => "build/cm7.elf",
        _ => "build/firmware.elf",
    };
    let elf_path = elf_relative.unwrap_or(default_elf);

    let cal_procs: Vec<&str> = project["instances"]["algo-calibration"]["parameters"]["procedures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();

    let foc = crate::generator::foc::configuration(project).ok();
    let sdo_entries = sdo::build_entries(project, &cal_procs, foc.as_ref());
    let act = crate::model::active_equipment(project, "actuators");
    let rad_s_to_rpm = 60.0 / std::f64::consts::TAU;
    let reducer_ratio = act
        .pointer("/reducer/ratio")
        .and_then(Value::as_f64)
        .filter(|r| *r > 0.0)
        .unwrap_or(1.0);
    let rated_motor_rpm = act
        .pointer("/motor/ratedVelocityRpm")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| {
            act.pointer("/motor/maxVelocityRpm")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v * 0.5)
        })
        .unwrap_or(1000.0);
    let rated_output_vel_rad_s =
        ((rated_motor_rpm / reducer_ratio) * (std::f64::consts::TAU / 60.0)).clamp(0.5, 500.0);
    let drv_eq = crate::model::active_equipment(project, "drivers");
    let rated_current_a = act
        .pointer("/motor/ratedCurrentA")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| {
            drv_eq["ratedCurrentA"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
        })
        .or_else(|| {
            act.pointer("/motor/maxCurrentA")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v * 0.5)
        })
        .unwrap_or(10.0)
        .clamp(0.5, 500.0);
    let rated_torque_nm = act
        .pointer("/motor/ratedTorqueNm")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| {
            act.pointer("/reducer/maxOutputTorqueNm")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v * 0.5)
        })
        .unwrap_or(15.0)
        .clamp(0.5, 5000.0);
    let mode_span_for_unit = |u: &str| -> f64 {
        let raw = match u {
            "rad/s" => rated_output_vel_rad_s,
            "A" => rated_current_a,
            "N·m" | "Nm" => rated_torque_nm,
            "rad" => std::f64::consts::TAU,
            "%" => 100.0,
            _ => 10.0,
        };
        (raw * 1000.0).round() / 1000.0
    };

    let configured_modes = project
        .pointer("/instances/app-state/parameters/cia402Modes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let torque_calibrated = crate::actuator::torque_calibrated(project);
    let effort_unit = if torque_calibrated { "N·m" } else { "A" };
    let effort_label = if torque_calibrated {
        "前馈力矩"
    } else {
        "前馈电流"
    };
    let max_output_vel_rad_s = foc
        .as_ref()
        .and_then(|f| {
            f["config"]["velocity"]["velocity_limit_rad_s"]
                .as_f64()
                .or_else(|| f["config"]["open_loop"]["velocity_limit_rad_s"].as_f64())
        })
        .or_else(|| crate::model::max_output_velocity_rad_s(project).ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| f64::from(v as f32));
    let board_peak_current_a = drv_eq["maxCurrentA"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(30.0)
        .clamp(0.1, 500.0);
    let current_limit_a = foc
        .as_ref()
        .and_then(|f| f["config"]["current"]["current_limit_a"].as_f64())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or_else(|| {
            act.pointer("/motor/maxCurrentA")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .map_or(board_peak_current_a, |m| m.min(board_peak_current_a))
        });
    let current_limit_f32 = current_limit_a as f32;
    let torque_cal_points: Vec<(f32, f32)> = if torque_calibrated {
        let cal = foc.as_ref().map(|f| &f["config"]["torque_calibration"]);
        let count = cal.and_then(|c| c["count"].as_u64()).unwrap_or(0) as usize;
        match cal.and_then(|c| Some((c["current_a"].as_array()?, c["torque_nm"].as_array()?))) {
            Some((xs, ys)) => (0..count.min(xs.len()).min(ys.len()))
                .filter_map(|i| Some((xs[i].as_f64()? as f32, ys[i].as_f64()? as f32)))
                .collect(),
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let effort_bounds = if torque_calibrated {
        if !torque_cal_points.is_empty() {
            rt_shared::model::project::torque_effort_limits(&torque_cal_points, current_limit_f32)
                .map(|(lo, hi)| (f64::from(lo), f64::from(hi)))
        } else {
            act.pointer("/reducer/maxOutputTorqueNm")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| {
                    let lim = f64::from(v as f32);
                    (-lim, lim)
                })
        }
    } else {
        let lim = f64::from(current_limit_f32);
        (lim.is_finite() && lim > 0.0).then_some((-lim, lim))
    };
    let mode_bounds_for_unit = |u: &str| -> Option<(f64, f64)> {
        match u {
            "rad/s" => max_output_vel_rad_s.map(|v| (-v, v)),
            "A" => {
                let lim = f64::from(current_limit_f32);
                (lim.is_finite() && lim > 0.0).then_some((-lim, lim))
            }
            "N·m" | "Nm" => effort_bounds,
            "%" => Some((0.0, 100.0)),
            _ => None,
        }
    };
    let modes = modes::Catalog::read(
        &configured_modes,
        effort_unit,
        mode_span_for_unit,
        mode_bounds_for_unit,
    );
    let mode_options = &modes.options;
    let mode_enum_map = &modes.labels;
    let foc_default_mode = foc
        .as_ref()
        .and_then(|f| f["config"]["default_mode"].as_i64())
        .unwrap_or(0);
    let supports_mode = |code: i64| {
        mode_options
            .iter()
            .any(|o| o["value"].as_i64() == Some(code))
    };
    let default_mode_code = if foc_default_mode != 0 && supports_mode(foc_default_mode) {
        foc_default_mode
    } else if supports_mode(-124) {
        -124
    } else if supports_mode(9) {
        9
    } else {
        mode_options
            .first()
            .and_then(|o| o["value"].as_i64())
            .unwrap_or(9)
    };
    let default_target_value = if default_mode_code == -124 {
        100.0
    } else {
        0.0
    };

    let txpdo = vec![
        json!({
            "id": "output_position_rad", "name": "output_position_rad", "label": "输出轴位置",
            "group": "输出轴", "type": "f32", "unit": "rad", "writable": false,
            "binding": { "mailboxOffset": 148, "index": "0x6064:0x00" }
        }),
        json!({
            "id": "output_velocity_rad_s", "name": "output_velocity_rad_s", "label": "输出轴速度",
            "group": "输出轴", "type": "f32", "unit": "rad/s", "writable": false,
            "binding": { "mailboxOffset": 152, "index": "0x606C:0x00" }
        }),
        json!({
            "id": "load_torque_nm", "name": "load_torque_nm", "label": "负载力矩",
            "group": "输出轴", "type": "f32", "unit": "N·m", "writable": false,
            "binding": { "mailboxOffset": 164, "index": "0x6077:0x00" }
        }),
        json!({
            "id": "em_torque_nm", "name": "em_torque_nm", "label": "电磁力矩",
            "group": "输出轴", "type": "f32", "unit": "N·m", "writable": false,
            "binding": { "mailboxOffset": 160, "index": "0x2602:0x01" }
        }),
        json!({
            "id": "motor_position_rad", "name": "motor_position_rad", "label": "电机轴位置",
            "group": "电机轴", "type": "f32", "unit": "rad", "writable": false,
            "binding": { "mailboxOffset": 140, "index": "0x2600:0x01" }
        }),
        json!({
            "id": "motor_velocity_rpm", "name": "motor_velocity_rpm", "label": "电机轴速度",
            "group": "电机轴", "type": "f32", "unit": "rpm", "scale": rad_s_to_rpm, "writable": false,
            "binding": { "mailboxOffset": 144, "index": "0x2600:0x02" }
        }),
        json!({
            "id": "electrical_angle_rad", "name": "electrical_angle_rad", "label": "电角度",
            "group": "电机轴", "type": "f32", "unit": "rad", "writable": false,
            "binding": { "index": "0x2601:0x01" }
        }),
        json!({
            "id": "id_a", "name": "id_a", "label": "d 轴电流",
            "group": "电流电压", "type": "f32", "unit": "A", "writable": false,
            "binding": { "mailboxOffset": 220, "index": "0x2601:0x02" }
        }),
        json!({
            "id": "iq_a", "name": "iq_a", "label": "q 轴电流",
            "group": "电流电压", "type": "f32", "unit": "A", "writable": false,
            "binding": { "mailboxOffset": 156, "index": "0x2601:0x03" }
        }),
        json!({
            "id": "bus_voltage_v", "name": "bus_voltage_v", "label": "母线电压",
            "group": "电流电压", "type": "f32", "unit": "V", "writable": false,
            "binding": { "mailboxOffset": 168, "index": "0x6079:0x00" }
        }),
        json!({
            "id": "input_power_w", "name": "input_power_w", "label": "输入功率",
            "group": "功率", "type": "f32", "unit": "W", "writable": false,
            "binding": { "index": "0x2602:0x02" }
        }),
        json!({
            "id": "output_power_w", "name": "output_power_w", "label": "输出功率",
            "group": "功率", "type": "f32", "unit": "W", "writable": false,
            "binding": { "index": "0x2602:0x03" }
        }),
        json!({
            "id": "loss_power_w", "name": "loss_power_w", "label": "损耗功率",
            "group": "功率", "type": "f32", "unit": "W", "writable": false,
            "binding": { "index": "0x2602:0x04" }
        }),
        json!({
            "id": "inverter_temp_c", "name": "inverter_temp_c", "label": "驱动板温度",
            "group": "温度", "type": "f32", "unit": "°C", "writable": false,
            "binding": { "mailboxOffset": 172, "index": "0x2603:0x02" }
        }),
        json!({
            "id": "motor_temp_c", "name": "motor_temp_c", "label": "电机温度",
            "group": "温度", "type": "f32", "unit": "°C", "writable": false,
            "binding": { "mailboxOffset": 176, "index": "0x2603:0x01" }
        }),
        json!({
            "id": "feedback_mode", "name": "feedback_mode", "label": "控制模式",
            "group": "状态", "type": "i8", "unit": "", "writable": false,
            "options": mode_enum_map,
            "binding": { "mailboxOffset": 126, "index": "0x6061:0x00" }
        }),
        json!({
            "id": "statusword", "name": "statusword", "label": "状态字",
            "group": "状态", "type": "u16", "unit": "", "format": "hex", "writable": false,
            "binding": { "mailboxOffset": 124, "index": "0x6041:0x00" }
        }),
        json!({
            "id": "error_code", "name": "error_code", "label": "故障码",
            "group": "状态", "type": "u16", "unit": "", "format": "hex", "writable": false,
            "binding": { "mailboxOffset": 190, "index": "0x603F:0x00" }
        }),
        json!({
            "id": "fault_bits", "name": "fault_bits", "label": "故障字 · 执行器",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "mailboxOffset": 128, "index": "0x2604:0x04" }
        }),
        json!({
            "id": "fault_bits_1", "name": "fault_bits_1", "label": "故障字 · 驱动板",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "index": "0x2604:0x05" }
        }),
        json!({
            "id": "fault_bits_2", "name": "fault_bits_2", "label": "故障字 · 软件",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "index": "0x2604:0x06" }
        }),
        json!({
            "id": "fault_bits_3", "name": "fault_bits_3", "label": "故障字 · 校准 · 编码器",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "index": "0x2604:0x07" }
        }),
        json!({
            "id": "fault_bits_4", "name": "fault_bits_4", "label": "故障字 · 校准 · 力矩传感器",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "index": "0x2604:0x08" }
        }),
        json!({
            "id": "fault_bits_5", "name": "fault_bits_5", "label": "故障字 · 校准 · 摩擦与齿槽",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "index": "0x2604:0x09" }
        }),
        json!({
            "id": "calibration_progress", "name": "calibration_progress", "label": "校准进度",
            "group": "状态", "type": "u32", "unit": "%", "scale": 0.1, "writable": false, "hidden": true,
            "binding": { "mailboxOffset": 180, "bitMask": 65535, "index": "0x2604:0x01" }
        }),
        json!({
            "id": "pending_calibration_confirm", "name": "pending_calibration_confirm", "label": "校准阶段",
            "group": "状态", "type": "u32", "unit": "", "writable": false, "hidden": true,
            "binding": { "mailboxOffset": 180, "bitShift": 16, "bitMask": 255, "index": "0x2604:0x02" }
        }),
        json!({
            "id": "completed_calibrations", "name": "completed_calibrations", "label": "已校准掩码",
            "group": "状态", "type": "f32", "unit": "", "writable": false, "hidden": true,
            "binding": { "mailboxOffset": 216, "index": "0x2604:0x03" }
        }),
    ];

    let rxpdo = vec![
        json!({
            "id": "rx_output_position_rad", "name": "rx_output_position_rad", "label": "输出轴目标位置",
            "group": "输出轴", "type": "f32", "unit": "rad", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x607A:0x00" }
        }),
        json!({
            "id": "rx_output_velocity_rad_s", "name": "rx_output_velocity_rad_s", "label": "输出轴目标速度",
            "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 240, "index": "0x60FF:0x00" }
        }),
        json!({
            "id": "rx_torque_nm", "name": "rx_torque_nm", "label": "输出轴目标力矩",
            "group": "输出轴", "type": "f32", "unit": "N·m", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 244, "index": "0x6071:0x00" }
        }),
        json!({
            "id": "rx_motor_position_rad", "name": "rx_motor_position_rad", "label": "电机轴目标位置",
            "group": "电机轴", "type": "f32", "unit": "rad", "scale": reducer_ratio, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x2710:0x01" }
        }),
        json!({
            "id": "rx_motor_velocity_rpm", "name": "rx_motor_velocity_rpm", "label": "电机轴目标速度",
            "group": "电机轴", "type": "f32", "unit": "rpm", "scale": reducer_ratio * rad_s_to_rpm, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 240, "index": "0x2710:0x02" }
        }),
        json!({
            "id": "rx_id_a", "name": "rx_id_a", "label": "d 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 52, "index": "0x2710:0x03" }
        }),
        json!({
            "id": "rx_iq_a", "name": "rx_iq_a", "label": "q 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 244, "index": "0x2710:0x04" }
        }),
        json!({
            "id": "rx_mode", "name": "rx_mode", "label": "控制模式",
            "group": "状态", "type": "i8", "unit": "", "defaultValue": default_mode_code, "writable": false,
            "options": mode_enum_map,
            "binding": { "mailboxOffset": 250, "index": "0x6060:0x00" }
        }),
        json!({
            "id": "rx_controlword", "name": "rx_controlword", "label": "控制字",
            "group": "状态", "type": "u16", "unit": "", "format": "hex", "defaultValue": 6, "writable": false,
            "binding": { "mailboxOffset": 248, "index": "0x6040:0x00" }
        }),
        json!({
            "id": "rx_torque_kt", "name": "rx_torque_kt", "label": "力矩环 Kt",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210B:0x00" }
        }),
        json!({
            "id": "rx_torque_ks", "name": "rx_torque_ks", "label": "力矩环 Ks",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210C:0x00" }
        }),
        json!({
            "id": "rx_torque_kv", "name": "rx_torque_kv", "label": "力矩环 Kv",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210D:0x00" }
        }),
        json!({
            "id": "rx_torque_limit", "name": "rx_torque_limit", "label": "力矩限幅",
            "group": "调参", "type": "f32", "unit": "N·m", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210F:0x00" }
        }),
        json!({
            "id": "rx_pd_kp", "name": "rx_pd_kp", "label": "PD 环 Kp",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2106:0x00" }
        }),
        json!({
            "id": "rx_pd_kd", "name": "rx_pd_kd", "label": "PD 环 Kd",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2107:0x00" }
        }),
        json!({
            "id": "rx_velocity_kp", "name": "rx_velocity_kp", "label": "速度环 Kp",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2108:0x00" }
        }),
        json!({
            "id": "rx_velocity_ki", "name": "rx_velocity_ki", "label": "速度环 Ki",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2109:0x00" }
        }),
        json!({
            "id": "rx_position_kp", "name": "rx_position_kp", "label": "位置环 Kp",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210A:0x00" }
        }),
        json!({ "id": "controlword", "name": "controlword", "label": "控制字", "group": "状态", "type": "u16", "defaultValue": 6, "writable": true, "hidden": true, "binding": { "mailboxOffset": 32, "index": "0x6040:0x00" } }),
        json!({ "id": "mode", "name": "mode", "label": "控制模式", "group": "状态", "type": "i8", "defaultValue": default_mode_code, "writable": true, "hidden": true, "binding": { "mailboxOffset": 34, "index": "0x6060:0x00" } }),
        json!({ "id": "target", "name": "target", "label": "目标值", "group": "输出轴", "type": "f32", "defaultValue": default_target_value, "writable": true, "hidden": true, "binding": { "mailboxOffset": 44, "index": "0x2700:0x01" } }),
        json!({ "id": "velocity_ff", "name": "velocity_ff", "label": "前馈速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 44, "index": "0x60B1:0x00" } }),
        json!({ "id": "torque_ff", "name": "torque_ff", "label": effort_label, "group": if torque_calibrated {"力矩"} else {"电流"}, "type": "f32", "unit": effort_unit, "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 48, "index": "0x60B2:0x00" } }),
        json!({ "id": "cal_command", "name": "cal_command", "label": "校准控制字", "group": "状态", "type": "u8", "defaultValue": 0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 35, "index": "0x2701:0x01" } }),
        json!({ "id": "cal_confirm", "name": "cal_confirm", "label": "校准确认字", "group": "状态", "type": "u8", "defaultValue": 0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 35, "index": "0x2701:0x02" } }),
        json!({ "id": "torque_kt", "name": "torque_kt", "label": "力矩环 Kt", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 76, "index": "0x210B:0x00" } }),
        json!({ "id": "torque_ks", "name": "torque_ks", "label": "力矩环 Ks", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 80, "index": "0x210C:0x00" } }),
        json!({ "id": "torque_kv", "name": "torque_kv", "label": "力矩环 Kv", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 84, "index": "0x210D:0x00" } }),
        json!({ "id": "torque_limit", "name": "torque_limit", "label": "力矩限幅", "group": "调参", "type": "f32", "unit": "N·m", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 92, "index": "0x210F:0x00" } }),
        json!({ "id": "pd_kp", "name": "pd_kp", "label": "PD 环 Kp", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 56, "index": "0x2106:0x00" } }),
        json!({ "id": "pd_kd", "name": "pd_kd", "label": "PD 环 Kd", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 60, "index": "0x2107:0x00" } }),
        json!({ "id": "velocity_kp", "name": "velocity_kp", "label": "速度环 Kp", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 64, "index": "0x2108:0x00" } }),
        json!({ "id": "velocity_ki", "name": "velocity_ki", "label": "速度环 Ki", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 68, "index": "0x2109:0x00" } }),
        json!({ "id": "position_kp", "name": "position_kp", "label": "位置环 Kp", "group": "调参", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 72, "index": "0x210A:0x00" } }),
    ];

    let host_commands = vec![
        json!({
            "id": "cmd_output_position_rad", "name": "cmd_output_position_rad", "label": "输出轴目标位置",
            "group": "输出轴", "type": "f32", "unit": "rad", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x607A:0x00" }
        }),
        json!({
            "id": "cmd_output_velocity_rad_s", "name": "cmd_output_velocity_rad_s", "label": "输出轴目标速度",
            "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 44, "index": "0x60FF:0x00" }
        }),
        json!({
            "id": "cmd_torque_nm", "name": "cmd_torque_nm", "label": "输出轴目标力矩",
            "group": "输出轴", "type": "f32", "unit": "N·m", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 48, "index": "0x6071:0x00" }
        }),
        json!({
            "id": "cmd_motor_position_rad", "name": "cmd_motor_position_rad", "label": "电机轴目标位置",
            "group": "电机轴", "type": "f32", "unit": "rad", "scale": reducer_ratio, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x2720:0x01" }
        }),
        json!({
            "id": "cmd_motor_velocity_rpm", "name": "cmd_motor_velocity_rpm", "label": "电机轴目标速度",
            "group": "电机轴", "type": "f32", "unit": "rpm", "scale": reducer_ratio * rad_s_to_rpm, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 44, "index": "0x2720:0x02" }
        }),
        json!({
            "id": "cmd_id_a", "name": "cmd_id_a", "label": "d 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 52, "index": "0x2720:0x03" }
        }),
        json!({
            "id": "cmd_iq_a", "name": "cmd_iq_a", "label": "q 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 48, "index": "0x2720:0x04" }
        }),
        json!({
            "id": "cmd_mode", "name": "cmd_mode", "label": "控制模式",
            "group": "状态", "type": "i8", "unit": "", "defaultValue": default_mode_code, "writable": false,
            "options": mode_enum_map,
            "binding": { "mailboxOffset": 34, "index": "0x6060:0x00" }
        }),
        json!({
            "id": "cmd_controlword", "name": "cmd_controlword", "label": "控制字",
            "group": "状态", "type": "u16", "unit": "", "format": "hex", "defaultValue": 6, "writable": false,
            "binding": { "mailboxOffset": 32, "index": "0x6040:0x00" }
        }),
        json!({
            "id": "torque_kt", "name": "torque_kt", "label": "力矩环 Kt",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210B:0x00" }
        }),
        json!({
            "id": "torque_ks", "name": "torque_ks", "label": "力矩环 Ks",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210C:0x00" }
        }),
        json!({
            "id": "torque_kv", "name": "torque_kv", "label": "力矩环 Kv",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210D:0x00" }
        }),
        json!({
            "id": "torque_limit", "name": "torque_limit", "label": "力矩限幅",
            "group": "调参", "type": "f32", "unit": "N·m", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210F:0x00" }
        }),
        json!({
            "id": "pd_kp", "name": "pd_kp", "label": "PD 环 Kp",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2106:0x00" }
        }),
        json!({
            "id": "pd_kd", "name": "pd_kd", "label": "PD 环 Kd",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2107:0x00" }
        }),
        json!({
            "id": "velocity_kp", "name": "velocity_kp", "label": "速度环 Kp",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2108:0x00" }
        }),
        json!({
            "id": "velocity_ki", "name": "velocity_ki", "label": "速度环 Ki",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x2109:0x00" }
        }),
        json!({
            "id": "position_kp", "name": "position_kp", "label": "位置环 Kp",
            "group": "调参", "type": "f32", "unit": "", "defaultValue": 0.0, "writable": false,
            "binding": { "index": "0x210A:0x00" }
        }),
    ];

    let (effort_min_panel, effort_max_panel) =
        effort_bounds.unwrap_or((-current_limit_a, current_limit_a));

    let panels = vec![
        json!({
            "id": "drive-control",
            "title": "运行控制",
            "collapsible": false,
            "widgets": [
                {
                    "id": "ctrl.mode",
                    "kind": "select",
                    "label": "控制模式",
                    "bind": "rxpdo.mode",
                    "searchable": true,
                    "options": mode_options
                },
                {
                    "id": "ctrl.target",
                    "kind": "slider",
                    "label": "目标值",
                    "bind": "rxpdo.target",
                    "min": effort_min_panel,
                    "max": effort_max_panel,
                    "step": 0.05
                },
                {
                    "id": "ctrl.torque_ff",
                    "kind": "slider",
                    "label": format!("{effort_label} ({effort_unit})"),
                    "unit": effort_unit,
                    "bind": "rxpdo.torque_ff",
                    "min": effort_min_panel,
                    "max": effort_max_panel,
                    "step": 0.02
                },
                {
                    "id": "ctrl.enable",
                    "kind": "button",
                    "label": "解锁并使能电机",
                    "tone": "primary",
                    "command": { "write": { "rxpdo.controlword": 15 } }
                },
                {
                    "id": "ctrl.disable",
                    "kind": "button",
                    "label": "停止电机输出",
                    "tone": "danger",
                    "command": { "write": { "rxpdo.controlword": 6 } }
                },
                {
                    "id": "ctrl.fault_reset",
                    "kind": "button",
                    "label": "清除故障",
                    "tone": "outline",
                    "command": { "write": { "rxpdo.controlword": 128 } }
                }
            ]
        }),
        json!({
            "id": "signal-generator",
            "title": "激励信号源",
            "collapsible": true,
            "widgets": [
                {
                    "id": "wave.shape",
                    "kind": "select",
                    "label": "波形类型",
                    "bind": "excitation.shape",
                    "options": [
                        {"value": "none", "label": "关闭", "note": "手动给定"},
                        {"value": "sine", "label": "正弦波", "note": "Sine"},
                        {"value": "square", "label": "方波", "note": "Square"},
                        {"value": "triangle", "label": "三角波", "note": "Triangle / 锯齿"}
                    ]
                },
                {
                    "id": "wave.amplitude",
                    "kind": "number_input",
                    "label": "幅值",
                    "bind": "excitation.amplitude",
                    "min": 0.0,
                    "max": effort_max_panel,
                    "defaultValue": 2.0
                },
                {
                    "id": "wave.frequency_hz",
                    "kind": "number_input",
                    "label": "频率 (Hz)",
                    "bind": "excitation.frequency_hz",
                    "min": 0.05,
                    "max": 200.0,
                    "defaultValue": 1.0
                }
            ]
        }),
    ];

    let workflows = workflows::build(project, &cal_procs, foc.as_ref());
    let diagnostics = build_diagnostics_descriptor(project, &parameters);
    let protected_regions: Vec<_> = crate::deployment::protected_flash_ranges(project)
        .into_iter()
        .map(|(start, end, _)| format!("0x{start:08X}:0x{end:08X}"))
        .collect();

    let supports_storage =
        crate::platforms::for_project(project).is_none_or(|p| p.supports("sdoStorage"));
    let firmware_image = format!("build/{}", rt_shared::project::SLAVE_HEX_FILE);
    let mut profile = json!({
        "schema": SCHEMA_RTLINK_V1,
        "schemaVersion": 1,
        "projectFingerprint": crate::model::configuration_fingerprint(project),
        "name": name,
        "description": format!("{name} ({mcu}) 自动生成的通用设备运行描述包"),
        "companionScope": format!("{safe_name}.rtscope.json"),
        "firmwareImage": firmware_image,
        "capabilities": {
            "canPdoRead": true,
            "canPdoWrite": true,
            "canSdoRead": true,
            "canSdoWrite": true,
            "canSdoSave": supports_storage,
            "canSdoRestore": supports_storage,
            "canUpdateTransfer": true,
            "isExternal": false
        },
        "connection": {
            "transport": "debugger",
            "supportsEthercat": ethercat_enabled,
            "supportsCanfd": canfd_enabled,
            "device": device,
            "interface": interface,
            "speedKhz": 4000,
            "elf": elf_path,
            "flashAddress": image_addr,
            "bootVectorAddress": crate::deployment::external::boot_vector(project).map(|v| format!("0x{v:08X}")),
            "protectedRegions": protected_regions,
            "mailboxAddress": mailbox,
            "sdoMailboxAddress": parameters,
            "identityAddress": identity_addr,
            "uidAddress": uid_addr,
            "uidBytes": uid_bytes,
            "mailbox": {
                "protocol": "seqlock-v1",
                "size": 256,
                "magic": "0x4A4C4E4B",
                "session": "0x52544C4B",
                "leaseUs": 500000,
                "commandTimeoutUs": crate::firmware_policy::command_timeout_us(project).ok(),
                "enableSequence": [6, 7, 15],
                "targetRouting": modes.routing(40)
            },
            "canfd": {
                "protocol": "generic-canfd-pdo-v1",
                "nodeId": canfd_node_id,
                "nominalBitrate": canfd_nominal_bps,
                "dataBitrate": canfd_data_bps,
                "termination": false,
                "txPdoCobBase": 0x180,
                "auxFaultCobBase": 0x1A0,
                "rxPdoCobBase": 0x200,
                "streamCfgCobBase": 0x2A0,
                "sdoReqCobBase": 0x600,
                "sdoRespCobBase": 0x580,
                "enableSequence": [6, 7, 15],
                "targetRouting": modes.routing(8),
                "rxPdo": {
                    "size": 64,
                    "sequenceOffset": 0,
                    "entries": [
                        { "id": "rxpdo.controlword", "offset": 4, "type": "u16" },
                        { "id": "rxpdo.mode", "offset": 6, "type": "i8" },
                        { "id": "rxpdo.cal_command", "offset": 7, "type": "u8" },
                        { "id": "rxpdo.target", "offset": 12, "type": "f32" },
                        { "id": "rxpdo.velocity_ff", "offset": 12, "type": "f32" },
                        { "id": "rxpdo.torque_ff", "offset": 16, "type": "f32" },
                        { "id": "rxpdo.pd_kp", "offset": 24, "type": "f32" },
                        { "id": "rxpdo.pd_kd", "offset": 28, "type": "f32" }
                    ]
                },
                "txPdo": {
                    "size": 64,
                    "timestampOffset": 8,
                    "timestampScaleSec": 0.000001,
                    "entries": [
                        { "id": "statusword", "offset": 0, "type": "u16" },
                        { "id": "feedback_mode", "offset": 2, "type": "i8" },
                        { "id": "valid_flags", "offset": 3, "type": "u8" },
                        { "id": "fault_bits", "offset": 4, "type": "u32" },
                        { "id": "sample_us", "offset": 8, "type": "u32" },
                        { "id": "motor_position_rad", "offset": 12, "type": "f32" },
                        { "id": "motor_velocity_rpm", "offset": 16, "type": "f32", "scale": rad_s_to_rpm },
                        { "id": "output_position_rad", "offset": 20, "type": "f32" },
                        { "id": "output_velocity_rad_s", "offset": 24, "type": "f32" },
                        { "id": "iq_a", "offset": 28, "type": "f32" },
                        { "id": "em_torque_nm", "offset": 32, "type": "f32" },
                        { "id": "load_torque_nm", "offset": 36, "type": "f32" },
                        { "id": "bus_voltage_v", "offset": 40, "type": "f32" },
                        { "id": "inverter_temp_c", "offset": 44, "type": "i16", "scale": 0.01 },
                        { "id": "motor_temp_c", "offset": 46, "type": "i16", "scale": 0.01 },
                        { "id": "id_a", "offset": 48, "type": "f32" },
                        { "id": "calibration_progress", "offset": 52, "type": "u16", "scale": 0.1 },
                        { "id": "pending_calibration_confirm", "offset": 54, "type": "u8" },
                        { "id": "rx_output_position_rad", "offset": 56, "type": "f32" },
                        { "id": "rx_output_velocity_rad_s", "offset": 56, "type": "f32" },
                        { "id": "rx_motor_position_rad", "offset": 56, "type": "f32", "scale": reducer_ratio },
                        { "id": "rx_motor_velocity_rpm", "offset": 56, "type": "f32", "scale": reducer_ratio * rad_s_to_rpm },
                        { "id": "rx_torque_nm", "offset": 56, "type": "f32" },
                        { "id": "rx_iq_a", "offset": 56, "type": "f32" },
                        { "id": "rx_controlword", "offset": 60, "type": "u16" },
                        { "id": "rx_mode", "offset": 62, "type": "i8" },
                        { "id": "completed_calibrations", "offset": 63, "type": "u8" }
                    ]
                }
            }
        },
    });
    profile["diagnostics"] = diagnostics;
    profile["sdo"] = Value::Array(sdo_entries);
    let mut pdo = json!({"defaultHz": 1000.0, "mode": "hss"});
    pdo["torqueCalibration"] = Value::Array(
        torque_cal_points
            .iter()
            .map(|&(curr, trq)| json!([curr, trq]))
            .collect(),
    );
    pdo["txpdo"] = Value::Array(txpdo);
    pdo["rxpdo"] = Value::Array(rxpdo);
    pdo["hostCommands"] = Value::Array(host_commands);
    profile["pdo"] = pdo;
    profile["panels"] = Value::Array(panels);
    profile["workflows"] = Value::Array(workflows);
    profile["custom"] = json!({
        "sdo": [], "txpdo": [], "rxpdo": [], "panels": [], "workflows": []
    });
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_pdo_and_host_commands_follow_inner_to_outer_loop_order() {
        let raw: Value = serde_json::from_str(include_str!(
            "../../../../../projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"
        ))
        .unwrap();
        let view = crate::build_view(&crate::project_schema::expand_project(&raw));
        let link = build_rtlink_profile(&view, None);
        let expected_labels = [
            "力矩环 Kt",
            "力矩环 Ks",
            "力矩环 Kv",
            "力矩限幅",
            "PD 环 Kp",
            "PD 环 Kd",
            "速度环 Kp",
            "速度环 Ki",
            "位置环 Kp",
        ];
        let rx_visible: Vec<&str> = link["pdo"]["rxpdo"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["group"] == "调参" && e["hidden"] != true)
            .map(|e| e["label"].as_str().unwrap())
            .collect();
        let rx_hidden: Vec<&str> = link["pdo"]["rxpdo"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["group"] == "调参" && e["hidden"] == true)
            .map(|e| e["label"].as_str().unwrap())
            .collect();
        let host_cmds: Vec<&str> = link["pdo"]["hostCommands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["group"] == "调参")
            .map(|e| e["label"].as_str().unwrap())
            .collect();
        assert_eq!(rx_visible, expected_labels);
        assert_eq!(rx_hidden, expected_labels);
        assert_eq!(host_cmds, expected_labels);
    }

    #[test]
    fn output_channels_keep_both_torques_together_without_rescaling() {
        let raw: Value = serde_json::from_str(include_str!(
            "../../../../../projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"
        ))
        .unwrap();
        let view = crate::build_view(&crate::project_schema::expand_project(&raw));
        let link = build_rtlink_profile(&view, None);
        let scope = crate::rtscope_profile::build_rtscope_profile(&view);
        for (channels, group) in [
            (&link["pdo"]["txpdo"], "输出轴"),
            (&scope["channels"], "TxPDO · 输出轴"),
        ] {
            let rows = channels.as_array().unwrap();
            let load = rows
                .iter()
                .position(|c| c["id"] == "load_torque_nm")
                .unwrap();
            let em = &rows[load + 1];
            assert_eq!(rows[load]["group"], group);
            assert_eq!(em["id"], "em_torque_nm");
            assert_eq!(em["group"], group);
            assert_eq!(em["unit"], "N·m");
            assert!(em["scale"].is_null());
            assert_eq!(rows.iter().filter(|c| c["id"] == "em_torque_nm").count(), 1);
            if group == "输出轴" {
                assert_eq!(em["binding"]["mailboxOffset"], 160);
                assert_eq!(em["binding"]["index"], "0x2602:0x01");
            }
        }
    }

    #[test]
    fn stm32_mailboxes_follow_the_active_communication_layout() {
        let raw: Value = serde_json::from_str(include_str!(
            "../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"
        ))
        .unwrap();
        let mut project = crate::project_schema::expand_project(&raw);
        let check = |project: &Value, host: &str, params: &str| {
            let profile = build_rtlink_profile(&crate::build_view(project), None);
            assert_eq!(profile["connection"]["mailboxAddress"], host);
            assert_eq!(profile["connection"]["sdoMailboxAddress"], params);
            assert_eq!(
                profile["connection"]["mailbox"]["commandTimeoutUs"],
                100_000
            );
            assert_eq!(profile["diagnostics"]["sdoMailboxAddress"], params);
            for (id, seconds) in [
                ("friction_id", 615.),
                ("harmonic_reducer_torque_ripple", 1815.),
                ("load_torque_zero", 615.),
            ] {
                let wf = profile["workflows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|wf| wf["id"] == id)
                    .unwrap();
                assert_eq!(wf["poll"]["timeoutSeconds"], seconds);
            }
        };
        check(&project, "0x2001FC00", "0x2001FD00");
        crate::deployment::apply_template(&mut project, "full-direct").unwrap();
        check(&project, "0x2001FC00", "0x2001FD00");
    }

    #[test]
    fn rxpdo_and_host_commands_expose_output_target_torque() {
        let raw: Value = serde_json::from_str(include_str!(
            "../../../../../projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"
        ))
        .unwrap();
        let view = crate::build_view(&crate::project_schema::expand_project(&raw));
        let link = build_rtlink_profile(&view, None);
        let scope = crate::rtscope_profile::build_rtscope_profile(&view);

        let rx_trq = link["pdo"]["rxpdo"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "rx_torque_nm")
            .expect("rxpdo must include rx_torque_nm");
        assert_eq!(rx_trq["label"], "输出轴目标力矩");
        assert_eq!(rx_trq["group"], "输出轴");
        assert_eq!(rx_trq["unit"], "N·m");
        assert!(rx_trq["hidden"] != true);

        let cmd_trq = link["pdo"]["hostCommands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "cmd_torque_nm")
            .expect("hostCommands must include cmd_torque_nm");
        assert_eq!(cmd_trq["label"], "输出轴目标力矩");
        assert_eq!(cmd_trq["group"], "输出轴");
        assert_eq!(cmd_trq["unit"], "N·m");
        assert!(cmd_trq["hidden"] != true);

        let channels = scope["channels"].as_array().unwrap();
        assert_eq!(
            channels
                .iter()
                .filter(|c| c["id"] == "rx_torque_nm")
                .count(),
            1
        );
        assert_eq!(
            channels
                .iter()
                .filter(|c| c["id"] == "cmd_torque_nm")
                .count(),
            1
        );
        assert!(
            channels
                .iter()
                .any(|c| c["id"] == "rx_torque_nm" && c["hidden"] != true)
        );
        assert!(
            channels
                .iter()
                .any(|c| c["id"] == "cmd_torque_nm" && c["hidden"] != true)
        );
    }

    #[test]
    fn txpdo_and_scope_expose_input_output_and_loss_power_channels() {
        let raw: Value = serde_json::from_str(include_str!(
            "../../../../../projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"
        ))
        .unwrap();
        let view = crate::build_view(&crate::project_schema::expand_project(&raw));
        let link = build_rtlink_profile(&view, None);
        let scope = crate::rtscope_profile::build_rtscope_profile(&view);
        let tx = link["pdo"]["txpdo"].as_array().unwrap();
        let channels = scope["channels"].as_array().unwrap();
        for (id, pdo_label, scope_label) in [
            ("input_power_w", "输入功率", "Tx 输入功率"),
            ("output_power_w", "输出功率", "Tx 输出功率"),
            ("loss_power_w", "损耗功率", "Tx 损耗功率"),
        ] {
            let entry = tx.iter().find(|e| e["id"] == id).unwrap();
            assert_eq!(entry["label"], pdo_label);
            assert_eq!(entry["group"], "功率");
            assert_eq!(entry["unit"], "W");
            assert!(entry["hidden"] != true);

            let ch = channels.iter().find(|c| c["id"] == id).unwrap();
            assert_eq!(ch["label"], scope_label);
            assert_eq!(ch["group"], "TxPDO · 功率");
            assert_eq!(ch["unit"], "W");
            assert_eq!(ch["axisGroup"], "power");
            assert_eq!(ch["dashed"], false);
        }
        let rx = link["pdo"]["rxpdo"].as_array().unwrap();
        let mode_entry = rx.iter().find(|e| e["id"] == "mode").unwrap();
        let target_entry = rx.iter().find(|e| e["id"] == "target").unwrap();
        assert_eq!(mode_entry["defaultValue"], -124);
        assert_eq!(target_entry["defaultValue"], 100.0);
    }
}
