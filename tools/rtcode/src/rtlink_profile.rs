use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Emit a declarative `rtlink-profile/v2` (`<project>.rtlink.json`) runtime descriptor
/// so `rtlink` and `rtscope` stay 100% universal without hardcoding FOC motor logic.
pub fn build_rtlink_profile(project: &Value, elf_relative: Option<&str>) -> Value {
    let name = project["name"].as_str().unwrap_or("untitled");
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
                "0x20000100".to_owned(),
                "0x08000000".to_owned(),
                "0x00000000".to_owned(),
                "0x00000000".to_owned(),
                12usize,
            )
        };

    let ethercat_enabled = crate::communication::enabled(project, "ethercat");
    let default_elf = match platform.map(|p| p.backend) {
        Some(crate::platforms::Backend::Hpm5e) => "rv32.elf",
        Some(crate::platforms::Backend::Stm32h7) => "cm7.elf",
        _ => "firmware.elf",
    };
    let elf_path = elf_relative.unwrap_or(default_elf);

    // Extract SDO parameter dictionary from schema modules & project instances
    let mut sdo_entries = Vec::new();
    let catalog = crate::configuration::catalog();
    if let Some(modules) = catalog["modules"].as_array() {
        for (mod_idx, module) in modules.iter().enumerate() {
            let mod_id = module["id"].as_str().unwrap_or("");
            let group_title = crate::configuration::label(&module["title"]);
            let inst_params = &project["instances"][mod_id]["parameters"];
            if let Some(params) = module["params"].as_array() {
                for (param_idx, param) in params.iter().enumerate() {
                    if param["hidden"] == true {
                        continue;
                    }
                    let key = param["key"].as_str().unwrap_or("");
                    if key.is_empty() {
                        continue;
                    }
                    let param_type = param["type"].as_str().unwrap_or("number");
                    if !matches!(param_type, "number" | "integer" | "boolean" | "select") {
                        continue;
                    }
                    let index_code = 0x2000u16.saturating_add((mod_idx as u16) * 0x20 + param_idx as u16);
                    let sdo_index = format!("0x{index_code:04X}:0x00");
                    let data_type = match param_type {
                        "integer" => "i32",
                        "boolean" => "u8",
                        "select" => "i32",
                        _ => "f32",
                    };
                    let mut enum_labels = serde_json::Map::new();
                    if let Some(opts) = param["options"].as_array() {
                        for (oi, opt) in opts.iter().enumerate() {
                            let val_key = opt["value"]
                                .as_i64()
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| oi.to_string());
                            let lbl = crate::configuration::label(&opt["label"]);
                            if lbl != "尚未确定" {
                                enum_labels.insert(val_key, Value::String(lbl.to_owned()));
                            }
                        }
                    }
                    let default_val = inst_params
                        .get(key)
                        .cloned()
                        .or_else(|| param.get("defaultValue").cloned())
                        .unwrap_or(Value::Null);
                    let writable = param["phase"].as_str() != Some("compile");
                    sdo_entries.push(json!({
                        "id": format!("{mod_id}.{key}"),
                        "name": key,
                        "label": crate::configuration::label(&param["label"]),
                        "group": group_title,
                        "index": sdo_index,
                        "symbol": format!("g_sdo_{}_{}", mod_id.replace('-', "_"), key),
                        "type": data_type,
                        "unit": param["unit"].as_str().unwrap_or(""),
                        "min": param.get("min").cloned().unwrap_or(Value::Null),
                        "max": param.get("max").cloned().unwrap_or(Value::Null),
                        "writable": writable,
                        "defaultValue": default_val,
                        "options": enum_labels,
                    }));
                }
            }
        }
    }

    // Add standard Friction / Calibration model SDOs (current A based!)
    for (idx, id, label, unit, def) in [
        ("0x5020:0x00", "cal.friction_coulomb_pos_a", "正向库仑摩擦电流", "A", 0.18),
        ("0x5021:0x00", "cal.friction_coulomb_neg_a", "反向库仑摩擦电流", "A", -0.18),
        ("0x5022:0x00", "cal.friction_viscous_a_per_rad_s", "粘滞摩擦系数", "A/(rad/s)", 0.025),
        ("0x5023:0x00", "cal.friction_stribeck_a", "Stribeck 静摩擦增量", "A", 0.06),
        ("0x5024:0x00", "cal.friction_stribeck_vel_rad_s", "Stribeck 特征角速度", "rad/s", 0.35),
        ("0x5010:0x00", "cal.electrical_zero_rad", "电角度零位偏置", "rad", 0.0),
        ("0x5011:0x00", "cal.output_zero_rad", "输出轴零位偏置", "rad", 0.0),
        ("0x5012:0x00", "cal.load_torque_zero_nm", "力矩传感器零偏", "N·m", 0.0),
    ] {
        sdo_entries.push(json!({
            "id": id,
            "name": id,
            "label": label,
            "group": "校准与辨识参数",
            "index": idx,
            "symbol": format!("g_{}", id.replace('.', "_")),
            "type": "f32",
            "unit": unit,
            "writable": true,
            "defaultValue": def,
        }));
    }

    // Build TxPDO & RxPDO process data channels
    let txpdo = vec![
        json!({"id": "output_position_rad", "name": "output_position_rad", "label": "输出轴位置", "group": "运动状态", "index": "0x6064:0x00", "symbol": "g_pdo_tx.output_position_rad", "type": "f32", "unit": "rad", "writable": false}),
        json!({"id": "output_speed_rad_s", "name": "output_speed_rad_s", "label": "出轴角速度", "group": "运动状态", "index": "0x606C:0x00", "symbol": "g_pdo_tx.output_speed_rad_s", "type": "f32", "unit": "rad/s", "writable": false}),
        json!({"id": "motor_position_rad", "name": "motor_position_rad", "label": "电机轴位置", "group": "运动状态", "index": "0x2600:0x01", "symbol": "g_pdo_tx.motor_position_rad", "type": "f32", "unit": "rad", "writable": false}),
        json!({"id": "motor_speed_rpm", "name": "motor_speed_rpm", "label": "电机转速", "group": "运动状态", "index": "0x2600:0x02", "symbol": "g_pdo_tx.motor_speed_rpm", "type": "f32", "unit": "rpm", "writable": false}),
        json!({"id": "electrical_angle_rad", "name": "electrical_angle_rad", "label": "电角度", "group": "电流与磁场", "index": "0x2601:0x01", "symbol": "g_pdo_tx.electrical_angle_rad", "type": "f32", "unit": "rad", "writable": false}),
        json!({"id": "id_a", "name": "id_a", "label": "d 轴电流", "group": "电流与磁场", "index": "0x2601:0x02", "symbol": "g_pdo_tx.id_a", "type": "f32", "unit": "A", "writable": false}),
        json!({"id": "iq_a", "name": "iq_a", "label": "q 轴电流", "group": "电流与磁场", "index": "0x2601:0x03", "symbol": "g_pdo_tx.iq_a", "type": "f32", "unit": "A", "writable": false}),
        json!({"id": "iq_target_a", "name": "iq_target_a", "label": "q 轴电流指令", "group": "电流与磁场", "index": "0x2601:0x04", "symbol": "g_pdo_tx.iq_target_a", "type": "f32", "unit": "A", "writable": false}),
        json!({"id": "load_torque_nm", "name": "load_torque_nm", "label": "负载力矩", "group": "力矩与功率", "index": "0x6077:0x00", "symbol": "g_pdo_tx.load_torque_nm", "type": "f32", "unit": "N·m", "writable": false}),
        json!({"id": "em_torque_nm", "name": "em_torque_nm", "label": "电磁力矩", "group": "力矩与功率", "index": "0x2602:0x01", "symbol": "g_pdo_tx.em_torque_nm", "type": "f32", "unit": "N·m", "writable": false}),
        json!({"id": "bus_voltage_v", "name": "bus_voltage_v", "label": "母线电压", "group": "电源与温度", "index": "0x6079:0x00", "symbol": "g_pdo_tx.bus_voltage_v", "type": "f32", "unit": "V", "writable": false}),
        json!({"id": "motor_temp_c", "name": "motor_temp_c", "label": "电机温度", "group": "电源与温度", "index": "0x2603:0x01", "symbol": "g_pdo_tx.motor_temp_c", "type": "f32", "unit": "°C", "writable": false}),
        json!({"id": "inverter_temp_c", "name": "inverter_temp_c", "label": "驱动板温度", "group": "电源与温度", "index": "0x2603:0x02", "symbol": "g_pdo_tx.inverter_temp_c", "type": "f32", "unit": "°C", "writable": false}),
        json!({"id": "statusword", "name": "statusword", "label": "状态字", "group": "状态机与故障", "index": "0x6041:0x00", "symbol": "g_pdo_tx.statusword", "type": "u16", "unit": "", "writable": false}),
        json!({"id": "fault_bits", "name": "fault_bits", "label": "故障位图", "group": "状态机与故障", "index": "0x603F:0x00", "symbol": "g_pdo_tx.fault_bits", "type": "u32", "unit": "", "writable": false}),
        json!({"id": "calibration_progress", "name": "calibration_progress", "label": "校准进度", "group": "状态机与故障", "index": "0x2604:0x01", "symbol": "g_pdo_tx.calibration_progress", "type": "f32", "unit": "%", "writable": false}),
        json!({"id": "pending_calibration_confirm", "name": "pending_calibration_confirm", "label": "待确认校准结果", "group": "状态机与故障", "index": "0x2604:0x02", "symbol": "g_pdo_tx.pending_calibration_confirm", "type": "u8", "unit": "", "writable": false}),
    ];

    let rxpdo = vec![
        json!({"id": "controlword", "name": "controlword", "label": "控制字", "group": "运行指令", "index": "0x6040:0x00", "symbol": "g_pdo_rx.controlword", "type": "u16", "unit": "", "writable": true}),
        json!({"id": "mode", "name": "mode", "label": "控制模式", "group": "运行指令", "index": "0x6060:0x00", "symbol": "g_pdo_rx.mode", "type": "i8", "unit": "", "writable": true}),
        json!({"id": "target", "name": "target", "label": "目标给定", "group": "运行指令", "index": "0x2700:0x01", "symbol": "g_pdo_rx.target", "type": "f32", "unit": "", "writable": true}),
        json!({"id": "velocity_ff", "name": "velocity_ff", "label": "速度前馈", "group": "运行指令", "index": "0x60B1:0x00", "symbol": "g_pdo_rx.velocity_ff", "type": "f32", "unit": "rad/s", "writable": true}),
        json!({"id": "torque_ff", "name": "torque_ff", "label": "前馈电流", "group": "运行指令", "index": "0x60B2:0x00", "symbol": "g_pdo_rx.torque_ff", "type": "f32", "unit": "A", "writable": true}),
    ];

    // Control mode options configured on this project (right-aligned Chinese note without middle dot!)
    let configured_modes = project
        .pointer("/instances/app-state/parameters/cia402Modes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mode_catalog = [
        ("pp", 1, "PP", "轮廓位置"),
        ("pv", 3, "PV", "轮廓速度"),
        ("pt", 4, "PT", "轮廓力矩"),
        ("hm", 6, "HM", "回零"),
        ("csp", 8, "CSP", "周期同步位置"),
        ("csv", 9, "CSV", "周期同步速度"),
        ("cst", 10, "CST", "周期同步力矩"),
        ("pd", -128, "PD", "力位混合"),
        ("asc", -124, "ASC", "主动短路制动"),
    ];
    let mut mode_options = Vec::new();
    for (slug, code, short, zh) in mode_catalog {
        if configured_modes.is_empty()
            || configured_modes.iter().any(|m| m.as_str() == Some(slug))
        {
            mode_options.push(json!({
                "value": code,
                "label": short,
                "note": zh
            }));
        }
    }
    if mode_options.is_empty() {
        mode_options.push(json!({"value": 10, "label": "CST", "note": "周期同步力矩"}));
        mode_options.push(json!({"value": 9, "label": "CSV", "note": "周期同步速度"}));
        mode_options.push(json!({"value": 8, "label": "CSP", "note": "周期同步位置"}));
    }

    let max_current = crate::model::active_equipment(project, "drivers")["maxCurrentA"]
        .as_f64()
        .unwrap_or(30.0)
        .clamp(1.0, 500.0);

    let panels = vec![
        json!({
            "id": "drive-control",
            "title": "运行控制",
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
                    "label": "目标给定",
                    "bind": "rxpdo.target",
                    "min": -max_current,
                    "max": max_current,
                    "step": 0.05
                },
                {
                    "id": "ctrl.torque_ff",
                    "kind": "slider",
                    "label": "前馈电流 (A)",
                    "bind": "rxpdo.torque_ff",
                    "min": -max_current * 0.5,
                    "max": max_current * 0.5,
                    "step": 0.02
                },
                {
                    "id": "ctrl.enable",
                    "kind": "button",
                    "label": "使能输出",
                    "tone": "primary",
                    "command": { "write": { "rxpdo.controlword": 15 } }
                },
                {
                    "id": "ctrl.disable",
                    "kind": "button",
                    "label": "停止输出",
                    "tone": "outline",
                    "command": { "write": { "rxpdo.controlword": 6 } }
                },
                {
                    "id": "ctrl.fault_reset",
                    "kind": "button",
                    "label": "清除故障",
                    "tone": "ghost",
                    "command": { "write": { "rxpdo.controlword": 128 } }
                }
            ]
        }),
        json!({
            "id": "signal-generator",
            "title": "激励信号源",
            "widgets": [
                {
                    "id": "wave.shape",
                    "kind": "select",
                    "label": "波形类型",
                    "bind": "excitation.shape",
                    "options": [
                        {"value": "none", "label": "关闭", "note": "手动给定"},
                        {"value": "sine", "label": "Sine", "note": "正弦波"},
                        {"value": "square", "label": "Square", "note": "方波"},
                        {"value": "triangle", "label": "Triangle", "note": "三角波"},
                        {"value": "step", "label": "Step", "note": "阶跃脉冲"}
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

    // Declarative calibration & identification workflows (with live sub-oscilloscope + inline 写入/废弃 + result characteristic plot!)
    let workflows = vec![
        json!({
            "id": "electrical_zero",
            "group": "辨识与校准",
            "title": "电角度零位校准",
            "liveScope": {
                "tabTitle": "电角度校准 · 实时观测",
                "channels": ["electrical_angle_rad", "iq_a", "motor_position_rad"]
            },
            "startCommand": { "mailboxCall": { "op": "commission", "code": 1 } },
            "progressBind": "txpdo.calibration_progress",
            "reviewStateBind": "txpdo.pending_calibration_confirm",
            "onConfirm": { "label": "写入", "tone": "primary", "command": { "mailboxCall": { "op": "calibration_commit", "workflow": "electrical_zero" } } },
            "onDiscard": { "label": "废弃", "tone": "danger", "command": { "mailboxCall": { "op": "calibration_discard", "workflow": "electrical_zero" } } },
            "resultChart": {
                "tabTitle": "电角度校准 · 锁定特性",
                "kind": "xy_model",
                "xLabel": "采样相位角 (rad)",
                "yLabel": "电角度误差 (rad)",
                "model": "electrical_zero_lock",
                "paramSdos": ["0x5010:0x00"]
            }
        }),
        json!({
            "id": "encoder_joint",
            "group": "辨识与校准",
            "title": "编码器偏心与非线性标定",
            "liveScope": {
                "tabTitle": "编码器标定 · 实时观测",
                "channels": ["electrical_angle_rad", "motor_position_rad", "output_position_rad", "iq_a"]
            },
            "startCommand": { "mailboxCall": { "op": "commission", "code": 8 } },
            "progressBind": "txpdo.calibration_progress",
            "reviewStateBind": "txpdo.pending_calibration_confirm",
            "onConfirm": { "label": "写入", "tone": "primary", "command": { "mailboxCall": { "op": "calibration_commit", "workflow": "encoder_joint" } } },
            "onDiscard": { "label": "废弃", "tone": "danger", "command": { "mailboxCall": { "op": "calibration_discard", "workflow": "encoder_joint" } } },
            "resultChart": {
                "tabTitle": "编码器标定 · 误差补偿曲线",
                "kind": "xy_model",
                "xLabel": "机械角位置 (rad)",
                "yLabel": "非线性角度补偿 (mrad)",
                "model": "encoder_nonlinearity",
                "paramSdos": ["0x5010:0x00", "0x5011:0x00"]
            }
        }),
        json!({
            "id": "friction_id",
            "group": "辨识与校准",
            "title": "摩擦辨识",
            "liveScope": {
                "tabTitle": "摩擦辨识 · 实时观测",
                "channels": ["output_speed_rad_s", "iq_a"]
            },
            "startCommand": { "mailboxCall": { "op": "commission", "code": 128 } },
            "progressBind": "txpdo.calibration_progress",
            "reviewStateBind": "txpdo.pending_calibration_confirm",
            "onConfirm": { "label": "写入", "tone": "primary", "command": { "mailboxCall": { "op": "calibration_commit", "workflow": "friction_id" } } },
            "onDiscard": { "label": "废弃", "tone": "danger", "command": { "mailboxCall": { "op": "calibration_discard", "workflow": "friction_id" } } },
            "resultChart": {
                "tabTitle": "摩擦辨识 · 电流-角速度特性曲线",
                "kind": "xy_model",
                "xLabel": "出轴角速度 (rad/s)",
                "yLabel": "空载 q 轴电流 iq_a (A)",
                "model": "coulomb_viscous_stribeck",
                "paramSdos": ["0x5020:0x00", "0x5021:0x00", "0x5022:0x00", "0x5023:0x00", "0x5024:0x00"]
            }
        }),
        json!({
            "id": "torque_ripple",
            "group": "辨识与校准",
            "title": "负载力矩倍频辨识",
            "liveScope": {
                "tabTitle": "倍频辨识 · 实时观测",
                "channels": ["load_torque_nm", "em_torque_nm", "electrical_angle_rad", "iq_a"]
            },
            "startCommand": { "mailboxCall": { "op": "commission", "code": 129 } },
            "progressBind": "txpdo.calibration_progress",
            "reviewStateBind": "txpdo.pending_calibration_confirm",
            "onConfirm": { "label": "写入", "tone": "primary", "command": { "mailboxCall": { "op": "calibration_commit", "workflow": "torque_ripple" } } },
            "onDiscard": { "label": "废弃", "tone": "danger", "command": { "mailboxCall": { "op": "calibration_discard", "workflow": "torque_ripple" } } },
            "resultChart": {
                "tabTitle": "倍频辨识 · 谐波拟合曲线",
                "kind": "xy_model",
                "xLabel": "输出轴转角 (rad)",
                "yLabel": "纹波补偿电流 (A)",
                "model": "torque_ripple_harmonics",
                "paramSdos": ["0x5012:0x00"]
            }
        }),
        json!({
            "id": "output_zero",
            "group": "辨识与校准",
            "title": "输出轴编码器标零",
            "liveScope": {
                "tabTitle": "输出轴标零 · 实时观测",
                "channels": ["output_position_rad", "motor_position_rad"]
            },
            "startCommand": { "mailboxCall": { "op": "commission", "code": 16 } },
            "progressBind": "txpdo.calibration_progress",
            "reviewStateBind": "txpdo.pending_calibration_confirm",
            "onConfirm": { "label": "写入", "tone": "primary", "command": { "mailboxCall": { "op": "calibration_commit", "workflow": "output_zero" } } },
            "onDiscard": { "label": "废弃", "tone": "danger", "command": { "mailboxCall": { "op": "calibration_discard", "workflow": "output_zero" } } },
            "resultChart": {
                "tabTitle": "输出轴标零 · 零位前后对比",
                "kind": "xy_model",
                "xLabel": "采样时间 (s)",
                "yLabel": "输出轴位置 (rad)",
                "model": "zero_offset_step",
                "paramSdos": ["0x5011:0x00"]
            }
        }),
        json!({
            "id": "load_torque_zero",
            "group": "辨识与校准",
            "title": "力矩传感器标零",
            "liveScope": {
                "tabTitle": "力矩标零 · 实时观测",
                "channels": ["load_torque_nm", "output_position_rad"]
            },
            "startCommand": { "mailboxCall": { "op": "commission", "code": 32 } },
            "progressBind": "txpdo.calibration_progress",
            "reviewStateBind": "txpdo.pending_calibration_confirm",
            "onConfirm": { "label": "写入", "tone": "primary", "command": { "mailboxCall": { "op": "calibration_commit", "workflow": "load_torque_zero" } } },
            "onDiscard": { "label": "废弃", "tone": "danger", "command": { "mailboxCall": { "op": "calibration_discard", "workflow": "load_torque_zero" } } },
            "resultChart": {
                "tabTitle": "力矩标零 · 零偏收敛特性",
                "kind": "xy_model",
                "xLabel": "采样时间 (s)",
                "yLabel": "负载力矩 (N·m)",
                "model": "zero_offset_step",
                "paramSdos": ["0x5012:0x00"]
            }
        }),
    ];

    json!({
        "schema": "rtlink-profile/v2",
        "name": name,
        "description": format!("{name} ({mcu}) 自动生成的通用设备运行描述包"),
        "connection": {
            "transport": if ethercat_enabled { "jlink" } else { "jlink" },
            "supportsEthercat": ethercat_enabled,
            "device": device,
            "interface": interface,
            "speedKhz": 4000,
            "elf": elf_path,
            "flashAddress": image_addr,
            "mailboxAddress": mailbox,
            "parametersAddress": parameters,
            "identityAddress": identity_addr,
            "uidAddress": uid_addr,
            "uidBytes": uid_bytes
        },
        "sdo": sdo_entries,
        "pdo": {
            "defaultHz": 1000.0,
            "mode": "hss",
            "txpdo": txpdo,
            "rxpdo": rxpdo
        },
        "panels": panels,
        "workflows": workflows
    })
}

pub fn write_rtlink_profile(
    output_dir: &Path,
    project: &Value,
    elf_relative: Option<&str>,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let raw_name = project["name"].as_str().unwrap_or("project").trim();
    let safe_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!(
        "{}.rtlink.json",
        if safe_name.is_empty() {
            "project"
        } else {
            &safe_name
        }
    );
    let path = output_dir.join(filename);
    let profile = build_rtlink_profile(project, elf_relative);
    let bytes = serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
