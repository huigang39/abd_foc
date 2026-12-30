use super::*;

impl ProjectService {
    pub(super) fn normalize_current(&mut self) {
        if self.configuration["updatedAt"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            self.configuration["updatedAt"] = json!("2026-12-12T00:00:00.000Z");
        }
        if self.configuration["id"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            self.configuration["id"] = json!("new-project");
        }
        if self.configuration["catalog"]["actuators"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            self.configuration["catalog"]["actuators"] = json!([{
                "id": "actuator-0",
                "name": "",
                "motor": {
                    "polePairs": 7,
                    "resistanceOhm": Value::Null,
                    "inductanceDH": Value::Null,
                    "inductanceQH": Value::Null,
                    "fluxWb": Value::Null,
                    "torqueConstantNmA": Value::Null,
                    "ratedCurrentA": Value::Null,
                    "maxCurrentA": Value::Null,
                    "maxVelocityRpm": Value::Null
                },
                "reducer": {
                    "ratio": 1.0,
                    "efficiency": Value::Null,
                    "backlashArcmin": Value::Null,
                    "maxOutputTorqueNm": Value::Null
                },
                "torqueCalibration": [],
                "torqueCalibrationEnabled": false,
                "stallCurve": []
            }]);
            self.configuration["catalog"]["activeActuatorId"] = json!("actuator-0");
        }
        if self.configuration["catalog"]["drivers"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            self.configuration["catalog"]["drivers"] = json!([{
                "id": "driver-0",
                "name": "",
                "vendor": "unselected",
                "mcu": "",
                "board": "",
                "busVoltageV": Value::Null,
                "busVoltageMinV": Value::Null,
                "busVoltageMaxV": Value::Null,
                "ratedCurrentA": Value::Null,
                "maxCurrentA": Value::Null,
                "pwmHz": Value::Null,
                "adcBits": Value::Null,
                "adcClockHz": Value::Null,
                "deadtimeNs": Value::Null,
                "flashKiB": Value::Null,
                "eraseKiB": Value::Null,
                "firmwareReserveKiB": Value::Null,
                "phaseCurrentScale": Value::Null,
                "terminalVoltageScale": Value::Null,
                "busVoltageScale": Value::Null,
                "shuntResistanceOhm": Value::Null,
                "currentAmplifierGain": Value::Null,
                "bindings": [],
                "memoryLayout": self.configuration["memory"]["layout"].clone(),
                "hardware": {
                    "hw-platform": self.configuration["instances"]["hw-platform"]["parameters"].clone(),
                    "hw-peripherals": self.configuration["instances"]["hw-peripherals"]["parameters"].clone(),
                    "hw-drivers": self.configuration["instances"]["hw-drivers"]["parameters"].clone()
                }
            }]);
            self.configuration["catalog"]["activeDriverId"] = json!("driver-0");
        }
        configuration::normalize_project(&mut self.configuration);
        firmware_policy::initialize(&mut self.configuration);

        {
            let mut children =
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
            if let Some(ad) = children
                .iter_mut()
                .find(|c| c["type"].as_str() == Some("angle_delay"))
            {
                ad["compiled"] = json!(true);
                ad["enabled"] = json!(true);
                ad["routing"]["source"] = json!("feedback.angle");
                if ad["parameters"]["delayCycles"].is_null() {
                    ad["parameters"]["delayCycles"] = json!(1.5);
                }
            } else {
                children.insert(
                    0,
                    json!({
                        "id": "angle_delay",
                        "type": "angle_delay",
                        "name": "角度延迟补偿",
                        "compiled": true,
                        "enabled": true,
                        "routing": { "source": "feedback.angle" },
                        "parameters": { "delayCycles": 1.5 }
                    }),
                );
            }
            self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                Value::Array(children);
        }

        if self.configuration["instances"]["hw-drivers"]["parameters"].is_object() {
            self.configuration["instances"]["hw-drivers"]["parameters"]["gateDriverCapability"] =
                json!("present");
            let cur_gate_model =
                self.configuration["instances"]["hw-drivers"]["parameters"]["gateDriverModel"]
                    .as_str()
                    .unwrap_or("")
                    .trim();
            if cur_gate_model.is_empty() || cur_gate_model == "unselected" {
                self.configuration["instances"]["hw-drivers"]["parameters"]["gateDriverModel"] =
                    json!("discrete");
            }
        }
        sync_encoder_uart_bitrate(&mut self.configuration, None);
        sync_torque_uart_bitrate(&mut self.configuration, None);

        let act_idx = self.active_equipment_index("actuators");
        let motor_ntc = self.configuration["catalog"]["actuators"]
            .as_array()
            .and_then(|a| a.get(act_idx))
            .and_then(|act| act["motor"]["ntcModel"].as_str())
            .filter(|s| !s.is_empty() && *s != "unselected")
            .map(str::to_owned);
        if let Some(res_arr) =
            self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                .as_array_mut()
        {
            for r in res_arr {
                if let Some(ref ntc) = motor_ntc
                    && (r["id"].as_str() == Some("motor-temperature")
                        || (r["preset"].as_str() == Some("temperature")
                            && r["name"].as_str().is_some_and(|n| n.contains("电机"))))
                {
                    let cur_ntc = r["settings"]["ntcModel"].as_str().unwrap_or("");
                    if cur_ntc.is_empty() || cur_ntc == "unselected" || cur_ntc != ntc {
                        r["settings"]["ntcModel"] = json!(ntc);
                    }
                }
            }
        }

        {
            let hw_drv = &self.configuration["instances"]["hw-drivers"]["parameters"];
            let mut active_res_ids = std::collections::BTreeSet::new();
            if hw_drv["encoderCapability"].as_str() == Some("present") {
                for k in ["motorEncoderResource", "outputEncoderResource"] {
                    if let Some(s) = hw_drv[k].as_str().filter(|s| !s.is_empty()) {
                        active_res_ids.insert(s.to_owned());
                    }
                }
            }
            if hw_drv["torqueCapability"].as_str() == Some("present")
                && let Some(s) = hw_drv["torqueSensorResource"]
                    .as_str()
                    .filter(|s| !s.is_empty())
            {
                active_res_ids.insert(s.to_owned());
            }
            if hw_drv["gateDriverCapability"].as_str() == Some("present")
                && hw_drv["gateDriverModel"].as_str().unwrap_or("discrete") != "discrete"
                && let Some(s) = hw_drv["gateDriverResource"]
                    .as_str()
                    .filter(|s| !s.is_empty())
            {
                active_res_ids.insert(s.to_owned());
            }
            if let Some(res_arr) =
                self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                    .as_array_mut()
            {
                res_arr.retain(|r| {
                    let rid = r["id"].as_str().unwrap_or("");
                    let is_auto_bus = rid.starts_with("encoder-bus-")
                        || rid.starts_with("torque-bus-")
                        || rid.starts_with("gate-spi-")
                        || matches!(
                            rid,
                            "gw-uart"
                                | "jg-uart"
                                | "kw-uart"
                                | "xh-uart"
                                | "ld-uart"
                                | "smh-uart"
                                | "drv8353-spi"
                        );
                    !is_auto_bus || active_res_ids.contains(rid)
                });
            }
        }

        let drv_idx = self.active_equipment_index("drivers");
        if let Some(drv_mut) = self.configuration["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.get_mut(drv_idx))
            && let Some(bus_v) = drv_mut["busVoltageV"].as_f64().filter(|v| *v > 0.0)
        {
            let needs_range = drv_mut["busVoltageRangeV"]
                .as_str()
                .and_then(|s| s.split_once('-'))
                .and_then(|(lo, hi)| {
                    Some((
                        lo.trim().parse::<f64>().ok()?,
                        hi.trim().parse::<f64>().ok()?,
                    ))
                })
                .is_none_or(|(lo, hi)| hi <= lo);
            if needs_range {
                let hi = ((bus_v * 1.25).round()).max(60.0);
                drv_mut["busVoltageRangeV"] = json!(format!("0-{hi}"));
            }
        }
        if let Some(drv) = self.configuration["catalog"]["drivers"]
            .as_array()
            .and_then(|a| a.get(drv_idx))
            .cloned()
        {
            for (drv_k, periph_k) in [
                ("pwmHz", "pwmHz"),
                ("deadtimeNs", "deadtimeNs"),
                ("busVoltageV", "busVoltageV"),
                ("adcBits", "adcBits"),
                ("adcReferenceV", "adcReferenceV"),
                ("currentAmplifierGain", "currentGain"),
            ] {
                if periph_k == "currentGain" && crate::neo_pins::supported(&self.configuration) {
                    if let Some(scale) = drv["phaseCurrentScale"].as_f64().filter(|v| *v > 0.) {
                        self.configuration["instances"]["hw-peripherals"]["parameters"][periph_k] =
                            json!(1.0 / scale);
                    }
                    continue;
                }
                if let Some(v) = drv.get(drv_k).filter(|v| !v.is_null()) {
                    self.configuration["instances"]["hw-peripherals"]["parameters"][periph_k] =
                        v.clone();
                }
            }
        }

        self.reconcile_feature_prerequisites();

        if crate::neo_pins::supported(&self.configuration) {
            let choice =
                &self.configuration["instances"]["hw-platform"]["parameters"]["microsecondTimer"];
            if !matches!(choice.as_str(), Some("TIM2" | "TIM5")) {
                let timer =
                    crate::generator::stm32_board::default_microsecond_timer(&self.configuration);
                self.configuration["instances"]["hw-platform"]["parameters"]["microsecondTimer"] =
                    json!(timer);
            }
        }

        let hw_snap = json!({
            "hw-platform": self.configuration["instances"]["hw-platform"]["parameters"],
            "hw-peripherals": self.configuration["instances"]["hw-peripherals"]["parameters"],
            "hw-drivers": self.configuration["instances"]["hw-drivers"]["parameters"],
        });
        if let Some(drv_mut) = self.configuration["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.get_mut(drv_idx))
            && drv_mut["hardware"].is_object()
        {
            drv_mut["hardware"] = hw_snap;
        }
    }

    pub(super) fn reconcile_feature_prerequisites(&mut self) {
        let hw_drv = &self.configuration["instances"]["hw-drivers"]["parameters"];
        let has_encoder = hw_drv["encoderCapability"].as_str() == Some("present");
        let has_torque = hw_drv["torqueCapability"].as_str() == Some("present");

        if let Some(arr) =
            self.configuration["instances"]["algo-observer"]["parameters"]["children"]
                .as_array_mut()
        {
            if !has_torque {
                arr.retain(|c| c["type"].as_str() != Some("torque_dob"));
            }
            crate::project_schema::normalize_module_children("algo-observer", arr);
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-observer"]["enabled"] = json!(any_compiled);
        }

        if let Some(arr) =
            self.configuration["instances"]["algo-filter"]["parameters"]["children"].as_array_mut()
        {
            if !has_torque {
                arr.retain(|c| {
                    !matches!(
                        c["type"].as_str(),
                        Some(
                            "load_torque_low_pass"
                                | "harmonic_reducer_load_torque_motor_velocity_notch"
                        )
                    )
                });
            } else if !has_encoder {
                arr.retain(|c| {
                    c["type"].as_str() != Some("harmonic_reducer_load_torque_motor_velocity_notch")
                });
            }
            crate::project_schema::normalize_module_children("algo-filter", arr);
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-filter"]["enabled"] = json!(any_compiled);
        }

        let mut has_friction_comp = false;
        let mut has_harmonic_comp = false;
        if let Some(arr) =
            self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                .as_array_mut()
        {
            if !has_torque {
                arr.retain(|c| {
                    !matches!(
                        c["type"].as_str(),
                        Some(
                            "harmonic_reducer_torque_harmonic"
                                | "vibration_damping"
                                | "torque_thermal_gradient"
                        )
                    )
                });
            }
            crate::project_schema::normalize_module_children("algo-compensator", arr);
            for c in arr.iter() {
                if c["compiled"].as_bool() != Some(false) && c["enabled"].as_bool() != Some(false) {
                    match c["type"].as_str() {
                        Some("friction") => has_friction_comp = true,
                        Some("harmonic_reducer_torque_harmonic") => has_harmonic_comp = true,
                        _ => {}
                    }
                }
            }
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-compensator"]["enabled"] = json!(any_compiled);
            if any_compiled
                && self.configuration["instances"]["algo-compensator"]["runtimeEnabled"].is_null()
            {
                self.configuration["instances"]["algo-compensator"]["runtimeEnabled"] = json!(true);
            }
        }

        if let Some(loops) =
            self.configuration["instances"]["algo-control"]["parameters"]["controlLoops"]
                .as_array_mut()
        {
            if !has_torque {
                loops.retain(|v| v.as_str() != Some("torque"));
            }
            let has_velocity = loops.iter().any(|v| v.as_str() == Some("velocity"));
            if !has_velocity {
                loops.retain(|v| v.as_str() != Some("position"));
            }
            loops.sort_by_key(|v| {
                crate::control_loops::ORDER
                    .iter()
                    .position(|id| *id == v.as_str().unwrap_or(""))
                    .unwrap_or(crate::control_loops::ORDER.len())
            });
        }
        crate::control_loops::reconcile_modes(&mut self.configuration);

        let is_hfi_sensorless = !has_encoder
            && crate::sensorless::selection(&self.configuration) != "none"
            && self.configuration["instances"]["algo-observer"]["parameters"]["sensorlessStartup"]
                .as_str()
                == Some("hfi");
        for proc_key in ["procedures", "enabledProcedures"] {
            if let Some(procs) = self.configuration["instances"]["algo-calibration"]["parameters"]
                [proc_key]
                .as_array_mut()
            {
                for item in procs.iter_mut() {
                    if item.as_str() == Some("cogging") {
                        *item = json!("friction");
                    }
                }
                let mut seen = Vec::new();
                procs.retain(|v| {
                    let Some(name) = v.as_str() else {
                        return false;
                    };
                    if seen.contains(&name.to_owned()) {
                        return false;
                    }
                    let keep = match name {
                        "electrical_zero"
                        | "motor_encoder_nonlinear"
                        | "output_encoder_nonlinear" => has_encoder,
                        "friction" => (has_encoder || is_hfi_sensorless) && has_friction_comp,
                        "harmonic_reducer_torque_ripple" => {
                            has_torque && has_encoder && has_harmonic_comp
                        }
                        _ => true,
                    };
                    if keep {
                        seen.push(name.to_owned());
                    }
                    keep
                });
            }
        }
        let has_any_cal =
            self.configuration["instances"]["algo-calibration"]["parameters"]["procedures"]
                .as_array()
                .is_some_and(|a| !a.is_empty());
        self.configuration["instances"]["algo-calibration"]["enabled"] = json!(has_any_cal);
        let active_sl = crate::sensorless::selection(&self.configuration).to_owned();
        if self.configuration["instances"]["algo-calibration"]["parameters"]["nonlinearSource"]
            .as_str()
            .is_some_and(|s| s == "observer" || s.starts_with("observer:"))
            && active_sl == "none"
        {
            self.configuration["instances"]["algo-calibration"]["parameters"]["nonlinearSource"] =
                json!("forced");
        }

        let bad_fault_kinds: std::collections::HashSet<String> =
            self.configuration["design"]["faults"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f["detection"]["kind"].as_str())
                .filter(|k| fault_prerequisite_reason(&self.configuration, k).is_some())
                .map(str::to_owned)
                .collect();
        if !bad_fault_kinds.is_empty()
            && let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
        {
            faults.retain(|f| {
                f["detection"]["kind"]
                    .as_str()
                    .is_none_or(|k| !bad_fault_kinds.contains(k))
            });
        }
        firmware_policy::migrate_configuration(&mut self.configuration);
        populate_default_fault_thresholds(&mut self.configuration);
    }
}
