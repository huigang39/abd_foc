use super::*;

pub(super) fn sensor_bus_kind_for_iface(iface: &str) -> &'static str {
    match iface {
        "spi" => "spi",
        "can" | "canfd" => "can",
        _ => "uart",
    }
}

pub(super) fn collect_compatible_board_interfaces(
    config: &Value,
    mcu_def: &Value,
    wanted_kind: &str,
    cur_res_id: &str,
) -> (String, Vec<Value>) {
    let mut opts = Vec::new();
    let mut seen_instances = std::collections::BTreeSet::new();
    let mut cur_selected = String::new();

    if let Some(res_arr) =
        config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array()
    {
        for r in res_arr {
            let r_kind = r["kind"].as_str().unwrap_or("");
            if r_kind != wanted_kind {
                continue;
            }
            let rid = r["id"].as_str().unwrap_or("");
            let inst = r["instance"].as_str().unwrap_or("");
            let key = if !inst.is_empty() { inst } else { rid };
            if key.is_empty() {
                continue;
            }
            if rid == cur_res_id || (!cur_res_id.is_empty() && inst == cur_res_id) {
                cur_selected = key.to_owned();
            }
            if !seen_instances.insert(key.to_owned()) {
                continue;
            }
            let lbl = key;
            opts.push(json!({ "value": key, "label": lbl }));
        }
    }

    if let Some(routes) = mcu_def["routes"].as_array() {
        for route in routes {
            if route["kind"].as_str() != Some(wanted_kind) {
                continue;
            }
            let inst = route["instance"].as_str().unwrap_or("");
            if inst.is_empty() || !seen_instances.insert(inst.to_owned()) {
                continue;
            }
            if cur_res_id == inst && cur_selected.is_empty() {
                cur_selected = inst.to_owned();
            }
            let lbl = inst;
            opts.push(json!({ "value": inst, "label": lbl }));
        }
    }

    if cur_selected.is_empty() && !cur_res_id.is_empty() {
        cur_selected = cur_res_id.to_owned();
        if seen_instances.insert(cur_res_id.to_owned()) {
            opts.push(json!({ "value": cur_res_id, "label": cur_res_id }));
        }
    }

    (cur_selected, opts)
}

