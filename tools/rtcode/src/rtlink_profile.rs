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
        "algo-current" => ("算法", "电流环".into(), None),
        "algo-modulation" => ("算法", "调制器".into(), None),
        "algo-observer" => ("算法", "观测器".into(), None),
        "algo-filter" => ("算法", "滤波器".into(), None),
        "algo-compensator" => ("算法", "补偿器".into(), None),
        "app-scheduler" => ("应用", "调度器".into(), None),
        "app-state" => ("应用", "状态机".into(), None),
        "app-control" => {
            let sec = if key.starts_with("position") && key != "positionFeedback" {
                Some("位置环")
            } else if key.starts_with("speed") && key != "speedFeedback" {
                Some("速度环")
            } else if key.starts_with("torque") || key.starts_with("vibrationDamping") {
                Some("力矩环")
            } else if key.starts_with("pd") {
                Some("PD环")
            } else if matches!(
                key,
                "ifCurrentA" | "vfVoltsPerHz" | "vfBoostV" | "openLoopAccelerationRadS2"
            ) {
                Some("开环调试")
            } else {
                Some("反馈来源")
            };
            ("算法", "控制环".into(), sec)
        }
        "app-communication" => ("应用", "通信".into(), None),
        "app-calibration" => {
            let sec = if key.starts_with("nonlinear") {
                Some("编码器标定")
            } else if key.starts_with("electricalZero") {
                Some("电角度零位校准")
            } else if key.starts_with("friction") {
                Some("摩擦辨识")
            } else if key.starts_with("ripple") {
                Some("负载力矩倍频辨识")
            } else {
                None
            };
            ("算法", "校准".into(), sec)
        }
        "app-fault" => ("应用", "故障".into(), None),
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
        "控制环",
        "调制器",
        "观测器",
        "滤波器",
        "补偿器",
        "校准",
        "调度器",
        "状态机",
        "通信",
        "故障",
    ]
    .iter()
    .position(|g| *g == group)
    .unwrap_or(20);
    let s_rank = [
        "电机参数",
        "减速器参数",
        "编码器",
        "力矩传感器",
        "电流采样",
        "电压采样",
        "PWM",
        "栅极驱动器",
        "反馈来源",
        "力矩环",
        "速度环",
        "位置环",
        "PD环",
        "开环调试",
        "磁链观测器",
        "滑模观测器",
        "负载力矩扰动观测器",
        "温度低通滤波器",
        "负载力矩低通滤波器",
        "负载力矩动态陷波器",
        "摩擦补偿",
        "负载力矩倍频",
        "负载力矩动态惯量",
        "编码器标定",
        "电角度零位校准",
        "摩擦辨识",
        "负载力矩倍频辨识",
        "任务频率",
    ]
    .iter()
    .position(|s| *s == section)
    .unwrap_or(30);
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

