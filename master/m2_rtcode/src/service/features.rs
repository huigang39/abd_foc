use super::*;

pub(super) fn format_freq_rate_label(hz: f64) -> String {
    if hz >= 1e9 {
        let v = hz / 1e9;
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0} GHz", v)
        } else {
            format!("{v:.2} GHz")
        }
    } else if hz >= 1e6 {
        let v = hz / 1e6;
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0} MHz", v)
        } else {
            format!("{v:.2} MHz")
        }
    } else if hz >= 1e3 {
        let v = hz / 1e3;
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0} kHz", v)
        } else {
            format!("{v:.2} kHz")
        }
    } else {
        format!("{hz:.0} Hz")
    }
}

pub(super) fn make_prereq_opt(value: &str, label: &str, missing_reason: Option<&str>) -> Value {
    match missing_reason {
        Some(reason) => json!({
            "value": value,
            "label": label,
            "disabled": true,
            "disabledReason": reason
        }),
        None => json!({
            "value": value,
            "label": label
        }),
    }
}

pub(super) fn build_available_feature_options(config: &Value) -> Value {
    let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
    let has_encoder = hw_drv["encoderCapability"].as_str() == Some("present");
    let has_torque = hw_drv["torqueCapability"].as_str() == Some("present");

    let comp_children = config["instances"]["algo-compensator"]["parameters"]["children"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let has_friction_comp = config["instances"]["algo-compensator"]["enabled"].as_bool()
        == Some(true)
        && comp_children.iter().any(|c| {
            c["type"].as_str() == Some("friction")
                && c["compiled"].as_bool() != Some(false)
                && c["enabled"].as_bool() != Some(false)
        });
    let has_harmonic_comp = config["instances"]["algo-compensator"]["enabled"].as_bool()
        == Some(true)
        && comp_children.iter().any(|c| {
            c["type"].as_str() == Some("harmonic_reducer_torque_harmonic")
                && c["compiled"].as_bool() != Some(false)
                && c["enabled"].as_bool() != Some(false)
        });
    let has_cogging_comp = config["instances"]["algo-compensator"]["enabled"].as_bool()
        == Some(true)
        && comp_children.iter().any(|c| {
            c["type"].as_str() == Some("cogging")
                && c["compiled"].as_bool() != Some(false)
                && c["enabled"].as_bool() != Some(false)
        });

    let has_velocity_loop = config["instances"]["algo-control"]["parameters"]["controlLoops"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("velocity")));

    let is_hfi_sensorless = !has_encoder
        && crate::sensorless::selection(config) != "none"
        && config["instances"]["algo-observer"]["parameters"]["sensorlessStartup"].as_str()
            == Some("hfi");
    let need_enc_or_hfi = (!(has_encoder || is_hfi_sensorless))
        .then_some("需在\"执行器\"中添加编码器, 或启用\"高频注入\"无感控制");
    let need_tq = (!has_torque).then_some("需先在\"执行器\"中添加力矩传感器");
    let need_enc = (!has_encoder).then_some("需先在\"执行器\"中添加编码器");

    use crate::deployment::calibration_faults::{
        child_group, reason, subgroup, subgroup_order, title,
    };
    let display_order = |kind: &str, default_code: u16| -> u16 {
        match kind {
            "phase_current" => 0,
            "phase_loss" => 1,
            "bus_overvoltage" => 0,
            "bus_undervoltage" => 1,
            "motor_overtemperature" => 0,
            "inverter_overtemperature" => 1,
            "adc" => 0,
            "phase_current_offset" => 1,
            "gate_driver" => 2,
            "encoder_electrical_offset" => 0,
            "numeric" => 1,
            "timing" => 2,
            "encoder_timeout" => 0,
            "encoder_checksum" => 1,
            "torque_timeout" => 2,
            "torque_checksum" => 3,
            "gw_overvelocity" => 0,
            "gw_airgap" => 1,
            "gw_overtemperature" => 2,
            "command" => 0,
            "overvelocity" => 1,
            "control_oscillation" => 2,
            "stall" => 3,
            _ => default_code,
        }
    };
    let cat = configuration::catalog();
    let presets = configuration::items(&cat["faults"]);
    let mut fault_ranked: Vec<(usize, u8, bool, u16, usize, Value)> = presets
        .iter()
        .enumerate()
        .filter(|(_, p)| p["template"].is_object())
        .filter_map(|(idx, p)| {
            let kind = p["id"].as_str()?;
            if matches!(kind, "torque_zero" | "calibration" | "bus_voltage")
                || firmware_policy::fault_unavailable_reason(kind).is_some()
            {
                return None;
            }
            if !crate::deployment::calibration_faults::applicable(config, kind) {
                return None;
            }
            let label = title(kind, configuration::label(&p["title"]));
            let mut opt = make_prereq_opt(kind, label, fault_prerequisite_reason(config, kind));
            let category = firmware_policy::fault_category(kind);
            opt["group"] = json!(category);
            let sub = subgroup(kind);
            if let Some(name) = sub {
                opt["subgroup"] = json!(name);
            }
            let child = child_group(kind);
            if let Some(name) = child {
                opt["childGroup"] = json!(name);
            }
            let default_code = deployment::fault_codes::default_code(kind).unwrap_or(0xffff);
            if let Some(r) = reason(kind) {
                let code = r.code;
                opt["codeHex"] = json!(format!("0x{code:04X}"));
                let note = if category == "软件" && crate::sensorless::selection(config) != "none"
                {
                    ". 启用无感控制时, 需同时勾选当前启动方式所需的全部保护项"
                } else {
                    ""
                };
                opt["tooltip"] = json!(format!("0x{code:04X} · {}{note}", r.message));
            }
            let category_rank = firmware_policy::FAULT_CATEGORIES
                .iter()
                .position(|&g| g == category)?;
            Some((
                category_rank,
                subgroup_order(sub),
                child.is_some(),
                display_order(kind, default_code),
                idx,
                opt,
            ))
        })
        .collect();
    fault_ranked.sort_by_key(|(gr, sub_ord, has_child, ord, idx, _)| {
        (*gr, *sub_ord, *has_child, *ord, *idx)
    });
    let fault_options: Vec<Value> = fault_ranked
        .into_iter()
        .map(|(_, _, _, _, _, o)| o)
        .collect();

    json!({
        "observer": [
            make_prereq_opt("sensorless", "无感控制", None),
            make_prereq_opt("torque_dob", "负载力矩扰动观测器", need_tq)
        ],
        "filter": [
            make_prereq_opt("temperature_low_pass", "温度低通滤波器", None),
            make_prereq_opt("load_torque_low_pass", "负载力矩低通滤波器", need_tq),
            make_prereq_opt(
                "harmonic_reducer_load_torque_motor_velocity_notch",
                "谐波减速机力矩动态陷波器",
                need_tq.or(need_enc)
            )
        ],
        "compensator": [
            make_prereq_opt("friction", "摩擦补偿", None),
            make_prereq_opt("cogging", "齿槽转矩补偿", None),
            make_prereq_opt(
                "harmonic_reducer_torque_harmonic",
                "谐波减速机力矩倍频补偿",
                need_tq
            ),
            make_prereq_opt(
                "torque_thermal_gradient",
                "力矩传感器热梯度补偿",
                need_tq
            ),
            make_prereq_opt("vibration_damping", "振动抑制", need_tq)
        ],
        "controlLoops": [
            make_prereq_opt("torque", "力矩环", need_tq),
            make_prereq_opt("pd", "PD 环", None),
            make_prereq_opt("velocity", "速度环", None),
            make_prereq_opt(
                "position",
                "位置环",
                (!has_velocity_loop).then_some("需先启用\"速度环\"")
            )
        ],
        "calibration": [
            make_prereq_opt("nonlinear", "编码器校准", need_enc),
            make_prereq_opt("electrical_zero", "电角度零位校准", need_enc),
            make_prereq_opt(
                "friction",
                "摩擦与齿槽辨识",
                need_enc_or_hfi.or(
                    (!(has_friction_comp || has_cogging_comp))
                        .then_some("需先在\"补偿器\"中启用\"摩擦补偿\"或\"齿槽转矩补偿\""),
                )
            ),
            make_prereq_opt(
                "harmonic_reducer_torque_ripple",
                "谐波减速机力矩倍频辨识",
                need_tq.or(need_enc).or((!has_harmonic_comp)
                    .then_some("需先在\"补偿器\"中启用\"谐波减速机力矩倍频补偿\""))
            )
        ],
        "scheduleTasks": [
            make_prereq_opt("sound", "电机发声", None)
        ],
        "communication": [
            make_prereq_opt("canfd", "CAN-FD", None),
            make_prereq_opt("ethercat", "EtherCAT", None),
            make_prereq_opt(
                "shared_memory",
                "共享内存",
                (!crate::communication::supports_shared_memory(config))
                    .then_some("共享内存通信仅适用于多核 MCU")
            )
        ],
        "faults": fault_options
    })
}