pub(super) fn build_driver_device_state(config: &Value) -> Value {
    let catalog = configuration::catalog();
    let mcu = config["target"]["mcu"].as_str().unwrap_or("HPM5E3Y");
    let mcu_def = configuration::mcu_definition(mcu);
    let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
    let devices = catalog["devices"].as_array().cloned().unwrap_or_default();

    let has_enc = hw_drv["encoderCapability"].as_str() == Some("present");
    let has_tq = hw_drv["torqueCapability"].as_str() == Some("present");
    let has_gate_bus = hw_drv["gateDriverCapability"].as_str() == Some("present")
        && hw_drv["gateDriverModel"].as_str().unwrap_or("discrete") != "discrete";

    let mut enc_opts = Vec::new();
    let mut tq_opts = Vec::new();
    let mut gate_opts = vec![json!({ "value": "discrete", "label": "分立驱动" })];

    let cur_enc_model = hw_drv["motorEncoderModel"].as_str().unwrap_or("");
    let cur_enc_vendor = hw_drv["motorEncoderVendor"].as_str().unwrap_or("");
    let cur_tq_model = hw_drv["torqueSensorModel"].as_str().unwrap_or("");
    let cur_gate_model = hw_drv["gateDriverModel"].as_str().unwrap_or("discrete");

    let mut enc_id = String::new();
    let mut enc_title = String::from("编码器");
    let mut tq_id = String::new();
    let mut tq_title = String::from("力矩传感器");
    let mut gate_id = if cur_gate_model == "discrete" || cur_gate_model.is_empty() {
        "discrete".to_owned()
    } else {
        String::new()
    };

    for dev in &devices {
        let id = dev["id"].as_str().unwrap_or("");
        let cat = dev["category"].as_str().unwrap_or("");
        let title = configuration::label(&dev["title"]).to_owned();
        let aliases: Vec<String> = dev["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| configuration::label(a).to_owned())
            .collect();
        let matches_str = |s: &str| {
            !s.is_empty() && (s.eq_ignore_ascii_case(id) || aliases.iter().any(|a| a == s))
        };

        match cat {
            "encoder" => {
                let short_lbl = title.trim_end_matches("编码器").trim().to_owned();
                let disp = if short_lbl.is_empty() {
                    title
                } else {
                    short_lbl
                };
                if enc_id.is_empty() && (matches_str(cur_enc_model) || matches_str(cur_enc_vendor))
                {
                    enc_id = id.to_owned();
                    enc_title = disp.clone();
                }
                enc_opts.push(json!({ "value": id, "label": disp }));
            }
            "torque" => {
                let short_lbl = title.trim_end_matches("力矩传感器").trim().to_owned();
                let disp = if short_lbl.is_empty() {
                    title
                } else {
                    short_lbl
                };
                if tq_id.is_empty() && matches_str(cur_tq_model) {
                    tq_id = id.to_owned();
                    tq_title = disp.clone();
                }
                tq_opts.push(json!({ "value": id, "label": disp }));
            }
            "gate" => {
                if gate_id.is_empty() && matches_str(cur_gate_model) {
                    gate_id = id.to_owned();
                }
                gate_opts.push(json!({ "value": id, "label": title }));
            }
            _ => {}
        }
    }

    let enc_kind =
        sensor_bus_kind_for_iface(hw_drv["motorEncoderInterface"].as_str().unwrap_or("uart"));
    let tq_kind =
        sensor_bus_kind_for_iface(hw_drv["torqueSensorInterface"].as_str().unwrap_or("uart"));
    let gate_kind =
        sensor_bus_kind_for_iface(hw_drv["gateDriverInterface"].as_str().unwrap_or("spi"));

    let (enc_iface_val, mut enc_iface_opts) = collect_compatible_board_interfaces(
        config,
        &mcu_def,
        enc_kind,
        hw_drv["motorEncoderResource"].as_str().unwrap_or(""),
    );
    let (tq_iface_val, mut tq_iface_opts) = collect_compatible_board_interfaces(
        config,
        &mcu_def,
        tq_kind,
        hw_drv["torqueSensorResource"].as_str().unwrap_or(""),
    );
    let (gate_iface_val, mut gate_iface_opts) = collect_compatible_board_interfaces(
        config,
        &mcu_def,
        gate_kind,
        hw_drv["gateDriverResource"].as_str().unwrap_or(""),
    );

    if crate::neo_pins::supported(config) {
        enc_iface_opts.retain(|v| matches!(v["value"].as_str(), Some("USART2" | "USART3")));
        tq_iface_opts.retain(|v| matches!(v["value"].as_str(), Some("USART2" | "USART3")));
        gate_iface_opts.retain(|v| v["value"] == "SPI2");
    } else if crate::neo_pins::is_yita(config) {
        gate_opts.retain(|v| v["value"] == "discrete");
        enc_iface_opts.retain(|v| matches!(v["value"].as_str(), Some("UART0" | "UART4")));
    }
    let enc_iface = hw_drv["motorEncoderInterface"].as_str().unwrap_or("uart");
    let has_enc_bitrate = has_enc && matches!(enc_iface, "" | "unselected" | "uart" | "rs485");
    let enc_res_id = hw_drv["motorEncoderResource"].as_str().unwrap_or("");
    let res_bitrate = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["id"].as_str() == Some(enc_res_id))
                .and_then(|r| r["settings"]["bitrate"].as_u64())
        });
    let enc_bitrate = hw_drv["motorEncoderBitrate"]
        .as_u64()
        .or(res_bitrate)
        .unwrap_or(6_250_000);

    let tq_iface = hw_drv["torqueSensorInterface"].as_str().unwrap_or("rs485");
    let has_tq_bitrate = has_tq && matches!(tq_iface, "" | "unselected" | "uart" | "rs485");
    let tq_res_id = hw_drv["torqueSensorResource"].as_str().unwrap_or("");
    let tq_res_bitrate = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["id"].as_str() == Some(tq_res_id))
                .and_then(|r| r["settings"]["bitrate"].as_u64())
        });
    let default_tq_bps = if cur_tq_model.contains("SMH") {
        2_500_000
    } else {
        256_000
    };
    let tq_bitrate = hw_drv["torqueSensorBitrate"]
        .as_u64()
        .or(tq_res_bitrate)
        .unwrap_or(default_tq_bps);

    let cur_gate_pin = hw_drv["gateDriverEnablePin"].as_str().unwrap_or("");
    let mut used_pins = std::collections::BTreeSet::new();
    if let Some(res_arr) =
        config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array()
    {
        for r in res_arr {
            if let Some(pins_obj) = r["pins"].as_object() {
                for pv in pins_obj.values() {
                    if let Some(ps) = pv.as_str().filter(|s| !s.is_empty() && *s != cur_gate_pin) {
                        used_pins.insert(ps.to_owned());
                    }
                }
            }
        }
    }
    let mut all_gpio_pins = std::collections::BTreeSet::new();
    if let Some(routes) = mcu_def["routes"].as_array() {
        for rt in routes {
            if rt["kind"].as_str() == Some("gpio")
                && let Some(pins_obj) = rt["pins"].as_object()
            {
                for arr_v in pins_obj.values() {
                    if let Some(arr) = arr_v.as_array() {
                        for p in arr.iter().filter_map(Value::as_str) {
                            if !p.is_empty() && !used_pins.contains(p) {
                                all_gpio_pins.insert(p.to_owned());
                            }
                        }
                    }
                }
            }
        }
    }
    if !cur_gate_pin.is_empty() {
        all_gpio_pins.insert(cur_gate_pin.to_owned());
    }
    let gpio_pin_options: Vec<Value> = if crate::neo_pins::is_yita(config) {
        vec![json!({ "value": "PF06", "label": "PF06" })]
    } else {
        all_gpio_pins
            .into_iter()
            .map(|p| json!({ "value": p, "label": p }))
            .collect()
    };

    json!({
        "hasEncoder": has_enc,
        "hasEncoderBitrate": has_enc_bitrate,
        "encoderBitrate": enc_bitrate,
        "hasTorque": has_tq,
        "hasTorqueBitrate": has_tq_bitrate,
        "torqueBitrate": tq_bitrate,
        "hasAnyActuatorSensor": has_enc || has_tq,
        "hasGateBus": has_gate_bus,
        "gpioPinOptions": if crate::neo_pins::supported(config) {crate::neo_pins::gate_options(config)} else {gpio_pin_options},
        "encoderDeviceId": enc_id,
        "encoderDeviceTitle": enc_title,
        "encoderOptions": enc_opts,
        "encoderInterfaceValue": enc_iface_val,
        "encoderInterfaceOptions": enc_iface_opts,
        "torqueDeviceId": tq_id,
        "torqueDeviceTitle": tq_title,
        "torqueOptions": tq_opts,
        "torqueInterfaceValue": tq_iface_val,
        "torqueInterfaceOptions": tq_iface_opts,
        "gateDeviceId": gate_id,
        "gateOptions": gate_opts,
        "gateInterfaceValue": gate_iface_val,
        "gateInterfaceOptions": gate_iface_opts
    })
}

