use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GNU Arm/Arm Compiler and STM32CubeH7 SDK"]
    fn jlink_only_firmware_compiles_without_ethercat_stack() {
        let mut document = rtcore::configuration::Configuration::example().0;
        document["build"]["toolchainId"] = serde_json::json!("");
        document["build"]["version"] = serde_json::json!("");
        document["instances"]["app-communication"]["enabled"] = serde_json::json!(false);
        document["instances"]["app-communication"]["runtimeEnabled"] = serde_json::json!(false);
        document["instances"]["app-communication"]["parameters"]["bus"] =
            serde_json::json!("unselected");
        document["instances"]["app-communication"]["parameters"]["buses"] = serde_json::json!([]);
        document["instances"]["app-communication"]["parameters"]["protocolBusId"] =
            serde_json::json!("");
        document["instances"]["app-communication"]["parameters"]["protocol"] =
            serde_json::json!("raw");
        let mut timeout = rtcore::configuration::catalog()["faults"]
            .as_array()
            .unwrap()
            .iter()
            .find(|fault| fault["id"] == "command")
            .unwrap()["template"]
            .clone();
        timeout["code"] = serde_json::json!(20481);
        timeout["detection"]["timeoutMs"] = serde_json::json!(250);
        document["design"]["faults"]
            .as_array_mut()
            .unwrap()
            .push(timeout);
        for (index, kind) in ["encoder_timeout", "encoder_checksum"]
            .into_iter()
            .enumerate()
        {
            let mut fault = rtcore::configuration::catalog()["faults"]
                .as_array()
                .unwrap()
                .iter()
                .find(|fault| fault["id"] == kind)
                .unwrap()["template"]
                .clone();
            fault["code"] = serde_json::json!(20482 + index);
            document["design"]["faults"]
                .as_array_mut()
                .unwrap()
                .push(fault);
        }
        for bank_index in [0, 1] {
            let bank = &document["memory"]["layout"]["banks"][bank_index];
            document["memory"]["placements"]["parameters"] = serde_json::json!({
                "bankId": bank["id"], "sectorIds": [bank["sectors"][4]["id"]], "budgetKiB":128
            });
            let project = rtcore::Project::from_configuration(
                rtcore::configuration::Configuration::parse(document.clone()).unwrap(),
            );
            let output =
                std::env::temp_dir().join(format!("abd-foc-jlink-build-{}", uuid::Uuid::new_v4()));
            let result = build(&project, &output).expect("J-Link-only firmware must build");
            assert_eq!(result["manifest"]["operationTransports"]["ethercat"], false);
            assert_eq!(result["manifest"]["operationTransports"]["jlink"], true);
            assert_eq!(
                result["manifest"]["operationPolicy"]["controlDeadlineUs"],
                250000
            );
            assert!(
                !output
                    .join("firmware/application/communication/ecat.c")
                    .exists()
            );
            eprintln!(
                "PARAMETER_BANK_{}_BUILD {}",
                bank_index + 1,
                output.display()
            );
        }
    }

    #[test]
    #[ignore = "requires GNU Arm/Arm Compiler and STM32CubeH7 SDK; writes only to a unique temporary directory"]
    fn example_project_generates_and_compiles_foc_firmware() {
        let document: serde_json::Value =
            serde_json::from_str(include_str!("../../../project/NEO_75H_KW/NEO_75H_KW.json"))
                .expect("标准工程 example.json 有效");

        let configuration =
            rtcore::configuration::Configuration::parse(document).expect("neo-foc 配置解析");
        let project = rtcore::Project::from_configuration(configuration);
        let output =
            std::env::temp_dir().join(format!("abd-foc-build-test-{}", uuid::Uuid::new_v4()));

        let result = build(&project, &output).expect("示例工程必须能生成并编译固件");
        let artifacts = result["artifacts"]
            .as_array()
            .expect("artifacts array")
            .iter()
            .map(|artifact| {
                (
                    artifact["kind"].as_str().unwrap_or_default().to_owned(),
                    artifact["path"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        for (kind, path) in &artifacts {
            eprintln!("ARTIFACT {kind} -> {path}");
        }
        assert!(
            artifacts.iter().any(|(_, path)| path.ends_with(".hex")),
            "应产出合并 HEX:{artifacts:?}"
        );
        for (_, path) in &artifacts {
            assert!(std::path::Path::new(path).is_file(), "产物文件存在:{path}");
        }
    }
}

#[cfg(test)]
mod combination_matrix {
    use super::*;
    use serde_json::json;

    fn base_document() -> serde_json::Value {
        rtcore::configuration::Configuration::example().0
    }

    fn set_method(doc: &mut serde_json::Value, method: &str) {
        doc["instances"]["alg-modulation"]["parameters"]["method"] = json!(method);
    }

    fn set_angle_source(doc: &mut serde_json::Value, source: &str) {
        doc["instances"]["alg-feedback"]["parameters"]["angleSource"] = json!(source);
        doc["instances"]["alg-feedback"]["runtimeEnabled"] = json!(true);
    }

    fn enable_speed(doc: &mut serde_json::Value) {
        for module in ["app-control", "alg-feedback", "alg-observer"] {
            doc["instances"][module]["enabled"] = json!(true);
            doc["instances"][module]["runtimeEnabled"] = json!(true);
        }
        doc["instances"]["app-control"]["parameters"]["controlLoops"] = json!(["speed"]);
        doc["instances"]["app-control"]["parameters"]["outerHz"] = json!(200.0);
        doc["instances"]["app-control"]["parameters"]["controlLoops"] = json!(["speed"]);
        for (key, value) in [
            ("speedKp", json!(0.4)),
            ("speedKi", json!(0.05)),
            ("speedKd", json!(0.0)),
        ] {
            doc["instances"]["app-control"]["parameters"][key] = value.clone();
            doc["instances"]["app-control"]["parameters"][key] = value;
        }
        doc["instances"]["alg-observer"]["parameters"]["children"] = json!([{
            "id": "motor_pll", "type": "motor_pll", "name": "电机速度锁相环",
            "compiled": true, "enabled": true,
            "parameters": {"bandwidthHz": 50.0}
        }]);
    }

    fn set_torque(doc: &mut serde_json::Value, capability: &str) {
        let drivers = &mut doc["instances"]["bsp-drivers"]["parameters"];
        drivers["torqueCapability"] = json!(capability);
        if capability != "present" {
            return;
        }
        drivers["torqueSensorModel"] = json!("KW");
        drivers["torqueSensorInterface"] = json!("rs485");
        drivers["torqueSensorResource"] = json!("USART3");
        drivers["torqueSensorBitrate"] = json!(256000);
        drivers["torqueSensorTimeoutUs"] = json!(5000);
        drivers["torqueSensorUnit"] = json!("nm");
        drivers["torqueSensorDirection"] = json!("positive");
        drivers["torqueSensorTiming"] = json!("periodic");
        drivers["torqueSensorRateHz"] = json!(1000);
        drivers["torqueSensorCommands"] = json!([]);
        let resources = &mut doc["instances"]["bsp-peripherals"]["parameters"]["resources"];
        if !resources
            .as_array()
            .is_some_and(|list| list.iter().any(|r| r["id"] == "USART3"))
        {
            resources.as_array_mut().expect("resources").push(json!({
                "id": "USART3", "kind": "uart", "instance": "USART3",
                "name": "力矩传感器接口",
                "pins": {"TX": "PD8", "RX": "PD9", "DE": "PD12"},
                "settings": {"bitrate": 256000, "physical": "rs485",
                    "parity": "none", "stopBits": "1"}
            }));
        }
    }

    fn set_predriver(doc: &mut serde_json::Value, model: &str) {
        doc["instances"]["bsp-drivers"]["parameters"]["gateDriverModel"] = json!(model);
    }

    fn set_temperature(doc: &mut serde_json::Value, channels: usize) {
        let resources = doc["instances"]["bsp-peripherals"]["parameters"]["resources"]
            .as_array_mut()
            .expect("resources");
        resources.retain(|r| r["preset"] != "temperature");
        let templates = [
            json!({"id": "temp-inverter", "kind": "adc", "preset": "temperature",
                "name": "逆变器温度", "instance": "ADC2", "pins": {"INP15": "PA3"},
                "settings": {"ntcModel": "NCP15XV103J03RC", "adcBits": 14,
                    "sampleCycles": 32.5, "trigger": ""}}),
            json!({"id": "temp-motor", "kind": "adc", "preset": "temperature",
                "name": "电机温度 UV 相", "instance": "ADC1", "pins": {"INP16": "PA0"},
                "settings": {"ntcModel": "PT5_25E2", "adcBits": 14,
                    "sampleCycles": 32.5, "trigger": ""}}),
        ];
        for template in templates.iter().take(channels) {
            resources.push(template.clone());
        }
        if channels >= 2 {
            doc["catalog"]["actuators"][0]["motor"]["ntcModel"] = json!("NCP15XV103J03RC");
        }
    }

    fn build_combination(tag: &str, doc: &serde_json::Value) {
        let configuration = rtcore::configuration::Configuration::parse(doc.clone())
            .unwrap_or_else(|error| panic!("{tag}: 配置解析失败 {error}"));
        let project = rtcore::Project::from_configuration(configuration);
        let output =
            std::env::temp_dir().join(format!("abd-foc-build-test-{}", uuid::Uuid::new_v4()));
        let result =
            build(&project, &output).unwrap_or_else(|error| panic!("{tag}: 编译失败 {error}"));
        assert!(
            result["artifacts"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["kind"] == "hex")),
            "{tag}: 缺少 HEX 产物"
        );
    }

    #[test]
    #[ignore = "requires GNU Arm/Arm Compiler and STM32CubeH7 SDK; writes only to a unique temporary directory"]
    fn combination_matrix_builds_all_module_toggles() {
        let mut index = 0usize;
        for method in ["svpwm", "spwm"] {
            for speed in [false, true] {
                for torque in ["present", "absent"] {
                    for temperature in [0usize, 1, 2] {
                        {
                            let predriver = "discrete";
                            index += 1;
                            let mut doc = base_document();
                            set_method(&mut doc, method);
                            set_angle_source(&mut doc, "encoder");
                            set_torque(&mut doc, torque);
                            set_predriver(&mut doc, predriver);
                            set_temperature(&mut doc, temperature);
                            if speed {
                                enable_speed(&mut doc);
                            }
                            let tag = format!(
                                "combo-{index:03} {method} speed={speed} \
                                     torque={torque} temp={temperature} predrv={predriver}"
                            );
                            build_combination(&tag, &doc);
                        }
                    }
                }
            }
        }
        assert_eq!(index, 24, "组合数应为 24");
    }
}
