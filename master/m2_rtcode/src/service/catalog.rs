use super::*;

fn format_divider_rate(hz: f64) -> String {
    if !hz.is_finite() || hz <= 0.0 {
        return String::new();
    }
    if hz >= 1000.0 {
        let khz = hz / 1000.0;
        let text = format!("{khz:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} kHz")
    } else {
        let text = format!("{hz:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} Hz")
    }
}

fn divider_select_options(
    upstream_hz: f64,
    current: &Value,
    min_out_hz: f64,
    max_div: u64,
) -> Vec<Value> {
    let mut values: Vec<u64> = [1u64, 2, 4, 5, 8, 10, 20]
        .into_iter()
        .filter(|&d| {
            d <= max_div
                && (!upstream_hz.is_finite()
                    || upstream_hz <= 0.0
                    || upstream_hz / d as f64 >= min_out_hz)
        })
        .collect();
    if let Some(cur) = current.as_u64().or_else(|| {
        current
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 1.0 && v.fract() == 0.0)
            .map(|v| v as u64)
    }) && !values.contains(&cur)
    {
        values.push(cur);
        values.sort_unstable();
    }
    if values.is_empty() {
        values.push(1);
    }
    values
        .into_iter()
        .map(|d| {
            let note = if upstream_hz.is_finite() && upstream_hz > 0.0 {
                format_divider_rate(upstream_hz / d as f64)
            } else {
                String::new()
            };
            json!({
                "value": d,
                "label": d.to_string(),
                "note": note
            })
        })
        .collect()
}

fn control_parameters<'a>(
    catalog: &'a Value,
    fields: &'a [Value],
    params: &Value,
) -> Vec<&'a Value> {
    let selected = configuration::items(&params["controlLoops"]);
    let mut owned = std::collections::HashSet::new();
    let mut ordered = Vec::with_capacity(fields.len());
    for spec in configuration::items(&catalog["motionLoops"]) {
        let divider = format!("{}Divider", configuration::string(&spec["id"]));
        let active = selected.contains(&spec["id"]);
        for field in fields
            .iter()
            .filter(|f| f["key"] == divider)
            .chain(configuration::items(&spec["fields"]))
        {
            if owned.insert(configuration::string(&field["key"])) && active {
                ordered.push(field);
            }
        }
    }
    ordered.extend(
        fields
            .iter()
            .filter(|f| !owned.contains(configuration::string(&f["key"]))),
    );
    ordered
}