pub(super) fn sync_encoder_uart_bitrate(config: &mut Value, explicit_bps: Option<u64>) {
    let has_enc = config["instances"]["hw-drivers"]["parameters"]["encoderCapability"].as_str()
        == Some("present");
    let enc_iface = config["instances"]["hw-drivers"]["parameters"]["motorEncoderInterface"]
        .as_str()
        .unwrap_or("");
    if !has_enc || !matches!(enc_iface, "uart" | "rs485") {
        return;
    }
    let res_id = config["instances"]["hw-drivers"]["parameters"]["motorEncoderResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let res_bps = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["id"].as_str() == Some(res_id.as_str()))
                .and_then(|r| r["settings"]["bitrate"].as_u64())
        });
    let drv_bps = config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"].as_u64();
    let bps = explicit_bps.or(res_bps).or(drv_bps).unwrap_or(6_250_000);

    config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"] = json!(bps);
    if config["instances"]["hw-drivers"]["parameters"]["outputEncoderCapability"].as_str()
        == Some("present")
    {
        config["instances"]["hw-drivers"]["parameters"]["outputEncoderBitrate"] = json!(bps);
    }

    if config["instances"]["hw-drivers"]["parameters"]["motorEncoderVendor"].as_str()
        == Some("gongwang")
    {
        let m_bits = config["instances"]["hw-drivers"]["parameters"]["encoderBits"]
            .as_u64()
            .unwrap_or(17)
            .clamp(1, 24);
        let o_bits = config["instances"]["hw-drivers"]["parameters"]["outputEncoderBits"]
            .as_u64()
            .unwrap_or(19)
            .clamp(1, 24);
        let m_scale = std::f64::consts::TAU / ((1u64 << m_bits) as f64);
        let o_scale = std::f64::consts::TAU / ((1u64 << o_bits) as f64);
        let p = &mut config["instances"]["hw-drivers"]["parameters"];
        if bps <= 3_000_000 {
            p["motorEncoderModel"] = json!("MC_ENCODER_GW_INNER");
            p["outputEncoderModel"] = json!("MC_ENCODER_GW_OUTER");
            p["motorEncoderRateHz"] = json!(15625);
            p["outputEncoderRateHz"] = json!(15625);
            p["motorEncoderTimeoutUs"] = json!(500);
            p["outputEncoderTimeoutUs"] = json!(500);
            p["motorEncoderCommands"] = json!([{
                "id": "motor-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "1A", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "1A", "footerHex": "", "frameBytes": 11, "dataOffset": 2,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": m_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 9, "statusMask": 0, "statusExpected": 0
            }]);
            p["outputEncoderCommands"] = json!([{
                "id": "output-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "1A", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "1A", "footerHex": "", "frameBytes": 11, "dataOffset": 6,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": o_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 9, "statusMask": 0, "statusExpected": 0
            }]);
        } else {
            p["motorEncoderModel"] = json!("MC_ENCODER_GW_OUTER");
            p["outputEncoderModel"] = json!("MC_ENCODER_GW_INNER");
            p["motorEncoderRateHz"] = json!(20000);
            p["outputEncoderRateHz"] = json!(20000);
            p["motorEncoderTimeoutUs"] = json!(250);
            p["outputEncoderTimeoutUs"] = json!(250);
            p["motorEncoderCommands"] = json!([{
                "id": "motor-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "3B", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "3B", "footerHex": "", "frameBytes": 9, "dataOffset": 1,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": m_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 7, "statusMask": 0, "statusExpected": 0
            }]);
            p["outputEncoderCommands"] = json!([{
                "id": "output-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "3B", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "3B", "footerHex": "", "frameBytes": 9, "dataOffset": 4,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": o_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 7, "statusMask": 0, "statusExpected": 0
            }]);
        }
    }

    if !res_id.is_empty()
        && let Some(arr) =
            config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
    {
        for r in arr {
            if r["id"].as_str() == Some(res_id.as_str()) && r["kind"].as_str() == Some("uart") {
                if !r["settings"].is_object() {
                    r["settings"] = json!({});
                }
                if r["settings"]["physical"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["physical"] = json!("rs485");
                }
                if r["settings"]["parity"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["parity"] = json!("none");
                }
                if r["settings"]["stopBits"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["stopBits"] = json!("1");
                }
                r["settings"]["bitrate"] = json!(bps);
            }
        }
    }
}

