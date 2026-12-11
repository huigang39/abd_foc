use super::*;
pub(super) fn check_shape(value: &Value) -> Result<(), String> {
    super::super::shape::unique_rows(value, 128, "外设资源")?;
    for resource in array(value) {
        exact(
            resource,
            &[
                "id", "name", "kind", "instance", "pins", "settings", "preset", "role",
            ],
        )?;
        if ["id", "name", "kind", "instance"]
            .iter()
            .any(|key| !string(&resource[key], 120))
        {
            return Err("外设字段必须是 120 字以内的文本".into());
        }
        let kind = text(&resource["kind"]);
        if metadata()["resourceFields"].get(kind).is_none() {
            return Err("外设类型无效".into());
        }
        if let Some(preset) = resource.get("preset")
            && !(matches!(
                text(preset),
                "phase-current" | "bus-voltage" | "temperature" | "terminal-voltage"
            ) && kind == "adc"
                || preset == "pwm" && pwm(resource))
        {
            return Err("外设预设与类型不匹配".into());
        }
        let pins = resource["pins"].as_object().ok_or("外设引脚必须是对象")?;
        if pins.values().any(|pin| !string(pin, 40)) {
            return Err("外设引脚必须是 40 字以内的文本".into());
        }
        let settings = resource["settings"]
            .as_object()
            .ok_or("外设参数必须是对象")?;
        for (key, value) in settings {
            let field = array(&metadata()["resourceFields"][kind])
                .iter()
                .find(|field| field[0] == *key)
                .ok_or_else(|| format!("未知外设参数: {key}"))?;
            let valid = match text(&field[2]) {
                "number" => numeric(value),
                "integer" => {
                    value.is_null()
                        || integer(value, -9_007_199_254_740_991.0, 9_007_199_254_740_991.0)
                }
                "select" => {
                    value.is_string()
                        && (text(value).is_empty()
                            || array(&field[3]).iter().any(|option| option[0] == *value))
                }
                "text" => value.is_string() && (key != "ntcModel" || string(value, 120)),
                _ => false,
            };
            if !valid {
                return Err(format!("外设参数 {key} 类型或选项无效"));
            }
        }
    }
    Ok(())
}
pub(super) fn compatible(resource: &Value, transport: &str) -> bool {
    let kind = match transport {
        "uart" | "rs485" => "uart",
        "spi" | "ssi" | "biss" => "spi",
        "adc" => "adc",
        "i2c" => "i2c",
        "abz" => "timer",
        "can" => "can",
        _ => return false,
    };
    resource["kind"] == kind
        && (transport != "rs485" || resource["settings"]["physical"] == "rs485")
}
fn valid_choice(project: &Value, resource: &Value, key: &str, value: &Value) -> bool {
    if !mcu(project).is_some_and(|family| family["prefix"] == "STM32H745") {
        return true;
    }
    match (text(&resource["kind"]), key) {
        ("adc", "adcBits") => matches!(value.as_u64(), Some(8 | 10 | 12 | 14 | 16)),
        ("adc", "sampleCycles") => value
            .as_f64()
            .is_some_and(|v| [1.5, 2.5, 8.5, 16.5, 32.5, 64.5, 387.5, 810.5].contains(&v)),
        ("adc", "trigger") => matches!(text(value), "software" | "HRTIM1"),
        ("timer", "mode") => {
            value == "base"
                || !matches!(text(&resource["instance"]), "TIM6" | "TIM7")
                    && matches!(text(value), "pwm" | "capture")
                || matches!(
                    text(&resource["instance"]),
                    "TIM1" | "TIM2" | "TIM3" | "TIM4" | "TIM5" | "TIM8"
                ) && value == "encoder"
        }
        ("spi", "wordBits") => {
            let max = if matches!(text(&resource["instance"]), "SPI1" | "SPI2" | "SPI3") {
                32.0
            } else {
                16.0
            };
            integer(value, 4.0, max)
        }
        _ => true,
    }
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let mut peer_issues = Vec::new();
    let mut peer_ids = HashSet::new();
    let resources = array(&parameters(project, "hw-peripherals")["resources"]);
    let sensor = parameters(project, "hw-drivers");
    let platform = parameters(project, "hw-platform");
    let mut used_pins = HashSet::new();
    let mut used_instances = HashSet::new();
    let mut adc_channels = HashMap::<String, &str>::new();
    let mut resolutions = HashMap::<&str, (&Value, &str)>::new();
    let mut triggers = HashMap::<&str, &Value>::new();
    if resources.is_empty() {
        issues.push(issue(
            "pcba-empty",
            "pending",
            "尚未分配 PCBA 外设",
            "添加 PWM, ADC, 通信接口和硬件故障输入",
            "hw-peripherals",
            "resources",
        ));
    }
    let mut required = HashSet::new();
    if enabled(project, "hw-drivers") {
        for role in array(&catalog()["sensorRoles"]) {
            if sensor[text(&role["capability"])] == "present"
                && !(role["id"] == "gate" && sensor["gateDriverModel"] == "discrete")
            {
                required.insert(text(&sensor[format!("{}Resource", text(&role["prefix"]))]));
            }
        }
        for driver in array(&sensor["customDrivers"]) {
            if driver["enabled"] == true {
                required.insert(text(&driver["resource"]));
            }
        }
    }
    for resource in resources {
        let id = text(&resource["id"]);
        let kind = text(&resource["kind"]);
        let instance = text(&resource["instance"]);
        let settings = &resource["settings"];
        if resource["preset"] == "temperature"
            && (id == "common-temperature"
                || id
                    .strip_prefix("common-temperature-")
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())))
            && resource["name"] == "温度采样"
            && instance.is_empty()
            && resource["pins"].as_object().is_some_and(|p| p.is_empty())
            && settings
                .as_object()
                .is_some_and(|s| s.values().all(|v| v.is_null() || v == ""))
            && !required.contains(id)
        {
            continue;
        }
        let mut push = |suffix: &str, level: &str, message: &str| {
            issues.push(issue(
                &format!("pcba-{id}{suffix}"),
                level,
                "PCBA 外设配置",
                message,
                "hw-peripherals",
                "resources",
            ))
        };
        if kind == "adc" && settings["currentGain"].as_f64().is_some_and(|v| v <= 0.0) {
            push("-currentGain", "error", "电流测量链增益必须为正数");
        }
        if instance.trim().is_empty() {
            push("-instance", "pending", "请选择外设实例");
            continue;
        }
        let Some(route) = routes(project)
            .iter()
            .find(|route| route["kind"] == kind && route["instance"] == instance)
        else {
            push("", "pending", "当前 MCU 尚未收录此外设的封装引脚表");
            continue;
        };
        if array(&metadata()["resourceFields"][kind]).is_empty() {
            push("-adapter", "pending", "此外设的参数与生成适配尚未完成");
        }
        if !matches!(kind, "adc" | "gpio") && used_instances.contains(instance) {
            push(
                "-duplicate",
                "error",
                "外设实例重复分配; 多个传感器可直接引用同一接口",
            );
        }
        used_instances.insert(instance);
        let pins = resource["pins"].as_object().unwrap();
        let active: Vec<_> = pins
            .iter()
            .filter(|(_, pin)| !text(pin).is_empty())
            .collect();
        if kind == "adc" {
            let bits = &settings["adcBits"];
            if !bits.is_null() {
                if let Some((previous, previous_id)) = resolutions.get(instance) {
                    if *previous != bits {
                        push(
                            "-shared-adcBits",
                            "error",
                            "同一 ADC 的所有采样通道必须使用相同分辨率",
                        );
                        if peer_ids.insert(*previous_id) {
                            peer_issues.push(issue(
                                &format!("pcba-{previous_id}-shared-adcBits"),
                                "error",
                                "共享 ADC 分辨率不一致",
                                "同一 ADC 的所有采样通道必须使用相同分辨率",
                                "hw-peripherals",
                                "resources",
                            ));
                        }
                    }
                } else {
                    resolutions.insert(instance, (bits, id));
                }
            }
            let trigger = &settings["trigger"];
            if !text(trigger).is_empty() {
                if triggers
                    .get(instance)
                    .is_some_and(|previous| *previous != trigger)
                {
                    push("-shared-trigger", "error", "共享 ADC 的触发来源不一致");
                }
                triggers.entry(instance).or_insert(trigger);
            }
            for (signal, _) in &active {
                let channel = signal
                    .strip_prefix("INP")
                    .or_else(|| signal.strip_prefix("INN"))
                    .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                    .unwrap_or(signal);
                let key = format!("{instance}:{channel}");
                if adc_channels
                    .get(&key)
                    .is_some_and(|previous| *previous != id)
                {
                    push(
                        &format!("-{signal}-channel-conflict"),
                        "error",
                        "ADC 采样通道重复分配; 正负差分输入也属于同一通道",
                    );
                } else {
                    adc_channels.insert(key, id);
                }
            }
        }
        if route["pins"]
            .as_object()
            .is_some_and(|pins| !pins.is_empty())
            && active.is_empty()
        {
            push("-pins", "pending", "请为外设选择引脚");
        }
        for (signal, pin) in active {
            if !array(&route["pins"][signal]).contains(pin) {
                push(
                    &format!("-{signal}"),
                    "error",
                    "引脚不支持所选 MCU 外设信号",
                );
            }
            if !used_pins.insert(text(pin)) {
                push(
                    &format!("-{signal}-conflict"),
                    "error",
                    "引脚重复分配给多个外设",
                );
            }
        }
        for field in array(&metadata()["resourceFields"][kind]) {
            let key = text(&field[0]);
            let kind_type = text(&field[2]);
            let value = &settings[key];
            if key == "dividerOhm" && (resource["preset"] != "temperature" || value.is_null()) {
                continue;
            }
            if kind == "adc"
                && (matches!(key, "currentGain" | "ntcModel")
                    || key == "trigger" && text(value).is_empty())
                || key == "initialLevel" && settings["direction"] != "output"
            {
                continue;
            }
            if !value.is_null() && value != "" && !valid_choice(project, resource, key, value) {
                push(
                    &format!("-{key}-choice"),
                    "error",
                    "参数不属于当前 MCU 和外设支持的选项",
                );
            }
            if matches!(kind_type, "number" | "integer")
                && value
                    .as_f64()
                    .is_some_and(|v| v < 0.0 || v == 0.0 && key != "deadtimeNs")
            {
                push(&format!("-{key}"), "error", "请输入符合器件要求的正数");
            }
            if (value.is_null() || value == "")
                && !(kind == "pwm" && matches!(key, "mode" | "alignment" | "polarity"))
            {
                push(&format!("-{key}-empty"), "pending", "外设参数尚未配置");
            }
        }
        if kind == "adc"
            && settings["trigger"] == "HRTIM1"
            && !resources
                .iter()
                .any(|r| r["kind"] == "pwm" && r["instance"] == "HRTIM1")
        {
            push(
                "-trigger-resource",
                "pending",
                "先添加并配置 HRTIM1 PWM 触发源",
            );
        }
        if kind == "uart" && text(&resource["pins"]["RX"]).is_empty() {
            push("-rx", "pending", "接收传感器数据需要 RX 引脚");
        }
        if kind == "uart"
            && settings["physical"] == "rs485"
            && text(&resource["pins"]["DE"]).is_empty()
        {
            push(
                "-de",
                "pending",
                "RS-485 当前适配需要外设 DE 方向控制引脚",
            );
        }
    }
    issues.extend(peer_issues);
    if resources
        .iter()
        .any(|r| r["kind"] == "adc" && !text(&r["instance"]).is_empty())
    {
        let family = mcu(project);
        let bus = platform["busClockHz"].as_f64().unwrap_or(0.0);
        let core = platform["coreConfigs"]["cm7"]["clockHz"]
            .as_f64()
            .unwrap_or(0.0);
        let code = if abd_core::platforms::for_project(project)
            .is_some_and(|p| p.backend == abd_core::platforms::Backend::Generic)
        {
            None
        } else if !family.is_some_and(|f| f["prefix"] == "STM32H745") {
            Some("adapter")
        } else if bus <= 0.0 || core <= 0.0 {
            Some("source")
        } else if (bus == core || bus * 2.0 == core)
            && [1.0, 2.0, 4.0]
                .iter()
                .any(|d| (120000.0..=50000000.0).contains(&(bus / d / 2.0)))
            || matches!(text(&platform["clockSource"]), "external" | "bypass")
                && platform["oscillatorHz"] == 25000000
        {
            None
        } else {
            Some("divider")
        };
        if let Some(code) = code {
            issues.push(issue(
                &format!("hardware-adc-clock-{code}"),
                "pending",
                "ADC 自动时钟待适配",
                "需要已适配的 MCU, 时钟源及有效同步或异步 ADC 分频",
                "hw-platform",
                "coreConfigs",
            ));
        }
    }
    issues
}
