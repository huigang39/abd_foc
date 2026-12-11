pub mod neo {
    use crate::generator::{
        array, at, enabled, ethercat, issue, library::Library, modules, text, write, write_json,
    };
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    pub fn expected() -> &'static Value {
        static PROJECT: OnceLock<Value> = OnceLock::new();
        PROJECT.get_or_init(|| {
            serde_json::from_str(include_str!("schemas/legacy_neo75h_kw.json"))
                .expect("legacy Neo v1 target contract")
        })
    }
    pub fn is_target(project: &Value) -> bool {
        project["build"]["firmwareTarget"] == "neo75h-kw-v1"
    }
    fn fixed_actuator(value: &Value, part: &str) -> Value {
        let mut value = value.clone();
        if let Some(map) = value.as_object_mut() {
            if part == "motor" {
                map.remove("ratedSpeedRpm");
                map.remove("startupCurrentA");
            } else {
                map.remove("backdriveTorqueNm");
            }
        }
        value
    }

    fn fixed_layout(project: &Value, key: &str) -> Value {
        let mut value = if key == "design.schedule" {
            project["design"]["schedule"].clone()
        } else {
            project[key].clone()
        };
        match key {
            "design.schedule" => {
                if let Some(tasks) = value["tasks"].as_array_mut() {
                    for task in tasks {
                        if let Some(fields) = task.as_object_mut() {
                            fields.remove("name");
                        }
                    }
                }
            }
            "memory" => {
                if let Some(banks) = value["layout"]["banks"].as_array_mut() {
                    for bank in banks {
                        if let Some(fields) = bank.as_object_mut() {
                            fields.remove("name");
                        }
                        if let Some(sectors) = bank["sectors"].as_array_mut() {
                            for sector in sectors {
                                if let Some(fields) = sector.as_object_mut() {
                                    fields.remove("name");
                                }
                            }
                        }
                    }
                }
            }
            "execution" => {
                if let Some(assignments) = value["assignments"].as_object_mut() {
                    assignments.retain(|id, _| enabled(project, id));
                }
            }
            _ => {}
        }
        value
    }
    fn adjustable_parameter(id: &str, key: &str) -> bool {
        matches!(
            (id, key),
            ("algo-modulation", "method" | "dutyMin" | "dutyMax")
                | ("hw-peripherals", "adcOffsetDurationMs")
                | ("app-state", "cia402Modes")
                | ("algo-current", "velocityEstimation")
                | (
                    "app-scheduler",
                    "profilingEnabled"
                        | "eventLogEnabled"
                        | "controlIrqBudgetUs"
                        | "controlIrqIntervalLimitUs"
                        | "controlIrqBudgetPercent"
                        | "controlIrqIntervalLimitPercent"
                        | "hardwareProfile"
                )
                | (
                    "app-fault",
                    "adcOffsetTolerancePercent"
                        | "busVoltageProtectionEnabled"
                        | "phaseCurrentProtectionEnabled"
                )
                | ("app-communication", "timeoutMs")
        ) || matches!((id, key), ("app-params", "zeroing" | "zeroSamples"))
    }
    fn fixed_module_parameter(id: &str, key: &str, value: &Value) -> Value {
        let mut value = value.clone();
        if matches!(
            (id, key),
            ("app-calibration", "procedures" | "enabledProcedures") | ("app-state", "cia402Modes")
        ) && let Some(items) = value.as_array_mut()
        {
            items.sort_by(|a, b| text(a).cmp(text(b)));
        }
        if (id, key) == ("app-communication", "buses")
            && let Some(buses) = value.as_array_mut()
        {
            for bus in buses {
                if let Some(fields) = bus.as_object_mut() {
                    fields.remove("name");
                    fields.remove("timeoutMs");
                }
            }
        }
        value
    }
    fn fixed_hardware(id: &str, value: &Value, resources: &[Value]) -> Value {
        let mut result = value.clone();
        if id == "hw-peripherals" {
            if let Some(map) = result.as_object_mut() {
                map.remove("adcBits");
                map.remove("adcClockHz");
                map.remove("adcOffsetDurationMs");
            }
            if let Some(resources) = result["resources"].as_array_mut() {
                for resource in resources.iter_mut() {
                    if let Some(fields) = resource.as_object_mut() {
                        fields.remove("name");
                    }
                    if resource["kind"] == "adc"
                        && let Some(settings) = resource["settings"].as_object_mut()
                    {
                        settings.remove("adcBits");
                    }
                }

                let keyed: serde_json::Map<_, _> = resources
                    .iter()
                    .filter_map(|r| r["id"].as_str().map(|id| (id.to_owned(), r.clone())))
                    .collect();
                if keyed.len() == resources.len() {
                    result["resources"] = Value::Object(keyed);
                }
            }
        }
        if id == "hw-drivers" {
            for prefix in ["motorEncoder", "outputEncoder"] {
                let key = format!("{prefix}Model");
                let normalized = match text(&result[&key]) {
                    "MC_ENCODER_GW_OUTER" | "GW 外圈" | "GW Outer" => Some("MC_ENCODER_GW_OUTER"),
                    "MC_ENCODER_GW_INNER" | "GW 内圈" | "GW Inner" => Some("MC_ENCODER_GW_INNER"),
                    _ => None,
                };
                if let Some(value) = normalized {
                    result[&key] = value.into();
                }
            }
            for prefix in ["motorEncoder", "outputEncoder", "torqueSensor"] {
                if matches!(
                    text(&result[format!("{prefix}Interface")]),
                    "uart" | "rs485"
                ) && resources.iter().any(|r| {
                    r["id"] == result[format!("{prefix}Resource")]
                        && r["kind"] == "uart"
                        && r["settings"]["physical"] == "rs485"
                }) {
                    result[format!("{prefix}Interface")] = "rs485".into();
                }
            }
            if result["gateDriverCapability"] == "present"
                && result["gateDriverModel"] == "discrete"
                && result["gateDriverEnablePin"] == "PE1"
                && result["gateDriverEnableLevel"] == "low"
                && result["gateDriverResource"] == ""
                && result["gateDriverCommands"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
            {
                result
                    .as_object_mut()
                    .unwrap()
                    .remove("gateDriverInterface");
            }
        }
        result
    }

    fn first_difference<'a>(
        actual: &'a Value,
        required: &'a Value,
        path: &mut Vec<String>,
    ) -> Option<(&'a Value, &'a Value)> {
        if actual == required {
            return None;
        }
        match (actual, required) {
            (Value::Object(left), Value::Object(right)) => {
                for key in left
                    .keys()
                    .chain(right.keys().filter(|key| !left.contains_key(*key)))
                {
                    path.push(key.clone());
                    if !left.contains_key(key) || !right.contains_key(key) {
                        return Some((&actual[key], &required[key]));
                    }
                    if let Some(difference) = first_difference(&actual[key], &required[key], path) {
                        return Some(difference);
                    }
                    path.pop();
                }
                None
            }
            (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
                for (index, (a, b)) in left.iter().zip(right).enumerate() {
                    path.push(index.to_string());
                    if let Some(difference) = first_difference(a, b, path) {
                        return Some(difference);
                    }
                    path.pop();
                }
                None
            }
            (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => None,
            _ => Some((actual, required)),
        }
    }

    fn setting_value(value: &Value) -> String {
        match value {
            Value::String(s) if s == "enabled" => "启用".into(),
            Value::String(s) if s == "disabled" => "禁用".into(),
            Value::String(s) => s.chars().take(100).collect(),
            Value::Array(items) => format!("{} 项", items.len()),
            Value::Object(_) => "一组配置".into(),
            Value::Null => "未设置".into(),
            v => v.to_string(),
        }
    }

    fn hardware_issues(project: &Value, expected: &Value) -> Vec<Value> {
        let mut issues = Vec::new();
        for id in ["hw-platform", "hw-peripherals", "hw-drivers"] {
            let parameters = |p: &Value| {
                fixed_hardware(
                    id,
                    &p["instances"][id]["parameters"],
                    array(at(p, "hw-peripherals", "resources")),
                )
            };
            let actual = parameters(project);
            let required = parameters(expected);
            let Some(fields) = required.as_object() else {
                continue;
            };
            for key in fields.keys().chain(
                actual
                    .as_object()
                    .into_iter()
                    .flat_map(|m| m.keys())
                    .filter(|k| !fields.contains_key(*k)),
            ) {
                let mut parts = vec![key.clone()];
                let Some((a, b)) = first_difference(&actual[key], &required[key], &mut parts) else {
                    continue;
                };
                let location = format!("{id}.{}", parts.join("."));
                let label = if parts.as_slice() == ["coreConfigs", "cm7", "dataCache"] {
                    "Cortex-M7 数据缓存"
                } else {
                    &location
                };
                let mut item = issue(
                    "target-configuration",
                    &format!(
                        "{label} 当前为 {}, NEO_75H_KW 要求 {}",
                        setting_value(a),
                        setting_value(b)
                    ),
                    &location,
                );
                item["title"] = "NEO_75H_KW 板级参数不匹配".into();
                item["paramKey"] = key.clone().into();
                if parts[0] == "coreConfigs" && parts.len() == 3 {
                    item["coreId"] = parts[1].clone().into();
                    item["coreKey"] = parts[2].clone().into();
                }
                if !b.is_array() && !b.is_object() && !b.is_null() {
                    item["presetPath"] = json!(parts);
                }
                issues.push(item);
            }
        }
        issues
    }
    pub fn adc_configuration(project: &Value) -> Result<Value, String> {
        let board = &project["instances"]["hw-peripherals"]["parameters"];
        let platform = &project["instances"]["hw-platform"]["parameters"];
        let mcu = text(&project["target"]["mcu"]).to_ascii_uppercase();
        if !mcu.starts_with("STM32H745") || !mcu.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return Err("当前 MCU 的 ADC 自动时钟尚未适配".into());
        }
        let bus = platform["busClockHz"].as_f64().unwrap_or(0.0);
        let core = platform["coreConfigs"]["cm7"]["clockHz"]
            .as_f64()
            .unwrap_or(0.0);
        if bus <= 0.0 || core <= 0.0 {
            return Err("内核与总线时钟确定后自动选择 ADC 时钟".into());
        }
        let mut candidates = Vec::new();
        if bus == core || bus * 2.0 == core {
            for divisor in [1, 2, 4] {
                let hz = bus / divisor as f64 / 2.0;
                if (120000.0..=50000000.0).contains(&hz) {
                    candidates.push(json!({"source":"hclk","sourceHz":bus,"divisor":divisor,"hz":hz,"halClockPrescaler":format!("ADC_CLOCK_SYNC_PCLK_DIV{divisor}")}));
                    break;
                }
            }
        }
        if matches!(text(&platform["clockSource"]), "external" | "bypass")
            && platform["oscillatorHz"] == 25000000
        {
            candidates.push(json!({"source":"pll2","sourceHz":100000000,"divisor":1,"hz":50000000,"halClockPrescaler":"ADC_CLOCK_ASYNC_DIV1","pll2":{"m":2,"n":16,"p":2,"q":2,"r":2}}));
        }
        candidates.sort_by(|a, b| {
            b["hz"]
                .as_f64()
                .unwrap()
                .total_cmp(&a["hz"].as_f64().unwrap())
        });
        let mut clock = candidates
            .into_iter()
            .next()
            .ok_or("当前总线时钟没有可用的 ADC 同步分频, 且板级异步时钟源尚未适配")?;
        clock["supported"] = true.into();
        clock["internalDivisor"] = 2.into();
        clock["revisionId"] = 0x2003.into();
        let hz = clock["hz"].as_f64().unwrap();
        clock["boost"] = json!(if hz <= 6250000.0 {
            0
        } else if hz <= 12500000.0 {
            1
        } else if hz <= 25000000.0 {
            2
        } else {
            3
        });
        let mut resolutions = json!({});
        for instance in ["ADC1", "ADC2", "ADC3"] {
            let resources: Vec<_> = array(&board["resources"])
                .iter()
                .filter(|r| r["kind"] == "adc" && r["instance"] == instance)
                .collect();
            if resources.is_empty() {
                return Err(format!("{instance} 缺少采样资源"));
            }
            let bits: Vec<_> = resources
                .iter()
                .map(|r| r["settings"].get("adcBits").unwrap_or(&board["adcBits"]))
                .collect();
            if bits
                .iter()
                .any(|value| !matches!(value.as_u64(), Some(8 | 10 | 12 | 14 | 16)))
            {
                return Err(format!(
                    "{instance} 的各采样资源必须选择有效的 ADC 分辨率"
                ));
            }
            if bits.iter().any(|value| value != &bits[0]) {
                return Err(format!("{instance} 的共享采样资源分辨率不一致"));
            }
            resolutions[instance] = bits[0].clone();
        }
        Ok(json!({"resolutions":resolutions,"clock":clock}))
    }
    pub fn render_adc(project: &Value) -> Result<String, String> {
        let config = adc_configuration(project)?;
        let clock = &config["clock"];
        let mut output = "#ifndef ABD_ADC_CONFIG_H\n#define ABD_ADC_CONFIG_H\n".to_string();
        for instance in ["ADC1", "ADC2", "ADC3"] {
            let bits = &config["resolutions"][instance];
            output.push_str(&format!("#define ABD_{instance}_BITS {bits}u\n#define ABD_{instance}_LEVELS (1u << ABD_{instance}_BITS)\n#define ABD_{instance}_RESOLUTION ADC_RESOLUTION_{bits}B\n"));
        }
        output.push_str(&format!("#define ABD_ADC_CLOCK_HZ {:.0}u\n#define ABD_ADC_CLOCK_PRESCALER {}\n#define ABD_ADC_CLOCK_USE_PLL2 {}\n#define ABD_ADC_SILICON_REVISION {}u\n",clock["hz"].as_f64().unwrap(),text(&clock["halClockPrescaler"]),u8::from(clock["source"]=="pll2"),clock["revisionId"]));
        if let Some(pll) = clock["pll2"].as_object() {
            for (key, value) in pll {
                output.push_str(&format!(
                    "#define ABD_ADC_PLL2_{} {value}u\n",
                    key.to_uppercase()
                ));
            }
        }
        output.push_str("#endif\n");
        Ok(output)
    }
    pub fn inspect(project: &Value) -> Vec<Value> {
        if !is_target(project) {
            return Vec::new();
        }
        let expected = expected();
        let mut issues = Vec::new();
        let mut reject =
            |path: &str, message: &str| issues.push(issue("target-configuration", message, path));
        for part in ["motor", "reducer"] {
            let actual = fixed_actuator(&modules::actuator(project)[part], part);
            let required = fixed_actuator(&modules::actuator(expected)[part], part);
            let mut path = vec!["actuator".to_string(), part.to_string()];
            if let Some((a, b)) = first_difference(&actual, &required, &mut path) {
                reject(
                    &path.join("."),
                    &format!(
                        "{} 当前为 {}, 本目标的电机装配目前要求 {}",
                        path.join("."),
                        setting_value(a),
                        setting_value(b)
                    ),
                );
            }
        }
        for key in ["design.schedule", "target", "execution", "memory"] {
            let actual = fixed_layout(project, key);
            let required = fixed_layout(expected, key);
            let mut path = vec![key.to_string()];
            if let Some((a, b)) = first_difference(&actual, &required, &mut path) {
                reject(
                    &path.join("."),
                    &format!(
                        "{} 当前为 {}; NEO_75H_KW 尚未适配该调度或布局变更, 目前要求 {}",
                        path.join("."),
                        setting_value(a),
                        setting_value(b)
                    ),
                );
            }
        }
        for (id, instance) in expected["instances"].as_object().unwrap() {
            let actual = &project["instances"][id];
            if actual["enabled"] != instance["enabled"]
                || actual["runtimeEnabled"] != instance["runtimeEnabled"]
            {
                reject(id, "NEO_75H_KW 的模块编译与运行开关必须保持预置值");
            }
            if actual["enabled"] == true
                && instance["enabled"] == true
                && ![
                    "app-control",
                    "algo-current",
                    "app-calibration",
                    "hw-platform",
                    "hw-peripherals",
                    "hw-drivers",
                ]
                .contains(&id.as_str())
            {
                for (key, value) in instance["parameters"].as_object().unwrap() {
                    if adjustable_parameter(id, key) {
                        continue;
                    }
                    let a = fixed_module_parameter(id, key, &actual["parameters"][key]);
                    let b = fixed_module_parameter(id, key, value);
                    let mut path = vec![id.clone(), key.clone()];
                    if let Some((a, b)) = first_difference(&a, &b, &mut path) {
                        reject(
                            &path.join("."),
                            &format!(
                                "{} 当前为 {}; NEO_75H_KW 尚未适配此参数值, 目前要求 {}",
                                path.join("."),
                                setting_value(a),
                                setting_value(b)
                            ),
                        );
                    }
                }
            }
        }
        let motion = &project["instances"]["app-control"]["parameters"];
        if motion["positionFeedback"] != "motor_reduction" {
            reject(
                "app-control.positionFeedback",
                "本目标的位置控制使用电机编码器展开角度 / 减速比",
            );
        }
        if let Err(error) = crate::model::max_output_speed_rad_s(project) {
            reject("actuator.motor.maxSpeedRpm", &error);
        }
        if let Err(error) = adc_configuration(project) {
            reject("hw-peripherals.adc", &error);
        }
        if let Err(error) = crate::generator::neo_runtime::configuration(project) {
            let path: String = error
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_'))
                .collect();
            reject(
                if path.contains('.') {
                    &path
                } else {
                    "app-scheduler"
                },
                &error,
            );
        }
        for id in ["algo-observer", "algo-compensator", "algo-filter"] {
            if enabled(project, id) {
                reject(id, "此算法模块尚未装配到 NEO_75H_KW 目标");
            }
        }
        for (id, key) in [
            ("app-control", "outerHz"),
            ("app-control", "commandSource"),
            ("app-calibration", "procedures"),
            ("app-calibration", "enabledProcedures"),
            ("app-state", "stateMachine"),
        ] {
            let actual = fixed_module_parameter(id, key, at(project, id, key));
            let required = fixed_module_parameter(id, key, at(expected, id, key));
            if actual != required {
                let message = if id == "app-calibration" {
                    "本目标目前要求明确选择并启用电角度零位与电机编码器非线性校准(electrical_zero, motor_encoder_nonlinear); 导入工程不会自动添加未选择的校准功能"
                } else {
                    "参数不匹配当前板级运行装配"
                };
                reject(&format!("{id}.{key}"), message);
            }
        }
        for (key, low, high) in [("dutyMin", 0.05, 0.5), ("dutyMax", 0.5, 1.0)] {
            if !at(project, "algo-modulation", key)
                .as_f64()
                .is_some_and(|v| (low..=high).contains(&v))
            {
                reject(
                    &format!("algo-modulation.{key}"),
                    &format!("NEO_75H_KW 的 {key} 必须在 {low}–{high} 之间"),
                );
            }
        }
        for id in ["app-communication", "app-calibration"] {
            if !enabled(project, id) || project["instances"][id]["runtimeEnabled"] != true {
                reject(id, "本目标通信与校准模块必须编译并启用");
            }
        }
        let build = &project["build"];
        let version = text(&build["version"]);
        let arm = version.split('.').collect::<Vec<_>>();
        let supported = build["compiler"] == "gcc"
            || build["compiler"] == "armclang"
                && arm.len() >= 2
                && arm[0] == "6"
                && arm[1].parse::<u64>().is_ok_and(|v| v >= 22)
                && arm
                    .iter()
                    .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()));
        if !supported {
            reject(
                "build.compiler",
                "NEO_75H_KW 双核固件支持 GNU Arm GCC 或 Arm Compiler 6.22 及以上的 6.x 版本(armclang)",
            );
        }
        if build["lto"] == true {
            reject(
                "build.lto",
                "NEO_75H_KW 按层固定 Flash 扇区, 当前端口要求关闭 LTO",
            );
        }
        for item in &mut issues {
            if item["moduleId"].is_string() {
                let path = text(&item["path"]).to_string();
                if let Some(key) = path.split('.').nth(1) {
                    item["paramKey"] = key.into();
                }
            }
        }
        issues.extend(hardware_issues(project, expected));
        issues
    }
    fn dependencies(workspace: &Path) -> Result<(PathBuf, PathBuf), String> {
        Ok((
            crate::compiler_foc::cube_sdk(workspace)?,
            crate::compiler_foc::ssc_sdk(workspace)?,
        ))
    }
    fn hash_tree(hasher: &mut Sha256, base: &Path, folder: &Path) -> Result<(), String> {
        let mut entries = std::fs::read_dir(folder)
            .map_err(|e| e.to_string())?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                hash_tree(hasher, base, &path)?;
            } else if path.extension().is_some_and(|extension| {
                ["c", "h", "ld", "s", "sct", "json"]
                    .contains(&extension.to_string_lossy().to_ascii_lowercase().as_str())
            }) {
                hasher.update(
                    path.strip_prefix(base)
                        .map_err(|e| e.to_string())?
                        .to_string_lossy()
                        .as_bytes(),
                );
                hasher.update(std::fs::read(path).map_err(|e| e.to_string())?);
            }
        }
        Ok(())
    }
    pub fn prepare(
        root: &Path,
        project: &Value,
        workspace: &Path,
        library: &Library,
    ) -> Result<Value, String> {
        let adc = render_adc(project)?;
        let (cube, ssc) = dependencies(workspace)?;
        library.copy_target("neo75h-kw-v1", root)?;
        write(&root.join("include/abd_adc_config.h"), adc)?;
        let features = crate::generator::neo_runtime::emit(root, project)?;
        let manifest_path = root.join("build-manifest.json");
        let mut build: Value =
            serde_json::from_slice(&std::fs::read(&manifest_path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        build["artifactKind"] = "firmware".into();
        build["nativeTarget"] = "neo75h-kw-v1".into();
        build["firmwareFeatures"] = features;
        write_json(&manifest_path, &build)?;
        let mut hasher = Sha256::new();
        for folder in ["firmware", "target", "include"] {
            hash_tree(&mut hasher, root, &root.join(folder))?;
        }
        hasher.update(std::fs::read(&manifest_path).map_err(|e| e.to_string())?);
        hasher.update(include_bytes!("ethercat.rs"));
        hasher.update(include_bytes!("schemas/ethercat_protocol.json"));
        for name in [
            "ecat_def.h",
            "ecatslv.c",
            "ecatappl.c",
            "coeappl.c",
            "mailbox.c",
            "objdef.c",
            "sdoserv.c",
            "ecatcoe.c",
        ] {
            hasher.update(std::fs::read(ssc.join(name)).map_err(|e| e.to_string())?);
        }
        let build_id = format!("{:x}", hasher.finalize());
        ethercat::generate(root, &ssc, &build_id)?;
        let bytes = (0..64)
            .step_by(2)
            .map(|index| {
                u8::from_str_radix(&build_id[index..index + 2], 16)
                    .unwrap()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(",");
        write(
            &root.join("target/build_identity.h"),
            format!("#define ABD_BUILD_DIGEST {{{bytes}}}\n"),
        )?;
        write_json(
            &root.join("target-dependencies.json"),
            &json!({"cube":cube,"sscRoot":ssc,"buildId":build_id,"target":"neo75h-kw-v1"}),
        )?;
        Ok(
            json!({"buildId":build_id,"protocol":"abd-ethercat-v2","synchronization":"SM2","hardwareVerified":false}),
        )
    }
}

pub mod neo_runtime {
    use crate::generator::{at, modules, write, write_json};
    use serde_json::{Value, json};
    use std::path::Path;

    fn flag(project: &Value, module: &str, key: &str) -> Result<bool, String> {
        at(project, module, key)
            .as_bool()
            .ok_or_else(|| format!("{module}.{key} 必须显式配置; 请重新导入旧工程以迁移实际运行功能"))
    }
    fn bounded(project: &Value, module: &str, key: &str, min: f64, max: f64) -> Result<f64, String> {
        let n = modules::finite(at(project, module, key), &format!("{module}.{key}"))?;
        if n < min || n > max {
            return Err(format!("{module}.{key} 必须在 {min}–{max} 范围内"));
        }
        Ok(n)
    }
    pub fn configuration(project: &Value) -> Result<Value, String> {
        let driver = crate::model::active_equipment(project, "drivers");
        let min = modules::bounded(&driver["busVoltageMinV"], "驱动器最低母线电压", 0.0, 1000.0)?;
        let max = modules::bounded(&driver["busVoltageMaxV"], "驱动器最高母线电压", 0.0, 1000.0)?;
        if max <= min {
            return Err("驱动器最高母线电压必须大于最低母线电压".into());
        }
        let samples = crate::generator::timing::adc_offset_samples(project)?;
        let limits = abd_core::control_timing::resolve(project, 50.0)
            .map_err(|e| format!("app-scheduler.{} {}", e.key, e.message))?;
        let irq_budget = limits.budget_us;
        let irq_interval = limits.interval_us;
        if irq_interval > 100 {
            let key = if at(
                project,
                "app-scheduler",
                abd_core::control_timing::INTERVAL_PERCENT,
            )
            .is_null()
            {
                "controlIrqIntervalLimitUs"
            } else {
                abd_core::control_timing::INTERVAL_PERCENT
            };
            return Err(format!(
                "app-scheduler.{key} NEO 固定目标的最大间隔不能超过 200%(100 μs)"
            ));
        }
        let zeroing = at(project, "app-params", "zeroing")
            .as_array()
            .ok_or("app-params.zeroing 必须显式选择标零功能, 可留空")?;
        if zeroing
            .iter()
            .any(|item| !matches!(item.as_str(), Some("output_zero" | "torque_zero")))
        {
            return Err("app-params.zeroing 包含未实现的标零功能".into());
        }
        if !zeroing.is_empty() && at(project, "app-params", "zeroSamples").as_f64() != Some(1.0) {
            return Err("app-params.zeroSamples 当前板级标零使用一个有效样本, 必须设置为 1; 多样本平均尚未接入".into());
        }
        let motor = &modules::actuator(project)["motor"];
        let driver = crate::model::active_equipment(project, "drivers");
        let positive_limit = |value: &Value, label: &str| {
            value
                .as_f64()
                .filter(|n| n.is_finite() && *n > 0.0)
                .ok_or_else(|| format!("无法确定{label}, 请填写有效的正数边界"))
        };
        let motor_limit = positive_limit(&motor["maxCurrentA"], "电机峰值电流")?;
        let driver_limit = positive_limit(&driver["maxCurrentA"], "驱动器配置电流上限")?;
        let protection_limit = driver_limit;

        let offset_tolerance =
            bounded(project, "app-fault", "adcOffsetTolerancePercent", 0.0, 49.0)? / 100.0;
        let rail_margin = 0.002;
        let measurement_limit = (0.5 - offset_tolerance - rail_margin) * 3.3 / 0.025;
        if measurement_limit <= 0.0 {
            return Err("零偏容差超出有效电流测量量程".into());
        }
        let current_ceiling = motor_limit
            .min(driver_limit)
            .min(protection_limit)
            .min(measurement_limit);
        let current_limit = current_ceiling;
        let kt = 1.5
            * modules::finite(&motor["polePairs"], "极对数")?
            * modules::finite(&motor["fluxWb"], "磁链")?;
        if at(project, "app-state", "stateMachine") == "cia402"
            && crate::generator::array(at(project, "app-state", "cia402Modes"))
                .iter()
                .any(|mode| !matches!(mode.as_str(), Some("csv" | "csp" | "cst" | "pd")))
        {
            return Err("app-state.cia402Modes 包含尚未实现的 CiA 402 模式, 不能生成该固件".into());
        }
        let mut modes = 0u32;
        for mode in modules::motion_supported_modes(project) {
            let cia_key = match mode.as_str().unwrap_or("") {
                "current" => "cst",
                "speed" => "csv",
                "position" => "csp",
                "torque_feedback" => "cst",
                "impedance" => "pd",
                _ => "",
            };
            if mode != "calibration"
                && at(project, "app-state", "stateMachine") == "cia402"
                && !crate::generator::array(at(project, "app-state", "cia402Modes")).contains(&json!(cia_key))
            {
                continue;
            }
            modes |= match mode.as_str().unwrap_or("") {
                "current" => 1,
                "speed" => 2,
                "position" => 4,
                "torque_feedback" => 8,
                "impedance" => 16,
                "calibration" => 32,
                _ => return Err("配置的控制环包含未实现模式".into()),
            };
        }
        if modes & 31 == 0 {
            return Err("app-state.cia402Modes 未选择已实现且具有控制环的运行模式".into());
        }
        Ok(json!({
            "profilingEnabled":flag(project,"app-scheduler","profilingEnabled")?,
            "eventLogEnabled":flag(project,"app-scheduler","eventLogEnabled")?,
            "controlIrqBudgetUs":irq_budget as u32,"controlIrqIntervalLimitUs":irq_interval as u32,
            "busVoltageProtectionEnabled":flag(project,"app-fault","busVoltageProtectionEnabled")?,
            "phaseCurrentProtectionEnabled":flag(project,"app-fault","phaseCurrentProtectionEnabled")?,
            "outputZeroEnabled":zeroing.contains(&json!("output_zero")),"torqueZeroEnabled":zeroing.contains(&json!("torque_zero")),
            "busVoltageMinV":min,"busVoltageMaxV":max,"adcOffsetSamples":samples,
            "adcOffsetTolerance":offset_tolerance,
            "adcRailMargin":rail_margin,
            "controlDeadlineUs":(bounded(project,"app-communication","timeoutMs",1.0,1000.0)?*1000.0).round() as u32,
            "currentLimitA":current_limit,"currentLimitCeilingA":current_ceiling,
            "currentLimitBounds":{"motorA":motor_limit,"driverA":driver_limit,"protectionA":protection_limit,"measurementA":measurement_limit},
            "torqueConstantNmA":kt,"allowedModes":modes
        }))
    }
    pub fn render(project: &Value) -> Result<String, String> {
        let cfg = configuration(project)?;
        let mut lines = vec![
            "#ifndef ABD_RUNTIME_CONFIG_H".to_string(),
            "#define ABD_RUNTIME_CONFIG_H".to_string(),
        ];
        for (name, key, integer) in [
            ("RUNTIME_PROFILING_ENABLED", "profilingEnabled", true),
            ("RUNTIME_EVENT_LOG_ENABLED", "eventLogEnabled", true),
            ("CONTROL_IRQ_BUDGET_US", "controlIrqBudgetUs", true),
            (
                "CONTROL_IRQ_INTERVAL_LIMIT_US",
                "controlIrqIntervalLimitUs",
                true,
            ),
            (
                "BUS_VOLTAGE_PROTECTION_ENABLED",
                "busVoltageProtectionEnabled",
                true,
            ),
            (
                "PHASE_CURRENT_PROTECTION_ENABLED",
                "phaseCurrentProtectionEnabled",
                true,
            ),
            ("OUTPUT_ZERO_ENABLED", "outputZeroEnabled", true),
            ("TORQUE_ZERO_ENABLED", "torqueZeroEnabled", true),
            ("BUS_VOLTAGE_MIN_V", "busVoltageMinV", false),
            ("BUS_VOLTAGE_MAX_V", "busVoltageMaxV", false),
            ("ADC_OFFSET_SAMPLES", "adcOffsetSamples", true),
            ("ADC_OFFSET_TOLERANCE", "adcOffsetTolerance", false),
            ("ADC_RAIL_MARGIN", "adcRailMargin", false),
            ("CONTROL_DEADLINE_US", "controlDeadlineUs", true),
            ("APPLICATION_CURRENT_LIMIT_A", "currentLimitA", false),
            ("MOTOR_TORQUE_CONSTANT_NM_A", "torqueConstantNmA", false),
            ("ALLOWED_MODES", "allowedModes", true),
        ] {
            let v = if let Some(b) = cfg[key].as_bool() {
                if b { "1".into() } else { "0".into() }
            } else {
                modules::c_value(&cfg[key], integer)?
            };
            lines.push(format!("#define ABD_{name} {v}"));
        }
        lines.extend([
            "#define ABD_RUNTIME_EVENT_CAPACITY 64u".into(),
            "#endif".into(),
            String::new(),
        ]);
        Ok(lines.join("\n"))
    }
    pub fn emit(root: &Path, project: &Value) -> Result<Value, String> {
        let policy = configuration(project)?;
        write(&root.join("include/abd_runtime_config.h"), render(project)?)?;
        let modules:Vec<_>=project["instances"].as_object().ok_or("缺少模块配置")?.iter().filter(|(_,v)|v["enabled"]==true).map(|(id,v)|json!({"id":id,"runtimeEnabled":v["runtimeEnabled"],"parameters":v["parameters"]})).collect();
        let features = json!({"version":1,"target":"neo75h-kw-v1","modules":modules,"runtimePolicy":policy,
            "requiredBehavior":["ADC 零偏校准与饱和检查","传感器数据有效期检查","电流给定与通信指令有效期检查","有限数值检查","启动需完成电角度校准","故障关断, 锁存, 显式复位; 不自动使能","控制器电流限幅, 积分限幅与饱和停止积分"],
            "boardBinding":{"adcReferenceV":3.3,"busVoltageDivider":19,"currentVoltageFraction":0.45,"currentLoopHz":20000,"applicationHz":1000,"maximumMotionStepMs":10,"jlinkFeedbackIntervalMs":10,"torqueUploadRetryMs":10,"jlinkLeaseRangeMs":[20,200]}});
        write_json(&root.join("firmware-features.json"), &features)?;
        Ok(features)
    }
}