fn build_diagnostics_descriptor(project: &Value, parameters_addr: &str) -> Value {
    let hw_periph = &project["instances"]["hw-peripherals"]["parameters"];
    let board_periph = &project["board"]["peripheralSettings"];
    let pwm_hz = board_periph["pwmHz"]
        .as_f64()
        .or_else(|| hw_periph["pwmHz"].as_f64())
        .or_else(|| project["board"]["power"]["pwmHz"].as_f64())
        .unwrap_or(20000.0)
        .max(100.0);
    let divider = board_periph["currentLoopDivider"]
        .as_f64()
        .or_else(|| hw_periph["currentLoopDivider"].as_f64())
        .unwrap_or(1.0)
        .max(1.0);
    let foc_hz = (pwm_hz / divider).round().max(100.0) as u32;
    let period_us = 1_000_000.0 / f64::from(foc_hz);
    let budget_us = (period_us * 0.80 * 100.0).round() / 100.0;

    let hw_drv = &project["instances"]["hw-drivers"]["parameters"];
    let enc_v3 = &project["actuator"]["sensors"]["motorEncoder"];
    let out_enc_v3 = &project["actuator"]["sensors"]["outputEncoder"];
    let motor_enc_present = enc_v3["encoderCapability"]
        .as_str()
        .or_else(|| hw_drv["encoderCapability"].as_str())
        == Some("present");
    let output_enc_present = out_enc_v3["outputEncoderCapability"]
        .as_str()
        .or_else(|| hw_drv["outputEncoderCapability"].as_str())
        == Some("present");
    let enc_present = motor_enc_present || output_enc_present;
    let enc_vendor = if motor_enc_present {
        enc_v3["motorEncoderVendor"]
            .as_str()
            .or_else(|| hw_drv["motorEncoderVendor"].as_str())
            .unwrap_or("")
    } else {
        out_enc_v3["outputEncoderVendor"]
            .as_str()
            .or_else(|| hw_drv["outputEncoderVendor"].as_str())
            .unwrap_or("")
    };
    let enc_model_str = if motor_enc_present {
        enc_v3["motorEncoderModel"]
            .as_str()
            .or_else(|| hw_drv["motorEncoderModel"].as_str())
            .unwrap_or("")
    } else {
        out_enc_v3["outputEncoderModel"]
            .as_str()
            .or_else(|| hw_drv["outputEncoderModel"].as_str())
            .unwrap_or("")
    };
    let (enc_name, enc_model_id) =
        if enc_vendor.eq_ignore_ascii_case("gongwang") || enc_model_str.contains("GW") {
            ("弓望编码器", 1u8)
        } else if enc_vendor.eq_ignore_ascii_case("jingang") || enc_model_str.contains("JG") {
            ("金刚编码器", 2u8)
        } else {
            ("编码器", 0u8)
        };
    let enc_hz = enc_v3["motorEncoderRateHz"]
        .as_u64()
        .or_else(|| hw_drv["motorEncoderRateHz"].as_u64())
        .or_else(|| out_enc_v3["outputEncoderRateHz"].as_u64())
        .or_else(|| hw_drv["outputEncoderRateHz"].as_u64())
        .unwrap_or(u64::from(foc_hz));

    let trq_v3 = &project["actuator"]["sensors"]["torqueSensor"];
    let trq_present = trq_v3["torqueCapability"]
        .as_str()
        .or_else(|| hw_drv["torqueCapability"].as_str())
        == Some("present");
    let trq_vendor = trq_v3["torqueVendor"]
        .as_str()
        .or_else(|| hw_drv["torqueVendor"].as_str())
        .unwrap_or("");
    let trq_model_str = trq_v3["torqueSensorModel"]
        .as_str()
        .or_else(|| hw_drv["torqueSensorModel"].as_str())
        .unwrap_or("");
    let (trq_name, trq_model_id) = if trq_vendor.eq_ignore_ascii_case("kunwei")
        || trq_model_str.to_ascii_uppercase().contains("KW")
    {
        ("昆维力矩传感器", 2u8)
    } else if trq_vendor.eq_ignore_ascii_case("xinjingcheng")
        || trq_model_str.to_ascii_uppercase().contains("XJC")
    {
        ("鑫精诚力矩传感器", 3u8)
    } else if trq_vendor.eq_ignore_ascii_case("songminghe")
        || trq_model_str.to_ascii_uppercase().contains("SMH")
    {
        ("松铭禾力矩传感器", 4u8)
    } else {
        ("蓝点力矩传感器", 1u8)
    };
    let trq_hz = trq_v3["torqueRateHz"]
        .as_u64()
        .or_else(|| hw_drv["torqueRateHz"].as_u64())
        .unwrap_or(1000);

    let faults: Vec<Value> = crate::firmware::policy::firmware_policy::FAULTS
        .iter()
        .map(|(bit, id, title)| {
            json!({
                "bit": *bit,
                "id": *id,
                "title": *title,
                "category": crate::firmware::policy::firmware_policy::fault_category(id)
            })
        })
        .collect();

    let alert_codes = json!({
        "1": "无感启动超时: 观测器未达到切换条件",
        "3": "无感观测器失锁: 角度或速度反馈无效",
        "4": "无感参数或采样周期无效",
        "11": "高频注入定位超时: 未取得稳定的转子位置信号",
        "12": "高频注入极性检测失败: 正反向响应差异不足",
        "13": "高频注入失锁: 定位信号过弱或相位波动过大"
    });

    let mut drivers = Vec::new();
    if enc_present {
        drivers.push(json!({
            "slot": 0,
            "id": "encoder",
            "name": enc_name,
            "model": enc_model_id,
            "present": true,
            "reportHz": enc_hz,
            "models": {
                "1": "弓望编码器",
                "2": "金刚编码器"
            },
            "statusBits": {
                "1": [
                    { "mask": 1, "text": "电机超速", "faultMask": 1u32 << 21 },
                    { "mask": 4, "text": "电机端气隙异常(过近或过远)", "faultMask": 1u32 << 22 },
                    { "mask": 16, "text": "编码器过温(超过 125 °C)", "faultMask": 1u32 << 23 }
                ]
            }
        }));
    }
    if trq_present {
        drivers.push(json!({
            "slot": 1,
            "id": "torque_sensor",
            "name": trq_name,
            "model": trq_model_id,
            "present": true,
            "reportHz": trq_hz,
            "defaultFaultMask": (1u32 << 26) | (1u32 << 27),
            "models": {
                "1": "蓝点力矩传感器",
                "2": "昆维力矩传感器",
                "3": "鑫精诚力矩传感器",
                "4": "松铭禾力矩传感器"
            },
            "statusBits": {
                "2": [
                    { "mask": 2, "text": "传感器过热" },
                    { "mask": 4, "text": "传感器内部 CRC 校验错误" },
                    { "mask": 8, "text": "VIN 与 GND 短路" },
                    { "mask": 16, "text": "VIN 开路或与 VREF 短路" },
                    { "mask": 32, "text": "VIP 与 GND 短路" },
                    { "mask": 64, "text": "VIP 开路或与 VREF 短路" },
                    { "mask": 128, "text": "传感器内部通信中断" }
                ]
            }
        }));
    }

    json!({
        "modalTitle": "状态",
        "note": "",
        "parametersAddress": parameters_addr,
        "ethercatPdoStart": "0x2080",
        "timing": {
            "title": "FOC 状态",
            "frequencyHz": foc_hz,
            "periodUs": (period_us * 100.0).round() / 100.0,
            "budgetUs": budget_us
        },
        "alertCodes": alert_codes,
        "drivers": drivers,
        "faults": faults
    })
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

    // Extract SDO parameter dictionary strictly aligned with Configuration Page Cards!
    let mut sdo_entries = Vec::new();
    let mut sdo_offset: u32 = 0;
    let catalog = crate::configuration::catalog();
    let control_loops: Vec<&str> = project["instances"]["app-control"]["parameters"]["controlLoops"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let cal_procs: Vec<&str> = project["instances"]["app-calibration"]["parameters"]["procedures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();

    if let Some(modules) = catalog["modules"].as_array() {
        for (mod_idx, module) in modules.iter().enumerate() {
            let mod_id = module["id"].as_str().unwrap_or("");
            // `hw-platform` (clock/flash/core exceptions), `hw-peripherals` (handled under `驱动板` cards),
            // and `app-params` have no standalone SDO tuning card.
            if matches!(mod_id, "hw-platform" | "hw-peripherals" | "app-params") {
                continue;
            }
            let required = module["required"].as_bool().unwrap_or(false);
            let mod_enabled = project["instances"][mod_id]["enabled"]
                .as_bool()
                .unwrap_or(required);
            if !mod_enabled {
                continue;
            }
            let group_title = crate::configuration::label(&module["title"]);
            let inst_params = &project["instances"][mod_id]["parameters"];

            // `algo-observer`, `algo-filter`, and `algo-compensator` render ONLY their active compiled child cards!
            if matches!(mod_id, "algo-observer" | "algo-filter" | "algo-compensator") {
                if mod_id == "algo-observer" {
                    let sl_kind = crate::sensorless::selection(project);
                    if sl_kind != "none" {
                        let startup = inst_params["sensorlessStartup"]
                            .as_str()
                            .unwrap_or("forced");
                        let active_child = inst_params["children"]
                            .as_array()
                            .and_then(|arr| arr.iter().find(|c| c["type"].as_str() == Some(sl_kind)));
                        let pll_bw = active_child
                            .and_then(|c| c["parameters"]["pllBandwidthHz"].as_f64())
                            .unwrap_or(50.0);
                        let smo_gain = active_child
                            .and_then(|c| c["parameters"]["gain"].as_f64())
                            .unwrap_or(5.0);

                        let mut sl_specs: Vec<(&str, &str, &str, f64, bool)> = Vec::new();
                        if sl_kind == "smo" {
                            sl_specs.push(("smo_gain", "滑模注入幅值", "V", smo_gain, true));
                        }
                        sl_specs.push(("pll_bandwidth_hz", "锁相环带宽", "Hz", pll_bw, true));
                        if startup == "forced" {
                            sl_specs.push((
                                "startup_current_a",
                                "强拖电流",
                                "A",
                                inst_params["startupCurrentA"].as_f64().unwrap_or(1.2),
                                true,
                            ));
                        }
                        sl_specs.push((
                            "handoff_electrical_hz",
                            "切换电频率",
                            "Hz",
                            inst_params["handoffElectricalHz"].as_f64().unwrap_or(20.0),
                            true,
                        ));
                        sl_specs.push((
                            "startup_acceleration_hz_s",
                            "启动加速度",
                            "Hz/s",
                            inst_params["startupAccelerationHzS"].as_f64().unwrap_or(10.0),
                            true,
                        ));
                        sl_specs.push((
                            "handoff_time_ms",
                            "切换时长",
                            "ms",
                            inst_params["handoffTimeMs"].as_f64().unwrap_or(500.0),
                            true,
                        ));
                        if startup == "hfi" {
                            sl_specs.push((
                                "hfi_frequency_hz",
                                "注入频率",
                                "Hz",
                                inst_params["hfiFrequencyHz"].as_f64().unwrap_or(2000.0),
                                true,
                            ));
                            sl_specs.push((
                                "hfi_voltage_v",
                                "注入电压",
                                "V",
                                inst_params["hfiVoltageV"].as_f64().unwrap_or(1.0),
                                true,
                            ));
                            sl_specs.push((
                                "hfi_polarity_current_a",
                                "极性检测电流",
                                "A",
                                inst_params["hfiPolarityCurrentA"].as_f64().unwrap_or(0.5),
                                true,
                            ));
                        }
                        for (s_idx, (s_key, s_lbl, s_unit, s_val, s_excl)) in
                            sl_specs.into_iter().enumerate()
                        {
                            let cur_offset = sdo_offset;
                            sdo_offset += 4;
                            let index_code = 0x2200u16.saturating_add(s_idx as u16);
                            let mut entry_obj = json!({
                                "id": format!("algo-observer.sensorless.{s_key}"),
                                "name": s_key,
                                "label": s_lbl,
                                "layer": "算法",
                                "group": "观测器",
                                "section": "无感控制",
                                "type": "f32",
                                "unit": s_unit,
                                "min": 0.0,
                                "max": Value::Null,
                                "writable": true,
                                "defaultValue": s_val,
                                "options": {},
                                "binding": {
                                    "symbol": format!("g_sdo.algo_observer.sensorless.{s_key}"),
                                    "mailboxOffset": 512 + cur_offset,
                                    "index": format!("0x{index_code:04X}:0x00")
                                }
                            });
                            if s_excl {
                                entry_obj["exclusiveMin"] = json!(true);
                            }
                            sdo_entries.push(entry_obj);
                        }
                    }
                }
                if let Some(children) = inst_params["children"].as_array() {
                    for (c_idx, child) in children.iter().enumerate() {
                        if child["compiled"].as_bool() == Some(false)
                            || child["enabled"].as_bool() == Some(false)
                        {
                            continue;
                        }
                        let kind = child["type"].as_str().unwrap_or("");
                        // `flux` and `smo` are folded into `无感控制` above
                        if mod_id == "algo-observer" && matches!(kind, "flux" | "smo") {
                            continue;
                        }
                        // `angle_delay` belongs to `电流环` and `current_calibration` belongs to `驱动板 -> 电流采样`
                        if mod_id == "algo-compensator"
                            && matches!(kind, "angle_delay" | "current_calibration")
                        {
                            continue;
                        }
                        let c_def = crate::configuration::child_definition(mod_id, kind);
                        let card_title = {
                            let schema_t = crate::configuration::label(&c_def["title"]).to_owned();
                            if !schema_t.is_empty() {
                                schema_t
                            } else {
                                child["name"].as_str().unwrap_or(kind).to_owned()
                            }
                        };
                        let (_, canon_group, _) = classify_sdo_entry(mod_id, "", &group_title);
                        if let Some(fields) = c_def["fields"].as_array() {
                            for (f_idx, field) in fields.iter().enumerate() {
                                if field["hidden"] == true {
                                    continue;
                                }
                                let f_key = field["key"].as_str().unwrap_or("");
                                if f_key.is_empty() {
                                    continue;
                                }
                                let raw_val = child["parameters"]
                                    .get(f_key)
                                    .cloned()
                                    .or_else(|| field.get("defaultValue").cloned())
                                    .unwrap_or(Value::Null);
                                if raw_val.is_null() {
                                    continue;
                                }
                                let f_ty = field["type"].as_str().unwrap_or("number");
                                let data_type = match f_ty {
                                    "integer" => "i32",
                                    "boolean" => "u8",
                                    "select" => "i32",
                                    _ => "f32",
                                };
                                let mut enum_labels = serde_json::Map::new();
                                let def_val = if f_ty == "boolean" {
                                    enum_labels.insert("1".into(), Value::String("启用".into()));
                                    enum_labels.insert("0".into(), Value::String("禁用".into()));
                                    json!(if raw_val.as_bool().unwrap_or(false) { 1 } else { 0 })
                                } else {
                                    raw_val
                                };
                                let (clean_min, exclusive_min) =
                                    match field.get("min").and_then(Value::as_f64) {
                                        Some(m) if m > 0.0 && m < 1e-9 => (json!(0.0), true),
                                        Some(m) => {
                                            (json!(m), field["exclusiveMin"].as_bool() == Some(true))
                                        }
                                        None => (Value::Null, false),
                                    };
                                let clean_max = field
                                    .get("max")
                                    .and_then(Value::as_f64)
                                    .map(|m| if m.abs() < 1e-9 { json!(0.0) } else { json!(m) })
                                    .unwrap_or(Value::Null);
                                let index_code = 0x2200u16.saturating_add(
                                    (mod_idx as u16) * 0x40
                                        + (c_idx as u16) * 0x10
                                        + (f_idx as u16),
                                );
                                let cur_offset = sdo_offset;
                                sdo_offset += 4;
                                let mut entry_obj = json!({
                                    "id": format!("{mod_id}.{kind}.{f_key}"),
                                    "name": f_key,
                                    "label": crate::configuration::label(&field["label"]),
                                    "layer": "算法",
                                    "group": canon_group,
                                    "section": card_title,
                                    "type": data_type,
                                    "unit": field["unit"].as_str().unwrap_or(""),
                                    "min": clean_min,
                                    "max": clean_max,
                                    "writable": true,
                                    "defaultValue": def_val,
                                    "options": enum_labels,
                                    "binding": {
                                        "symbol": format!("g_sdo.{}.{}.{}", mod_id.replace('-', "_"), kind, f_key),
                                        "mailboxOffset": 512 + cur_offset,
                                        "index": format!("0x{index_code:04X}:0x00")
                                    }
                                });
                                if exclusive_min {
                                    entry_obj["exclusiveMin"] = json!(true);
                                }
                                sdo_entries.push(entry_obj);
                            }
                        }
                    }
                }
                continue;
            }

            if let Some(params) = module["params"].as_array() {
                for (param_idx, param) in params.iter().enumerate() {
                    if !crate::project::runtime_configuration::parameter_visible(
                        project, mod_id, param,
                    ) {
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
                    if mod_id == "app-control" {
                        // Only include parameters belonging to cards actually shown on the `控制环` page!
                        if key == "outerHz" {
                            continue;
                        }
                        if (key.starts_with("torque") || key.starts_with("vibrationDamping"))
                            && !control_loops.contains(&"torque")
                        {
                            continue;
                        }
                        if key.starts_with("speed")
                            && key != "speedFeedback"
                            && !control_loops.contains(&"speed")
                        {
                            continue;
                        }
                        if key.starts_with("position")
                            && key != "positionFeedback"
                            && !control_loops.contains(&"position")
                        {
                            continue;
                        }
                        if key.starts_with("pd") && !control_loops.contains(&"pd") {
                            continue;
                        }
                    }
                    if mod_id == "app-calibration" {
                        // Only include parameters belonging to calibration cards actually selected!
                        let keep_cal = if key.starts_with("electricalZero") {
                            cal_procs.contains(&"electrical_zero")
                        } else if key.starts_with("nonlinear") {
                            cal_procs.contains(&"nonlinear")
                                || cal_procs.contains(&"motor_encoder_nonlinear")
                                || cal_procs.contains(&"output_encoder_nonlinear")
                        } else if key.starts_with("friction") {
                            cal_procs.contains(&"friction")
                        } else if key.starts_with("ripple") {
                            cal_procs.contains(&"torque_ripple")
                        } else {
                            false
                        };
                        if !keep_cal {
                            continue;
                        }
                    }

                    let param_type = param["type"].as_str().unwrap_or("number");
                    if !matches!(param_type, "number" | "integer" | "boolean" | "select") {
                        continue;
                    }
                    let mut raw_default = inst_params
                        .get(key)
                        .cloned()
                        .or_else(|| param.get("defaultValue").cloned())
                        .unwrap_or(Value::Null);
                    if raw_default.is_null()
                        || matches!(raw_default.as_str(), Some("unselected" | "unconfirmed"))
                    {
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

            // Mandatory `角度延迟补偿` inside `电流环` card
            if mod_id == "algo-current" {
                let cyc = project["instances"]["algo-compensator"]["parameters"]["children"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|c| c["type"].as_str() == Some("angle_delay")))
                    .and_then(|ad| ad["parameters"]["delayCycles"].as_f64())
                    .unwrap_or(1.5);
                let cur_offset = sdo_offset;
                sdo_offset += 4;
                sdo_entries.push(json!({
                    "id": "algo-current.angleDelayCycles",
                    "name": "angleDelayCycles",
                    "label": "角度延迟补偿",
                    "layer": "算法",
                    "group": "电流环",
                    "type": "f32",
                    "unit": "周期",
                    "min": 0.0,
                    "max": Value::Null,
                    "writable": true,
                    "defaultValue": cyc,
                    "options": {},
                    "binding": {
                        "symbol": "g_sdo.algo_current.angleDelayCycles",
                        "mailboxOffset": 512 + cur_offset,
                        "index": "0x20EF:0x00"
                    }
                }));
            }
        }
    }

    // Active actuator `电机参数` & `减速器参数` cards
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
        ("0x2500:0x09", "actuator.rated_speed_rpm", "/motor/ratedSpeedRpm", "额定速度", "电机参数", "f32", "rpm", Some(0.0), true),
        ("0x2500:0x0A", "actuator.max_speed_rpm", "/motor/maxSpeedRpm", "峰值速度", "电机参数", "f32", "rpm", Some(0.0), true),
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

    // Active driver board `电流采样`, `电压采样`, and `PWM` cards (no duplicate `hw-peripherals` entries!)
    let drv = crate::model::active_equipment(project, "drivers");
    let hw_periph = &project["instances"]["hw-peripherals"]["parameters"];
    for (idx, id, drv_ptr, periph_key, label, section, ty, unit, min_v, excl) in [
        ("0x2510:0x01", "board.max_current_a", "/maxCurrentA", None, "最大采样电流", "电流采样", "f32", "A", Some(0.0), true),
        ("0x2510:0x02", "board.shunt_resistance_ohm", "/shuntResistanceOhm", None, "采样电阻", "电流采样", "f32", "Ω", Some(0.0), true),
        ("0x2510:0x03", "board.current_amp_gain", "/currentAmplifierGain", Some("currentGain"), "电流运放增益", "电流采样", "f32", "倍", Some(0.0), true),
        ("0x2510:0x04", "board.phase_current_scale_a", "/phaseCurrentScale", None, "相电流满量程", "电流采样", "f32", "A", Some(0.0), true),
        ("0x2510:0x05", "board.adc_bits", "/adcBits", Some("adcBits"), "ADC 有效位数", "电流采样", "i32", "bit", Some(1.0), false),
        ("0x2511:0x01", "board.bus_voltage_v", "/busVoltageV", Some("busVoltageV"), "母线标称电压", "电压采样", "f32", "V", Some(0.0), true),
        ("0x2511:0x02", "board.bus_voltage_scale", "/busVoltageScale", None, "母线电压转换系数", "电压采样", "f32", "V/V", Some(0.0), true),
        ("0x2511:0x03", "board.terminal_voltage_scale", "/terminalVoltageScale", None, "端电压转换系数", "电压采样", "f32", "V/V", Some(0.0), true),
        ("0x2512:0x01", "board.pwm_hz", "/pwmHz", Some("pwmHz"), "PWM 载波频率", "PWM", "f32", "Hz", Some(1000.0), false),
        ("0x2512:0x02", "board.current_loop_divider", "/currentLoopDivider", Some("currentLoopDivider"), "电流环分频", "PWM", "i32", "", Some(1.0), false),
        ("0x2512:0x03", "board.deadtime_ns", "/deadtimeNs", Some("deadtimeNs"), "死区时间", "PWM", "f32", "ns", Some(0.0), false),
    ] {
        let def_opt = drv
            .pointer(drv_ptr)
            .filter(|v| !v.is_null())
            .cloned()
            .or_else(|| {
                periph_key.and_then(|pk| hw_periph.get(pk).filter(|v| !v.is_null()).cloned())
            });
        let Some(def_val) = def_opt else {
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

    // If `每次使能前采集零偏` is enabled on `电流采样`, include its parameters under `电流采样`
    if let Some(cc) = project["instances"]["algo-compensator"]["parameters"]["children"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|c| c["type"].as_str() == Some("current_calibration"))
        })
        && cc["compiled"].as_bool() != Some(false)
        && cc["enabled"].as_bool() == Some(true)
        && cc["parameters"]["captureOnEnable"].as_bool() == Some(true)
        && let Some(dur) = hw_periph["adcOffsetDurationMs"].as_f64()
    {
        let cur_offset = sdo_offset;
        sdo_offset += 4;
        sdo_entries.push(json!({
            "id": "board.adc_offset_duration_ms",
            "name": "adcOffsetDurationMs",
            "label": "零偏采样时长",
            "layer": "硬件",
            "group": "驱动板",
            "section": "电流采样",
            "type": "f32",
            "unit": "ms",
            "min": 0.1,
            "max": Value::Null,
            "writable": false,
            "defaultValue": dur,
            "options": {},
            "binding": {
                "symbol": "g_sdo.board.adc_offset_duration_ms",
                "mailboxOffset": 512 + cur_offset,
                "index": "0x2510:0x06"
            }
        }));
    }

    // Active periodic scheduler task frequencies from `实时调度任务` card on `调度器` page
    if let Some(tasks) = project["design"]["schedule"]["tasks"].as_array() {
        for (t_idx, t) in tasks.iter().enumerate() {
            let tid = t["id"].as_str().unwrap_or("");
            if tid == "current" || t["trigger"].as_str() == Some("current") {
                continue;
            }
            let Some(hz) = t["frequencyHz"].as_f64().filter(|v| *v > 0.0) else {
                continue;
            };
            let raw_tname = t["name"].as_str().unwrap_or(tid);
            let tname = if tid == "diagnostics" {
                "故障检测"
            } else {
                raw_tname
            };
            let (min_hz, max_hz) = match tid {
                "temperature" => (1.0, 1000.0),
                "sound" => (100.0, 2000.0),
                _ => (1.0, 50_000.0),
            };
            let cur_offset = sdo_offset;
            sdo_offset += 4;
            sdo_entries.push(json!({
                "id": format!("app-scheduler.task_{tid}_hz"),
                "name": format!("task_{tid}_hz"),
                "label": format!("{tname}频率"),
                "layer": "应用",
                "group": "调度器",
                "section": "调度任务",
                "type": "f32",
                "unit": "Hz",
                "min": min_hz,
                "max": max_hz,
                "writable": false,
                "defaultValue": hz,
                "options": {},
                "binding": {
                    "symbol": format!("g_sdo.app_scheduler.task_{tid}_hz"),
                    "mailboxOffset": 512 + cur_offset,
                    "index": format!("0x{:04X}:0x00", 0x2010u16.saturating_add(t_idx as u16))
                }
            }));
        }
    }
    let _ = sdo_offset;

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

    // Rated slider default bounds per control mode (`额定速度 / 额定电流 / 额定力矩`)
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

    // Control mode options configured on this project
    let configured_modes = project
        .pointer("/instances/app-state/parameters/cia402Modes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mode_catalog = [
        ("pp", 1, "PP", "轮廓位置", "rad"),
        ("pv", 3, "PV", "轮廓速度", "rad/s"),
        ("pt", 4, "PT", "轮廓力矩", "A"),
        ("hm", 6, "HM", "自动回零", ""),
        ("csp", 8, "CSP", "周期同步位置", "rad"),
        ("csv", 9, "CSV", "周期同步速度", "rad/s"),
        ("cst", 10, "CST", "周期同步力矩", "A"),
        ("pd", -128, "PD", "力位混合", "rad"),
        ("asc", -124, "ASC", "主动短路制动", ""),
    ];
    let mut mode_options = Vec::new();
    let mut mode_enum_map = serde_json::Map::new();
    for (slug, code, short, zh, unit) in mode_catalog {
        mode_enum_map.insert(code.to_string(), Value::String(short.to_owned()));
        if configured_modes.is_empty()
            || configured_modes.iter().any(|m| m.as_str() == Some(slug))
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
        mode_options.push(json!({"value": 10, "label": "CST", "note": "周期同步力矩", "unit": "A", "defaultSpan": mode_span_for_unit("A")}));
        mode_options.push(json!({"value": 9, "label": "CSV", "note": "周期同步速度", "unit": "rad/s", "defaultSpan": mode_span_for_unit("rad/s")}));
        mode_options.push(json!({"value": 8, "label": "CSP", "note": "周期同步位置", "unit": "rad", "defaultSpan": mode_span_for_unit("rad")}));
    }

    // Build TxPDO (MCU 实际反馈), RxPDO (MCU 实际收到指令), and HostCommands (上位机 / rtlink 下发指令)
    let txpdo = vec![
        // 1. 输出轴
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
        // 2. 电机轴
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
        // 3. 电流电压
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
        // 4. 温度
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
        // 5. 状态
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
        // Internal workflow polling channels (hidden from PDO UI)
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

    // RxPDO: MCU 实际接收并生效的指令 (输出轴 | 电机轴 | 电流 | 状态)
    let rxpdo = vec![
        // 1. 输出轴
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
        // 2. 电机轴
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
        // 3. 电流
        json!({
            "id": "rx_iq_a", "name": "rx_iq_a", "label": "q 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 244, "index": "0x6071:0x00" }
        }),
        // 4. 状态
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
        // Hidden internal RPC control bindings (`control.write` keys)
        json!({ "id": "controlword", "name": "controlword", "label": "控制字", "group": "状态", "type": "u16", "defaultValue": 6, "writable": true, "hidden": true, "binding": { "mailboxOffset": 32, "index": "0x6040:0x00" } }),
        json!({ "id": "mode", "name": "mode", "label": "控制模式", "group": "状态", "type": "i8", "defaultValue": 9, "writable": true, "hidden": true, "binding": { "mailboxOffset": 34, "index": "0x6060:0x00" } }),
        json!({ "id": "target", "name": "target", "label": "目标给定", "group": "输出轴", "type": "f32", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 44, "index": "0x2700:0x01" } }),
        json!({ "id": "velocity_ff", "name": "velocity_ff", "label": "速度前馈", "group": "输出轴", "type": "f32", "unit": "rad/s", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 44, "index": "0x60B1:0x00" } }),
        json!({ "id": "torque_ff", "name": "torque_ff", "label": "前馈电流", "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 48, "index": "0x60B2:0x00" } }),
        json!({ "id": "cal_command", "name": "cal_command", "label": "校准控制字", "group": "状态", "type": "u8", "defaultValue": 0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 35, "index": "0x2701:0x01" } }),
        json!({ "id": "cal_confirm", "name": "cal_confirm", "label": "校准确认字", "group": "状态", "type": "u8", "defaultValue": 0, "writable": true, "hidden": true, "binding": { "mailboxOffset": 35, "index": "0x2701:0x02" } }),
    ];

    // HostCommands: 上位机 / rtlink 当前下发的指令 (输出轴 | 电机轴 | 电流 | 状态)
    let host_commands = vec![
        // 1. 输出轴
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
        // 2. 电机轴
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
        // 3. 电流
        json!({
            "id": "cmd_iq_a", "name": "cmd_iq_a", "label": "q 轴目标电流",
            "group": "电流", "type": "f32", "unit": "A", "defaultValue": 0.0, "writable": false,
            "binding": { "mailboxOffset": 48, "index": "0x6071:0x00" }
        }),
        // 4. 状态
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

    // Declarative state-machine calibration & identification workflows aligned with active configuration!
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
                    "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 8 }
                },
                {
                    "id": "motor",
                    "label": "电机轴标定",
                    "completedMask": 2,
                    "timeoutSeconds": 195.0,
                    "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 136 }
                },
                {
                    "id": "output",
                    "label": "输出轴标定",
                    "completedMask": 4,
                    "timeoutSeconds": 195.0,
                    "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 24 }
                }
            ],
            "onStart": {
                "writes": { "rxpdo.controlword": 6, "rxpdo.target": 0.0, "rxpdo.cal_hold": 132, "rxpdo.cal_confirm": 0, "rxpdo.cal_command": 8 },
                "openScopeTab": "live-encoder_joint"
            },
            "poll": {
                "progressChannel": "txpdo.calibration_progress",
                "stateChannel": "txpdo.pending_calibration_confirm",
                "readyValue": 5,
                "timeoutSeconds": 375.0,
                "captureScatter": { "xChannel": "motor_position_rad", "yChannel": "electrical_angle_rad" },
                "previewScopeModel": "model-encoder_joint"
            },
            "onConfirm": {
                "label": "写入",
                "writes": { "rxpdo.cal_confirm": 1, "rxpdo.cal_command": 130 },
                "commitScopeModel": "model-encoder_joint"
            },
            "onDiscard": {
                "label": "放弃",
                "writes": { "rxpdo.cal_confirm": 2, "rxpdo.cal_command": 131 }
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
                "readyValue": 5,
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