pub(super) fn sync_torque_uart_bitrate(config: &mut Value, explicit_bps: Option<u64>) {
    let has_tq = config["instances"]["hw-drivers"]["parameters"]["torqueCapability"].as_str()
        == Some("present");
    let tq_iface = {
        let cur = config["instances"]["hw-drivers"]["parameters"]["torqueSensorInterface"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if has_tq && matches!(cur.as_str(), "" | "unselected") {
            config["instances"]["hw-drivers"]["parameters"]["torqueSensorInterface"] =
                json!("rs485");
            String::from("rs485")
        } else {
            cur
        }
    };
    if !has_tq || !matches!(tq_iface.as_str(), "uart" | "rs485") {
        return;
    }
    let res_id = config["instances"]["hw-drivers"]["parameters"]["torqueSensorResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let res_bps = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["id"].as_str() == Some(res_id.as_str()))
                .and_then(|r| r["settings"]["bitrate"].as_u64())
        });
    let drv_bps = config["instances"]["hw-drivers"]["parameters"]["torqueSensorBitrate"].as_u64();
    let default_bps = if config["instances"]["hw-drivers"]["parameters"]["torqueSensorModel"]
        .as_str()
        .unwrap_or("")
        .contains("SMH")
    {
        2_500_000
    } else {
        256_000
    };
    let bps = explicit_bps.or(drv_bps).or(res_bps).unwrap_or(default_bps);

    config["instances"]["hw-drivers"]["parameters"]["torqueSensorBitrate"] = json!(bps);
    if !res_id.is_empty()
        && let Some(arr) =
            config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
    {
        for r in arr {
            if r["id"].as_str() == Some(res_id.as_str()) && r["kind"].as_str() == Some("uart") {
                if !r["settings"].is_object() {
                    r["settings"] = json!({});
                }
                if r["settings"]["physical"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["physical"] = json!("rs485");
                }
                if r["settings"]["parity"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["parity"] = json!("none");
                }
                if r["settings"]["stopBits"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["stopBits"] = json!("1");
                }
                r["settings"]["bitrate"] = json!(bps);
            }
        }
    }
}

fn neo_canonical_uart_pins(instance: &str) -> Option<Value> {
    match instance {
        "USART2" => Some(json!({"TX": "PD5", "RX": "PD6", "DE": "PD4"})),
        "USART3" => Some(json!({"TX": "PD8", "RX": "PD9", "DE": "PD12"})),
        _ => None,
    }
}

fn neo_other_uart(instance: &str) -> Option<&'static str> {
    match instance {
        "USART2" => Some("USART3"),
        "USART3" => Some("USART2"),
        _ => None,
    }
}

