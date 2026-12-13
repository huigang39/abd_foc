use super::*;

impl ServeState {
    pub fn apply_mutation(&mut self, params: &Value) -> Result<Value, String> {
        let op = params["op"].as_str().unwrap_or("");
        match op {
            "set_pointer" => {
                let ptr = params["pointer"]
                    .as_str()
                    .ok_or_else(|| "缺少 pointer".to_owned())?;
                let val = params.get("value").cloned().unwrap_or(Value::Null);
                if ptr == "/instances/algo-observer/parameters/sensorlessObserver"
                    && let Some(kind) = val.as_str()
                {
                    crate::sensorless::select(&mut self.configuration, kind)?;
                } else {
                    set_json_pointer(&mut self.configuration, ptr, val.clone());
                    if let Some(mirror_key) = dual_encoder_mirror_target(ptr) {
                        let mirror_ptr = format!("/instances/hw-drivers/parameters/{mirror_key}");
                        set_json_pointer(&mut self.configuration, &mirror_ptr, val);
                    }
                }
                self.normalize_current();
            }
            "set_observer_selections" => {
                if let Some(arr) = params["selections"].as_array() {
                    let want_sl = arr.iter().any(|v| v.as_str() == Some("sensorless"));
                    let want_dob = arr.iter().any(|v| v.as_str() == Some("torque_dob"));
                    let cur_sl = crate::sensorless::selection(&mut self.configuration).to_owned();
                    if want_sl && cur_sl == "none" {
                        let pref = self.configuration["instances"]["algo-observer"]["parameters"]
                            ["sensorlessObserver"]
                            .as_str()
                            .filter(|s| matches!(*s, "flux" | "smo"))
                            .unwrap_or("flux")
                            .to_owned();
                        crate::sensorless::select(&mut self.configuration, &pref)?;
                    } else if !want_sl && cur_sl != "none" {
                        crate::sensorless::select(&mut self.configuration, "none")?;
                    }

                    let mut children =
                        self.configuration["instances"]["algo-observer"]["parameters"]["children"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                    let has_dob = children.iter().any(|c| {
                        c["type"].as_str() == Some("torque_dob")
                            && c["compiled"].as_bool() != Some(false)
                    });
                    if want_dob && !has_dob {
                        if let Some(existing) = children
                            .iter_mut()
                            .find(|c| c["type"].as_str() == Some("torque_dob"))
                        {
                            existing["compiled"] = json!(true);
                            existing["enabled"] = json!(true);
                        } else {
                            let def =
                                configuration::child_definition("algo-observer", "torque_dob");
                            let mut tpl = def["template"].clone();
                            tpl["compiled"] = json!(true);
                            tpl["enabled"] = json!(true);
                            children.push(tpl);
                        }
                    } else if !want_dob {
                        children.retain(|c| c["type"].as_str() != Some("torque_dob"));
                    }
                    let any_compiled = children
                        .iter()
                        .any(|c| c["compiled"].as_bool() != Some(false));
                    self.configuration["instances"]["algo-observer"]["parameters"]["children"] =
                        Value::Array(children);
                    self.configuration["instances"]["algo-observer"]["enabled"] =
                        json!(any_compiled);
                    self.configuration["instances"]["algo-observer"]["runtimeEnabled"] =
                        json!(any_compiled);
                    self.normalize_current();
                }
            }
            "set_sensorless_param" => {
                if let Some(kind) = params["value"].as_str() {
                    crate::sensorless::select(&mut self.configuration, kind)?;
                    self.normalize_current();
                }
            }
            "set_sensorless_child_param" => {
                if let (Some(key), Some(val)) = (params["key"].as_str(), params["value"].as_f64()) {
                    let sl_kind = crate::sensorless::selection(&self.configuration).to_owned();
                    let target_kind = if matches!(sl_kind.as_str(), "flux" | "smo") {
                        sl_kind
                    } else {
                        "flux".to_owned()
                    };
                    if let Some(children) =
                        self.configuration["instances"]["algo-observer"]["parameters"]["children"]
                            .as_array_mut()
                        && let Some(ch) = children
                            .iter_mut()
                            .find(|c| c["type"].as_str() == Some(target_kind.as_str()))
                    {
                        ch["parameters"][key] = json!(val.max(1e-6));
                    }
                    self.normalize_current();
                }
            }
            "set_encoder_bitrate" => {
                if let Some(bps_f) = params["bitrate"].as_f64() {
                    let bps = (bps_f.round() as u64).clamp(300, 50_000_000);
                    sync_encoder_uart_bitrate(&mut self.configuration, Some(bps));
                    self.normalize_current();
                }
            }
            "set_torque_bitrate" => {
                if let Some(bps_f) = params["bitrate"].as_f64() {
                    let bps = (bps_f.round() as u64).clamp(300, 50_000_000);
                    sync_torque_uart_bitrate(&mut self.configuration, Some(bps));
                    self.normalize_current();
                }
            }
            "set_mcu" => {
                if let Some(mcu) = params["mcu"].as_str() {
                    let def = configuration::mcu_definition(mcu);
                    self.configuration["target"]["mcu"] = json!(mcu);
                    if let Some(vendor) = def["vendor"].as_str() {
                        self.configuration["target"]["vendor"] = json!(vendor);
                    }
                    if def["memory"]["layout"].is_object() {
                        self.configuration["memory"]["layout"] = def["memory"]["layout"].clone();
                    }
                    let drv_idx = self.active_equipment_index("drivers");
                    if let Some(drv) = self.configuration["catalog"]["drivers"]
                        .as_array_mut()
                        .and_then(|a| a.get_mut(drv_idx))
                    {
                        drv["mcu"] = json!(mcu);
                        if let Some(vendor) = def["vendor"].as_str() {
                            drv["vendor"] = json!(vendor);
                        }
                    }
                    self.normalize_current();
                }
            }
            "apply_board_preset" => {
                if let Some(target_id) = params["presetId"].as_str() {
                    let prev_drv_params =
                        self.configuration["instances"]["hw-drivers"]["parameters"].clone();
                    let had_enc = prev_drv_params["encoderCapability"].as_str() == Some("present");
                    let presets = configuration::catalog()["boardPresets"]
                        .as_array()
                        .cloned()
                        .unwrap_or_else(|| configuration::load_presets("boards"));
                    if let Some(found) = presets
                        .into_iter()
                        .find(|b| b["id"].as_str() == Some(target_id))
                    {
                        let mut drv = configuration::localized(found["driver"].clone());
                        drv["id"] = json!(target_id);
                        drv["name"] = found["name"].clone();
                        let mcu = drv["mcu"].as_str().unwrap_or("HPM5E3Y").to_owned();
                        let mcu_def = configuration::mcu_definition(&mcu);
                        self.configuration["target"] = json!({
                            "vendor": drv["vendor"],
                            "mcu": mcu,
                            "board": drv["board"]
                        });
                        if drv["hardware"].is_object() {
                            for m in ["hw-platform", "hw-peripherals", "hw-drivers"] {
                                if drv["hardware"][m].is_object() {
                                    self.configuration["instances"][m]["parameters"] =
                                        drv["hardware"][m].clone();
                                }
                            }
                        }
                        if mcu_def["memory"].is_object() {
                            self.configuration["memory"] =
                                configuration::localized(mcu_def["memory"].clone());
                            self.configuration["memory"]["layout"]["board"] = drv["board"].clone();
                            self.configuration["memory"]["layout"]["mcu"] = json!(mcu);
                            self.configuration["memory"]["placementMode"] = json!("layers");
                            if target_id == "neo" {
                                self.configuration["memory"]["placements"] = json!({
                                    "parameters": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector1"],
                                        "budgetKiB": Value::Null
                                    },
                                    "motion-calibration": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector2"],
                                        "budgetKiB": Value::Null
                                    },
                                    "fault-records": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector3"],
                                        "budgetKiB": Value::Null
                                    },
                                    "hw": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector4"],
                                        "budgetKiB": Value::Null
                                    },
                                    "algo": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector5"],
                                        "budgetKiB": Value::Null
                                    },
                                    "app": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector6"],
                                        "budgetKiB": Value::Null
                                    }
                                });
                            } else {
                                ensure_layered_flash_placements(&mut self.configuration);
                            }
                        }
                        let boot_core = mcu_def["cores"]
                            .as_array()
                            .and_then(|a| a.first())
                            .and_then(|c| c["id"].as_str())
                            .unwrap_or("rv32");
                        let mut exec = configuration::Configuration::empty().0["execution"].clone();
                        exec["mcu"] = json!(mcu);
                        exec["bootCore"] = json!(boot_core);
                        if let Some(assigns) = exec["assignments"].as_object_mut() {
                            for v in assigns.values_mut() {
                                *v = json!(boot_core);
                            }
                        }
                        self.configuration["execution"] = exec;
                        self.configuration["build"]["compiler"] =
                            json!(if mcu.starts_with("STM32H7") {
                                "armclang"
                            } else {
                                "gcc"
                            });
                        self.configuration["build"]["toolchainId"] = json!("");
                        self.configuration["build"]["version"] = json!("");
                        if matches!(
                            self.configuration["build"]["optimization"].as_str(),
                            None | Some("" | "unselected")
                        ) {
                            self.configuration["build"]["optimization"] = json!("O2");
                        }
                        if self.configuration["build"]["lto"].is_null() {
                            self.configuration["build"]["lto"] = json!(false);
                        }
                        self.configuration["operation"]["transport"] = json!("jlink");
                        if mcu.starts_with("STM32H7") {
                            let cur_bus =
                                self.configuration["instances"]["app-communication"]["parameters"]
                                    ["bus"]
                                    .as_str()
                                    .unwrap_or("");
                            if cur_bus.is_empty() || cur_bus == "unselected" || cur_bus == "canfd" {
                                self.configuration["instances"]["app-communication"]["enabled"] =
                                    json!(true);
                                self.configuration["instances"]["app-communication"]["runtimeEnabled"] =
                                    json!(true);
                                let comm = &mut self.configuration["instances"]["app-communication"]
                                    ["parameters"];
                                comm["bus"] = json!("shared_memory");
                                comm["protocol"] = json!("neo_shared_memory");
                                comm["protocolBusId"] = json!("ethercat");
                                comm["buses"] = json!([{
                                    "id": "ethercat",
                                    "name": "共享内存",
                                    "transport": "shared_memory",
                                    "protocol": "neo_shared_memory"
                                }]);
                                self.configuration["design"]["protocol"]["transport"] =
                                    json!("shared_memory");
                            }
                            self.configuration["instances"]["algo-modulation"]["parameters"]["dutyMin"] =
                                json!(0.04);
                        }
                        crate::cache_policy::initialize(&mut self.configuration);

