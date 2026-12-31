use super::*;
fn classify_sdo_entry(
    mod_id: &str,
    key: &str,
    fallback_group: &str,
) -> (&'static str, String, Option<&'static str>) {
    match mod_id {
        "actuator" => ("硬件", "执行器".into(), None),
        "board" => ("硬件", "驱动板".into(), None),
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
        "algo-control" => {
            let sec = if key.starts_with("position") {
                Some("位置环")
            } else if key.starts_with("velocity") && !key.starts_with("velocityFeedback") {
                Some("速度环")
            } else if key.starts_with("torque") {
                Some("力矩环")
            } else if key.starts_with("pd") {
                Some("PD 环")
            } else {
                Some("速度源")
            };
            ("算法", "控制环".into(), sec)
        }
        "app-communication" => ("应用", "通信".into(), None),
        "algo-calibration" => {
            let sec = if key.starts_with("nonlinear") {
                Some("编码器校准")
            } else if key.starts_with("electricalZero") {
                Some("电角度零位校准")
            } else if key.starts_with("friction") || key.starts_with("cogging") {
                Some("摩擦与齿槽辨识")
            } else if key.starts_with("harmonicReducerTorqueRipple") {
                Some("谐波减速机力矩倍频辨识")
            } else if key.starts_with("torqueZero") {
                Some("力矩传感器零位校准")
            } else {
                None
            };
            ("算法", "校准".into(), sec)
        }
        "app-fault" => ("应用", "故障".into(), None),
        _ => ("应用", fallback_group.to_owned(), None),
    }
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

pub(super) fn build_entries(
    project: &Value,
    cal_procs: &[&str],
    foc: Option<&Value>,
) -> Vec<Value> {
    let mut sdo_entries = Vec::new();
    let mut sdo_offset: u32 = 0;
    let catalog = crate::configuration::catalog();
    let control_loops: Vec<&str> =
        project["instances"]["algo-control"]["parameters"]["controlLoops"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
    if let Some(modules) = catalog["modules"].as_array() {
        for module in modules {
            let mod_id = module["id"].as_str().unwrap_or("");
            let Some(page) = crate::sdo::page_base(mod_id)
                .or_else(|| (mod_id == "hw-drivers").then_some(0x2000))
            else {
                continue;
            };
            let required = module["required"].as_bool().unwrap_or(false);
            let mod_enabled = project["instances"][mod_id]["enabled"]
                .as_bool()
                .unwrap_or(required)
                || (mod_id == "algo-calibration"
                    && crate::deployment::calibration_faults::procedure_enabled(
                        project,
                        "torque_zero",
                    ));
            if !mod_enabled {
                continue;
            }
            let group_title = crate::configuration::label(&module["title"]);
            let inst_params = &project["instances"][mod_id]["parameters"];

            if matches!(mod_id, "algo-observer" | "algo-filter" | "algo-compensator") {
                if mod_id == "algo-observer" {
                    let sl_kind = crate::sensorless::selection(project);
                    if sl_kind != "none" {
                        let startup = inst_params["sensorlessStartup"]
                            .as_str()
                            .unwrap_or("forced");
                        let child_of = |kind: &str| {
                            inst_params["children"].as_array().and_then(|arr| {
                                arr.iter().find(|c| {
                                    c["type"].as_str() == Some(kind)
                                        && c["compiled"].as_bool() != Some(false)
                                        && c["enabled"].as_bool() != Some(false)
                                })
                            })
                        };

                        let mut sl_specs: Vec<(&str, &str, &str, f64, bool)> = Vec::new();
                        if let Some(smo) = child_of("smo") {
                            let smo_gain = smo["parameters"]["gain"].as_f64().unwrap_or(5.0);
                            let smo_pll =
                                smo["parameters"]["pllBandwidthHz"].as_f64().unwrap_or(50.0);
                            sl_specs.push(("smoGain", "滑模注入幅值", "V", smo_gain, true));
                            sl_specs.push((
                                "smoPllBandwidthHz",
                                "滑模锁相环带宽",
                                "Hz",
                                smo_pll,
                                true,
                            ));
                        }
                        if let Some(flux) = child_of("flux") {
                            let flux_pll = flux["parameters"]["pllBandwidthHz"]
                                .as_f64()
                                .unwrap_or(50.0);
                            sl_specs.push((
                                "fluxPllBandwidthHz",
                                "磁链锁相环带宽",
                                "Hz",
                                flux_pll,
                                true,
                            ));
                        }
                        if startup == "forced" {
                            sl_specs.push((
                                "startupCurrentA",
                                "强拖 d 轴电流",
                                "A",
                                inst_params["startupCurrentA"].as_f64().unwrap_or(1.2),
                                true,
                            ));
                        }
                        sl_specs.push((
                            "handoffElectricalHz",
                            "切换电频率",
                            "Hz",
                            inst_params["handoffElectricalHz"].as_f64().unwrap_or(20.0),
                            true,
                        ));
                        sl_specs.push((
                            "startupAccelerationHzS",
                            "启动加速度",
                            "Hz/s",
                            inst_params["startupAccelerationHzS"]
                                .as_f64()
                                .unwrap_or(10.0),
                            true,
                        ));
                        sl_specs.push((
                            "handoffTimeMs",
                            "切换时长",
                            "ms",
                            inst_params["handoffTimeMs"].as_f64().unwrap_or(500.0),
                            true,
                        ));
                        if startup == "hfi" {
                            sl_specs.push((
                                "hfiFrequencyHz",
                                "注入频率",
                                "Hz",
                                inst_params["hfiFrequencyHz"].as_f64().unwrap_or(10000.0),
                                true,
                            ));
                            sl_specs.push((
                                "hfiVoltageV",
                                "注入电压",
                                "V",
                                inst_params["hfiVoltageV"].as_f64().unwrap_or(1.0),
                                true,
                            ));
                            sl_specs.push((
                                "hfiPolarityCurrentA",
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
                            let index_code = page + 0xD00 + s_idx as u16;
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
                                    "index": index_code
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
                        let kind = child["type"].as_str().unwrap_or("");
                        if child["compiled"].as_bool() == Some(false)
                            || (kind != "harmonic_reducer_load_torque_motor_velocity_notch"
                                && child["enabled"].as_bool() == Some(false))
                        {
                            continue;
                        }
                        if mod_id == "algo-observer" && matches!(kind, "flux" | "smo") {
                            continue;
                        }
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
                        let (_, canon_group, _) = classify_sdo_entry(mod_id, "", group_title);
                        if let Some(fields) = c_def["fields"].as_array() {
                            for (f_idx, field) in fields.iter().enumerate() {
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
                                    json!(if raw_val.as_bool().unwrap_or(false) {
                                        1
                                    } else {
                                        0
                                    })
                                } else {
                                    raw_val
                                };
                                let (clean_min, exclusive_min) =
                                    match field.get("min").and_then(Value::as_f64) {
                                        Some(m) if m > 0.0 && m < 1e-9 => (json!(0.0), true),
                                        Some(m) => (
                                            json!(m),
                                            field["exclusiveMin"].as_bool() == Some(true),
                                        ),
                                        None => (Value::Null, false),
                                    };
                                let clean_max = field
                                    .get("max")
                                    .and_then(Value::as_f64)
                                    .map(|m| if m.abs() < 1e-9 { json!(0.0) } else { json!(m) })
                                    .unwrap_or(Value::Null);
                                let index_code =
                                    page + 0x800 + (c_idx as u16) * 0x10 + f_idx as u16;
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
                                        "index": index_code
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

            if matches!(mod_id, "app-communication" | "app-fault") {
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
                    if key.is_empty() || (mod_id == "algo-modulation" && key == "dutyMin") {
                        continue;
                    }
                    if mod_id == "hw-drivers" {
                        let keep_in_sdo = match key {
                            "torqueSensorGain" | "torqueSensorRangeNm" => {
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
                    if mod_id == "algo-control" {
                        if key.starts_with("velocityFeedback") {
                            if !foc.is_some_and(|f| f["velocityEnabled"] == true) {
                                continue;
                            }
                        } else if key.starts_with("torque") {
                            if !control_loops.contains(&"torque") {
                                continue;
                            }
                            if matches!(
                                key,
                                "torqueKt"
                                    | "torqueKs"
                                    | "torqueKv"
                                    | "torqueSlewNmS"
                                    | "torqueReferenceCutoffHz"
                                    | "torqueMeasurementCutoffHz"
                                    | "torqueRateCutoffHz"
                                    | "torqueVelocityCutoffHz"
                                    | "torqueOutputVelocityCutoffHz"
                                    | "torqueDobGain"
                                    | "torqueDobCutoffHz"
                                    | "torqueDobSlewNmS"
                                    | "torqueDobLimitNm"
                            ) && inst_params["torqueClosedLoop"] != true
                            {
                                continue;
                            }
                        } else if key.starts_with("velocity")
                            && !control_loops.contains(&"velocity")
                        {
                            continue;
                        } else if key.starts_with("position")
                            && !control_loops.contains(&"position")
                        {
                            continue;
                        } else if key.starts_with("pd") && !control_loops.contains(&"pd") {
                            continue;
                        }
                    }
                    if mod_id == "algo-calibration" {
                        let comp_on = |ty: &str| {
                            project["instances"]["algo-compensator"]["enabled"] == json!(true)
                                && project["instances"]["algo-compensator"]["parameters"]
                                    ["children"]
                                    .as_array()
                                    .is_some_and(|arr| {
                                        arr.iter().any(|c| {
                                            c["type"].as_str() == Some(ty)
                                                && c["compiled"].as_bool() != Some(false)
                                        })
                                    })
                        };
                        let keep_cal = if key.starts_with("electricalZero") {
                            matches!(key, "electricalZeroCurrentA" | "electricalZeroVelocityRadS")
                                && cal_procs.contains(&"electrical_zero")
                        } else if key.starts_with("nonlinear") {
                            cal_procs.contains(&"motor_encoder_nonlinear")
                                || cal_procs.contains(&"output_encoder_nonlinear")
                        } else if key.starts_with("friction") || key.starts_with("cogging") {
                            cal_procs.contains(&"friction") && comp_on("friction")
                        } else if key.starts_with("harmonicReducerTorqueRipple") {
                            cal_procs.contains(&"harmonic_reducer_torque_ripple")
                        } else if key.starts_with("torqueZero") {
                            crate::deployment::calibration_faults::procedure_enabled(
                                project,
                                "torque_zero",
                            )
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
                    if mod_id == "algo-calibration"
                        && key == "electricalZeroVelocityRadS"
                        && raw_default.is_null()
                    {
                        let act = crate::actuator::selected(project);
                        if let (Some(pp), Some(ratio)) = (
                            act["motor"]["polePairs"]
                                .as_f64()
                                .filter(|v| v.is_finite() && *v > 0.0),
                            act["reducer"]["ratio"]
                                .as_f64()
                                .filter(|v| v.is_finite() && *v > 0.0),
                        ) {
                            let sweep = project["firmwarePolicy"]["calibrationSweepS"]
                                .as_f64()
                                .or_else(|| {
                                    project["firmware"]["policy"]["calibrationSweepS"].as_f64()
                                })
                                .filter(|v| v.is_finite() && (0.01..=30.0).contains(v))
                                .unwrap_or(1.0);
                            raw_default = json!(3.0 * std::f64::consts::PI / (pp * ratio * sweep));
                        }
                    }
                    if raw_default.is_null()
                        || matches!(raw_default.as_str(), Some("unselected" | "unconfirmed"))
                    {
                        continue;
                    }

                    let base = if mod_id == "hw-drivers" && key.starts_with("torque") {
                        0x1D00
                    } else {
                        page + 0xE00
                    };
                    let index_code = base + param_idx as u16;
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
                                lbl,
                                "尚未确定"
                                    | "待确定"
                                    | "尚未确认"
                                    | "未确认"
                                    | "未选择"
                                    | "待选择"
                                    | "请选择"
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
                    let writable = !matches!(param["phase"].as_str(), Some("compile" | "reboot"));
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
                    let clean_lbl = disambiguate_sdo_label(mod_id, key, raw_lbl);
                    let (layer_str, canon_group, section_opt) =
                        classify_sdo_entry(mod_id, key, group_title);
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
                            "index": index_code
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

            if mod_id == "algo-current" {
                let cyc = project["instances"]["algo-compensator"]["parameters"]["children"]
                    .as_array()
                    .and_then(|arr| {
                        arr.iter()
                            .find(|c| c["type"].as_str() == Some("angle_delay"))
                    })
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
                        "index": 0x3105u16
                    }
                }));
            }
        }
    }

    let act = crate::model::active_equipment(project, "actuators");
    for (idx, id, ptr, label, section, ty, unit, min_v, excl) in [
        (
            0x1101u16,
            "actuator.polePairs",
            "/motor/polePairs",
            "极对数",
            "电机参数",
            "i32",
            "对",
            Some(1.0),
            false,
        ),
        (
            0x1102u16,
            "actuator.resistanceOhm",
            "/motor/resistanceOhm",
            "相电阻",
            "电机参数",
            "f32",
            "mΩ",
            Some(0.0),
            true,
        ),
        (
            0x1103u16,
            "actuator.inductanceDH",
            "/motor/inductanceDH",
            "d 轴电感 Ld",
            "电机参数",
            "f32",
            "μH",
            Some(0.0),
            true,
        ),
        (
            0x1104u16,
            "actuator.inductanceQH",
            "/motor/inductanceQH",
            "q 轴电感 Lq",
            "电机参数",
            "f32",
            "μH",
            Some(0.0),
            true,
        ),
        (
            0x1105u16,
            "actuator.fluxWb",
            "/motor/fluxWb",
            "永磁磁链",
            "电机参数",
            "f32",
            "Wb",
            Some(0.0),
            true,
        ),
        (
            0x1106u16,
            "actuator.inertiaKgM2",
            "/motor/inertiaKgM2",
            "转子惯量",
            "电机参数",
            "f32",
            "kg·m²",
            Some(0.0),
            false,
        ),
        (
            0x1107u16,
            "actuator.ratedCurrentA",
            "/motor/ratedCurrentA",
            "额定相电流",
            "电机参数",
            "f32",
            "A",
            Some(0.0),
            true,
        ),
        (
            0x1108u16,
            "actuator.maxCurrentA",
            "/motor/maxCurrentA",
            "峰值相电流",
            "电机参数",
            "f32",
            "A",
            Some(0.0),
            true,
        ),
        (
            0x1109u16,
            "actuator.ratedVelocityRpm",
            "/motor/ratedVelocityRpm",
            "额定转速",
            "电机参数",
            "f32",
            "rpm",
            Some(0.0),
            true,
        ),
        (
            0x110Au16,
            "actuator.maxVelocityRpm",
            "/motor/maxVelocityRpm",
            "峰值转速",
            "电机参数",
            "f32",
            "rpm",
            Some(0.0),
            true,
        ),
        (
            0x1201u16,
            "actuator.reducerRatio",
            "/reducer/ratio",
            "减速比",
            "减速器参数",
            "f32",
            ":1",
            Some(1.0),
            false,
        ),
        (
            0x1202u16,
            "actuator.ratedOutputTorqueNm",
            "/reducer/ratedOutputTorqueNm",
            "额定输出力矩",
            "减速器参数",
            "f32",
            "N·m",
            Some(0.0),
            false,
        ),
        (
            0x1203u16,
            "actuator.maxOutputTorqueNm",
            "/reducer/maxOutputTorqueNm",
            "峰值输出力矩",
            "减速器参数",
            "f32",
            "N·m",
            Some(0.0),
            false,
        ),
    ] {
        let def_val = match act.pointer(ptr).filter(|v| !v.is_null()).cloned() {
            Some(v) => match idx {
                0x1102 => v
                    .as_f64()
                    .map(|n| {
                        json!(
                            format!("{:.12e}", n * 1_000.0)
                                .parse::<f64>()
                                .unwrap_or(n * 1_000.0)
                        )
                    })
                    .unwrap_or(v),
                0x1103 | 0x1104 => v
                    .as_f64()
                    .map(|n| {
                        json!(
                            format!("{:.12e}", n * 1_000_000.0)
                                .parse::<f64>()
                                .unwrap_or(n * 1_000_000.0)
                        )
                    })
                    .unwrap_or(v),
                _ => v,
            },
            None if matches!(idx, 0x1106 | 0x1202 | 0x1203) => json!(0.0),
            None => continue,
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
    let hw_periph = &project["instances"]["hw-peripherals"]["parameters"];
    for (idx, id, drv_ptr, periph_key, label, section, ty, unit, min_v, excl) in [
        (
            0x2102u16,
            "board.maxCurrentA",
            "/maxCurrentA",
            None,
            "峰值相电流",
            "电流采样",
            "f32",
            "A",
            Some(0.0),
            true,
        ),
        (
            0x2103u16,
            "board.shuntResistanceOhm",
            "/shuntResistanceOhm",
            None,
            "采样电阻",
            "电流采样",
            "f32",
            "Ω",
            Some(0.0),
            true,
        ),
        (
            0x2104u16,
            "board.currentAmplifierGain",
            "/currentAmplifierGain",
            Some("currentGain"),
            "电流运放增益",
            "电流采样",
            "f32",
            "倍",
            Some(0.0),
            true,
        ),
        (
            0x2105u16,
            "board.phaseCurrentScaleA",
            "/phaseCurrentScale",
            None,
            "相电流满量程",
            "电流采样",
            "f32",
            "A",
            Some(0.0),
            true,
        ),
        (
            0x2201u16,
            "board.busVoltageScale",
            "/busVoltageScale",
            None,
            "母线电压转换系数",
            "电压采样",
            "f32",
            "V/V",
            Some(0.0),
            true,
        ),
        (
            0x2202u16,
            "board.terminalVoltageScale",
            "/terminalVoltageScale",
            None,
            "端电压转换系数",
            "电压采样",
            "f32",
            "V/V",
            Some(0.0),
            true,
        ),
        (
            0x2401u16,
            "board.pwmHz",
            "/pwmHz",
            Some("pwmHz"),
            "PWM 载波频率",
            "PWM",
            "f32",
            "kHz",
            Some(1.0),
            false,
        ),
        (
            0x2402u16,
            "board.deadtimeNs",
            "/deadtimeNs",
            Some("deadtimeNs"),
            "死区时间",
            "PWM",
            "f32",
            "ns",
            Some(0.0),
            false,
        ),
    ] {
        let def_opt = drv
            .pointer(drv_ptr)
            .filter(|v| !v.is_null())
            .cloned()
            .or_else(|| {
                periph_key.and_then(|pk| hw_periph.get(pk).filter(|v| !v.is_null()).cloned())
            });
        let Some(raw_def) = def_opt else {
            continue;
        };
        let def_val = if idx == 0x2401 {
            raw_def
                .as_f64()
                .map(|hz| json!((hz / 1000.0 * 1e6).round() / 1e6))
                .unwrap_or(raw_def)
        } else {
            raw_def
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
            "id": "board.adcOffsetDurationMs",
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
                "symbol": "g_sdo.board.adcOffsetDurationMs",
                "mailboxOffset": 512 + cur_offset,
                "index": 0x2107u16
            }
        }));
    }

    if let Some(tasks) = project["design"]["schedule"]["tasks"].as_array() {
        for t in tasks {
            let tid = t["id"].as_str().unwrap_or("");
            if t["trigger"].as_str() == Some("current") {
                continue;
            }
            let sdo_index = match tid {
                "diagnostics" => 0xA301u16,
                "communication" => 0xA302u16,
                "control" => 0xA303u16,
                "calibration" => 0xA304u16,
                "temperature" => 0xA305u16,
                "sound" => 0xA306u16,
                _ => continue,
            };
            let Some(hz) = t["frequencyHz"].as_f64().filter(|v| *v > 0.0) else {
                continue;
            };
            let raw_tname = t["name"].as_str().unwrap_or(tid);
            let tname = match tid {
                "diagnostics" => "故障",
                "communication" => "通信",
                "control" => "控制环",
                "calibration" => "校准",
                "temperature" => "温度采样",
                "sound" => "电机发声",
                _ => raw_tname,
            };
            let (min_hz, max_hz) = match tid {
                "temperature" => (1.0, 1000.0),
                "sound" => (100.0, 2000.0),
                _ => (1.0, 50_000.0),
            };
            let cur_offset = sdo_offset;
            sdo_offset += 4;
            let task_key = {
                let mut chars = tid.chars();
                match chars.next() {
                    Some(first) => {
                        format!("task{}{}Hz", first.to_ascii_uppercase(), chars.as_str())
                    }
                    None => "taskHz".into(),
                }
            };
            sdo_entries.push(json!({
                "id": format!("app-scheduler.{task_key}"),
                "name": task_key,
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
                    "symbol": format!("g_sdo.app_scheduler.{task_key}"),
                    "mailboxOffset": 512 + cur_offset,
                    "index": sdo_index
                }
            }));
        }
    }
    let _ = sdo_offset;

    let preview = foc.map(preview::from_foc).unwrap_or_default();
    bind_entries(sdo_entries, preview)
}

fn bind_entries(entries: Vec<Value>, preview: Vec<Value>) -> Vec<Value> {
    let mut settings: std::collections::HashMap<_, _> = entries
        .into_iter()
        .map(|entry| (entry["id"].as_str().unwrap().to_owned(), entry))
        .collect();
    let mut sorted = std::collections::BTreeMap::new();
    for row in preview {
        let index = row["sdoId"].as_u64().unwrap() as u16;
        let id = row["profileId"]
            .as_str()
            .unwrap_or_else(|| row["id"].as_str().unwrap());
        let mut entry = settings.remove(id).unwrap_or_else(|| {
            let page = row["moduleId"].as_str().unwrap();
            let (layer, group, _) = classify_sdo_entry(page, "", page);
            let ty = if row["type"] == "bool" {
                "u8"
            } else if row["integer"] == true {
                "i32"
            } else {
                "f32"
            };
            json!({
                "id": id,
                "name": id,
                "layer": layer,
                "group": group,
                "section": row["group"],
                "type": ty,
                "unit": row["unit"].as_str().unwrap_or(""),
                "min": row["min"],
                "max": row["max"],
                "writable": false,
                "defaultValue": row["value"],
                "options": row["options"].as_object().cloned().unwrap_or_default(),
                "binding": {}
            })
        });
        if entry["min"].is_null() && !row["min"].is_null() {
            entry["min"] = row["min"].clone();
        }
        if entry["max"].is_null() && !row["max"].is_null() {
            entry["max"] = row["max"].clone();
        }
        entry["label"] = row["label"].clone();
        entry["binding"]["index"] = json!(format!("0x{index:04X}:0x00"));
        sorted.insert(index, entry);
    }
    for (_, mut entry) in settings {
        let index = entry["binding"]["index"].as_u64().unwrap() as u16;
        entry["writable"] = json!(false);
        entry["binding"]["index"] = json!(format!("0x{index:04X}:0x00"));
        sorted.entry(index).or_insert(entry);
    }
    sorted.into_values().collect()
}