fn bind_neo_sensor_uart(config: &mut Value, role: &str, target_inst: &str) -> bool {
    if !matches!(role, "encoder" | "torque") || !matches!(target_inst, "USART2" | "USART3") {
        return false;
    }
    let Some(target_pins) = neo_canonical_uart_pins(target_inst) else {
        return false;
    };
    let (res_keys, other_keys, other_cap_key, default_prefix, display_name) = if role == "encoder" {
        (
            &["motorEncoderResource", "outputEncoderResource"][..],
            &["torqueSensorResource"][..],
            "torqueCapability",
            "encoder-bus",
            "编码器通信",
        )
    } else {
        (
            &["torqueSensorResource"][..],
            &["motorEncoderResource", "outputEncoderResource"][..],
            "encoderCapability",
            "torque-bus",
            "力矩传感器通信",
        )
    };
    let cur_res_id = config["instances"]["hw-drivers"]["parameters"][res_keys[0]]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let other_enabled = config["instances"]["hw-drivers"]["parameters"][other_cap_key] == "present";
    let other_res_id = if other_enabled {
        config["instances"]["hw-drivers"]["parameters"][other_keys[0]]
            .as_str()
            .unwrap_or("")
            .to_owned()
    } else {
        String::new()
    };

    let mut cur_id_after = cur_res_id.clone();
    let mut other_id_after = other_res_id.clone();
    if let Some(arr) =
        config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
    {
        let other_idx = if !other_res_id.is_empty() {
            arr.iter()
                .position(|r| r["id"].as_str() == Some(other_res_id.as_str()))
        } else {
            None
        };
        let cur_idx = if !cur_res_id.is_empty() {
            arr.iter()
                .position(|r| r["id"].as_str() == Some(cur_res_id.as_str()))
        } else {
            arr.iter().enumerate().find_map(|(i, r)| {
                (Some(i) != other_idx
                    && r["kind"].as_str() == Some("uart")
                    && r["instance"].as_str() == Some(target_inst))
                .then_some(i)
            })
        };
        let cur_inst_before = cur_idx
            .and_then(|i| arr[i]["instance"].as_str())
            .unwrap_or("")
            .to_owned();
        if cur_idx.is_some() && cur_inst_before == target_inst {
            if let Some(ci) = cur_idx
                && let Some(id) = arr[ci]["id"].as_str()
            {
                cur_id_after = id.to_owned();
            }
        } else {
            let need_swap = other_idx
                .is_some_and(|oi| arr[oi]["instance"].as_str() == Some(target_inst))
                && Some(cur_idx) != Some(other_idx);
            let fallback_other_inst = if matches!(cur_inst_before.as_str(), "USART2" | "USART3") {
                cur_inst_before.as_str()
            } else {
                neo_other_uart(target_inst).unwrap_or("USART2")
            };
            let cur_pins_before = cur_idx
                .and_then(|i| arr[i].get("pins").cloned())
                .filter(|v| v.is_object())
                .or_else(|| neo_canonical_uart_pins(fallback_other_inst));
            let other_pins_before = other_idx
                .and_then(|i| arr[i].get("pins").cloned())
                .filter(|v| v.is_object());

            if let Some(ci) = cur_idx {
                let next_pins = if need_swap {
                    other_pins_before.unwrap_or(target_pins.clone())
                } else {
                    target_pins.clone()
                };
                arr[ci]["instance"] = json!(target_inst);
                arr[ci]["pins"] = next_pins;
                if matches!(arr[ci]["id"].as_str(), Some("USART2" | "USART3")) {
                    cur_id_after = format!("{default_prefix}-{}", target_inst.to_ascii_lowercase());
                    arr[ci]["id"] = json!(cur_id_after);
                } else if let Some(id) = arr[ci]["id"].as_str() {
                    cur_id_after = id.to_owned();
                }
            } else {
                cur_id_after = format!("{default_prefix}-{}", target_inst.to_ascii_lowercase());
                arr.push(json!({
                    "id": cur_id_after,
                    "name": display_name,
                    "kind": "uart",
                    "instance": target_inst,
                    "pins": target_pins,
                    "settings": {
                        "physical": "rs485",
                        "parity": "none",
                        "stopBits": "1"
                    }
                }));
            }

            if need_swap && let Some(oi) = other_idx {
                let swap_pins = cur_pins_before
                    .or_else(|| neo_canonical_uart_pins(fallback_other_inst))
                    .unwrap_or_else(|| json!({}));
                arr[oi]["instance"] = json!(fallback_other_inst);
                arr[oi]["pins"] = swap_pins;
                if matches!(arr[oi]["id"].as_str(), Some("USART2" | "USART3")) {
                    let other_prefix = if role == "encoder" {
                        "torque-bus"
                    } else {
                        "encoder-bus"
                    };
                    other_id_after = format!(
                        "{other_prefix}-{}",
                        fallback_other_inst.to_ascii_lowercase()
                    );
                    arr[oi]["id"] = json!(other_id_after);
                }
            }
        }
    }

    for rk in res_keys {
        config["instances"]["hw-drivers"]["parameters"][*rk] = json!(cur_id_after);
    }
    if other_enabled && !other_id_after.is_empty() {
        for rk in other_keys {
            config["instances"]["hw-drivers"]["parameters"][*rk] = json!(other_id_after);
        }
    }
    let enc_bps = config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"].as_u64();
    sync_encoder_uart_bitrate(config, enc_bps);
    if config["instances"]["hw-drivers"]["parameters"]["torqueCapability"] == "present" {
        let tq_bps =
            config["instances"]["hw-drivers"]["parameters"]["torqueSensorBitrate"].as_u64();
        sync_torque_uart_bitrate(config, tq_bps);
    }
    true
}