pub(super) fn build_sensorless_fields(config: &Value) -> Vec<Value> {
    let obs_params = &config["instances"]["algo-observer"]["parameters"];
    let cur_sel = crate::sensorless::selection(config);
    let obs_kind = if matches!(cur_sel, "flux" | "smo") {
        cur_sel
    } else {
        obs_params["sensorlessObserver"]
            .as_str()
            .filter(|s| matches!(*s, "flux" | "smo"))
            .unwrap_or("flux")
    };
    let startup = obs_params["sensorlessStartup"]
        .as_str()
        .filter(|s| matches!(*s, "forced" | "hfi"))
        .unwrap_or("forced");
    let is_forced = startup == "forced";
    let is_hfi = startup == "hfi";

    let is_flux = obs_kind == "flux";
    let is_smo = obs_kind == "smo";
    let child_param = |kind: &str, key: &str, default: f64| {
        obs_params["children"]
            .as_array()
            .and_then(|arr| arr.iter().find(|c| c["type"].as_str() == Some(kind)))
            .and_then(|c| c["parameters"][key].as_f64())
            .unwrap_or(default)
    };
    let smo_gain = child_param("smo", "gain", 5.0);
    let smo_pll_bw = child_param("smo", "pllBandwidthHz", 50.0);
    let flux_pll_bw = child_param("flux", "pllBandwidthHz", 50.0);

    let mut fields = vec![
        json!({
            "key": "sensorlessObserver",
            "label": "观测器",
            "type": "select",
            "value": obs_kind,
            "options": [
                { "value": "flux", "label": "磁链" },
                { "value": "smo", "label": "滑模" }
            ],
            "op": "set_sensorless_param"
        }),
        json!({
            "key": "sensorlessStartup",
            "label": "零速启动",
            "type": "select",
            "value": startup,
            "options": [
                { "value": "forced", "label": "强拖" },
                { "value": "hfi", "label": "高频注入" }
            ],
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/sensorlessStartup"
        }),
    ];
    fields.extend([
        json!({
            "key": "smo.gain",
            "label": "滑模注入幅值",
            "type": "number",
            "unit": "V",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_smo,
            "value": smo_gain,
            "op": "set_sensorless_child_param"
        }),
        json!({
            "key": "smo.pllBandwidthHz",
            "label": "滑模锁相环带宽",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_smo,
            "value": smo_pll_bw,
            "op": "set_sensorless_child_param"
        }),
        json!({
            "key": "flux.pllBandwidthHz",
            "label": "磁链锁相环带宽",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_flux,
            "value": flux_pll_bw,
            "op": "set_sensorless_child_param"
        }),
        json!({
            "key": "startupCurrentA",
            "label": "强拖 d 轴电流",
            "type": "number",
            "unit": "A",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_forced,
            "value": obs_params["startupCurrentA"].as_f64().unwrap_or(1.2),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/startupCurrentA"
        }),
        json!({
            "key": "handoffElectricalHz",
            "label": "切换电频率",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": obs_params["handoffElectricalHz"].as_f64().unwrap_or(20.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/handoffElectricalHz"
        }),
        json!({
            "key": "startupAccelerationHzS",
            "label": "启动加速度",
            "type": "number",
            "unit": "Hz/s",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": obs_params["startupAccelerationHzS"].as_f64().unwrap_or(10.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/startupAccelerationHzS"
        }),
        json!({
            "key": "handoffTimeMs",
            "label": "切换时长",
            "type": "number",
            "unit": "ms",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": obs_params["handoffTimeMs"].as_f64().unwrap_or(500.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/handoffTimeMs"
        }),
        json!({
            "key": "hfiFrequencyHz",
            "label": "注入频率",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_hfi,
            "value": obs_params["hfiFrequencyHz"].as_f64().unwrap_or(10000.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/hfiFrequencyHz"
        }),
        json!({
            "key": "hfiVoltageV",
            "label": "注入电压",
            "type": "number",
            "unit": "V",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_hfi,
            "value": obs_params["hfiVoltageV"].as_f64().unwrap_or(1.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/hfiVoltageV"
        }),
        json!({
            "key": "hfiPolarityCurrentA",
            "label": "极性检测电流",
            "type": "number",
            "unit": "A",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_hfi,
            "value": obs_params["hfiPolarityCurrentA"].as_f64().unwrap_or(0.5),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/hfiPolarityCurrentA"
        }),
    ]);
    fields
}

pub(super) fn fault_prerequisite_reason(config: &Value, kind: &str) -> Option<&'static str> {
    firmware_policy::fault_prerequisite_reason(config, kind)
}

pub(super) fn populate_default_fault_thresholds(config: &mut Value) {
    let act = crate::model::active_equipment(config, "actuators").clone();
    let drv = crate::model::active_equipment(config, "drivers").clone();
    let motor_warn_c = act["motor"]["warningTemperatureC"].as_f64().unwrap_or(85.0);
    let motor_max_c = act["motor"]["maxTemperatureC"]
        .as_f64()
        .unwrap_or(105.0)
        .max(motor_warn_c + 5.0);
    let motor_rec_c = (motor_warn_c - 10.0).max(0.0);
    let bus_v = drv["busVoltageV"].as_f64().unwrap_or(48.0);
    let bus_min_v = drv["busVoltageMinV"]
        .as_f64()
        .filter(|v| *v > 0.0)
        .unwrap_or((bus_v * 0.5).max(12.0));
    let bus_max_v = drv["busVoltageMaxV"]
        .as_f64()
        .filter(|v| *v > bus_min_v)
        .unwrap_or((bus_v * 1.25).max(60.0));

    let Some(faults) = config["design"]["faults"].as_array_mut() else {
        return;
    };
    for f in faults {
        let kind = f["detection"]["kind"].as_str().unwrap_or("");
        match kind {
            "bus_undervoltage" => {
                if f["detection"]["thresholdV"].is_null() {
                    f["detection"]["thresholdV"] = json!(bus_min_v);
                }
            }
            "bus_overvoltage" => {
                if f["detection"]["thresholdV"].is_null() {
                    f["detection"]["thresholdV"] = json!(bus_max_v);
                }
            }
            "phase_loss" => {
                if f["detection"]["durationMs"].is_null() {
                    f["detection"]["durationMs"] = json!(50.0);
                }
            }
            "motor_overtemperature" => {
                if f["detection"]["warningC"].is_null() {
                    f["detection"]["warningC"] = json!(motor_warn_c);
                }
                if f["detection"]["tripC"].is_null() {
                    f["detection"]["tripC"] = json!(motor_max_c);
                }
                if f["detection"]["recoveryC"].is_null() {
                    f["detection"]["recoveryC"] = json!(motor_rec_c);
                }
            }
            "inverter_overtemperature" => {
                if f["detection"]["warningC"].is_null() {
                    f["detection"]["warningC"] = json!(85.0);
                }
                if f["detection"]["tripC"].is_null() {
                    f["detection"]["tripC"] = json!(100.0);
                }
                if f["detection"]["recoveryC"].is_null() {
                    f["detection"]["recoveryC"] = json!(75.0);
                }
            }
            _ => {}
        }
    }
}
