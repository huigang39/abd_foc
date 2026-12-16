use super::*;

impl ProjectService {
    pub(super) fn normalize_current(&mut self) {
        if let Some(obj) = self.configuration.as_object_mut() {
            obj.remove("assembly");
        }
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
                    "maxSpeedRpm": Value::Null
                },
                "reducer": {
                    "ratio": 1.0,
                    "efficiency": Value::Null,
                    "backlashArcmin": Value::Null,
                    "maxOutputTorqueNm": Value::Null
                },
                "torqueCalibration": [],
                "torqueCalibrationEnabled": false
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
        // Some earlier projects only named the board family. Identify the model
        // on import when its original current rating and shunt agree as well.
        if crate::project_v3::is_v3(&self.configuration)
            && self.configuration["board"]["id"] == "neo"
            && self.configuration["board"]["name"] == "NEO"
            && let Some(asset) = neo_board_variants().find(|a|
                a["id"] == self.configuration["actuator"]["id"]
                && a["motor"]["maxCurrentA"] == self.configuration["board"]["power"]["maxCurrentA"]
                && a["boardConfig"]["shuntResistanceOhm"] == self.configuration["board"]["power"]["shuntResistanceOhm"])
        {
            let board = &mut self.configuration["board"];
            board["id"] = asset["id"].clone();
            board["presetId"] = asset["id"].clone();
            board["name"] = asset["name"].clone();
        }
        configuration::normalize_project(&mut self.configuration);
        // Older NEO files used the same unlisted driver ID for every model.
        let idx = self.active_equipment_index("drivers");
        let board = &self.configuration["catalog"]["drivers"][idx];
        if matches!(board["id"].as_str(),Some("neo-driver" | "neo_driver")) {
            let old = board["id"].clone();
            // An unmatched legacy board still uses the NEO base internally.
            let id = neo_board_variant_id(&board["name"]).unwrap_or_else(|| json!("neo"));
            let catalog = &mut self.configuration["catalog"];
            catalog["drivers"][idx]["id"] = id.clone();
            catalog["activeDriverId"] = id.clone();
            if let Some(assemblies) = catalog["assemblies"].as_array_mut() {
                for assembly in assemblies.iter_mut().filter(|a|a["driverId"]==old) {
                    assembly["driverId"] = id.clone();
                }
            }
        }
        firmware_policy::initialize(&mut self.configuration);
        crate::speed_feedback::migrate(&mut self.configuration);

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
                        "parameters": { "delayCycles": 1.5, "delayUs": Value::Null }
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
                if r["name"].as_str() == Some("逆变器温度") {
                    r["name"] = json!("驱动板温度");
                }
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
        if let Some(drivers) = self.configuration["catalog"]["drivers"].as_array_mut() {
            for drv in drivers {
                if let Some(res_arr) = drv["hardware"]["hw-peripherals"]["resources"].as_array_mut()
                {
                    for r in res_arr {
                        if r["name"].as_str() == Some("逆变器温度") {
                            r["name"] = json!("驱动板温度");
                        }
                    }
                }
            }
        }
        if let Some(faults) = self.configuration["design"]["faults"].as_array_mut() {
            for f in faults {
                if f["detection"]["kind"].as_str() == Some("inverter_overtemperature") {
                    if f["name"].as_str() == Some("逆变器过温") {
                        f["name"] = json!("驱动板过温");
                    }
                    if let Some(desc) = f["description"].as_str()
                        && desc.contains("逆变器")
                    {
                        f["description"] = json!(desc.replace("逆变器", "驱动板"));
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
        {
            if let Some(bus_v) = drv_mut["busVoltageV"].as_f64().filter(|v| *v > 0.0) {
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
                    if let Some(scale) = drv["phaseCurrentScale"].as_f64().filter(|v|*v>0.) {
                        self.configuration["instances"]["hw-peripherals"]["parameters"][periph_k] = json!(1.0 / scale);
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
            if let Some(obj) = drv_mut["hardware"]["hw-drivers"].as_object_mut() {
                obj.remove("motorEncoderCapability");
            }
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
                        Some("load_torque_low_pass" | "load_torque_motor_speed_notch")
                    )
                });
            } else if !has_encoder {
                arr.retain(|c| c["type"].as_str() != Some("load_torque_motor_speed_notch"));
            }
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-filter"]["enabled"] = json!(any_compiled);
        }

        let mut has_friction_comp = false;
        let mut has_harmonic_comp = false;
        if let Some(arr) =
            self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                .as_array_mut()
        {
            if !has_encoder {
                arr.retain(|c| c["type"].as_str() != Some("friction"));
            }
            if !has_torque {
                arr.retain(|c| {
                    !matches!(
                        c["type"].as_str(),
                        Some("torque_harmonic" | "vibration_damping")
                    )
                });
            }
            for c in arr.iter() {
                if c["compiled"].as_bool() != Some(false) && c["enabled"].as_bool() != Some(false) {
                    match c["type"].as_str() {
                        Some("friction") => has_friction_comp = true,
                        Some("torque_harmonic") => has_harmonic_comp = true,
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
            self.configuration["instances"]["app-control"]["parameters"]["controlLoops"]
                .as_array_mut()
        {
            if !has_torque {
                loops.retain(|v| v.as_str() != Some("torque"));
            }
            let has_speed = loops.iter().any(|v| v.as_str() == Some("speed"));
            if !has_speed {
                loops.retain(|v| v.as_str() != Some("position"));
            }
        }
        crate::control_loops::reconcile_modes(&mut self.configuration);

        for proc_key in ["procedures", "enabledProcedures"] {
            if let Some(procs) = self.configuration["instances"]["app-calibration"]["parameters"]
                [proc_key]
                .as_array_mut()
            {
                procs.retain(|v| match v.as_str() {
                    Some(
                        "electrical_zero"
                        | "nonlinear"
                        | "motor_encoder_nonlinear"
                        | "output_encoder_nonlinear",
                    ) => has_encoder,
                    Some("friction") => has_encoder && has_friction_comp,
                    Some("torque_ripple") => has_torque && has_encoder && has_harmonic_comp,
                    _ => true,
                });
            }
        }
        let has_any_cal =
            self.configuration["instances"]["app-calibration"]["parameters"]["procedures"]
                .as_array()
                .is_some_and(|a| !a.is_empty());
        self.configuration["instances"]["app-calibration"]["enabled"] = json!(has_any_cal);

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
