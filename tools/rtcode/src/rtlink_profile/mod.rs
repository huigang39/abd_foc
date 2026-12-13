mod diagnostics;
mod preview;
pub(crate) use preview::runtime_preview;
mod sdo;
use diagnostics::*;
mod output;
pub use output::{
    notify_local_daemons, write_companion_profiles_and_notify, write_rtlink_profile,
    write_rtstudio_profile,
};

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

pub const SCHEMA_RTLINK_V3: &str = "rtlink-profile/v3";

pub fn build_rtlink_profile(project: &Value, elf_relative: Option<&str>) -> Value {
    let name = project["name"].as_str().unwrap_or("untitled");
    let safe_name = crate::rtscope_profile::safe_stem_name(name);
    let mcu = project["target"]["mcu"].as_str().unwrap_or("");
    let platform = crate::platforms::for_project(project);

    let (device, interface, mailbox, parameters, image_addr, identity_addr, uid_addr, uid_bytes) =
        if let Some(p) = platform {
            (
                p.debug.device.clone(),
                p.debug.interface.slug().to_owned(),
                format!("0x{:08X}", p.debug.mailbox),
                format!("0x{:08X}", p.debug.parameters),
                format!("0x{:08X}", p.debug.image_address),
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

    let ethercat_enabled = crate::communication::enabled(project, "ethercat");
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

    let cal_procs: Vec<&str> = project["instances"]["app-calibration"]["parameters"]["procedures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();

    let sdo_entries = sdo::build_entries(project, &cal_procs);
    let act = crate::model::active_equipment(project, "actuators");
    let rad_s_to_rpm = 60.0 / std::f64::consts::TAU;
    let reducer_ratio = act
        .pointer("/reducer/ratio")
        .and_then(Value::as_f64)
        .filter(|r| *r > 0.0)
        .unwrap_or(1.0);
    let rated_motor_rpm = act
        .pointer("/motor/ratedSpeedRpm")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| {
            act.pointer("/motor/maxSpeedRpm")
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
    let effort_label = if torque_calibrated { "前馈力矩" } else { "前馈电流" };
    let mode_catalog = [
        ("pp", 1, "PP", "轮廓位置", "rad"),
        ("pv", 3, "PV", "轮廓速度", "rad/s"),
        ("pt", 4, "PT", "轮廓力矩", effort_unit),
        ("hm", 6, "HM", "自动回零", ""),
        ("csp", 8, "CSP", "周期同步位置", "rad"),
        ("csv", 9, "CSV", "周期同步速度", "rad/s"),
        ("cst", 10, "CST", "周期同步力矩", effort_unit),
        ("pd", -128, "PD", "力位混合", "rad"),
        ("asc", -124, "ASC", "主动短路制动", ""),
    ];
    let mut mode_options = Vec::new();
    let mut mode_enum_map = serde_json::Map::new();
    for (slug, code, short, zh, unit) in mode_catalog {
        mode_enum_map.insert(code.to_string(), Value::String(short.to_owned()));
        if configured_modes.is_empty() || configured_modes.iter().any(|m| m.as_str() == Some(slug))
        {
            mode_options.push(json!({
                "value": code,
                "label": short,
                "note": zh,
                "unit": unit,
                "defaultSpan": mode_span_for_unit(unit)
            }));
        }
    }
    if mode_options.is_empty() {
        mode_options.push(json!({"value": 10, "label": "CST", "note": "周期同步力矩", "unit": effort_unit, "defaultSpan": mode_span_for_unit(effort_unit)}));
        mode_options.push(json!({"value": 9, "label": "CSV", "note": "周期同步速度", "unit": "rad/s", "defaultSpan": mode_span_for_unit("rad/s")}));
        mode_options.push(json!({"value": 8, "label": "CSP", "note": "周期同步位置", "unit": "rad", "defaultSpan": mode_span_for_unit("rad")}));
    }

    let txpdo = vec![
        json!({
            "id": "output_position_rad", "name": "output_position_rad", "label": "输出轴位置",
            "group": "输出轴", "type": "f32", "unit": "rad", "writable": false,
            "binding": { "mailboxOffset": 148, "index": "0x6064:0x00" }
        }),
        json!({
            "id": "output_speed_rad_s", "name": "output_velocity_rad_s", "label": "输出轴速度",
            "group": "输出轴", "type": "f32", "unit": "rad/s", "writable": false,
            "binding": { "mailboxOffset": 152, "index": "0x606C:0x00" }
        }),
        json!({
            "id": "load_torque_nm", "name": "load_torque_nm", "label": "负载力矩",
            "group": "输出轴", "type": "f32", "unit": "N·m", "writable": false,
            "binding": { "mailboxOffset": 164, "index": "0x6077:0x00" }
        }),
        json!({
            "id": "motor_position_rad", "name": "motor_position_rad", "label": "电机轴位置",
            "group": "电机轴", "type": "f32", "unit": "rad", "writable": false,
            "binding": { "mailboxOffset": 140, "index": "0x2600:0x01" }
        }),
        json!({
            "id": "motor_speed_rpm", "name": "motor_velocity_rpm", "label": "电机轴速度",
            "group": "电机轴", "type": "f32", "unit": "rpm", "scale": rad_s_to_rpm, "writable": false,
            "binding": { "mailboxOffset": 144, "index": "0x2600:0x02" }
        }),
        json!({
            "id": "electrical_angle_rad", "name": "electrical_angle_rad", "label": "电角度",
            "group": "电机轴", "type": "f32", "unit": "rad", "writable": false,
            "binding": { "index": "0x2601:0x01" }
        }),
        json!({
            "id": "em_torque_nm", "name": "em_torque_nm", "label": "电磁力矩",
            "group": "电机轴", "type": "f32", "unit": "N·m", "writable": false,
            "binding": { "mailboxOffset": 160, "index": "0x2602:0x01" }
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
            "id": "fault_bits", "name": "fault_bits", "label": "故障码",
            "group": "状态", "type": "u32", "unit": "", "format": "hex", "writable": false,
            "binding": { "mailboxOffset": 128, "index": "0x603F:0x00" }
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
            "id": "rx_output_speed_rad_s", "name": "rx_output_velocity_rad_s", "label": "输出轴目标速度",
            "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 240, "index": "0x60FF:0x00" }
        }),
        json!({
            "id": "rx_motor_position_rad", "name": "rx_motor_position_rad", "label": "电机轴目标位置",
            "group": "电机轴", "type": "f32", "unit": "rad", "scale": reducer_ratio, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x2710:0x01" }
        }),
        json!({
            "id": "rx_motor_speed_rpm", "name": "rx_motor_velocity_rpm", "label": "电机轴目标速度",
            "group": "电机轴", "type": "f32", "unit": "rpm", "scale": reducer_ratio * rad_s_to_rpm, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 240, "index": "0x2710:0x02" }
        }),
        json!({
            "id": "rx_iq_a", "name": "rx_iq_a", "label": "q 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 244, "index": "0x6071:0x00" }
        }),
        json!({
            "id": "rx_mode", "name": "rx_mode", "label": "控制模式",
            "group": "状态", "type": "i8", "unit": "", "defaultValue": 9, "writable": false,
            "options": mode_enum_map,
            "binding": { "mailboxOffset": 250, "index": "0x6060:0x00" }
        }),
        json!({
            "id": "rx_controlword", "name": "rx_controlword", "label": "控制字",
            "group": "状态", "type": "u16", "unit": "", "format": "hex", "defaultValue": 6, "writable": false,
            "binding": { "mailboxOffset": 248, "index": "0x6040:0x00" }
        }),
        json!({ "id": "controlword", "name": "controlword", "label": "控制字", "group": "状态", "type": "u16", "defaultValue": 6, "writable": true, "hidden": true, "binding": { "mailboxOffset": 32, "index": "0x6040:0x00" } }),
        json!({ "id": "mode", "name": "mode", "label": "控制模式", "group": "状态", "type": "i8", "defaultValue": 9, "writable": true, "hidden": true, "binding": { "mailboxOffset": 34, "index": "0x6060:0x00" } }),
        json!({ "id": "target", "name": "target", "label": "目标值", "group": "输出轴", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 44, "index": "0x2700:0x01" } }),
        json!({ "id": "velocity_ff", "name": "velocity_ff", "label": "前馈速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 44, "index": "0x60B1:0x00" } }),
        json!({ "id": "torque_ff", "name": "torque_ff", "label": effort_label, "group": if torque_calibrated {"力矩"} else {"电流"}, "type": "f32", "unit": effort_unit, "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 48, "index": "0x60B2:0x00" } }),
        json!({ "id": "cal_command", "name": "cal_command", "label": "校准控制字", "group": "状态", "type": "u8", "defaultValue": 0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 35, "index": "0x2701:0x01" } }),
        json!({ "id": "cal_confirm", "name": "cal_confirm", "label": "校准确认字", "group": "状态", "type": "u8", "defaultValue": 0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 35, "index": "0x2701:0x02" } }),
    ];

    let host_commands = vec![
        json!({
            "id": "cmd_output_position_rad", "name": "cmd_output_position_rad", "label": "输出轴目标位置",
            "group": "输出轴", "type": "f32", "unit": "rad", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x607A:0x00" }
        }),
        json!({
            "id": "cmd_output_speed_rad_s", "name": "cmd_output_velocity_rad_s", "label": "输出轴目标速度",
            "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 44, "index": "0x60FF:0x00" }
        }),
        json!({
            "id": "cmd_motor_position_rad", "name": "cmd_motor_position_rad", "label": "电机轴目标位置",
            "group": "电机轴", "type": "f32", "unit": "rad", "scale": reducer_ratio, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 40, "index": "0x2720:0x01" }
        }),
        json!({
            "id": "cmd_motor_speed_rpm", "name": "cmd_motor_velocity_rpm", "label": "电机轴目标速度",
            "group": "电机轴", "type": "f32", "unit": "rpm", "scale": reducer_ratio * rad_s_to_rpm, "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 44, "index": "0x2720:0x02" }
        }),
        json!({
            "id": "cmd_iq_a", "name": "cmd_iq_a", "label": "q 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 48, "index": "0x6071:0x00" }
        }),
        json!({
            "id": "cmd_mode", "name": "cmd_mode", "label": "控制模式",
            "group": "状态", "type": "i8", "unit": "", "defaultValue": 9, "writable": false,
            "options": mode_enum_map,
            "binding": { "mailboxOffset": 34, "index": "0x6060:0x00" }
        }),
        json!({
            "id": "cmd_controlword", "name": "cmd_controlword", "label": "控制字",
            "group": "状态", "type": "u16", "unit": "", "format": "hex", "defaultValue": 6, "writable": false,
            "binding": { "mailboxOffset": 32, "index": "0x6040:0x00" }
        }),
    ];

    let max_current = crate::model::active_equipment(project, "drivers")["maxCurrentA"]
        .as_f64()
        .unwrap_or(30.0)
        .clamp(1.0, 500.0);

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
                    "min": -max_current,
                    "max": max_current,
                    "step": 0.05
                },
                {
                    "id": "ctrl.torque_ff",
                    "kind": "slider",
                    "label": format!("{effort_label} ({effort_unit})"),
                    "unit": effort_unit,
                    "bind": "rxpdo.torque_ff",
                    "min": -max_current * 0.5,
                    "max": max_current * 0.5,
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
                        {"value": "sine", "label": "正弦波", "note": "Sine / 扫频"},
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
                    "max": max_current,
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

    let hw_drv_wf = &project["instances"]["hw-drivers"]["parameters"];
    let wf_has_enc = hw_drv_wf["encoderCapability"].as_str() == Some("present");
    let wf_has_tq = hw_drv_wf["torqueCapability"].as_str() == Some("present");
    let mut workflows = Vec::new();
    if wf_has_enc
        && (cal_procs.contains(&"nonlinear")
            || cal_procs.contains(&"motor_encoder_nonlinear")
            || cal_procs.contains(&"output_encoder_nonlinear"))
    {
        workflows.push(json!({
            "id": "encoder_joint",
            "title": "编码器标定",
            "subtitle": "匀速旋转自动拟合编码器安装偏心误差表（请确保轴端可自由旋转）",
            "actionLabel": "标定",
            "reActionLabel": "重新标定",
            "completedLabel": "已标定",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": 6,
            "variants": [
                {
                    "id": "all",
                    "label": "全部标定",
                    "completedMask": 6,
                    "timeoutSeconds": 375.0,
                    "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_command": 8 }
                },
                {
                    "id": "motor",
                    "label": "电机轴标定",
                    "completedMask": 2,
                    "timeoutSeconds": 195.0,
                    "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_command": 136 }
                },
                {
                    "id": "output",
                    "label": "输出轴标定",
                    "completedMask": 4,
                    "timeoutSeconds": 195.0,
                    "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_command": 24 }
                }
            ],
            "onStart": {
                "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_command": 8 },
                "openScopeTab": "live-encoder_joint"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 17,
                "timeoutSeconds": 375.0
            },
            "onDiscard": {
                "label": "中止",
                "writes": { "rxpdo.cal_command": 2 }
            }
        }));
    }
    if wf_has_enc && cal_procs.contains(&"electrical_zero") {
        workflows.push(json!({
            "id": "electrical_zero",
            "title": "电角度零位校准",
            "subtitle": "注入微弱定位电流自动对齐编码器电角度零点（电机会轻微摆动，请保持空载）",
            "actionLabel": "校准",
            "reActionLabel": "重新校准",
            "completedLabel": "已校准",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": 1,
            "onStart": {
                "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 1 },
                "openScopeTab": "live-electrical_zero"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 5,
                "timeoutSeconds": 120.0,
                "captureScatter": { "xChannel": "electrical_angle_rad", "yChannel": "motor_position_rad" },
                "previewScopeModel": "model-electrical_zero"
            },
            "onConfirm": {
                "label": "写入",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 130 },
                "commitScopeModel": "model-electrical_zero"
            },
            "onDiscard": {
                "label": "放弃",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 131 }
            }
        }));
    }
    if wf_has_enc && cal_procs.contains(&"friction") {
        workflows.push(json!({
            "id": "friction_id",
            "title": "摩擦辨识",
            "subtitle": "电机将在多组速度下空载运行，请确保输出轴悬空无遮挡",
            "actionLabel": "辨识",
            "reActionLabel": "重新辨识",
            "completedLabel": "已辨识",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": 16,
            "onStart": {
                "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 128 },
                "openScopeTab": "live-friction_id"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 94,
                "timeoutSeconds": 120.0,
                "captureScatter": { "xChannel": "output_speed_rad_s", "yChannel": "iq_a" },
                "previewScopeModel": "model-friction_id"
            },
            "onConfirm": {
                "label": "写入",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 130 },
                "commitScopeModel": "model-friction_id"
            },
            "onDiscard": {
                "label": "放弃",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 131 }
            }
        }));
    }
    if wf_has_tq && wf_has_enc && cal_procs.contains(&"torque_ripple") {
        workflows.push(json!({
            "id": "torque_ripple",
            "title": "负载力矩倍频辨识",
            "subtitle": "辨识齿槽与减速器周期性力矩脉动谐波，提升低速平顺度",
            "actionLabel": "辨识",
            "reActionLabel": "重新辨识",
            "completedLabel": "已辨识",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": 32,
            "onStart": {
                "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 129 },
                "openScopeTab": "live-torque_ripple"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 5,
                "timeoutSeconds": 120.0,
                "captureScatter": { "xChannel": "output_position_rad", "yChannel": "iq_a" },
                "previewScopeModel": "model-torque_ripple"
            },
            "onConfirm": {
                "label": "写入",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 130 },
                "commitScopeModel": "model-torque_ripple"
            },
            "onDiscard": {
                "label": "放弃",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 131 }
            }
        }));
    }
    if wf_has_tq {
        workflows.push(json!({
            "id": "load_torque_zero",
            "title": "力矩传感器标零",
            "subtitle": "在无外力状态下自动消除力矩传感器零点漂移（请勿触碰输出轴）",
            "actionLabel": "标零",
            "reActionLabel": "重新标零",
            "completedLabel": "已标零",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": 8,
            "onStart": {
                "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 32 },
                "openScopeTab": "live-load_torque_zero"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 5,
                "timeoutSeconds": 15.0,
                "captureScatter": null,
                "previewScopeModel": "model-load_torque_zero"
            },
            "onConfirm": {
                "label": "写入",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 130 },
                "commitScopeModel": "model-load_torque_zero"
            },
            "onDiscard": {
                "label": "放弃",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 131 }
            }
        }));
    }

    let diagnostics = build_diagnostics_descriptor(project, &parameters);

    json!({
        "schema": SCHEMA_RTLINK_V3,
        "name": name,
        "description": format!("{name} ({mcu}) 自动生成的通用设备运行描述包"),
        "companionScopeProfile": format!("{safe_name}.rtscope.json"),
        "connection": {
            "transport": "jlink",
            "supportsEthercat": ethercat_enabled,
            "supportsCanfd": canfd_enabled,
            "device": device,
            "interface": interface,
            "speedKhz": 4000,
            "elf": elf_path,
            "flashAddress": image_addr,
            "mailboxAddress": mailbox,
            "parametersAddress": parameters,
            "identityAddress": identity_addr,
            "uidAddress": uid_addr,
            "uidBytes": uid_bytes,
            "mailbox": {
                "protocol": "seqlock-v4",
                "size": 256,
                "magic": "0x4A4C4E4B",
                "session": "0x52544C4B",
                "leaseUs": 500000,
                "enableSequence": [6, 7, 15],
                "targetRouting": [
                    { "modes": [1, 8, -128], "offset": 40 },
                    { "modes": [3, 9, -126, -125], "offset": 44 },
                    { "modes": [4, 10], "offset": 48 }
                ]
            },
            "canfd": {
                "protocol": "generic-canfd-pdo-v1",
                "nodeId": canfd_node_id,
                "nominalBitrate": canfd_nominal_bps,
                "dataBitrate": canfd_data_bps,
                "termination": false,
                "txPdoCobBase": 0x180,
                "rxPdoCobBase": 0x200,
                "streamCfgCobBase": 0x2A0,
                "sdoReqCobBase": 0x600,
                "sdoRespCobBase": 0x580,
                "enableSequence": [6, 7, 15],
                "targetRouting": [
                    { "modes": [1, 8, -128], "offset": 8 },
                    { "modes": [3, 9, -126, -125], "offset": 12 },
                    { "modes": [4, 10], "offset": 16 }
                ],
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
                        { "id": "motor_speed_rpm", "offset": 16, "type": "f32", "scale": rad_s_to_rpm },
                        { "id": "output_position_rad", "offset": 20, "type": "f32" },
                        { "id": "output_speed_rad_s", "offset": 24, "type": "f32" },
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
                        { "id": "rx_output_speed_rad_s", "offset": 56, "type": "f32" },
                        { "id": "rx_motor_position_rad", "offset": 56, "type": "f32", "scale": reducer_ratio },
                        { "id": "rx_motor_speed_rpm", "offset": 56, "type": "f32", "scale": reducer_ratio * rad_s_to_rpm },
                        { "id": "rx_iq_a", "offset": 56, "type": "f32" },
                        { "id": "rx_controlword", "offset": 60, "type": "u16" },
                        { "id": "rx_mode", "offset": 62, "type": "i8" },
                        { "id": "completed_calibrations", "offset": 63, "type": "u8" }
                    ]
                }
            }
        },
        "diagnostics": diagnostics,
        "sdo": sdo_entries,
        "pdo": {
            "defaultHz": 1000.0,
            "mode": "hss",
            "txpdo": txpdo,
            "rxpdo": rxpdo,
            "hostCommands": host_commands
        },
        "panels": panels,
        "workflows": workflows,
        "custom": {
            "sdo": [],
            "txpdo": [],
            "rxpdo": [],
            "panels": [],
            "workflows": []
        }
    })
}