pub(super) fn bind_board_sensor_interface(config: &mut Value, role: &str, target_inst_or_id: &str) {
    if target_inst_or_id.trim().is_empty() {
        return;
    }
    if crate::neo_pins::supported(config) && bind_neo_sensor_uart(config, role, target_inst_or_id) {
        return;
    }
    let mcu = config["target"]["mcu"]
        .as_str()
        .unwrap_or("HPM5E3Y")
        .to_owned();
    let mcu_def = configuration::mcu_definition(&mcu);

    let (iface_key, res_keys, default_res_id, display_name) = match role {
        "encoder" => (
            "motorEncoderInterface",
            &["motorEncoderResource", "outputEncoderResource"][..],
            "encoder-bus",
            "编码器通信",
        ),
        "torque" => (
            "torqueSensorInterface",
            &["torqueSensorResource"][..],
            "torque-bus",
            "力矩传感器通信",
        ),
        "gate" => (
            "gateDriverInterface",
            &["gateDriverResource"][..],
            "gate-spi",
            "栅极驱动 SPI",
        ),
        _ => return,
    };

    let wanted_kind = sensor_bus_kind_for_iface(
        config["instances"]["hw-drivers"]["parameters"][iface_key]
            .as_str()
            .unwrap_or(if role == "gate" { "spi" } else { "uart" }),
    );

    let existing_id = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| {
                    r["kind"].as_str() == Some(wanted_kind)
                        && (r["id"].as_str() == Some(target_inst_or_id)
                            || r["instance"].as_str() == Some(target_inst_or_id))
                })
                .and_then(|r| r["id"].as_str())
                .map(str::to_owned)
        });

    let bound_res_id = if let Some(rid) = existing_id {
        rid
    } else {
        let mut pins_map = serde_json::Map::new();
        if let Some(route) = mcu_def["routes"].as_array().and_then(|arr| {
            arr.iter().find(|rt| {
                rt["kind"].as_str() == Some(wanted_kind)
                    && rt["instance"].as_str() == Some(target_inst_or_id)
            })
        }) && let Some(p_obj) = route["pins"].as_object()
        {
            for (pk, pv) in p_obj {
                if let Some(p0) = pv
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                {
                    pins_map.insert(pk.clone(), json!(p0));
                }
            }
        }
        let new_rid = format!(
            "{default_res_id}-{}",
            target_inst_or_id.to_ascii_lowercase()
        );
        let new_entry = json!({
            "id": new_rid,
            "name": display_name,
            "kind": wanted_kind,
            "instance": target_inst_or_id,
            "pins": Value::Object(pins_map),
            "settings": {}
        });
        if let Some(arr) =
            config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
        {
            arr.push(new_entry);
        }
        new_rid
    };

    for rk in res_keys {
        config["instances"]["hw-drivers"]["parameters"][*rk] = json!(bound_res_id);
    }
    if crate::neo_pins::is_yita(config) && role == "encoder" {
        let torque_res_id = config["instances"]["hw-drivers"]["parameters"]["torqueSensorResource"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if let Some(arr) =
            config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
        {
            arr.retain(|r| {
                r["kind"].as_str() != Some("uart")
                    || r["id"].as_str() == Some(bound_res_id.as_str())
                    || (!torque_res_id.is_empty()
                        && r["id"].as_str() == Some(torque_res_id.as_str()))
            });
        }
    }
    if role == "encoder" {
        let cur_bps =
            config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"].as_u64();
        sync_encoder_uart_bitrate(config, cur_bps);
    } else if role == "torque" {
        let cur_bps =
            config["instances"]["hw-drivers"]["parameters"]["torqueSensorBitrate"].as_u64();
        sync_torque_uart_bitrate(config, cur_bps);
    }
}

pub(super) fn ensure_compatible_sensor_interface(config: &mut Value, role: &str) {
    if role == "gate"
        && matches!(
            config["instances"]["hw-drivers"]["parameters"]["gateDriverModel"]
                .as_str()
                .unwrap_or("discrete"),
            "" | "discrete"
        )
    {
        return;
    }
    let state = build_driver_device_state(config);
    let (cur_val_key, opts_key, other_used_val) = match role {
        "encoder" => (
            "encoderInterfaceValue",
            "encoderInterfaceOptions",
            state["torqueInterfaceValue"].as_str().unwrap_or(""),
        ),
        "torque" => (
            "torqueInterfaceValue",
            "torqueInterfaceOptions",
            state["encoderInterfaceValue"].as_str().unwrap_or(""),
        ),
        "gate" => ("gateInterfaceValue", "gateInterfaceOptions", ""),
        _ => return,
    };
    let cur_val = state[cur_val_key].as_str().unwrap_or("");
    let opts = state[opts_key].as_array().cloned().unwrap_or_default();
    let is_valid = !cur_val.is_empty()
        && opts.iter().any(|o| o["value"].as_str() == Some(cur_val))
        && (other_used_val.is_empty() || cur_val != other_used_val || opts.len() <= 1);
    if !is_valid {
        let pick = opts
            .iter()
            .filter_map(|o| o["value"].as_str())
            .find(|v| *v != other_used_val)
            .or_else(|| opts.first().and_then(|o| o["value"].as_str()));
        if let Some(target) = pick {
            bind_board_sensor_interface(config, role, target);
        }
    }
}

