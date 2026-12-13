use super::*;
use std::collections::HashSet;

pub(super) fn exact(value: &Value, allowed: &[&str], location: &str) -> Result<(), String> {
    let map = value
        .as_object()
        .ok_or_else(|| format!("{location} 必须是对象"))?;
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{location} 含未知字段: {key}"));
        }
    }
    Ok(())
}
fn identifier(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| !s.is_empty() && s.len() <= 512 && !s.contains('\0'))
}
pub(super) fn unique_rows(value: &Value, maximum: usize, label: &str) -> Result<(), String> {
    let rows = value
        .as_array()
        .filter(|r| r.len() <= maximum)
        .ok_or_else(|| format!("{label} 列表无效或超过 {maximum} 项"))?;
    let mut ids = HashSet::new();
    for row in rows {
        if !row.is_object() || !identifier(&row["id"]) || !ids.insert(text(&row["id"])) {
            return Err(format!("{label} 格式或标识无效"));
        }
    }
    Ok(())
}
pub(super) fn parameter(value: &Value, field: &Value, location: &str) -> Result<(), String> {
    let kind = text(&field["type"]);
    if kind == "comms-binding" {
        if !value.as_str().is_some_and(|s| {
            s.is_empty()
                || s.len() <= 100
                    && s.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }) {
            return Err(format!("{location} 必须是有效的总线 ID 或空字符串"));
        }
        return Ok(());
    }
    if value.is_null() && kind != "comms-buses" {
        return Ok(());
    }
    let valid = match kind {
        "number" => value.as_f64().is_some_and(f64::is_finite),
        "integer" => value
            .as_f64()
            .is_some_and(|v| v.is_finite() && v.fract() == 0.0 && v.abs() <= 9007199254740991.0),
        "boolean" => value.is_boolean(),
        "signal-reference" | "text" | "string" => value.is_string(),
        "select" => array(&field["options"])
            .iter()
            .any(|option| option["value"] == *value),
        "multiselect" => value.as_array().is_some_and(|rows| {
            rows.iter().enumerate().all(|(i, item)| {
                !rows[..i].contains(item)
                    && array(&field["options"])
                        .iter()
                        .any(|option| option["value"] == *item)
            })
        }),
        "algorithm-children" => {
            check_children(value, location.split('.').next().unwrap_or(""))?;
            true
        }
        "core-config" => value.is_object(),
        "speed-feedback" => {
            crate::speed_feedback::validate_shape(value)?;
            true
        }
        "comms-buses" => {
            check_buses(value)?;
            true
        }
        "algorithm-paths" => {
            check_paths(value)?;
            true
        }
        "resource-list" | "trip-list" | "command-list" | "custom-driver-list" => {
            unique_rows(
                value,
                if kind == "resource-list" { 128 } else { 32 },
                location,
            )?;
            true
        }
        _ => return Err(format!("不支持的参数类型: {kind}")),
    };
    if valid {
        Ok(())
    } else {
        Err(format!("{location} 的 {kind} 参数类型或选项无效"))
    }
}
fn check_children(value: &Value, module: &str) -> Result<(), String> {
    unique_rows(value, 32, "算法子模块")?;
    let mut types = HashSet::new();
    for child in array(value) {
        let kind = array(&metadata()["childTypes"][module])
            .iter()
            .find(|kind| kind["id"] == child["type"])
            .ok_or("算法子模块类型无效")?;
        if !child["name"].is_string()
            || !child["compiled"].is_boolean()
            || !child["enabled"].is_boolean()
            || kind["repeatable"] != true && !types.insert(text(&child["type"]))
        {
            return Err("算法子模块格式无效".into());
        }
        if kind["fixedFunction"] == true && child["id"] != kind["id"] {
            return Err("固定功能标识不能修改".into());
        }
        let fields = array(&kind["fields"]);
        let params = child["parameters"]
            .as_object()
            .ok_or("子模块参数与类型不匹配")?;
        if params.len() != fields.len()
            || params
                .keys()
                .any(|key| !fields.iter().any(|field| field[0] == key.as_str()))
        {
            return Err("子模块参数与类型不匹配".into());
        }
        for field in fields {
            let value = &params[text(&field[0])];
            let valid = match text(&field[3]["type"]) {
                "boolean" => value.is_boolean(),
                "select" => array(&field[3]["choices"])
                    .iter()
                    .any(|choice| choice[0] == *value),
                _ => value.is_null() || value.as_f64().is_some_and(f64::is_finite),
            };
            if !valid {
                return Err("子模块参数类型无效".into());
            }
        }
        if let Some(names) = child.get("outputNames") {
            let ports: &[&str] = match text(&child["type"]) {
                "pll" => &["angle", "speed"],
                "low_pass" | "notch" => &["output"],
                _ => &[],
            };
            for (key, value) in names.as_object().ok_or("算法输出名称格式无效")? {
                if !ports.contains(&key.as_str())
                    || !value
                        .as_str()
                        .is_some_and(|s| s.encode_utf16().count() <= 120)
                {
                    return Err("算法输出名称格式无效".into());
                }
            }
        }
        if let Some(routing) = child.get("routing").filter(|v| !v.is_null()) {
            let defaults = &metadata()["childDesigns"][text(&child["type"])]["defaults"];
            for (key, value) in routing.as_object().ok_or("子模块连接字段无效")? {
                if defaults.get(key).is_none() || !value.is_string() {
                    return Err("子模块连接字段无效".into());
                }
                let reference = text(value);
                let valid = if key == "method" {
                    matches!(reference, "weighted" | "fallback")
                } else if matches!(key.as_str(), "angleOutput" | "speedOutput" | "output") {
                    reference == "none" || algorithms::field_ref(reference).is_some()
                } else if reference
                    .strip_prefix("instance:")
                    .and_then(|s| s.rsplit_once(':'))
                    .is_some_and(|(id, port)| {
                        !id.is_empty() && matches!(port, "angle" | "speed" | "output")
                    })
                {
                    true
                } else if matches!(text(&child["type"]), "pll" | "low_pass" | "notch") {
                    reference.is_empty()
                        || array(&metadata()["signals"])
                            .iter()
                            .any(|s| s["id"] == reference)
                } else {
                    let spec = &metadata()["childDesigns"][text(&child["type"])];
                    array(&metadata()["signals"]).iter().any(|s| {
                        s["id"] == reference
                            && s["child"] != child["type"]
                            && (array(&spec["quantities"]).contains(&s["quantity"])
                                || spec["quantity"] == s["quantity"])
                            && (spec.get("sourceIds").is_none()
                                || array(&spec["sourceIds"]).contains(&s["id"]))
                    })
                };
                if !valid {
                    return Err("子模块信号类型不匹配".into());
                }
            }
        }
    }
    Ok(())
}
fn check_buses(value: &Value) -> Result<(), String> {
    unique_rows(value, 16, "通信总线")?;
    for bus in array(value) {
        contracts::required(
            bus,
            &["id", "name", "transport", "protocol", "timeoutMs"],
            "通信总线",
        )?;
        let id = text(&bus["id"]);
        if id.len() > 100
            || !id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || !bus["name"].as_str().is_some_and(|s| {
                s.encode_utf16().count() <= 100 && !s.chars().any(|c| c <= '\u{1f}')
            })
        {
            return Err("通信总线标识或名称无效".into());
        }
        contracts::choice(
            &bus["transport"],
            &[
                "unselected",
                "can",
                "canfd",
                "uart",
                "ethercat",
                "ethernet",
                "shared_memory",
            ],
            "通信总线类型",
        )?;
        contracts::choice(
            &bus["protocol"],
            &["raw", "canopen", "ethercat", "shared_memory", "neo_shared_memory"],
            "通信总线协议",
        )?;
        if !bus["timeoutMs"].is_null() && bus["timeoutMs"].as_f64().is_none() {
            return Err("通信命令超时必须是有限数字或 null".into());
        }
    }
    Ok(())
}
fn check_paths(value: &Value) -> Result<(), String> {
    unique_rows(value, 32, "算法保护路径")?;
    for path in array(value) {
        contracts::required(
            path,
            &[
                "id",
                "name",
                "field",
                "operator",
                "threshold",
                "comparisonSource",
                "comparisonField",
                "action",
                "triggerDurationMs",
                "recoveryDurationMs",
                "compiled",
                "enabled",
            ],
            "算法保护路径",
        )?;
        contracts::strings(path, &["name", "field", "comparisonField"], "算法保护路径")?;
        contracts::choice(
            &path["action"],
            &["disable_output", "report", "asc"],
            "保护动作",
        )?;
        contracts::choice(
            &path["operator"],
            &["gt", "lt", "abs_gt", "eq", "ne", "invalid"],
            "保护比较条件",
        )?;
        contracts::choice(
            &path["comparisonSource"],
            &["constant", "field"],
            "保护比较值来源",
        )?;
        if !path["compiled"].is_boolean()
            || !path["enabled"].is_boolean()
            || !path["threshold"].is_null() && path["threshold"].as_f64().is_none()
            || ["triggerDurationMs", "recoveryDurationMs"]
                .iter()
                .any(|key| !path[*key].as_f64().is_some_and(|v| v >= 0.0))
        {
            return Err("保护路径时长, 阈值或开关无效".into());
        }
    }
    Ok(())
}
pub(super) fn check(project: &Value) -> Result<(), String> {
    exact(
        project,
        &[
            "schemaVersion",
            "firmwarePolicy",
            "id",
            "name",
            "revision",
            "updatedAt",
            "target",
            "instances",
            "provenance",
            "compatibility",
            "performance",
            "build",
            "design",
            "commissioning",
            "catalog",
            "layerVersions",
            "operation",
            "memory",
            "execution",
        ],
        "项目",
    )?;
    if project["schemaVersion"] != 2 {
        return Err("不支持的配置格式版本, 当前支持 schemaVersion 2".into());
    }
    if !project["id"]
        .as_str()
        .is_some_and(|id| !id.trim().is_empty())
    {
        return Err(crate::terminal::tr("Project ID must not be empty.", "项目 id 必须是非空文本").into());
    }
    if !project["name"]
        .as_str()
        .is_some_and(|s| s.chars().count() <= 300)
    {
        return Err(crate::terminal::tr("Project name must contain at most 300 characters.", "项目名称必须是 300 字以内的文本").into());
    }
    if !project["revision"]
        .as_u64()
        .is_some_and(|v| v <= 9007199254740991)
    {
        return Err(crate::terminal::tr("Project revision must be a nonnegative integer.", "项目 revision 必须是非负安全整数").into());
    }
    if !project["updatedAt"]
        .as_str()
        .is_some_and(|s| chrono::DateTime::parse_from_rfc3339(s).is_ok())
    {
        return Err(crate::terminal::tr("Project updatedAt must be a valid RFC 3339 timestamp.", "项目 updatedAt 必须是有效日期文本").into());
    }
    exact(&project["target"], &["vendor", "mcu", "board"], "target")?;
    for field in array(&metadata()["targetFields"]) {
        let key = text(&field["key"]);
        let value = project["target"]
            .get(key)
            .ok_or_else(|| format!("target 缺少字段: {key}"))?;
        parameter(value, field, &format!("target.{key}"))?;
    }
    let modules = array(&catalog()["modules"]);
    exact(
        &project["instances"],
        &modules.iter().map(|m| text(&m["id"])).collect::<Vec<_>>(),
        "instances(模块列表)",
    )?;
    for module in modules {
        let id = text(&module["id"]);
        let instance = project["instances"]
            .get(id)
            .ok_or_else(|| format!("模块列表缺少必需结构: {id}"))?;
        exact(
            instance,
            &["enabled", "runtimeEnabled", "parameters"],
            &format!("模块 {id}"),
        )?;
        if !instance["enabled"].is_boolean() || !instance["runtimeEnabled"].is_boolean() {
            return Err(format!("模块 {id} 的启用开关必须是布尔值"));
        }
        let fields = array(&module["params"]);

        let legacy: &[&str] = match id {
            "app-scheduler" => &[
                "controlIrqBudgetUs",
                "controlIrqIntervalLimitUs",
                "controlIrqBudgetPercent",
                "controlIrqIntervalLimitPercent",
            ],
            "app-fault" => &["controlIrqBudgetUs", "controlIrqIntervalLimitUs"],
            "app-communication" => &["timeoutMs"],
            "hw-drivers" => &["motorEncoderCapability"],
            _ => &[],
        };
        let mut allowed: Vec<_> = fields.iter().map(|p| text(&p["key"])).collect();
        allowed.extend(legacy);
        exact(
            &instance["parameters"],
            &allowed,
            &format!("{id}.parameters"),
        )?;
        for key in legacy {
            if let Some(value) = instance["parameters"].get(key) {
                let field = if *key == "motorEncoderCapability" {
                    json!({"type":"select","options":[{"value":"unconfirmed"},{"value":"present"},{"value":"absent"}]})
                } else {
                    json!({"type":"number"})
                };
                parameter(value, &field, &format!("{id}.{key}"))?;
            }
        }
        for field in fields {
            let key = text(&field["key"]);
            if let Some(value) = instance["parameters"].get(key) {
                parameter(value, field, &format!("{id}.{key}"))?;
            }
        }
    }
    let provenance = project["provenance"]
        .as_object()
        .ok_or("provenance 必须是对象")?;
    for (path, source) in provenance {
        let parts = path.split('.').collect::<Vec<_>>();
        if parts.len() != 2
            || !modules.iter().any(|m| {
                m["id"] == parts[0]
                    && (array(&m["params"]).iter().any(|p| p["key"] == parts[1])
                        || matches!(
                            (parts[0], parts[1]),
                            ("app-communication", "timeoutMs")
                                | (
                                    "app-scheduler",
                                    "controlIrqBudgetUs" | "controlIrqIntervalLimitUs"
                                )
                                | ("hw-drivers", "motorEncoderCapability")
                        ))
            })
        {
            return Err(format!("provenance 含未知参数路径: {path}"));
        }
        if source != "user" && source != "example" {
            return Err(format!("provenance 的来源无效: {path}"));
        }
    }
    exact(
        &project["build"],
        &[
            "compiler",
            "version",
            "toolchainId",
            "environment",
            "optimization",
            "lto",
            "encryptFirmware",
            "moduleOptimizations",
            "layerPackages",
            "bootloader",
            "deployment",
            "profiles",
            "activeProfile",
            "firmwareTarget",
        ],
        "build",
    )?;
    for (key, allowed) in [
        (
            "compiler",
            &["unselected", "gcc", "clang", "armclang", "vendor"][..],
        ),
        (
            "optimization",
            &["unselected", "O0", "Og", "O1", "O2", "O3", "Os", "Oz"][..],
        ),
    ] {
        if !allowed.contains(&text(&project["build"][key])) {
            return Err(format!("build.{key} 不是允许的选项"));
        }
    }
    if !project["build"]["version"].is_string() || !project["build"]["lto"].is_boolean() {
        return Err("build 版本或链接优化参数无效".into());
    }
    if project["build"]
        .get("firmwareTarget")
        .is_some_and(|v| !matches!(v.as_str(), Some("" | "neo75h-kw-v1" | "foc-v1")))
    {
        return Err("未知的固件装配目标".into());
    }
    for optional in ["catalog", "design", "commissioning"] {
        if !project[optional].is_object() {
            return Err(format!("{optional} 必须是对象"));
        }
    }
    contracts::check_shape(project)?;
    crate::deployment::validate_shape(project)?;
    crate::bootloader::resolve(project)?;
    crate::firmware_policy::resolve(project)?;
    deployment::check_shape(project)?;
    hardware::check_shape(project)?;
    host::check(project)?;
    Ok(())
}
