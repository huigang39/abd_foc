use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

pub const SCHEMA_RTLINK_V3: &str = "rtlink-profile/v3";

fn classify_sdo_entry(
    mod_id: &str,
    key: &str,
    fallback_group: &str,
) -> (&'static str, String, Option<&'static str>) {
    match mod_id {
        "hw-drivers" => {
            if key.starts_with("gateDriver") {
                ("硬件", "驱动板".into(), Some("栅极驱动器"))
            } else if key.starts_with("torque") {
                ("硬件", "执行器".into(), Some("力矩传感器"))
            } else {
                ("硬件", "执行器".into(), Some("编码器"))
            }
        }
        "hw-platform" => ("硬件", "驱动板".into(), Some("时钟与内核")),
        "hw-peripherals" => ("硬件", "驱动板".into(), Some("采样与外设")),
        "algo-current" => ("算法", "电流环".into(), None),
        "algo-modulation" => ("算法", "调制器".into(), None),
        "algo-observer" => ("算法", "观测器".into(), None),
        "algo-filter" => ("算法", "滤波器".into(), None),
        "algo-compensator" => ("算法", "补偿器".into(), None),
        "app-scheduler" => ("应用", "调度器".into(), None),
        "app-state" => ("应用", "状态机".into(), None),
        "app-control" => {
            let sec = if key.starts_with("position") {
                Some("位置环")
            } else if key.starts_with("speed") {
                Some("速度环")
            } else if key.starts_with("torque") {
                Some("力矩环")
            } else if key.starts_with("pd") {
                Some("PD 阻抗")
            } else {
                Some("反馈与开环")
            };
            ("应用", "控制环".into(), sec)
        }
        "app-communication" => ("应用", "通信".into(), None),
        "app-calibration" => {
            let sec = if key.starts_with("electricalZero") {
                Some("电角度零位")
            } else if key.starts_with("nonlinear") {
                Some("非线性标定")
            } else if key.starts_with("friction") {
                Some("摩擦辨识")
            } else if key.starts_with("ripple") {
                Some("纹波辨识")
            } else {
                None
            };
            ("应用", "校准".into(), sec)
        }
        "app-fault" => ("应用", "故障".into(), None),
        "app-params" => ("应用", "参数存储".into(), None),
        _ => ("应用", fallback_group.to_owned(), None),
    }
}

fn sdo_sort_rank(layer: &str, group: &str, section: &str) -> (usize, usize, usize) {
    let l_rank = match layer {
        "硬件" => 0,
        "算法" => 1,
        _ => 2,
    };
    let g_rank = [
        "执行器",
        "驱动板",
        "电流环",
        "调制器",
        "观测器",
        "滤波器",
        "补偿器",
        "调度器",
        "状态机",
        "控制环",
        "通信",
        "校准",
        "故障",
        "参数存储",
    ]
    .iter()
    .position(|g| *g == group)
    .unwrap_or(20);
    let s_rank = [
        "电机参数",
        "减速器参数",
        "编码器",
        "力矩传感器",
        "功率与采样",
        "栅极驱动器",
        "时钟与内核",
        "采样与外设",
        "反馈与开环",
        "位置环",
        "速度环",
        "力矩环",
        "PD 阻抗",
        "电角度零位",
        "非线性标定",
        "摩擦辨识",
        "纹波辨识",
    ]
    .iter()
    .position(|s| *s == section)
    .unwrap_or(20);
    (l_rank, g_rank, s_rank)
}

fn disambiguate_sdo_label(mod_id: &str, key: &str, raw_lbl: &str) -> String {
    if mod_id == "hw-drivers" {
        match key {
            "encoderBits" => return "内圈分辨率".into(),
            "outputEncoderBits" => return "外圈分辨率".into(),
            "motorEncoderCountsPerRev" => return "内圈每圈计数".into(),
            "outputEncoderCountsPerRev" => return "外圈每圈计数".into(),
            "motorEncoderModel" => return "内圈器件型号".into(),
            "outputEncoderModel" => return "外圈器件型号".into(),
            "motorEncoderDirection" => return "内圈方向处理".into(),
            "outputEncoderDirection" => return "外圈方向处理".into(),
            _ => {}
        }
    }
    if mod_id == "hw-platform" {
        let prefix = if key.starts_with("cm7") {
            Some("CM7")
        } else if key.starts_with("cm4") {
            Some("CM4")
        } else if key.starts_with("rv32") {
            Some("RISC-V")
        } else {
            None
        };
        if let Some(p) = prefix
            && !raw_lbl.contains(p)
        {
            return format!("{p} · {raw_lbl}");
        }
    }
    raw_lbl.to_owned()
}