fn matching_board_gate_bindings<'a>(
    config: &Value,
    boards: &'a [Value],
) -> Option<&'a serde_json::Map<String, Value>> {
    let target = &config["target"];
    let mcu = target["mcu"]
        .as_str()
        .filter(|v| !v.is_empty())
        .map(configuration::canonical_mcu);
    let board_name = target["board"].as_str().filter(|s| !s.is_empty());
    let active_drv_id = config["catalog"]["activeDriverId"]
        .as_str()
        .filter(|s| !s.is_empty());
    let mut compatible = boards.iter().filter(|board| {
        mcu.is_none()
            || board["driver"]["mcu"]
                .as_str()
                .map(configuration::canonical_mcu)
                == mcu
    });
    let found = active_drv_id
        .and_then(|id| compatible.clone().find(|board| board["id"] == id))
        .or_else(|| {
            board_name.and_then(|name| {
                compatible.find(|board| {
                    board["driver"]["board"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
            })
        })?;
    found["actuatorBindings"]["gateDrivers"].as_object()
}

fn apply_board_gate_binding(
    config: &mut Value,
    catalog: &Value,
    dev_id: &str,
    model: &str,
    aliases: &[String],
) -> bool {
    let Some(gate_drivers) =
        matching_board_gate_bindings(config, configuration::items(&catalog["boardPresets"]))
    else {
        return false;
    };
    let Some((_, gate)) = gate_drivers.iter().find(|(key, _)| {
        key.eq_ignore_ascii_case(dev_id)
            || (!model.is_empty() && key.eq_ignore_ascii_case(model))
            || aliases.iter().any(|a| key.eq_ignore_ascii_case(a))
    }) else {
        return false;
    };
    let prev_pin = config["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let prev_res = config["instances"]["hw-drivers"]["parameters"]["gateDriverResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let mut managed: std::collections::HashSet<String> = gate_drivers
        .values()
        .filter_map(|v| v["resources"].as_array())
        .flatten()
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect();
    if !prev_res.is_empty() {
        managed.insert(prev_res);
    }
    let mut used_pins = std::collections::BTreeSet::new();
    if let Some(resources) =
        config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
    {
        resources.retain(|r| !r["id"].as_str().is_some_and(|id| managed.contains(id)));
        for r in resources.iter() {
            if let Some(pins) = r["pins"].as_object() {
                for pv in pins.values() {
                    if let Some(p) = pv.as_str().filter(|s| !s.is_empty()) {
                        used_pins.insert(p.to_owned());
                    }
                }
            }
        }
    }
    let mcu = config["target"]["mcu"]
        .as_str()
        .unwrap_or("STM32H745")
        .to_owned();
    let mcu_def = configuration::mcu_definition(&mcu);
    let mut new_resources: Vec<Value> = gate["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    for r in new_resources.iter_mut().filter(|r| r["kind"] != "gpio") {
        let inst = r["instance"].as_str().unwrap_or("").to_owned();
        let kind = r["kind"].as_str().unwrap_or("").to_owned();
        let route_pins = mcu_def["routes"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|rt| rt["kind"] == kind && rt["instance"] == inst)
            })
            .and_then(|rt| rt["pins"].as_object());
        if let Some(pins) = r["pins"].as_object_mut() {
            for (sig, val) in pins.iter_mut() {
                let cur = val.as_str().unwrap_or("");
                if !cur.is_empty() && !used_pins.contains(cur) {
                    used_pins.insert(cur.to_owned());
                    continue;
                }
                let req = if sig == "CS" { "NSS" } else { sig.as_str() };
                if let Some(alt) = route_pins
                    .and_then(|rp| rp.get(req))
                    .and_then(Value::as_array)
                    .and_then(|arr| {
                        arr.iter().filter_map(Value::as_str).find(|cand| {
                            !cand.ends_with("_C")
                                && !used_pins.contains(*cand)
                                && (!crate::neo_pins::supported(config)
                                    || crate::neo_pins::number(cand).is_some())
                        })
                    })
                {
                    *val = json!(alt);
                    used_pins.insert(alt.to_owned());
                }
            }
        }
    }
    let mut resolved_pin = String::new();
    for r in new_resources.iter_mut().filter(|r| r["kind"] == "gpio") {
        let default_pin = r["pins"]["IO"].as_str().unwrap_or("").to_owned();
        let keep_prev = !prev_pin.is_empty()
            && !used_pins.contains(&prev_pin)
            && (!crate::neo_pins::supported(config)
                || crate::neo_pins::number(&prev_pin).is_some());
        let chosen = if keep_prev {
            prev_pin.clone()
        } else {
            default_pin
        };
        if !chosen.is_empty() {
            r["pins"]["IO"] = json!(chosen);
            resolved_pin = chosen;
        }
    }
    if config["instances"]["hw-peripherals"]["parameters"]["resources"].is_null() {
        config["instances"]["hw-peripherals"]["parameters"]["resources"] = json!([]);
    }
    if let Some(resources) =
        config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
    {
        resources.extend(new_resources);
    }
    if let Some(params) = gate["parameters"].as_object()
        && let Some(target) = config["instances"]["hw-drivers"]["parameters"].as_object_mut()
    {
        for (k, v) in params {
            target.insert(k.clone(), v.clone());
        }
        if !resolved_pin.is_empty() {
            target.insert("gateDriverEnablePin".into(), json!(resolved_pin));
        }
    }
    true
}

pub(super) fn apply_adapted_device_preset(config: &mut Value, role: &str, dev_id: &str) {
    let catalog = configuration::catalog();
    if role == "gate" {
        let found = catalog["devices"]
            .as_array()
            .and_then(|arr| arr.iter().find(|d| d["id"].as_str() == Some(dev_id)));
        let model = if dev_id == "discrete" {
            "discrete"
        } else {
            found.and_then(|d| d["model"].as_str()).unwrap_or(dev_id)
        };
        let aliases: Vec<String> = found
            .and_then(|d| d["aliases"].as_array())
            .into_iter()
            .flatten()
            .map(|a| configuration::label(a).to_owned())
            .collect();
        if apply_board_gate_binding(config, &catalog, dev_id, model, &aliases) {
            return;
        }
        if dev_id == "discrete" {
            let prev_res = config["instances"]["hw-drivers"]["parameters"]["gateDriverResource"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            if !prev_res.is_empty()
                && let Some(arr) =
                    config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
            {
                arr.retain(|r| r["id"].as_str() != Some(prev_res.as_str()));
            }
            let params = &mut config["instances"]["hw-drivers"]["parameters"];
            params["gateDriverCapability"] = json!("present");
            params["gateDriverModel"] = json!("discrete");
            params["gateDriverInterface"] = json!("unselected");
            params["gateDriverResource"] = json!("");
            return;
        }
        let Some(found) = found else {
            return;
        };
        let prev_pin = config["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let prev_level = config["instances"]["hw-drivers"]["parameters"]["gateDriverEnableLevel"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if let Some(preset_obj) = found["parameters"].as_object()
            && let Some(target_obj) =
                config["instances"]["hw-drivers"]["parameters"].as_object_mut()
        {
            for (k, v) in preset_obj {
                if k == "gateDriverEnablePin" && v.as_str() == Some("") && !prev_pin.is_empty() {
                    target_obj.insert(k.clone(), json!(prev_pin));
                } else if k == "gateDriverEnableLevel" && v.as_str() == Some("unselected") {
                    if dev_id.eq_ignore_ascii_case("drv8353") {
                        target_obj.insert(k.clone(), json!("high"));
                    } else if !prev_level.is_empty() && prev_level != "unselected" {
                        target_obj.insert(k.clone(), json!(prev_level));
                    } else {
                        target_obj.insert(k.clone(), v.clone());
                    }
                } else {
                    target_obj.insert(k.clone(), v.clone());
                }
            }
        }
        return;
    }
    let Some(found) = catalog["devices"]
        .as_array()
        .and_then(|arr| arr.iter().find(|d| d["id"].as_str() == Some(dev_id)))
    else {
        return;
    };
    let prev_enc_res = config["instances"]["hw-drivers"]["parameters"]["motorEncoderResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let prev_tq_res = config["instances"]["hw-drivers"]["parameters"]["torqueSensorResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();

    if let Some(preset_obj) = found["parameters"].as_object()
        && let Some(target_obj) = config["instances"]["hw-drivers"]["parameters"].as_object_mut()
    {
        for (k, v) in preset_obj {
            target_obj.insert(k.clone(), v.clone());
        }
        if role == "encoder" && !prev_enc_res.is_empty() {
            target_obj.insert("motorEncoderResource".into(), json!(prev_enc_res.clone()));
            target_obj.insert("outputEncoderResource".into(), json!(prev_enc_res));
        } else if role == "torque" && !prev_tq_res.is_empty() {
            target_obj.insert("torqueSensorResource".into(), json!(prev_tq_res));
        }
    }
    if role == "encoder" {
        let preset_bps = found["parameters"]["motorEncoderBitrate"]
            .as_u64()
            .or_else(|| {
                found["resources"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|r| r["settings"]["bitrate"].as_u64())
            });
        sync_encoder_uart_bitrate(config, preset_bps);
    } else if role == "torque" {
        let preset_bps = found["parameters"]["torqueSensorBitrate"]
            .as_u64()
            .or_else(|| {
                found["resources"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|r| r["settings"]["bitrate"].as_u64())
            });
        sync_torque_uart_bitrate(config, preset_bps);
    }
}