                        let idx = self.active_equipment_index("drivers");
                        if let Some(arr) = self.configuration["catalog"]["drivers"].as_array_mut() {
                            if idx < arr.len() {
                                arr[idx] = drv;
                            } else {
                                arr.push(drv);
                            }
                        }
                        self.configuration["catalog"]["activeDriverId"] = json!(target_id);
                        if let Some(asms) =
                            self.configuration["catalog"]["assemblies"].as_array_mut()
                        {
                            for a in asms {
                                a["driverId"] = json!(target_id);
                            }
                        }

                        if had_enc
                            && let (Some(prev_obj), Some(cur_obj)) = (
                                prev_drv_params.as_object(),
                                self.configuration["instances"]["hw-drivers"]["parameters"]
                                    .as_object_mut(),
                            )
                        {
                            for (k, v) in prev_obj {
                                if !k.starts_with("gateDriver") && !k.starts_with("torque") {
                                    cur_obj.insert(k.clone(), v.clone());
                                }
                            }
                            cur_obj.insert("motorEncoderResource".into(), json!(""));
                            cur_obj.insert("outputEncoderResource".into(), json!(""));
                            ensure_compatible_sensor_interface(&mut self.configuration, "encoder");
                        }
                        self.normalize_current();
                    }
                }
            }
            "apply_actuator_preset" => {
                if let Some(target_id) = params["presetId"].as_str() {
                    let presets = configuration::load_presets("actuators");
                    if let Some(found) = presets.into_iter().find(|p| {
                        let a = if p["asset"].is_object() {
                            &p["asset"]
                        } else {
                            p
                        };
                        a["id"].as_str() == Some(target_id)
                    }) {
                        let mut asset = if found["asset"].is_object() {
                            found["asset"].clone()
                        } else {
                            found
                        };
                        asset["id"] = json!(target_id);
                        let neo_board_cfg = asset.get("neoBoard").cloned().unwrap_or(Value::Null);
                        if let Some(obj) = asset.as_object_mut() {
                            obj.remove("neoBoard");
                        }
                        let preset_tq_sensor = asset["sensors"]["torque"]
                            .as_str()
                            .unwrap_or("")
                            .to_ascii_uppercase();
                        let act_rated_i = asset["motor"]["ratedCurrentA"].as_f64();
                        let act_max_i = asset["motor"]["maxCurrentA"].as_f64();
                        let act_max_out_t = asset["reducer"]["maxOutputTorqueNm"].as_f64();

                        let idx = self.active_equipment_index("actuators");
                        if let Some(arr) = self.configuration["catalog"]["actuators"].as_array_mut()
                        {
                            if idx < arr.len() {
                                arr[idx] = asset;
                            } else {
                                arr.push(asset);
                            }
                        }
                        self.configuration["catalog"]["activeActuatorId"] = json!(target_id);
                        if let Some(asms) =
                            self.configuration["catalog"]["assemblies"].as_array_mut()
                        {
                            for a in asms {
                                a["actuatorId"] = json!(target_id);
                            }
                        }

                        if target_id.starts_with("neo_") {
                            let has_tq = matches!(preset_tq_sensor.as_str(), "LD" | "KW" | "SMH");
                            if has_tq
                                && let Some(max_t) =
                                    act_max_out_t.filter(|v| v.is_finite() && *v > 0.0)
                            {
                                self.configuration["instances"]["app-control"]["parameters"]["torqueLimitNm"] =
                                    json!(max_t);
                            }
                            let is_stm32h7 = self.configuration["target"]["mcu"]
                                .as_str()
                                .is_some_and(|m| m.starts_with("STM32H7"));
                            if is_stm32h7 && neo_board_cfg.is_object() {
                                let shunt = neo_board_cfg["shuntResistanceOhm"]
                                    .as_f64()
                                    .unwrap_or(0.0025);
                                let amp_gain = neo_board_cfg["currentAmplifierGain"]
                                    .as_f64()
                                    .unwrap_or(10.0);
                                let scale_a = neo_board_cfg["phaseCurrentScale"]
                                    .as_f64()
                                    .unwrap_or_else(|| 1.0 / (shunt * amp_gain));
                                let cur_gain = 1.0 / scale_a;
                                let gate_kind =
                                    neo_board_cfg["gateDriver"].as_str().unwrap_or("discrete");

                                let drv_idx = self.active_equipment_index("drivers");
                                if let Some(drv) = self.configuration["catalog"]["drivers"]
                                    .as_array_mut()
                                    .and_then(|a| a.get_mut(drv_idx))
                                {
                                    drv["shuntResistanceOhm"] = json!(shunt);
                                    drv["currentAmplifierGain"] = json!(amp_gain);
                                    drv["phaseCurrentScale"] = json!(scale_a);
                                    if drv["busVoltageMinV"].is_null() {
                                        drv["busVoltageMinV"] = json!(18.0);
                                    }
                                    if drv["busVoltageMaxV"].is_null() {
                                        drv["busVoltageMaxV"] = json!(60.0);
                                    }
                                    if let Some(ri) = act_rated_i {
                                        drv["ratedCurrentA"] = json!(ri);
                                    }
                                    if let Some(mi) = act_max_i {
                                        drv["maxCurrentA"] = json!(mi);
                                    }
                                }
                                self.configuration["instances"]["hw-peripherals"]["parameters"]["currentGain"] =
                                    json!(cur_gain);
                                if let Some(res_arr) =
                                    self.configuration["instances"]["hw-peripherals"]["parameters"]
                                        ["resources"]
                                        .as_array_mut()
                                {
                                    for r in res_arr.iter_mut() {
                                        if r["preset"].as_str() == Some("phase-current") {
                                            r["settings"]["currentGain"] = json!(cur_gain);
                                        }
                                    }
                                    res_arr.retain(|r| {
                                        !matches!(
                                            r["id"].as_str(),
                                            Some(
                                                "GATE_ENABLE"
                                                    | "GATE_DISABLE"
                                                    | "drv8353-spi"
                                                    | "ld-uart"
                                                    | "kw-uart"
                                                    | "smh-uart"
                                            )
                                        )
                                    });
                                    if gate_kind == "DRV8353S" {
                                        res_arr.push(json!({
                                            "id": "GATE_ENABLE",
                                            "name": "门极使能",
                                            "kind": "gpio",
                                            "instance": "GPIO",
                                            "pins": { "IO": "PE1" },
                                            "settings": { "direction": "output", "pull": "none", "initialLevel": "low" }
                                        }));
                                        res_arr.push(json!({
                                            "id": "drv8353-spi",
                                            "name": "DRV8353",
                                            "kind": "spi",
                                            "instance": "SPI2",
                                            "pins": { "SCK": "PB13", "MISO": "PB14", "MOSI": "PB15", "NSS": "PB12" },
                                            "settings": { "clockHz": 1562500, "mode": "1", "wordBits": 16 }
                                        }));
                                    } else {
                                        res_arr.push(json!({
                                            "id": "GATE_DISABLE",
                                            "name": "门极禁止",
                                            "kind": "gpio",
                                            "instance": "GPIO",
                                            "pins": { "IO": "PE1" },
                                            "settings": { "direction": "output", "pull": "none", "initialLevel": "high" }
                                        }));
                                    }
                                    match preset_tq_sensor.as_str() {
                                        "LD" => res_arr.push(json!({
                                            "id": "ld-uart",
                                            "name": "蓝点力矩传感器",
                                            "kind": "uart",
                                            "instance": "USART3",
                                            "pins": { "TX": "PD8", "RX": "PD9", "DE": "PD12" },
                                            "settings": { "bitrate": 256000, "physical": "rs485", "parity": "none", "stopBits": "1" }
                                        })),
                                        "KW" => res_arr.push(json!({
                                            "id": "kw-uart",
                                            "name": "坤维力矩传感器",
                                            "kind": "uart",
                                            "instance": "USART3",
                                            "pins": { "TX": "PD8", "RX": "PD9", "DE": "PD12" },
                                            "settings": { "bitrate": 256000, "physical": "rs485", "parity": "none", "stopBits": "1" }
                                        })),
                                        "SMH" => res_arr.push(json!({
                                            "id": "smh-uart",
                                            "name": "三木禾力矩传感器",
                                            "kind": "uart",
                                            "instance": "USART3",
                                            "pins": { "TX": "PD8", "RX": "PD9", "DE": "PD12" },
                                            "settings": { "bitrate": 2500000, "physical": "rs485", "parity": "none", "stopBits": "1" }
                                        })),
                                        _ => {}
                                    }
                                }

                                let hw_drv = &mut self.configuration["instances"]["hw-drivers"]["parameters"];
                                hw_drv["encoderCapability"] = json!("present");
                                hw_drv["outputEncoderCapability"] = json!("present");
                                if gate_kind == "DRV8353S" {
                                    hw_drv["gateDriverCapability"] = json!("present");
                                    hw_drv["gateDriverModel"] = json!("DRV8353S");
                                    hw_drv["gateDriverEnablePin"] = json!("PE1");
                                    hw_drv["gateDriverEnableLevel"] = json!("high");
                                    hw_drv["gateDriverInterface"] = json!("spi");
                                    hw_drv["gateDriverResource"] = json!("drv8353-spi");
                                    hw_drv["gateDriverBitrate"] = json!(1562500);
                                    hw_drv["gateDriverSourceHighMa"] = json!("1000");
                                    hw_drv["gateDriverSinkHighMa"] = json!("2000");
                                    hw_drv["gateDriverSourceLowMa"] = json!("1000");
                                    hw_drv["gateDriverSinkLowMa"] = json!("2000");
                                    hw_drv["gateDriverDeadtimeNs"] = json!("100");
                                    hw_drv["gateDriverVdsMv"] = json!("600");
                                    hw_drv["gateDriverDeglitchUs"] = json!("2");
                                } else {
                                    hw_drv["gateDriverCapability"] = json!("present");
                                    hw_drv["gateDriverModel"] = json!("discrete");
                                    hw_drv["gateDriverEnablePin"] = json!("PE1");
                                    hw_drv["gateDriverEnableLevel"] = json!("low");
                                    hw_drv["gateDriverInterface"] = json!("unselected");
                                    hw_drv["gateDriverResource"] = json!("");
                                    hw_drv["gateDriverSourceHighMa"] = json!("unselected");
                                    hw_drv["gateDriverSinkHighMa"] = json!("unselected");
                                    hw_drv["gateDriverSourceLowMa"] = json!("unselected");
                                    hw_drv["gateDriverSinkLowMa"] = json!("unselected");
                                }
                                match preset_tq_sensor.as_str() {
                                    "LD" => {
                                        let default_ld_gain = match target_id {
                                            "neo_55h_ld" => 0.9559,
                                            "neo_65h_ld" => 1.22,
                                            "neo_75h_ld" => -1.1939,
                                            _ => 1.0,
                                        };
                                        let tq_gain = neo_board_cfg["torqueSensorGain"]
                                            .as_f64()
                                            .unwrap_or(default_ld_gain);
                                        hw_drv["torqueCapability"] = json!("present");
                                        hw_drv["torqueSensorModel"] = json!("MC_TOR_SENSOR_LD");
                                        hw_drv["torqueSensorInterface"] = json!("rs485");
                                        hw_drv["torqueSensorResource"] = json!("ld-uart");
                                        hw_drv["torqueSensorBitrate"] = json!(256000);
                                        hw_drv["torqueSensorTiming"] = json!("periodic");
                                        hw_drv["torqueSensorUnit"] = json!("nm");
                                        hw_drv["torqueSensorGain"] = json!(tq_gain);
                                    }
                                    "KW" => {
                                        let tq_gain = neo_board_cfg["torqueSensorGain"]
                                            .as_f64()
                                            .unwrap_or(-1.0);
                                        hw_drv["torqueCapability"] = json!("present");
                                        hw_drv["torqueSensorModel"] = json!("MC_TOR_SENSOR_KW");
                                        hw_drv["torqueSensorInterface"] = json!("rs485");
                                        hw_drv["torqueSensorResource"] = json!("kw-uart");
                                        hw_drv["torqueSensorBitrate"] = json!(256000);
                                        hw_drv["torqueSensorTiming"] = json!("periodic");
                                        hw_drv["torqueSensorUnit"] = json!("nm");
                                        hw_drv["torqueSensorGain"] = json!(tq_gain);
                                    }
                                    "SMH" => {
                                        let tq_gain = neo_board_cfg["torqueSensorGain"]
                                            .as_f64()
                                            .unwrap_or(-1.0);
                                        hw_drv["torqueCapability"] = json!("present");
                                        hw_drv["torqueSensorModel"] = json!("MC_TOR_SENSOR_SMH");
                                        hw_drv["torqueSensorInterface"] = json!("rs485");
                                        hw_drv["torqueSensorResource"] = json!("smh-uart");
                                        hw_drv["torqueSensorBitrate"] = json!(2500000);
                                        hw_drv["torqueSensorTiming"] = json!("periodic");
                                        hw_drv["torqueSensorUnit"] = json!("nm");
                                        hw_drv["torqueSensorGain"] = json!(tq_gain);
                                    }
                                    _ => {
                                        hw_drv["torqueCapability"] = json!("absent");
                                        hw_drv["torqueSensorModel"] = json!("none");
                                        hw_drv["torqueSensorInterface"] = json!("unselected");
                                        hw_drv["torqueSensorResource"] = json!("");
                                        hw_drv["torqueSensorBitrate"] = Value::Null;
                                    }
                                }
                            }

                            let has_tq = matches!(preset_tq_sensor.as_str(), "LD" | "KW" | "SMH");

                            let cur_mod = &mut self.configuration["instances"]["algo-modulation"]["parameters"];
                            if matches!(cur_mod["method"].as_str(), None | Some("" | "unselected"))
                            {
                                cur_mod["method"] = json!("svpwm");
                            }
                            if cur_mod["dutyMin"].is_null() {
                                cur_mod["dutyMin"] = json!(0.04);
                            }
                            if cur_mod["dutyMax"].is_null() {
                                cur_mod["dutyMax"] = json!(0.99);
                            }

                            let cur_loop =
                                &mut self.configuration["instances"]["algo-current"]["parameters"];
                            if cur_loop["bandwidthHz"].is_null() {
                                cur_loop["bandwidthHz"] = json!(1000.0);
                            }
                            if matches!(
                                cur_loop["angleSource"].as_str(),
                                None | Some("" | "unselected" | "forced")
                            ) {
                                cur_loop["angleSource"] = json!("encoder");
                            }

                            let st_p =
                                &mut self.configuration["instances"]["app-state"]["parameters"];
                            if matches!(
                                st_p["stateMachine"].as_str(),
                                None | Some("" | "unselected")
                            ) {
                                st_p["stateMachine"] = json!("cia402");
                                st_p["cia402Modes"] = json!([
                                    "pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc", "hm"
                                ]);
                                st_p["profileVelocityRadS"] = json!(0.3);
                                st_p["profileAccelerationRadS2"] = json!(0.5);
                                st_p["profileDecelerationRadS2"] = json!(1.0);
                                st_p["profileTorqueSlopeNmS"] = json!(0.5);
                                st_p["profilePositionWindowRad"] = json!(0.02);
                                st_p["profileVelocityWindowRadS"] = json!(0.03);
                                st_p["profileTorqueWindowNm"] = json!(0.03);
                                st_p["profileTargetTimeMs"] = json!(100);
                                st_p["homeOffsetRad"] = json!(0.0);
                                st_p["homingMethod"] = json!("37");
                            } else if matches!(
                                st_p["homingMethod"].as_str(),
                                None | Some("" | "unselected")
                            ) {
                                st_p["homeOffsetRad"] = json!(0.0);
                                st_p["homingMethod"] = json!("37");
                            }

                            if let Some(tasks) = self
                                .configuration
                                .pointer_mut("/design/schedule/tasks")
                                .and_then(Value::as_array_mut)
                            {
                                for task in tasks.iter_mut() {
                                    let tid = task["id"].as_str().unwrap_or("");
                                    if tid == "current" {
                                        continue;
                                    }
                                    if task["frequencyHz"].as_f64().filter(|v| *v >= 1.0).is_none()
                                    {
                                        task["frequencyHz"] = json!(1000);
                                    }
                                }
                            }

                            let ctrl =
                                &mut self.configuration["instances"]["app-control"]["parameters"];
                            if !has_tq {
                                if let Some(obj) = ctrl.as_object_mut() {
                                    obj.remove("torqueLimitNm");
                                }
                            }
                            if ctrl["outerHz"].as_f64().filter(|v| *v >= 1.0).is_none() {
                                ctrl["outerHz"] = json!(1000);
                            }
                            if ctrl["speedKp"].is_null() {
                                ctrl["speedKp"] = json!(5.0);
                            }
                            if ctrl["speedKi"].is_null() {
                                ctrl["speedKi"] = json!(10.0);
                            }
                            if ctrl["speedKd"].is_null() {
                                ctrl["speedKd"] = json!(0.0);
                            }
                            if ctrl["positionKp"].is_null() {
                                ctrl["positionKp"] = json!(5.0);
                            }
                            if ctrl["pdKp"].is_null() {
                                ctrl["pdKp"] = json!(2.0);
                            }
                            if ctrl["pdKd"].is_null() {
                                ctrl["pdKd"] = json!(0.2);
                            }
                            if matches!(
                                ctrl["speedFeedback"]["motor_reduction"]["method"].as_str(),
                                None | Some("" | "unselected")
                            ) || ctrl["speedFeedback"]["motor_reduction"]["bandwidthHz"]
                                .as_f64()
                                .filter(|v| *v > 0.0)
                                .is_none()
                            {
                                ctrl["speedFeedback"]["motor_reduction"] = json!({
                                    "method": "pll",
                                    "bandwidthHz": 50,
                                    "filterHz": Value::Null
                                });
                            }
                            if has_tq {
                                ctrl["controlLoops"] = json!(["torque", "speed", "position", "pd"]);
                                if ctrl["torqueKt"].is_null() {
                                    ctrl["torqueKt"] = json!(1.0);
                                }
                                if ctrl["torqueKs"].is_null() {
                                    ctrl["torqueKs"] = json!(0.0);
                                }
                                if ctrl["torqueKv"].is_null() {
                                    ctrl["torqueKv"] = json!(30.0);
                                }
                            } else {
                                ctrl["controlLoops"] = json!(["speed", "position", "pd"]);
                            }
                            if ctrl["positionFeedback"].as_str().unwrap_or("").is_empty()
                                || ctrl["positionFeedback"].as_str() == Some("unselected")
                            {
                                ctrl["positionFeedback"] = json!("motor_reduction");
                            }

                            self.configuration["instances"]["algo-observer"]["enabled"] =
                                json!(true);
                            self.configuration["instances"]["algo-observer"]["runtimeEnabled"] =
                                json!(true);
                            let mut obs_children = self.configuration["instances"]["algo-observer"]
                                ["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if !has_tq {
                                obs_children.retain(|c| c["type"].as_str() != Some("torque_dob"));
                            }
                            if !obs_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("motor_pll"))
                            {
                                obs_children.push(json!({
                                    "id": "motor_pll",
                                    "type": "motor_pll",
                                    "name": "电机速度锁相环",
                                    "compiled": true,
                                    "enabled": true,
                                    "parameters": { "bandwidthHz": 50 }
                                }));
                            }
                            if has_tq
                                && !obs_children
                                    .iter()
                                    .any(|c| c["type"].as_str() == Some("torque_dob"))
                            {
                                obs_children.push(json!({
                                    "id": "torque_dob",
                                    "type": "torque_dob",
                                    "name": "负载力矩扰动观测器",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": {},
                                    "parameters": { "cutoffHz": 10, "gain": 1, "limitNm": 30, "slewNmS": 128 }
                                }));
                            }
                            if !obs_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("flux"))
                            {
                                obs_children.push(json!({
                                    "id": "flux",
                                    "type": "flux",
                                    "name": "磁链观测器",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": {},
                                    "parameters": { "pllBandwidthHz": 50 }
                                }));
                            }
                            self.configuration["instances"]["algo-observer"]["parameters"]["children"] =
                                Value::Array(obs_children);
                            self.configuration["instances"]["algo-observer"]["parameters"]["speedOutput"] =
                                json!("motor_pll.speed");

                            self.configuration["instances"]["algo-compensator"]["enabled"] =
                                json!(true);
                            self.configuration["instances"]["algo-compensator"]["runtimeEnabled"] =
                                json!(true);
                            let mut comp_children = self.configuration["instances"]
                                ["algo-compensator"]["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if !has_tq {
                                comp_children.retain(|c| {
                                    !matches!(
                                        c["type"].as_str(),
                                        Some("torque_harmonic" | "torque_inertia")
                                    )
                                });
                            } else if !comp_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("torque_harmonic"))
                            {
                                comp_children.insert(
                                    0,
                                    json!({
                                        "id": "torque_harmonic",
                                        "type": "torque_harmonic",
                                        "name": "负载力矩倍频",
                                        "compiled": true,
                                        "enabled": true,
                                        "routing": {},
                                        "parameters": { "gain": 1, "limitNm": 2.0, "delayUs": 0 }
                                    }),
                                );
                            }
                            let safe_lim_a = (act_rated_i.unwrap_or(2.4) * 0.8).clamp(0.5, 5.0);
                            let safe_lim_a = (safe_lim_a * 100.0).round() / 100.0;
                            if !comp_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("friction"))
                            {
                                comp_children.push(json!({
                                    "id": "friction",
                                    "type": "friction",
                                    "name": "摩擦补偿",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": { "source": "feedback.speed" },
                                    "parameters": {
                                        "gain": 0.85,
                                        "limitA": safe_lim_a,
                                        "transitionRadS": 0.1,
                                        "slewAS": 10
                                    }
                                }));
                            }
                            if !comp_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("angle_delay"))
                            {
                                comp_children.push(json!({
                                    "id": "angle-delay",
                                    "type": "angle_delay",
                                    "name": "电角度延迟补偿",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": { "source": "feedback.angle" },
                                    "parameters": { "delayCycles": 1.5, "delayUs": Value::Null }
                                }));
                            }
                            self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                                Value::Array(comp_children);

                            let mut filt_children = self.configuration["instances"]["algo-filter"]
                                ["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if !has_tq {
                                filt_children.retain(|c| {
                                    !c["type"].as_str().unwrap_or("").starts_with("load_torque_")
                                });
                            } else if !filt_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("load_torque_low_pass"))
                            {
                                filt_children.push(json!({
                                    "id": "load_torque_low_pass",
                                    "type": "load_torque_low_pass",
                                    "name": "负载力矩低通",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": {},
                                    "parameters": { "cutoffHz": 20 }
                                }));
                            }
                            let has_filt = !filt_children.is_empty();
                            self.configuration["instances"]["algo-filter"]["parameters"]["children"] =
                                Value::Array(filt_children);
                            self.configuration["instances"]["algo-filter"]["enabled"] =
                                json!(has_filt);
                            self.configuration["instances"]["algo-filter"]["runtimeEnabled"] =
                                json!(has_filt);

                            let mut procs = vec![
                                json!("motor_encoder_nonlinear"),
                                json!("electrical_zero"),
                                json!("friction"),
                            ];
                            if has_tq {
                                procs.push(json!("torque_ripple"));
                            }
                            let rated_i = act_rated_i.unwrap_or(2.4).max(0.8);
                            let cal_i = ((rated_i * 0.45).clamp(0.6, 2.0) * 100.0).round() / 100.0;
                            let fric_i = ((rated_i * 0.65).clamp(0.8, 2.5) * 100.0).round() / 100.0;
                            self.configuration["instances"]["app-calibration"]["enabled"] =
                                json!(true);
                            self.configuration["instances"]["app-calibration"]["runtimeEnabled"] =
                                json!(true);
                            let cal_p = &mut self.configuration["instances"]["app-calibration"]["parameters"];
                            cal_p["procedures"] = Value::Array(procs.clone());
                            cal_p["enabledProcedures"] = Value::Array(procs);
                            cal_p["electricalZeroSource"] = json!("forced");
                            cal_p["nonlinearSource"] = json!("observer:flux:flux.angle");
                            if cal_p["electricalZeroCurrentA"]
                                .as_f64()
                                .filter(|v| *v > 0.0 && *v <= rated_i)
                                .is_none()
                            {
                                cal_p["electricalZeroCurrentA"] = json!(cal_i);
                            }
                            if cal_p["nonlinearCurrentA"]
                                .as_f64()
                                .filter(|v| *v > 0.0 && *v <= rated_i)
                                .is_none()
                            {
                                cal_p["nonlinearCurrentA"] = json!(cal_i);
                            }
                            if cal_p["nonlinearSpeedRadS"]
                                .as_f64()
                                .filter(|v| *v > 0.0)
                                .is_none()
                            {
                                cal_p["nonlinearSpeedRadS"] = json!(0.3);
                            }
                            if cal_p["frictionCurrentA"]
                                .as_f64()
                                .filter(|v| *v > 0.0 && *v <= rated_i)
                                .is_none()
                            {
                                cal_p["frictionCurrentA"] = json!(fric_i);
                            }
                            if cal_p["frictionSpeedRadS"]
                                .as_f64()
                                .filter(|v| *v > 0.0)
                                .is_none()
                            {
                                cal_p["frictionSpeedRadS"] = json!(0.5);
                            }
                            if has_tq {
                                if cal_p["rippleCurrentA"]
                                    .as_f64()
                                    .filter(|v| *v > 0.0 && *v <= rated_i)
                                    .is_none()
                                {
                                    cal_p["rippleCurrentA"] = json!(fric_i);
                                }
                                if cal_p["rippleSpeedRadS"]
                                    .as_f64()
                                    .filter(|v| *v > 0.0)
                                    .is_none()
                                {
                                    cal_p["rippleSpeedRadS"] = json!(0.08726646259971647);
                                }
                            }
                        }

                        self.normalize_current();
                    }
                }
            }
            "open_workspace_project" => {
                let stem = params["stem"].as_str().ok_or("缺少工程名称")?;
                let candidate = paths::resolve_project_file(&self.root.join("projects").join(stem));
                if !candidate.is_file() {
                    return Err(format!("找不到工作区工程 {stem}"));
                }
                self.open_project(&candidate)?;
            }
            "toggle_module" => {
                if let Some(mod_id) = params["moduleId"].as_str() {
                    let next = params["enabled"].as_bool().unwrap_or_else(|| {
                        !self.configuration["instances"][mod_id]["enabled"]
                            .as_bool()
                            .unwrap_or(false)
                    });
                    self.configuration["instances"][mod_id]["enabled"] = json!(next);
                    if next && mod_id == "app-communication" {
                        let cur_bus = self.configuration["instances"]["app-communication"]
                            ["parameters"]["bus"]
                            .as_str()
                            .unwrap_or("");
                        if cur_bus.is_empty() || cur_bus == "unselected" {
                            self.configuration["instances"]["app-communication"]["parameters"]["bus"] =
                                json!("canfd");
                        }
                        self.normalize_current();
                    }
                }
            }
            "toggle_child" => {
                if let (Some(mod_id), Some(idx)) =
                    (params["moduleId"].as_str(), params["index"].as_u64())
                    && let Some(child) =
                        self.configuration["instances"][mod_id]["parameters"]["children"]
                            .as_array_mut()
                            .and_then(|a| a.get_mut(idx as usize))
                {
                    let next = params["enabled"]
                        .as_bool()
                        .unwrap_or_else(|| !child["enabled"].as_bool().unwrap_or(true));
                    child["enabled"] = json!(next);
                }
            }
            "set_compiled_children" => {
                if let (Some(mod_id), Some(req_arr)) =
                    (params["moduleId"].as_str(), params["types"].as_array())
                {
                    let wanted: Vec<String> = req_arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let existing =
                        self.configuration["instances"][mod_id]["parameters"]["children"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                    let mut next_children = Vec::new();
                    for mut ch in existing {
                        let kind = ch["type"].as_str().unwrap_or("").to_owned();
                        if mod_id == "algo-compensator"
                            && matches!(kind.as_str(), "angle_delay" | "current_calibration")
                        {
                            next_children.push(ch);
                            continue;
                        }
                        if wanted.contains(&kind) {
                            ch["compiled"] = json!(true);
                            ch["enabled"] = json!(true);
                            next_children.push(ch);
                        }
                    }
                    for kind in &wanted {
                        if !next_children
                            .iter()
                            .any(|c| c["type"].as_str() == Some(kind.as_str()))
                        {
                            let def = configuration::child_definition(mod_id, kind);
                            let mut tpl = if def["template"].is_object() {
                                def["template"].clone()
                            } else {
                                json!({
                                    "id": kind,
                                    "type": kind,
                                    "name": configuration::label(&def["title"]),
                                    "routing": {},
                                    "parameters": {}
                                })
                            };
                            tpl["compiled"] = json!(true);
                            tpl["enabled"] = json!(true);
                            next_children.push(tpl);
                        }
                    }
                    let has_any_compiled = next_children
                        .iter()
                        .any(|c| c["compiled"].as_bool() != Some(false));
                    self.configuration["instances"][mod_id]["parameters"]["children"] =
                        Value::Array(next_children);
                    self.configuration["instances"][mod_id]["enabled"] = json!(has_any_compiled);
                    self.configuration["instances"][mod_id]["runtimeEnabled"] =
                        json!(has_any_compiled);
                    self.normalize_current();
                }
            }
            "set_communication_selection" => {
                let buses = params["buses"].as_array().ok_or("缺少通信通道列表")?;
                communication::select(&mut self.configuration, buses)?;
                self.normalize_current();
            }
            "set_canfd_config" => {
                let dp = &mut self.configuration["design"]["protocol"];
                if let Some(node_id) = params["nodeId"]
                    .as_u64()
                    .or_else(|| params["nodeId"].as_str().and_then(|s| s.parse().ok()))
                {
                    dp["nodeId"] = json!(node_id.clamp(1, 31));
                }
                if let Some(nom) = params["nominalBitrate"].as_u64().or_else(|| {
                    params["nominalBitrate"]
                        .as_str()
                        .and_then(|s| s.parse().ok())
                }) {
                    dp["bitrate"] = json!(nom);
                }
                if let Some(dat) = params["dataBitrate"]
                    .as_u64()
                    .or_else(|| params["dataBitrate"].as_str().and_then(|s| s.parse().ok()))
                {
                    dp["dataBitrate"] = json!(dat);
                }
                self.normalize_current();
            }
            "set_angle_delay" => {
                let mut children =
                    self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                let pos = children
                    .iter()
                    .position(|c| c["type"].as_str() == Some("angle_delay"));
                let mut entry = pos.map(|i| children[i].clone()).unwrap_or_else(|| {
                    json!({
                        "id": "angle_delay",
                        "type": "angle_delay",
                        "name": "角度延迟补偿",
                        "compiled": true,
                        "enabled": true,
                        "routing": { "source": "feedback.angle" },
                        "parameters": { "delayCycles": 1.5, "delayUs": Value::Null }
                    })
                });
                if let Some(en) = params["enabled"].as_bool() {
                    entry["compiled"] = json!(en);
                    entry["enabled"] = json!(en);
                }
                if let Some(cyc) = params["delayCycles"].as_f64() {
                    entry["parameters"]["delayCycles"] = json!(cyc.max(0.0));
                    entry["compiled"] = json!(true);
                }
                entry["routing"]["source"] = json!("feedback.angle");
                if let Some(i) = pos {
                    children[i] = entry;
                } else {
                    children.insert(0, entry);
                }
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                    Value::Array(children);
                self.normalize_current();
            }
            "set_board_ntc" => {
                if let Some(ntc) = params["ntcModel"].as_str() {
                    if let Some(res_arr) =
                        self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                            .as_array_mut()
                    {
                        for r in res_arr {
                            if r["id"].as_str() == Some("inverter-temperature")
                                || (r["preset"].as_str() == Some("temperature")
                                    && matches!(
                                        r["name"].as_str(),
                                        Some("驱动板温度" | "逆变器温度")
                                    ))
                            {
                                r["settings"]["ntcModel"] = json!(ntc);
                            }
                        }
                    }
                    let drv_idx = self.active_equipment_index("drivers");
                    if let Some(res_arr) = self.configuration["catalog"]["drivers"]
                        .as_array_mut()
                        .and_then(|a| a.get_mut(drv_idx))
                        .and_then(|d| d["hardware"]["hw-peripherals"]["resources"].as_array_mut())
                    {
                        for r in res_arr {
                            if r["id"].as_str() == Some("inverter-temperature")
                                || (r["preset"].as_str() == Some("temperature")
                                    && matches!(
                                        r["name"].as_str(),
                                        Some("驱动板温度" | "逆变器温度")
                                    ))
                            {
                                r["settings"]["ntcModel"] = json!(ntc);
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_current_offset_cal" => {
                if let Some(dur) = params["offsetDurationMs"].as_f64() {
                    self.configuration["instances"]["hw-peripherals"]["parameters"]["adcOffsetDurationMs"] =
                        json!(dur.max(0.1));
                }
                let mut children =
                    self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                let pos = children
                    .iter()
                    .position(|c| c["type"].as_str() == Some("current_calibration"));
                let mut entry = pos.map(|i| children[i].clone()).unwrap_or_else(|| {
                    json!({
                        "id": "current_calibration",
                        "type": "current_calibration",
                        "name": "电流零偏",
                        "compiled": true,
                        "enabled": false,
                        "routing": { "source": "sampling.current" },
                        "parameters": {
                            "captureOnEnable": false,
                            "pwmEnabled": false,
                            "pwmDutyPercent": 50.0
                        }
                    })
                });
                if let Some(cap) = params["captureOnEnable"].as_bool() {
                    entry["compiled"] = json!(cap);
                    entry["enabled"] = json!(cap);
                    entry["parameters"]["captureOnEnable"] = json!(cap);
                }
                if let Some(pwm_en) = params["pwmEnabled"].as_bool() {
                    entry["parameters"]["pwmEnabled"] = json!(pwm_en);
                    if pwm_en && entry["parameters"]["pwmDutyPercent"].is_null() {
                        entry["parameters"]["pwmDutyPercent"] = json!(50.0);
                    }
                }
                if let Some(duty) = params["pwmDutyPercent"].as_f64() {
                    entry["parameters"]["pwmDutyPercent"] = json!(duty.clamp(0.0, 100.0));
                }
                entry["routing"]["source"] = json!("sampling.current");
                if let Some(i) = pos {
                    children[i] = entry;
                } else {
                    children.push(entry);
                }
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                    Value::Array(children);
                self.normalize_current();
            }
            "set_optional_schedule_tasks" => {
                if let Some(arr) = params["tasks"].as_array() {
                    let want_sound = arr.iter().any(|v| v.as_str() == Some("sound"));
                    if let Some(tasks) = self
                        .configuration
                        .pointer_mut("/design/schedule/tasks")
                        .and_then(Value::as_array_mut)
                    {
                        let has_sound = tasks
                            .iter()
                            .any(|t| t["id"].as_str() == Some(crate::schedule::SOUND_TASK));
                        if want_sound && !has_sound {
                            tasks.push(crate::schedule::sound_task());
                        } else if !want_sound && has_sound {
                            tasks.retain(|t| t["id"].as_str() != Some(crate::schedule::SOUND_TASK));
                        }
                        crate::schedule::sort_tasks(tasks);
                    }
                    self.normalize_current();
                }
            }
            "set_schedule_task_freq" => {
                if let (Some(tid), Some(hz)) =
                    (params["taskId"].as_str(), params["frequencyHz"].as_f64())
                    && let Some(tasks) = self
                        .configuration
                        .pointer_mut("/design/schedule/tasks")
                        .and_then(Value::as_array_mut)
                    && let Some(task) = tasks.iter_mut().find(|t| t["id"].as_str() == Some(tid))
                {
                    task["frequencyHz"] = json!(hz.max(1.0));
                    self.normalize_current();
                }
            }
            "set_schedule_task_priority" => {
                let prio_opt = params["priority"].as_i64().or_else(|| {
                    params["priority"]
                        .as_str()
                        .and_then(|s| s.parse::<i64>().ok())
                });
                if let (Some(tid), Some(raw_prio)) = (params["taskId"].as_str(), prio_opt)
                    && tid != "current"
                {
                    let new_prio = raw_prio.clamp(1, 15);
                    if let Some(tasks) = self
                        .configuration
                        .pointer_mut("/design/schedule/tasks")
                        .and_then(Value::as_array_mut)
                    {
                        let old_prio = tasks
                            .iter()
                            .find(|t| t["id"].as_str() == Some(tid))
                            .and_then(|t| t["priority"].as_i64())
                            .unwrap_or(new_prio);
                        if old_prio != new_prio {
                            for other in tasks.iter_mut() {
                                if other["id"].as_str() != Some(tid)
                                    && other["id"].as_str() != Some("current")
                                    && other["priority"].as_i64() == Some(new_prio)
                                {
                                    other["priority"] = json!(old_prio);
                                    break;
                                }
                            }
                            if let Some(target) =
                                tasks.iter_mut().find(|t| t["id"].as_str() == Some(tid))
                            {
                                target["priority"] = json!(new_prio);
                            }
                            crate::schedule::sort_tasks(tasks);
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_selected_faults" => {
                if let Some(arr) = params["kinds"].as_array() {
                    let wanted: Vec<String> = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let mut existing = self.configuration["design"]["faults"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    existing.retain(|f| {
                        f["detection"]["kind"]
                            .as_str()
                            .is_some_and(|k| wanted.iter().any(|w| w == k))
                    });
                    for kind in &wanted {
                        if existing
                            .iter()
                            .any(|f| f["detection"]["kind"].as_str() == Some(kind.as_str()))
                        {
                            continue;
                        }
                        if fault_prerequisite_reason(&self.configuration, kind).is_some() {
                            continue;
                        }
                        if let Some(tpl) = crate::project_v3::instantiate_catalog_fault(
                            &self.configuration,
                            &existing,
                            &[],
                            kind,
                        ) {
                            existing.push(tpl);
                        }
                    }
                    self.configuration["design"]["faults"] = Value::Array(existing);
                    self.normalize_current();
                }
            }
            "set_fault_rule" => {
                if let Some(fid) = params["faultId"].as_str() {
                    let used_codes: std::collections::HashSet<u64> =
                        self.configuration["design"]["faults"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|f| f["id"].as_str() != Some(fid))
                            .filter_map(|f| f["code"].as_u64())
                            .collect();
                    if let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
                        && let Some(fault) =
                            faults.iter_mut().find(|f| f["id"].as_str() == Some(fid))
                    {
                        let kind = fault["detection"]["kind"].as_str().unwrap_or("").to_owned();
                        if let Some(code_v) = params.get("code") {
                            let parsed_code = if let Some(u) = code_v.as_u64() {
                                Some(u)
                            } else if let Some(f) = code_v.as_f64() {
                                (f.is_finite() && f >= 0.0).then_some(f.round() as u64)
                            } else if let Some(s) = code_v.as_str() {
                                let t = s.trim();
                                if let Some(hex) =
                                    t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"))
                                {
                                    u64::from_str_radix(hex.trim(), 16).ok()
                                } else {
                                    t.parse::<u64>().ok()
                                }
                            } else {
                                None
                            };
                            if let Some(c) = parsed_code
                                && c <= 0xFFFF
                                && !used_codes.contains(&c)
                            {
                                fault["code"] = json!(c);
                            }
                        }
                        if let Some(sev) = params["severity"].as_str()
                            && matches!(sev, "error" | "warning")
                        {
                            fault["severity"] = json!(sev);
                        }
                        if let Some(act) = params["action"].as_str()
                            && matches!(act, "none" | "stop" | "brake")
                        {
                            fault["action"] = json!(act);
                            if act == "none" && fault["severity"].as_str() == Some("critical") {
                                fault["severity"] = json!("error");
                            }
                        }
                        if let Some(rec) = params["recovery"].as_str()
                            && matches!(rec, "command" | "automatic" | "power_cycle")
                        {
                            let manual_only = firmware_policy::manual_recovery_required(&kind);
                            if !(manual_only && rec == "automatic") {
                                fault["recovery"] = json!(rec);
                                fault["latched"] = json!(rec != "automatic");
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_fault_detection" => {
                if let (Some(fid), Some(dkey)) =
                    (params["faultId"].as_str(), params["key"].as_str())
                    && let Some(val) = params.get("value").cloned()
                    && let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
                    && let Some(fault) = faults.iter_mut().find(|f| f["id"].as_str() == Some(fid))
                {
                    fault["detection"][dkey] = val;
                    self.normalize_current();
                }
            }
            "set_calibration_features" => {
                if let Some(arr) = params["features"].as_array() {
                    let mut procs = Vec::new();
                    for item in arr.iter().filter_map(Value::as_str) {
                        match item {
                            "nonlinear" => {
                                procs.push(json!("motor_encoder_nonlinear"));
                            }
                            other => procs.push(json!(other)),
                        }
                    }
                    let has_any = !procs.is_empty();
                    let has_elec_zero = procs.iter().any(|p| p.as_str() == Some("electrical_zero"));
                    let has_nonlinear = procs.iter().any(|p| {
                        matches!(
                            p.as_str(),
                            Some(
                                "motor_encoder_nonlinear"
                                    | "output_encoder_nonlinear"
                                    | "nonlinear"
                            )
                        )
                    });
                    if has_elec_zero
                        && self.configuration["instances"]["app-calibration"]["parameters"]
                            ["electricalZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                    {
                        self.configuration["instances"]["app-calibration"]["parameters"]
                            ["electricalZeroCurrentA"] = json!(2.0);
                    }
                    if has_nonlinear
                        && self.configuration["instances"]["app-calibration"]["parameters"]
                            ["nonlinearCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                    {
                        let fallback_cur = self.configuration["instances"]["app-calibration"]
                            ["parameters"]["electricalZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .unwrap_or(2.0);
                        self.configuration["instances"]["app-calibration"]["parameters"]
                            ["nonlinearCurrentA"] = json!(fallback_cur);
                    }
                    self.configuration["instances"]["app-calibration"]["parameters"]["procedures"] =
                        Value::Array(procs.clone());
                    self.configuration["instances"]["app-calibration"]["parameters"]["enabledProcedures"] =
                        Value::Array(procs);
                    self.configuration["instances"]["app-calibration"]["enabled"] = json!(has_any);
                    self.configuration["instances"]["app-calibration"]["runtimeEnabled"] =
                        json!(has_any);
                    self.normalize_current();
                }
            }
            "set_actuator_sensors" => {
                if let Some(arr) = params["sensors"].as_array() {
                    let has_enc = arr.iter().any(|v| v.as_str() == Some("encoder"));
                    let has_tq = arr.iter().any(|v| v.as_str() == Some("torque"));
                    let enc_val = if has_enc { "present" } else { "absent" };
                    let tq_val = if has_tq { "present" } else { "absent" };
                    self.configuration["instances"]["hw-drivers"]["parameters"]["encoderCapability"] =
                        json!(enc_val);
                    self.configuration["instances"]["hw-drivers"]["parameters"]["outputEncoderCapability"] =
                        json!(enc_val);
                    self.configuration["instances"]["hw-drivers"]["parameters"]["torqueCapability"] =
                        json!(tq_val);
                    if has_enc
                        && matches!(
                            self.configuration["instances"]["hw-drivers"]["parameters"]
                                ["motorEncoderModel"]
                                .as_str()
                                .unwrap_or("")
                                .trim(),
                            "" | "none" | "unselected"
                        )
                    {
                        apply_adapted_device_preset(&mut self.configuration, "encoder", "gw");
                    }
                    if has_tq
                        && matches!(
                            self.configuration["instances"]["hw-drivers"]["parameters"]
                                ["torqueSensorModel"]
                                .as_str()
                                .unwrap_or("")
                                .trim(),
                            "" | "none" | "unselected"
                        )
                    {
                        apply_adapted_device_preset(&mut self.configuration, "torque", "kw");
                    }
                    if has_enc {
                        ensure_compatible_sensor_interface(&mut self.configuration, "encoder");
                    }
                    if has_tq {
                        ensure_compatible_sensor_interface(&mut self.configuration, "torque");
                    }
                    self.normalize_current();
                }
            }
            "apply_driver_device" => {
                if let (Some(role), Some(dev_id)) =
                    (params["role"].as_str(), params["deviceId"].as_str())
                {
                    apply_adapted_device_preset(&mut self.configuration, role, dev_id);
                    ensure_compatible_sensor_interface(&mut self.configuration, role);
                    self.normalize_current();
                }
            }
            "bind_sensor_interface" => {
                if let (Some(role), Some(target)) =
                    (params["role"].as_str(), params["target"].as_str())
                {
                    bind_board_sensor_interface(&mut self.configuration, role, target);
                    self.normalize_current();
                }
            }
            "set_flash_mode" => {
                if let Some(mode) = params["mode"].as_str() {
                    self.configuration["memory"]["placementMode"] = json!(mode);
                    if mode == "layers" {
                        ensure_layered_flash_placements(&mut self.configuration);
                    }
                    let _ = deployment::inspect(&self.configuration);
                }
            }
            "set_flash_single" => {
                if let (Some(region), Some(val)) =
                    (params["region"].as_str(), params["sector"].as_str())
                    && let Some((bank, sec)) = val.split_once(':')
                {
                    self.configuration["memory"]["placements"][region]["bankId"] = json!(bank);
                    self.configuration["memory"]["placements"][region]["sectorIds"] = json!([sec]);
                }
            }
            "set_flash_start" => {
                if let (Some(region), Some(val)) =
                    (params["region"].as_str(), params["sector"].as_str())
                    && let Some((bank, sec)) = val.split_once(':')
                {
                    let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
                    let mcu_def = configuration::mcu_definition(mcu);
                    let mcu_sr = mcu_def["memory"]["flashRules"]["firmwareSelection"].as_str()
                        == Some("sector_range")
                        || mcu_def["memory"]["layout"]["banks"]
                            .as_array()
                            .is_some_and(|banks| {
                                banks.iter().any(|bk| {
                                    bk["sectors"]
                                        .as_array()
                                        .is_some_and(|secs| secs.len() >= 16)
                                })
                            });
                    let sr_mode = mcu_sr;
                    let is_storage = matches!(
                        region,
                        "parameters" | "motion-calibration" | "fault-records"
                    );
                    if is_storage || !sr_mode {
                        self.configuration["memory"]["placements"][region]["bankId"] = json!(bank);
                        self.configuration["memory"]["placements"][region]["sectorIds"] =
                            json!([sec]);
                    } else {
                        self.update_sector_range(region, bank, Some(sec), None);
                    }
                }
            }
            "set_flash_end" => {
                if let (Some(region), Some(val)) =
                    (params["region"].as_str(), params["sector"].as_str())
                    && let Some((bank, sec)) = val.split_once(':')
                {
                    self.update_sector_range(region, bank, None, Some(sec));
                }
            }
            "rescan_toolchains" => {
                self.toolchains_cache = toolchains::refresh(&self.root)?;
                self.toolchains_pending = false;
                self.last_build_status =
                    Some(format!("已扫描到 {} 套工具链", self.toolchains_cache.len()));
            }
            "set_codebase" => {
                if let Some(dir) = params["path"].as_str().filter(|s| !s.is_empty()) {
                    paths::set_configured_codebase(Some(PathBuf::from(dir)))?;
                    crate::reload_schemas();
                    self.last_build_status = Some("已更新外部固件代码库路径".into());
                }
            }
            "set_sdk" => {
                if let (Some(pid), Some(dir)) = (
                    params["platformId"].as_str(),
                    params["path"].as_str().filter(|s| !s.is_empty()),
                ) {
                    paths::set_configured_sdk(pid, Some(PathBuf::from(dir)))?;
                    self.last_build_status = Some(format!("已导入 {pid} 平台 SDK"));
                }
            }
            "reload_schemas" => {
                crate::reload_schemas();
                self.last_build_status = Some("已热重载硬件与模块字典".into());
            }
            "recheck" => {
                self.normalize_current();
                let v = self.collect_validation_data();
                let errs = v["totalErrors"].as_u64().unwrap_or(0);
                self.last_build_status = Some(if errs == 0 {
                    "配置检查完成：0 项错误".into()
                } else {
                    format!("配置检查完成：{errs} 项待修正")
                });
            }
            "set_boot_mode" => {
                if let Some(raw) = params["mode"].as_str()
                    && let Some(bm) = deployment::BootMode::parse(raw)
                {
                    deployment::set_boot_mode(&mut self.configuration, bm)?;
                    self.normalize_current();
                }
            }
            "export_bundle" => {
                let parsed = configuration::Configuration::parse(self.configuration.clone())?;
                let proj = crate::Project::from_configuration(parsed);
                let files = crate::configuration_bundle(&proj)?;
                let name = self.configuration["name"].as_str().unwrap_or("project");
                let out_dir =
                    paths::project_output(name, self.project_path.as_deref()).join("bundle");
                std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
                for file in &files {
                    std::fs::write(out_dir.join(file.name), file.contents.as_bytes())
                        .map_err(|e| e.to_string())?;
                }
                self.last_build_status = Some(format!("已导出配置备份至 {}", out_dir.display()));
            }
            _ => return Err(format!("未知 project.mutate 操作: {op}")),
        }

        self.revision += 1;
        self.sync_local_daemons();
        Ok(self.build_project_state())
    }

    pub(super) fn update_sector_range(
        &mut self,
        region: &str,
        bank_id: &str,
        new_start: Option<&str>,
        new_end: Option<&str>,
    ) {
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array() else {
            return;
        };
        let Some(bank) = banks.iter().find(|b| b["id"].as_str() == Some(bank_id)) else {
            return;
        };
        let Some(sectors) = bank["sectors"].as_array() else {
            return;
        };
        let all_ids: Vec<&str> = sectors.iter().filter_map(|s| s["id"].as_str()).collect();
        if all_ids.is_empty() {
            return;
        }

        let cur_sids: Vec<String> = self.configuration["memory"]["placements"][region]["sectorIds"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let cur_start = new_start
            .or_else(|| cur_sids.first().map(String::as_str))
            .unwrap_or(all_ids[0]);
        let cur_end = new_end
            .or_else(|| cur_sids.last().map(String::as_str))
            .unwrap_or(cur_start);

        let i0 = all_ids.iter().position(|s| *s == cur_start).unwrap_or(0);
        let i1 = all_ids.iter().position(|s| *s == cur_end).unwrap_or(i0);
        let (lo, hi) = if i0 <= i1 { (i0, i1) } else { (i1, i0) };
        let range: Vec<Value> = all_ids[lo..=hi].iter().map(|s| json!(s)).collect();
        self.configuration["memory"]["placements"][region]["bankId"] = json!(bank_id);
        self.configuration["memory"]["placements"][region]["sectorIds"] = Value::Array(range);
    }
}