impl ProjectService {
    pub(super) fn build_localized_module_catalog(&self) -> Vec<Value> {
        let catalog = configuration::catalog();
        let mut modules: Vec<&Value> = catalog["modules"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        modules.sort_by_key(|m| m["order"].as_i64().unwrap_or(99));

        let mut out = Vec::new();
        for module in modules {
            let mod_id = module["id"].as_str().unwrap_or("");
            if mod_id.is_empty() {
                continue;
            }
            let title = module_layout::page_for_module(mod_id)
                .map(|p| p.title().to_owned())
                .unwrap_or_else(|| configuration::label(&module["title"]).to_owned());
            let purpose = module_layout::page_for_module(mod_id)
                .map(|p| p.purpose)
                .unwrap_or_else(|| module["summary"].as_str().unwrap_or(""));
            let required = module["required"].as_bool().unwrap_or(false);
            let enabled = self.configuration["instances"][mod_id]["enabled"]
                .as_bool()
                .unwrap_or(required);
            let inst_params = &self.configuration["instances"][mod_id]["parameters"];
            let mut preview_params = inst_params.clone();
            if mod_id == "hw-drivers"
                && let Some(obj) = preview_params.as_object_mut()
            {
                for cap in [
                    "encoderCapability",
                    "torqueCapability",
                    "gateDriverCapability",
                ] {
                    obj.insert(cap.to_owned(), json!("present"));
                }
            } else if mod_id == "algo-calibration"
                && let Some(obj) = preview_params.as_object_mut()
            {
                obj.insert(
                    "procedures".to_owned(),
                    json!([
                        "electrical_zero",
                        "motor_encoder_nonlinear",
                        "output_encoder_nonlinear",
                        "friction",
                        "harmonic_reducer_torque_ripple"
                    ]),
                );
            }
            let vis_ctx = if matches!(mod_id, "hw-drivers" | "algo-calibration") {
                &preview_params
            } else {
                inst_params
            };

            let mut visible_params = Vec::new();
            if mod_id != "algo-observer"
                && let Some(params) = module["params"].as_array()
            {
                let fields = if mod_id == "algo-control" {
                    control_parameters(&catalog, params, inst_params)
                } else {
                    params.iter().collect()
                };
                for param in fields {
                    let key = param["key"].as_str().unwrap_or("");
                    if key.is_empty() {
                        continue;
                    }
                    if mod_id == "algo-modulation" && key == "dutyMin" {
                        let mut field = localize_param_schema(mod_id, key, param, inst_params);
                        if let Some(floor) = inst_params[key].as_f64() {
                            field["value"] = json!(crate::generator::stm32_board::minimum_duty(
                                &self.configuration,
                                floor,
                            ));
                        }
                        field["disabled"] = json!(true);
                        field["computed"] = json!(true);
                        field.as_object_mut().unwrap().remove("pointer");
                        visible_params.push(field);
                        continue;
                    }
                    let force_show =
                        mod_id == "app-communication" && matches!(key, "bus" | "protocol");
                    let vis_ok = if param["operationModes"].is_array()
                        || matches!(mod_id, "app-state" | "algo-current" | "algo-observer")
                    {
                        crate::project::runtime_configuration::parameter_visible(
                            &self.configuration,
                            mod_id,
                            param,
                        )
                    } else {
                        configuration::field_visible(param, vis_ctx)
                    };
                    if !force_show && !vis_ok {
                        continue;
                    }
                    let p_ty = param["type"].as_str().unwrap_or("number");
                    if matches!(p_ty, "command-list" | "custom-driver-list" | "core-config") {
                        continue;
                    }
                    if mod_id == "hw-drivers" && is_mirrored_dual_encoder_output_key(key) {
                        continue;
                    }
                    if mod_id == "hw-drivers"
                        && key == "motorEncoderHallMode"
                        && inst_params["motorEncoderType"].as_str() != Some("hall")
                    {
                        continue;
                    }
                    if mod_id == "algo-calibration" {
                        if key.starts_with("electricalZero")
                            && !matches!(
                                key,
                                "electricalZeroCurrentA" | "electricalZeroVelocityRadS"
                            )
                        {
                            continue;
                        }
                        let comp_on = |ty: &str| {
                            self.configuration["instances"]["algo-compensator"]["enabled"]
                                == json!(true)
                                && self.configuration["instances"]["algo-compensator"]["parameters"]
                                    ["children"]
                                    .as_array()
                                    .is_some_and(|arr| {
                                        arr.iter().any(|c| {
                                            c["type"].as_str() == Some(ty)
                                                && c["compiled"].as_bool() != Some(false)
                                        })
                                    })
                        };
                        if key.starts_with("friction") && !comp_on("friction") {
                            continue;
                        }
                        if key.starts_with("cogging") && !comp_on("cogging") {
                            continue;
                        }
                    }
                    let mut localized = localize_param_schema(mod_id, key, param, inst_params);
                    if mod_id == "algo-calibration" && key == "electricalZeroVelocityRadS" {
                        let act = crate::actuator::selected(&self.configuration);
                        if let (Some(pp), Some(ratio)) = (
                            act["motor"]["polePairs"]
                                .as_f64()
                                .filter(|v| v.is_finite() && *v > 0.0),
                            act["reducer"]["ratio"]
                                .as_f64()
                                .filter(|v| v.is_finite() && *v > 0.0),
                        ) {
                            let scale = 3.0 * std::f64::consts::PI / (pp * ratio);
                            let max_vel =
                                crate::model::max_output_velocity_rad_s(&self.configuration)
                                    .unwrap_or(f64::INFINITY);
                            localized["min"] = json!(scale / 30.0);
                            localized["exclusiveMin"] = json!(false);
                            localized["max"] = json!((scale / 0.01).min(max_vel));
                            if localized["value"].is_null() {
                                let sweep =
                                    self.configuration["firmwarePolicy"]["calibrationSweepS"]
                                        .as_f64()
                                        .or_else(|| {
                                            self.configuration["firmware"]["policy"]
                                            ["calibrationSweepS"]
                                            .as_f64()
                                        })
                                        .filter(|v| v.is_finite() && (0.01..=30.0).contains(v))
                                        .unwrap_or(1.0);
                                localized["value"] = json!(scale / sweep);
                            }
                        }
                    }
                    if mod_id == "algo-current" && key == "angleSource" {
                        let hw_drv_p = &self.configuration["instances"]["hw-drivers"]["parameters"];
                        let has_motor_enc =
                            hw_drv_p["encoderCapability"].as_str() == Some("present");
                        let obs_inst = &self.configuration["instances"]["algo-observer"];
                        let has_sensorless = obs_inst["enabled"].as_bool() == Some(true)
                            && obs_inst["parameters"]["children"]
                                .as_array()
                                .is_some_and(|arr| {
                                    arr.iter()
                                        .any(|c| matches!(c["type"].as_str(), Some("flux" | "smo")))
                                });
                        let active_sensorless = obs_inst["parameters"]["sensorlessObserver"]
                            .as_str()
                            .filter(|s| matches!(*s, "flux" | "smo"))
                            .unwrap_or("flux");
                        if matches!(
                            localized["value"].as_str(),
                            Some("flux" | "smo" | "observer")
                        ) {
                            localized["value"] = json!(active_sensorless);
                        }
                        localized["options"] = json!([
                            {
                                "value": "encoder",
                                "label": "有感",
                                "note": "",
                                "disabled": !has_motor_enc,
                                "disabledReason": if has_motor_enc { "" } else { "需先在\"执行器\"中启用\"电机轴编码器\"" }
                            },
                            {
                                "value": active_sensorless,
                                "label": "无感",
                                "note": "",
                                "disabled": !has_sensorless,
                                "disabledReason": if has_sensorless { "" } else { "需先在\"观测器\"中启用\"无感控制\"" }
                            }
                        ]);
                    }
                    if mod_id == "algo-calibration" && key == "nonlinearSource" {
                        let obs_inst = &self.configuration["instances"]["algo-observer"];
                        let active_sensorless = obs_inst["parameters"]["sensorlessObserver"]
                            .as_str()
                            .filter(|s| matches!(*s, "flux" | "smo"))
                            .unwrap_or("flux");
                        let obs_child = obs_inst["enabled"]
                            .as_bool()
                            .filter(|&v| v)
                            .filter(|_| obs_inst["runtimeEnabled"].as_bool() != Some(false))
                            .and_then(|_| obs_inst["parameters"]["children"].as_array())
                            .and_then(|arr| {
                                arr.iter()
                                    .find(|c| {
                                        c["type"].as_str() == Some(active_sensorless)
                                            && c["compiled"] == true
                                            && c["enabled"] == true
                                    })
                                    .or_else(|| {
                                        arr.iter().find(|c| {
                                            matches!(c["type"].as_str(), Some("flux" | "smo"))
                                                && c["compiled"] == true
                                                && c["enabled"] == true
                                        })
                                    })
                            });
                        let has_sensorless = obs_child.is_some();
                        let obs_kind = obs_child
                            .and_then(|c| c["type"].as_str())
                            .unwrap_or(active_sensorless);
                        let obs_id = obs_child
                            .and_then(|c| c["id"].as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(obs_kind);
                        let observer_val = format!("observer:{obs_id}:{obs_kind}.angle");
                        let ctrl_p = &self.configuration["instances"]["algo-control"]["parameters"];
                        let has_velocity = crate::generator::modules::motion_loops(ctrl_p)
                            .iter()
                            .any(|l| l == "velocity")
                            && ctrl_p["velocityKp"].as_f64().is_some_and(|v| v > 0.0)
                            && ctrl_p["velocityKi"].as_f64().is_some_and(|v| v > 0.0);
                        let can_sensorless = has_sensorless && has_velocity;
                        let disabled_reason = if !has_sensorless {
                            "需先在\"观测器\"中启用\"无感控制\""
                        } else if !has_velocity {
                            "需先在\"控制环\"中启用\"速度环\"并配置有效的 Kp, Ki"
                        } else {
                            ""
                        };
                        if localized["value"]
                            .as_str()
                            .is_some_and(|s| s == "observer" || s.starts_with("observer:"))
                        {
                            localized["value"] = json!(observer_val);
                        }
                        localized["type"] = json!("select");
                        localized["options"] = json!([
                            { "value": "forced", "label": "强拖", "note": "" },
                            {
                                "value": observer_val,
                                "label": "无感",
                                "note": "",
                                "disabled": !can_sensorless,
                                "disabledReason": disabled_reason
                            }
                        ]);
                    }
                    visible_params.push(localized);
                }
            }
            if mod_id == "algo-control" {
                let pos_fb = inst_params["positionFeedback"].as_str().unwrap_or("");
                if matches!(pos_fb, "motor_reduction" | "output_encoder") {
                    let sf = crate::velocity_feedback::settings(&self.configuration, pos_fb);
                    let sf_method = sf["method"]
                        .as_str()
                        .filter(|m| matches!(*m, "pll" | "difference"))
                        .map(|m| json!(m))
                        .unwrap_or(Value::Null);
                    visible_params.push(json!({
                        "key": "velocityFeedbackMethod",
                        "pointer": format!("/instances/algo-control/parameters/velocityFeedback/{pos_fb}/method"),
                        "label": "速度计算方式",
                        "description": "从编码器位置解算速度反馈的滤波器或观测器方式",
                        "type": "select",
                        "unit": "",
                        "min": Value::Null,
                        "exclusiveMin": false,
                        "max": Value::Null,
                        "value": sf_method,
                        "options": [
                            { "value": "pll", "label": "锁相环", "note": "" },
                            { "value": "difference", "label": "角度差分 + 滤波", "note": "" }
                        ]
                    }));
                    if sf["method"].as_str() == Some("pll") {
                        visible_params.push(json!({
                            "key": "velocityFeedbackBandwidthHz",
                            "pointer": format!("/instances/algo-control/parameters/velocityFeedback/{pos_fb}/bandwidthHz"),
                            "label": "锁相环带宽",
                            "description": "速度解算锁相环带宽频率",
                            "type": "number",
                            "unit": "Hz",
                            "min": 0.0,
                            "exclusiveMin": true,
                            "max": Value::Null,
                            "value": sf["bandwidthHz"],
                            "options": []
                        }));
                    } else if sf["method"].as_str() == Some("difference") {
                        visible_params.push(json!({
                            "key": "velocityFeedbackFilterHz",
                            "pointer": format!("/instances/algo-control/parameters/velocityFeedback/{pos_fb}/filterHz"),
                            "label": "速度滤波截止频率",
                            "description": "角度差分速度低通滤波截止频率",
                            "type": "number",
                            "unit": "Hz",
                            "min": 0.0,
                            "exclusiveMin": true,
                            "max": Value::Null,
                            "value": sf["filterHz"],
                            "options": []
                        }));
                    }
                }
                let has_torque_loop = crate::control_loops::selected(&self.configuration, "torque");
                let hw_drv = &self.configuration["instances"]["hw-drivers"];
                let has_output_encoder = hw_drv["enabled"] == true
                    && hw_drv["runtimeEnabled"] != false
                    && hw_drv["parameters"]["outputEncoderCapability"] == "present";
                let div_val = |key: &str| inst_params[key].as_f64().unwrap_or(1.0).max(1.0);
                let ctrl_base_hz =
                    crate::schedule::background_frequency_hz(&self.configuration, "control")
                        .unwrap_or(4000.0);
                let torque_hz = if has_torque_loop {
                    ctrl_base_hz / div_val("torqueDivider")
                } else {
                    ctrl_base_hz
                };
                let velocity_hz = torque_hz / div_val("velocityDivider");
                for param in &mut visible_params {
                    if param["key"] == "positionFullClosedLoop"
                        && !has_output_encoder
                        && param["value"] != true
                    {
                        param["disabled"] = json!(true);
                    }
                    let (rename_outer, upstream) = match param["key"].as_str().unwrap_or("") {
                        "torqueDivider" => (false, Some(ctrl_base_hz)),
                        "pdDivider" | "velocityDivider" => (!has_torque_loop, Some(torque_hz)),
                        "positionDivider" => (false, Some(velocity_hz)),
                        _ => (false, None),
                    };
                    if rename_outer {
                        param["label"] = json!("控制任务分频系数");
                    }
                    if let Some(base_hz) = upstream {
                        let opts = divider_select_options(base_hz, &param["value"], 1.0, 65535);
                        param["type"] = json!("select");
                        param["options"] = Value::Array(opts);
                    }
                }
            }
            if mod_id == "algo-current" {
                let owner = "hw-peripherals";
                let key = "currentLoopDivider";
                let hw_params = &self.configuration["instances"][owner]["parameters"];
                let mut divider =
                    localize_param_schema(owner, key, &configuration::field(owner, key), hw_params);
                divider["label"] = json!("PWM 分频系数");
                divider["max"] = json!(65536);
                let pwm_hz = hw_params["pwmHz"].as_f64().unwrap_or(20_000.0);
                divider["type"] = json!("select");
                divider["options"] = Value::Array(divider_select_options(
                    pwm_hz,
                    &divider["value"],
                    1000.0,
                    65536,
                ));
                visible_params.insert(0, divider);
                let ad_cycles =
                    self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                        .as_array()
                        .and_then(|arr| {
                            arr.iter()
                                .find(|c| c["type"].as_str() == Some("angle_delay"))
                        })
                        .and_then(|c| c["parameters"]["delayCycles"].as_f64())
                        .unwrap_or(1.5);
                visible_params.push(json!({
                    "key": "angleDelayCycles",
                    "op": "set_angle_delay",
                    "pointer": "",
                    "label": "角度延迟补偿",
                    "description": "按控制周期补偿采样与调制之间的电角度延迟",
                    "type": "number",
                    "unit": "周期",
                    "min": 0.0,
                    "exclusiveMin": false,
                    "max": Value::Null,
                    "value": ad_cycles,
                    "options": []
                }));
            }

            let mut child_items = Vec::new();
            if let Some(children) = inst_params["children"].as_array() {
                for (c_idx, child) in children.iter().enumerate() {
                    if child["compiled"].as_bool() == Some(false) {
                        continue;
                    }
                    let kind = child["type"].as_str().unwrap_or("");
                    if mod_id == "algo-compensator"
                        && matches!(kind, "angle_delay" | "current_calibration")
                    {
                        continue;
                    }
                    if mod_id == "algo-observer" && matches!(kind, "flux" | "smo") {
                        continue;
                    }
                    let c_def = configuration::child_definition(mod_id, kind);
                    let c_title = {
                        let schema_t = configuration::label(&c_def["title"]).to_owned();
                        if !schema_t.is_empty() {
                            schema_t
                        } else {
                            child["name"].as_str().unwrap_or(kind).to_owned()
                        }
                    };
                    let mut c_fields = Vec::new();
                    if let Some(f_arr) = c_def["fields"].as_array() {
                        for f in f_arr {
                            if f["hidden"] == true {
                                continue;
                            }
                            let f_key = f["key"].as_str().unwrap_or("");
                            if f_key.is_empty() {
                                continue;
                            }
                            c_fields.push(localize_child_field(
                                mod_id,
                                c_idx,
                                f_key,
                                f,
                                &child["parameters"],
                            ));
                        }
                    }
                    child_items.push(json!({
                        "index": c_idx,
                        "id": child["id"].as_str().unwrap_or(kind),
                        "type": kind,
                        "title": c_title,
                        "compiled": true,
                        "enabled": true,
                        "fields": c_fields
                    }));
                }
            }

            out.push(json!({
                "id": mod_id,
                "layer": module["layer"].as_str().unwrap_or(""),
                "title": title,
                "purpose": purpose,
                "required": required,
                "enabled": enabled,
                "params": visible_params,
                "children": child_items
            }));
        }
        out
    }
}

#[cfg(test)]
mod calibration_sweep_tests {
    use super::*;

    #[test]
    fn custom_calibration_sweep_scales_electrical_zero_velocity_on_expanded_project() {
        let root = crate::workspace_root();
        let proj_path = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
        let mut service =
            ProjectService::new(root, Some(&proj_path)).expect("load NEO_75H_LD project");
        service.configuration["instances"]["algo-calibration"]["parameters"]["electricalZeroVelocityRadS"] =
            Value::Null;
        service.configuration["firmwarePolicy"]["calibrationSweepS"] = json!(1.0);
        let modules_1s = service.build_localized_module_catalog();
        let find_vel = |mods: &[Value]| -> f64 {
            mods.iter()
                .find(|m| m["id"] == "algo-calibration")
                .and_then(|m| m["params"].as_array())
                .and_then(|ps| ps.iter().find(|p| p["key"] == "electricalZeroVelocityRadS"))
                .and_then(|p| p["value"].as_f64())
                .expect("electricalZeroVelocityRadS value")
        };
        let vel_1s = find_vel(&modules_1s);

        service.configuration["firmwarePolicy"]["calibrationSweepS"] = json!(3.0);
        let modules_3s = service.build_localized_module_catalog();
        let vel_3s = find_vel(&modules_3s);
        assert!(
            (vel_1s / 3.0 - vel_3s).abs() < 1e-6,
            "expected vel_3s={} to equal vel_1s/3={}",
            vel_3s,
            vel_1s / 3.0
        );

        let view = crate::build_view(&service.configuration);
        let profile = crate::rtlink_profile::build_rtlink_profile(&view, None);
        let sdo_vel = profile["sdo"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e["id"] == "algo-calibration.electricalZeroVelocityRadS")
            })
            .and_then(|e| e["defaultValue"].as_f64())
            .expect("SDO electricalZeroVelocityRadS defaultValue");
        assert!(
            (sdo_vel - vel_3s).abs() < 1e-5,
            "expected SDO default {} to match catalog value {}",
            sdo_vel,
            vel_3s
        );
    }
}