/// Emit a declarative `rtlink-profile/v3` (`<NAME>.rtlink.json`) runtime descriptor
/// with 3-mode variable bindings (`symbol` + `mailboxOffset` + `index`) and real state-machine workflows.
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
    let default_elf = match platform.map(|p| p.backend) {
        Some(crate::platforms::Backend::Hpm5e) => "build/rv32.elf",
        Some(crate::platforms::Backend::Stm32h7) => "build/cm7.elf",
        _ => "build/firmware.elf",
    };
    let elf_path = elf_relative.unwrap_or(default_elf);

    // Extract SDO parameter dictionary from schema modules & project instances
    let mut sdo_entries = Vec::new();
    let mut sdo_offset: u32 = 0;
    let catalog = crate::configuration::catalog();
    if let Some(modules) = catalog["modules"].as_array() {
        for (mod_idx, module) in modules.iter().enumerate() {
            let mod_id = module["id"].as_str().unwrap_or("");
            let required = module["required"].as_bool().unwrap_or(false);
            let mod_enabled = project["instances"][mod_id]["enabled"]
                .as_bool()
                .unwrap_or(required);
            if !mod_enabled {
                continue;
            }
            let group_title = crate::configuration::label(&module["title"]);
            let inst_params = &project["instances"][mod_id]["parameters"];
            if let Some(params) = module["params"].as_array() {
                for (param_idx, param) in params.iter().enumerate() {
                    if !crate::configuration::field_visible(param, inst_params) {
                        continue;
                    }
                    let key = param["key"].as_str().unwrap_or("");
                    if key.is_empty() {
                        continue;
                    }
                    if mod_id == "hw-drivers" {
                        let keep_in_sdo = match key {
                            "torqueSensorGain" | "torqueSensorRangeNm" | "torqueSensorScale" => {
                                inst_params["torqueCapability"].as_str() == Some("present")
                            }
                            "gateDriverSourceHighMa"
                            | "gateDriverSinkHighMa"
                            | "gateDriverSourceLowMa"
                            | "gateDriverSinkLowMa" => {
                                inst_params["gateDriverCapability"].as_str() == Some("present")
                                    && inst_params["gateDriverModel"]
                                        .as_str()
                                        .is_some_and(|m| m.starts_with("DRV8353"))
                            }
                            _ => false,
                        };
                        if !keep_in_sdo {
                            continue;
                        }
                    }
                    let param_type = param["type"].as_str().unwrap_or("number");
                    if !matches!(param_type, "number" | "integer" | "boolean" | "select") {
                        continue;
                    }
                    let index_code =
                        0x2000u16.saturating_add((mod_idx as u16) * 0x20 + param_idx as u16);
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
                            let lbl = crate::configuration::label(&opt["label"]);
                            if matches!(
                                lbl.as_ref(),
                                "尚未确定" | "待确定" | "尚未确认" | "未确认" | "未选择"
                            ) || matches!(
                                opt["value"].as_str(),
                                Some("unselected" | "unconfirmed")
                            ) {
                                continue;
                            }
                            if let Some(sv) = opt["value"].as_str() {
                                enum_labels.insert(sv.to_owned(), Value::String(lbl.to_owned()));
                            } else if let Some(iv) = opt["value"].as_i64() {
                                enum_labels.insert(iv.to_string(), Value::String(lbl.to_owned()));
                            } else {
                                enum_labels.insert(oi.to_string(), Value::String(lbl.to_owned()));
                            }
                        }
                    } else if param_type == "boolean" {
                        enum_labels.insert("1".into(), Value::String("启用".into()));
                        enum_labels.insert("0".into(), Value::String("禁用".into()));
                    }
                    let mut raw_default = inst_params
                        .get(key)
                        .cloned()
                        .or_else(|| param.get("defaultValue").cloned())
                        .unwrap_or(Value::Null);
                    if matches!(raw_default.as_str(), Some("unselected" | "unconfirmed")) {
                        continue;
                    }
                    if param_type == "boolean"
                        && let Some(b) = raw_default.as_bool()
                    {
                        raw_default = json!(if b { 1 } else { 0 });
                    }
                    let writable = param["phase"].as_str() != Some("compile");
                    let (clean_min, exclusive_min) = match param.get("min").and_then(Value::as_f64)
                    {
                        Some(m) if m > 0.0 && m < 1e-9 => (json!(0.0), true),
                        Some(m) => (json!(m), false),
                        None => (Value::Null, false),
                    };
                    let clean_max = param
                        .get("max")
                        .and_then(Value::as_f64)
                        .map(|m| if m.abs() < 1e-9 { json!(0.0) } else { json!(m) })
                        .unwrap_or(Value::Null);
                    let symbol = format!("g_sdo.{}.{}", mod_id.replace('-', "_"), key);
                    let cur_offset = sdo_offset;
                    sdo_offset += 4;
                    let raw_lbl = crate::configuration::label(&param["label"]);
                    let clean_lbl = disambiguate_sdo_label(mod_id, key, &raw_lbl);
                    let (layer_str, canon_group, section_opt) =
                        classify_sdo_entry(mod_id, key, &group_title);
                    let mut entry_obj = json!({
                        "id": format!("{mod_id}.{key}"),
                        "name": key,
                        "label": clean_lbl,
                        "layer": layer_str,
                        "group": canon_group,
                        "type": data_type,
                        "unit": param["unit"].as_str().unwrap_or(""),
                        "min": clean_min,
                        "max": clean_max,
                        "writable": writable,
                        "defaultValue": raw_default,
                        "options": enum_labels,
                        "binding": {
                            "symbol": symbol,
                            "mailboxOffset": 512 + cur_offset,
                            "index": sdo_index
                        }
                    });
                    if let Some(sec) = section_opt {
                        entry_obj["section"] = json!(sec);
                    }
                    if exclusive_min {
                        entry_obj["exclusiveMin"] = json!(true);
                    }
                    sdo_entries.push(entry_obj);
                }
            }
        }
    }

    // Add active actuator motor & reducer SDOs and driver board power SDOs for online parameter tuning
    let act = crate::model::active_equipment(project, "actuators");
    for (idx, id, ptr, label, section, ty, unit, min_v, excl) in [
        ("0x2500:0x01", "actuator.pole_pairs", "/motor/polePairs", "极对数", "电机参数", "i32", "对", Some(1.0), false),
        ("0x2500:0x02", "actuator.resistance_ohm", "/motor/resistanceOhm", "相电阻", "电机参数", "f32", "Ω", Some(0.0), true),
        ("0x2500:0x03", "actuator.inductance_d_h", "/motor/inductanceDH", "直轴电感 Ld", "电机参数", "f32", "H", Some(0.0), true),
        ("0x2500:0x04", "actuator.inductance_q_h", "/motor/inductanceQH", "交轴电感 Lq", "电机参数", "f32", "H", Some(0.0), true),
        ("0x2500:0x05", "actuator.flux_wb", "/motor/fluxWb", "永磁磁链", "电机参数", "f32", "Wb", Some(0.0), true),
        ("0x2500:0x06", "actuator.inertia_kg_m2", "/motor/inertiaKgM2", "转子转动惯量", "电机参数", "f32", "kg·m²", Some(0.0), false),
        ("0x2500:0x07", "actuator.rated_current_a", "/motor/ratedCurrentA", "额定电流", "电机参数", "f32", "A", Some(0.0), true),
        ("0x2500:0x08", "actuator.max_current_a", "/motor/maxCurrentA", "峰值电流", "电机参数", "f32", "A", Some(0.0), true),
        ("0x2500:0x09", "actuator.rated_speed_rpm", "/motor/ratedSpeedRpm", "额定转速", "电机参数", "f32", "rpm", Some(0.0), true),
        ("0x2500:0x0A", "actuator.max_speed_rpm", "/motor/maxSpeedRpm", "最高转速", "电机参数", "f32", "rpm", Some(0.0), true),
        ("0x2500:0x0B", "actuator.warning_temp_c", "/motor/warningTemperatureC", "告警温度", "电机参数", "f32", "°C", Some(0.0), false),
        ("0x2500:0x0C", "actuator.max_temp_c", "/motor/maxTemperatureC", "极限温度", "电机参数", "f32", "°C", Some(0.0), false),
        ("0x2501:0x01", "actuator.reducer_ratio", "/reducer/ratio", "减速比", "减速器参数", "f32", ":1", Some(1.0), false),
        ("0x2501:0x02", "actuator.rated_torque_nm", "/motor/ratedTorqueNm", "额定输出力矩", "减速器参数", "f32", "N·m", Some(0.0), false),
        ("0x2501:0x03", "actuator.max_output_torque_nm", "/reducer/maxOutputTorqueNm", "最大输出力矩", "减速器参数", "f32", "N·m", Some(0.0), false),
    ] {
        let Some(def_val) = act.pointer(ptr).filter(|v| !v.is_null()).cloned() else {
            continue;
        };
        let cur_offset = sdo_offset;
        sdo_offset += 4;
        let mut obj = json!({
            "id": id,
            "name": id,
            "label": label,
            "layer": "硬件",
            "group": "执行器",
            "section": section,
            "type": ty,
            "unit": unit,
            "min": min_v,
            "max": Value::Null,
            "writable": true,
            "defaultValue": def_val,
            "options": {},
            "binding": {
                "symbol": format!("g_sdo.{}", id),
                "mailboxOffset": 512 + cur_offset,
                "index": idx
            }
        });
        if excl {
            obj["exclusiveMin"] = json!(true);
        }
        sdo_entries.push(obj);
    }

    let drv = crate::model::active_equipment(project, "drivers");
    for (idx, id, ptr, label, ty, unit, min_v, excl) in [
        ("0x2510:0x01", "board.bus_voltage_v", "/busVoltageV", "母线标称电压", "f32", "V", Some(0.0), true),
        ("0x2510:0x02", "board.max_current_a", "/maxCurrentA", "最大采样电流", "f32", "A", Some(0.0), true),
        ("0x2510:0x03", "board.shunt_resistance_ohm", "/shuntResistanceOhm", "采样电阻", "f32", "Ω", Some(0.0), true),
        ("0x2510:0x04", "board.current_amp_gain", "/currentAmplifierGain", "电流运放增益", "f32", "倍", Some(0.0), true),
        ("0x2510:0x05", "board.pwm_hz", "/pwmHz", "PWM 载波频率", "f32", "Hz", Some(1000.0), false),
        ("0x2510:0x06", "board.deadtime_ns", "/deadtimeNs", "死区时间", "f32", "ns", Some(0.0), false),
    ] {
        let Some(def_val) = drv.pointer(ptr).filter(|v| !v.is_null()).cloned() else {
            continue;
        };
        let cur_offset = sdo_offset;
        sdo_offset += 4;
        let mut obj = json!({
            "id": id,
            "name": id,
            "label": label,
            "layer": "硬件",
            "group": "驱动板",
            "section": "功率与采样",
            "type": ty,
            "unit": unit,
            "min": min_v,
            "max": Value::Null,
            "writable": true,
            "defaultValue": def_val,
            "options": {},
            "binding": {
                "symbol": format!("g_sdo.{}", id),
                "mailboxOffset": 512 + cur_offset,
                "index": idx
            }
        });
        if excl {
            obj["exclusiveMin"] = json!(true);
        }
        sdo_entries.push(obj);
    }

    // Add standard identification & calibration model SDOs
    for (idx, id, label, section, unit, def) in [
        ("0x5020:0x00", "cal.friction_coulomb_pos_a", "正向库仑摩擦电流", "摩擦辨识", "A", 0.18),
        ("0x5021:0x00", "cal.friction_coulomb_neg_a", "反向库仑摩擦电流", "摩擦辨识", "A", -0.18),
        ("0x5022:0x00", "cal.friction_viscous_a_per_rad_s", "粘滞摩擦系数", "摩擦辨识", "A/(rad/s)", 0.025),
        ("0x5023:0x00", "cal.friction_stribeck_a", "Stribeck 静摩擦增量", "摩擦辨识", "A", 0.06),
        ("0x5024:0x00", "cal.friction_stribeck_vel_rad_s", "Stribeck 特征角速度", "摩擦辨识", "rad/s", 0.35),
        ("0x5010:0x00", "cal.electrical_zero_rad", "电角度零位偏置", "电角度零位", "rad", 0.0),
        ("0x5011:0x00", "cal.output_zero_rad", "输出轴零位偏置", "电角度零位", "rad", 0.0),
        ("0x5012:0x00", "cal.load_torque_zero_nm", "力矩传感器零偏", "电角度零位", "N·m", 0.0),
        ("0x5013:0x00", "cal.encoder_ecc_mrad", "编码器一阶偏心幅值", "非线性标定", "mrad", 1.85),
        ("0x5014:0x00", "cal.encoder_harm2_mrad", "编码器二阶谐波幅值", "非线性标定", "mrad", 0.42),
        ("0x5015:0x00", "cal.ripple_h6_a", "6 倍频纹波补偿幅值", "纹波辨识", "A", 0.14),
        ("0x5016:0x00", "cal.ripple_h12_a", "12 倍频纹波补偿幅值", "纹波辨识", "A", 0.05),
    ] {
        let cur_offset = sdo_offset;
        sdo_offset += 4;
        sdo_entries.push(json!({
            "id": id,
            "name": id,
            "label": label,
            "layer": "应用",
            "group": "校准",
            "section": section,
            "type": "f32",
            "unit": unit,
            "writable": true,
            "defaultValue": def,
            "binding": {
                "symbol": format!("g_sdo.{}", id),
                "mailboxOffset": 512 + cur_offset,
                "index": idx
            }
        }));
    }

    sdo_entries.sort_by(|a, b| {
        let ra = sdo_sort_rank(
            a["layer"].as_str().unwrap_or(""),
            a["group"].as_str().unwrap_or(""),
            a["section"].as_str().unwrap_or(""),
        );
        let rb = sdo_sort_rank(
            b["layer"].as_str().unwrap_or(""),
            b["group"].as_str().unwrap_or(""),
            b["section"].as_str().unwrap_or(""),
        );
        ra.cmp(&rb)
    });

    // Build TxPDO & RxPDO process data channels with 3-mode binding
    let txpdo_specs = [
        ("output_position_rad", "输出轴位置", "运动状态", "0x6064:0x00", "f32", "rad", 0u32),
        ("output_speed_rad_s", "出轴角速度", "运动状态", "0x606C:0x00", "f32", "rad/s", 4),
        ("motor_position_rad", "电机轴位置", "运动状态", "0x2600:0x01", "f32", "rad", 8),
        ("motor_speed_rpm", "电机转速", "运动状态", "0x2600:0x02", "f32", "rpm", 12),
        ("electrical_angle_rad", "电角度", "电流与磁场", "0x2601:0x01", "f32", "rad", 16),
        ("id_a", "d 轴电流", "电流与磁场", "0x2601:0x02", "f32", "A", 20),
        ("iq_a", "q 轴电流", "电流与磁场", "0x2601:0x03", "f32", "A", 24),
        ("iq_target_a", "q 轴电流指令", "电流与磁场", "0x2601:0x04", "f32", "A", 28),
        ("load_torque_nm", "负载力矩", "力矩与功率", "0x6077:0x00", "f32", "N·m", 32),
        ("em_torque_nm", "电磁力矩", "力矩与功率", "0x2602:0x01", "f32", "N·m", 36),
        ("bus_voltage_v", "母线电压", "电源与温度", "0x6079:0x00", "f32", "V", 40),
        ("motor_temp_c", "电机温度", "电源与温度", "0x2603:0x01", "f32", "°C", 44),
        ("inverter_temp_c", "驱动板温度", "电源与温度", "0x2603:0x02", "f32", "°C", 48),
        ("statusword", "状态字", "状态机与故障", "0x6041:0x00", "u16", "", 52),
        ("fault_bits", "故障位图", "状态机与故障", "0x603F:0x00", "u32", "", 56),
        ("calibration_progress", "校准进度", "状态机与故障", "0x2604:0x01", "f32", "%", 60),
        ("pending_calibration_confirm", "待确认校准结果", "状态机与故障", "0x2604:0x02", "u8", "", 64),
    ];
    let txpdo: Vec<Value> = txpdo_specs
        .into_iter()
        .map(|(id, label, grp, idx, ty, unit, off)| {
            json!({
                "id": id,
                "name": id,
                "label": label,
                "group": grp,
                "type": ty,
                "unit": unit,
                "writable": false,
                "binding": {
                    "symbol": format!("g_pdo_tx.{id}"),
                    "mailboxOffset": 64 + off,
                    "index": idx
                }
            })
        })
        .collect();

    let rxpdo_specs = [
        ("controlword", "控制字", "运行指令", "0x6040:0x00", "u16", "", json!(6), 0u32),
        ("mode", "控制模式", "运行指令", "0x6060:0x00", "i8", "", json!(9), 2),
        ("target", "目标给定", "运行指令", "0x2700:0x01", "f32", "", json!(0.0), 4),
        ("velocity_ff", "速度前馈", "运行指令", "0x60B1:0x00", "f32", "rad/s", json!(0.0), 8),
        ("torque_ff", "前馈电流", "运行指令", "0x60B2:0x00", "f32", "A", json!(0.0), 12),
        ("cal_command", "校准控制字", "辨识与校准", "0x2701:0x01", "u16", "", json!(0), 16),
        ("cal_confirm", "校准确认字", "辨识与校准", "0x2701:0x02", "u8", "", json!(0), 18),
    ];
    let rxpdo: Vec<Value> = rxpdo_specs
        .into_iter()
        .map(|(id, label, grp, idx, ty, unit, def, off)| {
            json!({
                "id": id,
                "name": id,
                "label": label,
                "group": grp,
                "type": ty,
                "unit": unit,
                "defaultValue": def,
                "writable": true,
                "binding": {
                    "symbol": format!("g_pdo_rx.{id}"),
                    "mailboxOffset": off,
                    "index": idx
                }
            })
        })
        .collect();

    // Control mode options configured on this project
    let configured_modes = project
        .pointer("/instances/app-state/parameters/cia402Modes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mode_catalog = [
        ("pp", 1, "轮廓位置 (PP)", "点到点平滑定位"),
        ("pv", 3, "轮廓速度 (PV)", "平滑加减速定速旋转"),
        ("pt", 4, "轮廓力矩 (PT)", "斜坡平滑力矩输出"),
        ("hm", 6, "自动回零 (HM)", "寻找机械零点"),
        ("csp", 8, "同步位置 (CSP)", "高频实时位置跟随"),
        ("csv", 9, "同步速度 (CSV)", "高频实时调速试转"),
        ("cst", 10, "力矩/电流 (CST)", "直接控制转矩电流"),
        ("pd", -128, "柔顺力位混合 (PD)", "关节阻抗控制"),
        ("asc", -124, "主动短路制动 (ASC)", "电磁阻尼刹车"),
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
        mode_options.push(json!({"value": 10, "label": "力矩/电流 (CST)", "note": "直接控制转矩电流"}));
        mode_options.push(json!({"value": 9, "label": "同步速度 (CSV)", "note": "高频实时调速试转"}));
        mode_options.push(json!({"value": 8, "label": "同步位置 (CSP)", "note": "高频实时位置跟随"}));
    }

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

    // Declarative state-machine calibration & identification workflows (zero motor hardcoding in rtlink!)
    let workflows = vec![
        json!({
            "id": "electrical_zero",
            "title": "电角度零位校准",
            "subtitle": "注入微弱定位电流自动对齐编码器电角度零点（电机会轻微摆动，请保持空载）",
            "onStart": {
                "writes": { "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 1 },
                "openScopeTab": "live-electrical_zero"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 1,
                "timeoutSeconds": 30.0,
                "captureScatter": { "xChannel": "electrical_angle_rad", "yChannel": "motor_position_rad" },
                "previewScopeModel": "model-electrical_zero"
            },
            "onConfirm": {
                "label": "写入 Flash",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 0 },
                "commitScopeModel": "model-electrical_zero"
            },
            "onDiscard": {
                "label": "放弃回滚",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 0 }
            }
        }),
        json!({
            "id": "encoder_joint",
            "title": "编码器偏心与非线性标定",
            "subtitle": "匀速旋转一整圈自动拟合编码器安装偏心误差表（请确保轴端可自由旋转）",
            "onStart": {
                "writes": { "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 2 },
                "openScopeTab": "live-encoder_joint"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 1,
                "timeoutSeconds": 45.0,
                "captureScatter": { "xChannel": "motor_position_rad", "yChannel": "electrical_angle_rad" },
                "previewScopeModel": "model-encoder_joint"
            },
            "onConfirm": {
                "label": "写入 Flash",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 0 },
                "commitScopeModel": "model-encoder_joint"
            },
            "onDiscard": {
                "label": "放弃回滚",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 0 }
            }
        }),
        json!({
            "id": "friction_id",
            "title": "库仑与粘滞摩擦辨识",
            "subtitle": "电机将在多组转速下空载运行，请确保输出轴悬空无遮挡",
            "onStart": {
                "writes": { "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 4 },
                "openScopeTab": "live-friction_id"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 1,
                "timeoutSeconds": 45.0,
                "captureScatter": { "xChannel": "output_speed_rad_s", "yChannel": "iq_a" },
                "previewScopeModel": "model-friction_id"
            },
            "onConfirm": {
                "label": "写入 Flash",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 0 },
                "commitScopeModel": "model-friction_id"
            },
            "onDiscard": {
                "label": "放弃回滚",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 0 }
            }
        }),
        json!({
            "id": "torque_ripple",
            "title": "负载力矩倍频辨识",
            "subtitle": "辨识齿槽与减速器周期性力矩脉动谐波，提升低速平顺度",
            "onStart": {
                "writes": { "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 8 },
                "openScopeTab": "live-torque_ripple"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 1,
                "timeoutSeconds": 45.0,
                "captureScatter": { "xChannel": "output_position_rad", "yChannel": "iq_a" },
                "previewScopeModel": "model-torque_ripple"
            },
            "onConfirm": {
                "label": "写入 Flash",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 0 },
                "commitScopeModel": "model-torque_ripple"
            },
            "onDiscard": {
                "label": "放弃回滚",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 0 }
            }
        }),
        json!({
            "id": "output_zero",
            "title": "输出轴编码器标零",
            "subtitle": "将当前机械姿态记为输出轴零度参考位置（电机不会转动）",
            "onStart": {
                "writes": { "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 16 },
                "openScopeTab": "live-output_zero"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 1,
                "timeoutSeconds": 15.0,
                "captureScatter": null,
                "previewScopeModel": "model-output_zero"
            },
            "onConfirm": {
                "label": "写入 Flash",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 0 },
                "commitScopeModel": "model-output_zero"
            },
            "onDiscard": {
                "label": "放弃回滚",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 0 }
            }
        }),
        json!({
            "id": "load_torque_zero",
            "title": "力矩传感器标零",
            "subtitle": "在无外力状态下自动消除力矩传感器零点漂移（请勿触碰输出轴）",
            "onStart": {
                "writes": { "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 32 },
                "openScopeTab": "live-load_torque_zero"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 1,
                "timeoutSeconds": 15.0,
                "captureScatter": null,
                "previewScopeModel": "model-load_torque_zero"
            },
            "onConfirm": {
                "label": "写入 Flash",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 0 },
                "commitScopeModel": "model-load_torque_zero"
            },
            "onDiscard": {
                "label": "放弃回滚",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 0 }
            }
        }),
    ];

    json!({
        "schema": SCHEMA_RTLINK_V3,
        "name": name,
        "description": format!("{name} ({mcu}) 自动生成的通用设备运行描述包"),
        "companionScopeProfile": format!("{safe_name}.rtscope.json"),
        "connection": {
            "transport": "jlink",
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

/// Writes `<NAME>.rtlink.json` while preserving any existing user `"custom"` block on disk.
pub fn write_rtlink_profile(
    output_dir: &Path,
    project: &Value,
    elf_relative: Option<&str>,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let safe_name =
        crate::rtscope_profile::safe_stem_name(project["name"].as_str().unwrap_or("project"));
    let path = output_dir.join(format!("{safe_name}.rtlink.json"));
    let mut profile = build_rtlink_profile(project, elf_relative);

    if let Ok(existing_bytes) = std::fs::read(&path)
        && let Ok(existing_doc) = serde_json::from_slice::<Value>(&existing_bytes)
        && existing_doc.get("custom").is_some_and(Value::is_object)
    {
        profile["custom"] = existing_doc["custom"].clone();
    }

    let bytes = serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Writes `<NAME>.rtstudio.json` (`rtstudio-workbench/v1`) inheriting the joint-module template,
/// while preserving any existing user `"extends"`, `"overrides"`, and `"custom"` blocks on disk.
pub fn write_rtstudio_profile(output_dir: &Path, project: &Value) -> Result<PathBuf, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let name = project["name"].as_str().unwrap_or("project");
    let safe_name = crate::rtscope_profile::safe_stem_name(name);
    let path = output_dir.join(format!("{safe_name}.rtstudio.json"));

    let mut doc = json!({
        "schema": "rtstudio-workbench/v1",
        "name": name,
        "extends": "../../configuration/templates/joint-module.rtstudio.json",
        "project": format!("{safe_name}.rtcode.json"),
        "rtlinkProfile": format!("{safe_name}.rtlink.json"),
        "rtscopeProfile": format!("{safe_name}.rtscope.json"),
        "overrides": {},
        "custom": {}
    });

    if let Ok(existing_bytes) = std::fs::read(&path)
        && let Ok(existing_doc) = serde_json::from_slice::<Value>(&existing_bytes)
    {
        if let Some(ext) = existing_doc.get("extends").and_then(Value::as_str)
            && !ext.is_empty()
        {
            doc["extends"] = json!(ext);
        }
        if existing_doc.get("overrides").is_some_and(Value::is_object) {
            doc["overrides"] = existing_doc["overrides"].clone();
        }
        if existing_doc.get("custom").is_some_and(Value::is_object) {
            doc["custom"] = existing_doc["custom"].clone();
        }
    }

    let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Writes `<NAME>.rtstudio.json` (v1), `<NAME>.rtlink.json` (v3), and `<NAME>.rtscope.json` (v1) to `output_dir`,
/// preserving each file's custom/override blocks, and notifies running local `rtlink` & `rtscope` daemons.
pub fn write_companion_profiles_and_notify(
    output_dir: &Path,
    project: &Value,
    elf_relative: Option<&str>,
) -> Result<(PathBuf, PathBuf), String> {
    let _ = write_rtstudio_profile(output_dir, project);
    let scope_path = crate::rtscope_profile::write_rtscope_profile(output_dir, project)?;
    let link_path = write_rtlink_profile(output_dir, project, elf_relative)?;
    notify_local_daemons(Some(&link_path), None, Some(&scope_path), None);
    Ok((link_path, scope_path))
}

fn send_daemon_rpc(disc_file: &Path, method: &str, params: Value) {
    let Ok(bytes) = std::fs::read(disc_file) else {
        return;
    };
    let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(port) = doc["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
        return;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(80),
    ) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
    let msg = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    });
    if writeln!(stream, "{msg}").is_ok() && stream.flush().is_ok() {
        let mut reader = BufReader::new(stream);
        let mut ack = String::new();
        let _ = reader.read_line(&mut ack);
    }
}

/// Autonomous background direct link (`rtcode` -> `rtscope` & `rtlink` over local service discovery).
/// Zero GUI involvement required: works identically in headless CLI and `rtstudio` GUI mode.
pub fn notify_local_daemons(
    rtlink_path: Option<&Path>,
    rtlink_inline: Option<&Value>,
    rtscope_path: Option<&Path>,
    rtscope_inline: Option<&Value>,
) {
    let scope_disc = std::env::temp_dir()
        .join("rtscope")
        .join("rtscope-daemon.json");
    if let Some(p) = rtscope_path.filter(|p| p.is_file()) {
        send_daemon_rpc(
            &scope_disc,
            "scope.load_profile",
            json!({ "path": p.display().to_string() }),
        );
    } else if let Some(inline) = rtscope_inline {
        send_daemon_rpc(
            &scope_disc,
            "scope.apply_profile",
            json!({ "profile": inline }),
        );
    }

    let link_disc = std::env::temp_dir()
        .join("rtlink")
        .join("sessions")
        .join("rtlink-daemon.json");
    if let Some(p) = rtlink_path.filter(|p| p.is_file()) {
        send_daemon_rpc(
            &link_disc,
            "profile.load",
            json!({ "path": p.display().to_string() }),
        );
    } else if let Some(inline) = rtlink_inline {
        send_daemon_rpc(
            &link_disc,
            "profile.apply",
            json!({ "profile": inline }),
        );
    }
}
