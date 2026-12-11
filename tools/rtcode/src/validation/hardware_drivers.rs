use super::*;
const COMMAND_KEYS: [&str; 21] = [
    "id",
    "name",
    "purpose",
    "mode",
    "requestHex",
    "periodUs",
    "startupDelayUs",
    "headerHex",
    "footerHex",
    "frameBytes",
    "dataOffset",
    "dataType",
    "dataBits",
    "byteOrder",
    "valueScale",
    "valueOffset",
    "checksum",
    "checksumStart",
    "statusOffset",
    "statusMask",
    "statusExpected",
];
const INTERFACES: [&str; 11] = [
    "unselected",
    "adc",
    "spi",
    "i2c",
    "uart",
    "rs485",
    "abz",
    "ssi",
    "biss",
    "can",
    "custom",
];
const SERIAL: [&str; 7] = ["spi", "uart", "rs485", "i2c", "ssi", "biss", "can"];
fn hex_count(value: &Value) -> Option<usize> {
    let s = value.as_str()?;
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len().is_multiple_of(2) && compact.bytes().all(|c| c.is_ascii_hexdigit()) {
        Some(compact.len() / 2)
    } else {
        None
    }
}
pub(super) fn check_shape(p: &Value) -> Result<(), String> {
    for role in array(&catalog()["sensorRoles"]) {
        let commands = &p[format!("{}Commands", text(&role["prefix"]))];
        super::super::shape::unique_rows(commands, 4, "驱动命令")?;
        let mut data = 0;
        for command in array(commands) {
            exact(command, &COMMAND_KEYS)?;
            if COMMAND_KEYS.iter().any(|key| command.get(*key).is_none())
                || !command["name"].is_string()
                || !matches!(text(&command["purpose"]), "data" | "status" | "other")
                || !matches!(text(&command["mode"]), "request_response" | "active_upload")
            {
                return Err("驱动命令字段或选项无效".into());
            }
            if command["purpose"] == "data" {
                data += 1;
            }
            for (key, max) in [("requestHex", 32), ("headerHex", 64), ("footerHex", 64)] {
                if !hex_count(&command[key]).is_some_and(|count| count <= max) {
                    return Err("驱动帧必须是长度受限的完整十六进制字节".into());
                }
            }
            for (key, min, max) in [
                ("periodUs", 1.0, 60e6),
                ("startupDelayUs", 0.0, 10e6),
                ("frameBytes", 1.0, 64.0),
                ("dataOffset", 0.0, 63.0),
                ("dataBits", 8.0, 32.0),
                ("checksumStart", 0.0, 63.0),
                ("statusOffset", 0.0, 63.0),
                ("statusMask", 0.0, 255.0),
                ("statusExpected", 0.0, 255.0),
            ] {
                if !command[key].is_null() && !integer(&command[key], min, max) {
                    return Err(format!("驱动命令 {key} 超出允许整数范围"));
                }
            }
            if !matches!(
                text(&command["dataType"]),
                "unselected" | "unsigned" | "signed" | "float32"
            ) || !matches!(text(&command["byteOrder"]), "unselected" | "little" | "big")
                || !matches!(
                    text(&command["checksum"]),
                    "unselected" | "none" | "xor8" | "sum8" | "crc16_modbus"
                )
                || !numeric(&command["valueScale"])
                || !numeric(&command["valueOffset"])
            {
                return Err("驱动命令数值格式, 校验或倍率无效".into());
            }
        }
        if data > 1 {
            return Err("每个通道最多一条主数据指令".into());
        }
    }
    let custom = p.get("customDrivers").cloned().unwrap_or_else(|| json!([]));
    super::super::shape::unique_rows(&custom, 64, "其他驱动")?;
    for driver in array(&custom) {
        exact(
            driver,
            &[
                "id",
                "name",
                "model",
                "interface",
                "resource",
                "enabled",
                "bitrate",
            ],
        )?;
        if ["id", "name", "model", "interface", "resource"]
            .iter()
            .any(|key| !string(&driver[key], 160))
            || !INTERFACES.contains(&text(&driver["interface"]))
            || !numeric(&driver["bitrate"])
            || !driver["enabled"].is_boolean()
        {
            return Err("其他驱动的字段类型或选项无效".into());
        }
    }
    Ok(())
}
fn command_issues(p: &Value, role: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let prefix = text(&role["prefix"]);
    let commands_key = format!("{prefix}Commands");
    if p[text(&role["capability"])] != "present"
        || role["id"] == "gate" && matches!(text(&p["gateDriverModel"]), "discrete" | "DRV8353" | "DRV8353S")
        || prefix == "torqueSensor"
            && matches!(
                text(&p["torqueSensorModel"]).trim_start_matches("MC_TOR_SENSOR_"),
                "KW" | "LD" | "SMH" | "XH"
            )
        || !SERIAL.contains(&text(&p[format!("{prefix}Interface")]))
    {
        return issues;
    }
    let mut pending = |key: &str| {
        issues.push(issue(
            &format!("sensor-command-{prefix}-{key}"),
            "pending",
            "传感器指令待填写",
            "补充当前传感器方案所需的指令配置",
            "hw-drivers",
            &commands_key,
        ))
    };
    let Some(data) = array(&p[&commands_key])
        .iter()
        .find(|c| c["purpose"] == "data")
    else {
        pending("data");
        return issues;
    };
    if data["mode"] == "request_response" && text(&data["requestHex"]).trim().is_empty() {
        pending("requestHex");
    }
    for key in [
        "frameBytes",
        "dataOffset",
        "dataType",
        "dataBits",
        "byteOrder",
        "checksum",
        "valueScale",
    ] {
        if data[key].is_null() || data[key] == "unselected" {
            pending(key);
        }
    }
    let mut add = |key: &str, message: &str| {
        issues.push(issue(
            &format!("sensor-frame-{prefix}-{key}"),
            "error",
            "传感器帧格式无效",
            message,
            "hw-drivers",
            &commands_key,
        ))
    };
    let bytes = data["frameBytes"].as_f64();
    let offset = data["dataOffset"].as_f64();
    let bits = data["dataBits"].as_f64();
    let header = hex_count(&data["headerHex"]).unwrap_or(0) as f64;
    let footer = hex_count(&data["footerHex"]).unwrap_or(0) as f64;
    let checks = match text(&data["checksum"]) {
        "crc16_modbus" => 2.0,
        "xor8" | "sum8" => 1.0,
        _ => 0.0,
    };
    let end = bytes.map(|b| b - footer - checks);
    if header > 0.0 && offset.is_some_and(|offset| offset < header) {
        add("dataOffset", "数据起始位置与固定帧头重叠");
    }
    if let (Some(offset), Some(bits), Some(end)) = (offset, bits, end)
        && offset + bits / 8.0 > end
    {
        add("frameBytes", "帧长不足以容纳帧头, 数值, 校验和帧尾");
    }
    if bits.is_some_and(|b| ![8.0, 16.0, 24.0, 32.0].contains(&b)) {
        add("dataBits", "数值位宽只能为 8, 16, 24 或 32 bit");
    }
    if data["dataType"] == "float32" && bits.is_some_and(|b| b != 32.0) {
        add("dataBits", "float32 数值位宽必须为 32 bit");
    }
    if checks > 0.0
        && data["checksumStart"]
            .as_f64()
            .zip(end)
            .is_some_and(|(start, end)| start >= end)
    {
        add("checksumStart", "校验起始位置必须位于校验字段之前");
    }
    let status = data["statusOffset"].as_f64();
    if status
        .zip(end)
        .is_some_and(|(status, end)| status < header || status >= end)
    {
        add("statusOffset", "状态字节必须位于帧头之后, 校验和帧尾之前");
    }
    let mask = data["statusMask"].as_u64().unwrap_or(0);
    let expected = data["statusExpected"].as_u64().unwrap_or(0);
    if mask > 0 && status.is_none() {
        add("statusOffset", "使用状态位检查时需要指定状态字节");
    }
    if expected & mask != expected {
        add("statusExpected", "状态期望值不能包含掩码范围外的位");
    }
    issues
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let p = parameters(project, "hw-drivers");
    let resources = array(&parameters(project, "hw-peripherals")["resources"]);
    let shared = crate::generator::drivers::shared(p, resources);
    let mut users = Vec::<(String, String, &Value, String)>::new();
    for role in array(&catalog()["sensorRoles"]) {
        issues.extend(command_issues(p, role));
        let prefix = text(&role["prefix"]);
        let role_id = text(&role["id"]);
        if p[text(&role["capability"])] != "present" {
            continue;
        }
        let mut add = |id: &str, level: &str, message: &str, key: &str| {
            issues.push(issue(
                &format!("sensor-{id}"),
                level,
                "传感器配置",
                message,
                "hw-drivers",
                key,
            ))
        };
        let fixed = builtin_interface(prefix, text(&p[format!("{prefix}Model")]));
        let transport = text(&p[format!("{prefix}Interface")]);
        if !fixed.is_empty() && transport != fixed && !(fixed == "rs485" && transport == "uart") {
            add(
                &format!("{prefix}model-interface"),
                if !known(&p[format!("{prefix}Interface")]) {
                    "pending"
                } else {
                    "error"
                },
                "型号的固定接口与所选接口不一致",
                &format!("{prefix}Model"),
            );
        }
        for field in array(&catalog()["sensorParams"]).iter().filter(|f| {
            f["sensorRole"] == role["id"]
                && (f["required"] == true
                    || f["sensorRequired"] == true && sensor_field_visible(f, p))
        }) {
            let key = text(&field["key"]);
            if p[key].is_null()
                || p[key] == "unselected"
                || p[key].as_str().is_some_and(|s| s.trim().is_empty())
            {
                add(key, "pending", "补充当前传感器方案所需的配置", key);
            }
        }
        if role_id == "output" && p[format!("{prefix}AngleDomain")] == "electrical" {
            add(
                "output-domain",
                "error",
                "输出轴编码器需要机械角度, 不能直接使用电角度",
                &format!("{prefix}AngleDomain"),
            );
        }
        if p[format!("{prefix}Type")] == "hall" && p[format!("{prefix}HallMode")] == "linear" {
            let sin = text(&p[format!("{prefix}SinResource")]).trim();
            let cos = text(&p[format!("{prefix}CosResource")]).trim();
            if !sin.is_empty() && !cos.is_empty() && sin.eq_ignore_ascii_case(cos) {
                add(
                    &format!("{prefix}channels"),
                    "error",
                    "sin / cos 不能使用同一采样通道",
                    &format!("{prefix}CosResource"),
                );
            }
            if p[format!("{prefix}AmplitudeMin")]
                .as_f64()
                .zip(p[format!("{prefix}AmplitudeMax")].as_f64())
                .is_some_and(|(min, max)| min >= max)
            {
                add(
                    &format!("{prefix}amplitude"),
                    "error",
                    "霍尔幅值上限必须大于下限",
                    &format!("{prefix}AmplitudeMax"),
                );
            }
        }
        if role_id != "torque"
            && p[format!("{prefix}Timing")] == "periodic"
            && p[format!("{prefix}RateHz")]
                .as_f64()
                .zip(p[format!("{prefix}TimeoutUs")].as_f64())
                .is_some_and(|(hz, timeout)| hz > 0.0 && timeout > 0.0 && timeout < 1e6 / hz)
        {
            add(
                &format!("{prefix}freshness"),
                "error",
                "传感器有效期不足以覆盖一次采样",
                &format!("{prefix}TimeoutUs"),
            );
        }
        if role_id == "gate" && p["gateDriverModel"] == "discrete" {
            continue;
        }
        let key = format!("{prefix}Resource");
        let reference = text(&p[&key]);
        if reference.is_empty() {
            continue;
        }
        let bound = resources.iter().find(|r| r["id"] == reference);
        let interface = if fixed.is_empty() { transport } else { &fixed };
        let mut add = |suffix: &str, message: &str| {
            issues.push(issue(
                &format!("hardware-{role_id}-{suffix}"),
                "error",
                "传感器外设绑定",
                message,
                "hw-drivers",
                &key,
            ))
        };
        if let Some(resource) = bound {
            if !resources::compatible(resource, interface) {
                add("interface", "传感器协议与绑定外设, 电气接口类型不一致");
            } else {
                let rate = resource["settings"]
                    .get("bitrate")
                    .filter(|v| !v.is_null())
                    .unwrap_or(&resource["settings"]["clockHz"]);
                let sensor_rate = &p[format!("{prefix}Bitrate")];
                if !rate.is_null() && !sensor_rate.is_null() && rate != sensor_rate {
                    add("bitrate", "传感器与 PCBA 接口速率不一致");
                }
            }
            if !(shared && role_id == "output")
                && known(&resource["instance"])
                && resource["instance"] != "none"
            {
                users.push((
                    prefix.into(),
                    format!("{prefix}Resource"),
                    resource,
                    String::new(),
                ));
            }
        } else {
            add("resource", "所引用的 PCBA 接口不存在");
        }
    }
    if p["gateDriverCapability"] == "present" && !text(&p["gateDriverEnablePin"]).is_empty() {
        let pin = &p["gateDriverEnablePin"];
        let gpio = routes(project)
            .iter()
            .filter(|route| route["kind"] == "gpio")
            .flat_map(|route| {
                route["pins"]
                    .as_object()
                    .into_iter()
                    .flat_map(|pins| pins.values())
            })
            .flat_map(array)
            .collect::<Vec<_>>();
        let mut add = |id: &str, level: &str, message: &str| {
            issues.push(issue(
                &format!("hardware-gate-enable-{id}"),
                level,
                "门极使能引脚",
                message,
                "hw-drivers",
                "gateDriverEnablePin",
            ))
        };
        if gpio.is_empty() {
            add("pin-map", "pending", "当前 MCU 尚无可用的 GPIO 引脚表");
        } else if !gpio.contains(&pin) {
            add("pin", "error", "门极使能引脚不属于当前 MCU 维护的 GPIO");
        }
        if resources.iter().any(|r| {
            r["pins"]
                .as_object()
                .is_some_and(|pins| pins.values().any(|v| v == pin))
                && !(r["kind"] == "gpio"
                    && r["settings"]["direction"] == "output"
                    && r["pins"]["IO"] == *pin)
        }) {
            add(
                "pin-conflict",
                "error",
                "使能信号引脚已被其他外设占用, 需要 GPIO 输出",
            );
        }
    }
    for driver in array(&p["customDrivers"]) {
        if driver["enabled"] != true {
            continue;
        }
        let id = text(&driver["id"]);
        let mut add = |suffix: &str, level: &str, message: &str| {
            let mut value = issue(
                &format!("custom-driver-{id}-{suffix}"),
                level,
                "其他驱动配置",
                message,
                "hw-drivers",
                "customDrivers",
            );
            value["itemId"] = id.into();
            issues.push(value);
        };
        let interface = text(&driver["interface"]);
        if text(&driver["model"]).trim().is_empty() {
            add("model", "pending", "请填写器件型号");
        }
        if interface == "unselected" {
            add("interface", "pending", "通信方式待确定");
        }
        let candidates = resources
            .iter()
            .filter(|r| {
                known(&r["instance"])
                    && (interface == "custom" || resources::compatible(r, interface))
            })
            .collect::<Vec<_>>();
        let explicit = candidates
            .iter()
            .find(|r| r["id"] == driver["resource"])
            .copied();
        let available = candidates
            .iter()
            .filter(|r| {
                !users.iter().any(|(_, _, used, _)| {
                    used["kind"] == r["kind"] && used["instance"] == r["instance"]
                })
            })
            .copied()
            .collect::<Vec<_>>();
        if explicit.is_none() && available.len() != 1 {
            add(
                "resource",
                "pending",
                "需要配置或明确选择独立且兼容的外设接口",
            );
        }
        if matches!(
            interface,
            "uart" | "rs485" | "can" | "spi" | "i2c" | "ssi" | "biss"
        ) {
            if driver["bitrate"].is_null() {
                add("bitrate", "pending", "外设速率待配置");
            } else if driver["bitrate"].as_f64().is_some_and(|v| v <= 0.0) {
                add("bitrate", "error", "外设速率必须为正数");
            }
        }
        add(
            "adapter",
            "pending",
            "自定义通信协议, 解析和固件调用尚未接入",
        );
        if let Some(resource) = resources.iter().find(|r| {
            r["id"] == driver["resource"] && known(&r["instance"]) && r["instance"] != "none"
        }) {
            users.push((
                format!("custom-driver-{id}"),
                "customDrivers".into(),
                resource,
                id.into(),
            ));
        }
    }
    for (owner, key, resource, custom_id) in &users {
        if users.iter().any(|(other, _, peer, _)| {
            other != owner
                && peer["kind"] == resource["kind"]
                && peer["instance"] == resource["instance"]
        }) {
            let mut value = issue(
                &format!("hardware-{owner}-resource-choice"),
                "error",
                "外设重复占用",
                "多个驱动占用同一物理外设实例, 请选择独立接口",
                "hw-drivers",
                key,
            );
            value["code"] = "driver-resource-conflict".into();
            if !custom_id.is_empty() {
                value["itemId"] = custom_id.clone().into();
            }
            issues.push(value);
        }
    }
    issues
}
