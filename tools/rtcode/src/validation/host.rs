use super::contracts::{choice, integer, required, strings};
use super::*;
const OPTIMIZATIONS: &[&str] = &["O0", "Og", "O1", "O2", "O3", "Os", "Oz"];
fn length(value: &Value, max: usize, nonempty: bool) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.encode_utf16().count() <= max && (!nonempty || !s.trim().is_empty()))
}
pub(super) fn build(value: &Value) -> Result<(), String> {
    super::shape::exact(
        value,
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
    choice(
        &value["compiler"],
        &["unselected", "gcc", "clang", "armclang", "vendor"],
        "build.compiler",
    )?;
    choice(
        &value["optimization"],
        &["unselected", "O0", "Og", "O1", "O2", "O3", "Os", "Oz"],
        "build.optimization",
    )?;
    strings(value, &["version"], "build")?;
    if !value["lto"].is_boolean()
        || value
            .get("encryptFirmware")
            .is_some_and(|v| !v.is_boolean())
        || value
            .get("toolchainId")
            .is_some_and(|v| !length(v, 100, false))
    {
        return Err("构建开关或工具链标识无效".into());
    }
    if let Some(environment) = value.get("environment") {
        choice(environment, &["local", "server"], "构建环境")?;
    }
    if let Some(target) = value.get("firmwareTarget") {
        choice(target, &["", "neo75h-kw-v1", "foc-v1"], "固件装配目标")?;
    }
    if let Some(bootloader) = value.get("bootloader") {
        serde_json::from_value::<abd_core::bootloader::BootSettings>(bootloader.clone())
            .map_err(|e| format!("Bootloader 配置无效: {e}"))?;
    }
    if let Some(map) = value.get("layerPackages") {
        super::shape::exact(map, &["hw", "algo", "app"], "分层编译包")?;
        for package in map.as_object().unwrap().values() {
            super::shape::exact(package, &["path", "manifestSha256", "version"], "层包版本")?;
            if !length(&package["path"], 32768, true)
                || !length(&package["version"], 256, true)
                || package["manifestSha256"]
                    .as_str()
                    .is_none_or(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err("分层编译包路径或版本摘要无效".into());
            }
        }
    }
    if let Some(map) = value.get("moduleOptimizations") {
        let modules = array(&catalog()["modules"])
            .iter()
            .map(|m| text(&m["id"]))
            .collect::<Vec<_>>();
        super::shape::exact(map, &modules, "模块优化配置")?;
        for value in map.as_object().unwrap().values() {
            choice(value, OPTIMIZATIONS, "模块优化等级")?;
        }
    }
    Ok(())
}
pub(super) fn bench(value: &Value) -> Result<(), String> {
    super::shape::exact(
        value,
        &[
            "modelId",
            "transport",
            "adapter",
            "address",
            "nodeId",
            "periodMs",
            "serial",
        ],
        "台架",
    )?;
    strings(value, &["adapter", "address"], "台架")?;
    choice(
        &value["transport"],
        &["unselected", "ethernet", "ethercat", "rs485"],
        "台架接口",
    )?;
    if !integer(&value["nodeId"], true)
        || value.get("nodeId").is_none()
        || value.get("periodMs").is_none()
        || !value["periodMs"].is_null() && value["periodMs"].as_f64().is_none()
    {
        return Err("台架节点或采样间隔无效".into());
    }
    if let Some(model) = value.get("modelId") {
        choice(model, &["", "dyn200-reluctance"], "台架型号")?;
    }
    if let Some(serial) = value.get("serial") {
        required(
            serial,
            &[
                "port",
                "protocol",
                "baudRate",
                "stopBits",
                "timeoutMs",
                "torqueDecimals",
                "speedDecimals",
            ],
            "DYN200 串口参数",
        )?;
        if !length(&serial["port"], 63, false)
            || text(&serial["port"]).chars().any(|c| c <= '\u{1f}')
        {
            return Err("串口名无效".into());
        }
        choice(
            &serial["protocol"],
            &["modbus", "active6", "active8"],
            "DYN200 通信模式",
        )?;
        for (key, min, max) in [
            ("baudRate", 1200., 4_000_000.),
            ("stopBits", 1., 2.),
            ("timeoutMs", 20., 5000.),
            ("torqueDecimals", 0., 6.),
            ("speedDecimals", 0., 6.),
        ] {
            if !serial[key]
                .as_f64()
                .is_some_and(|n| n.fract() == 0.0 && (min..=max).contains(&n))
            {
                return Err(format!("DYN200 {key} 必须为 {min}–{max} 的整数"));
            }
        }
    }
    Ok(())
}
fn operation(value: &Value) -> Result<(), String> {
    let required_keys = [
        "transport",
        "adapter",
        "address",
        "nodeId",
        "periodMs",
        "mode",
        "positionRad",
        "speedRadS",
        "torqueNm",
        "kp",
        "kd",
    ];
    let mut keys = required_keys.to_vec();
    keys.extend([
        "enableRequest",
        "bench",
        "scopes",
        "pid",
        "currentA",
        "speedKHz",
    ]);
    super::shape::exact(value, &keys, "operation")?;
    if required_keys.iter().any(|key| value.get(*key).is_none()) {
        return Err("operation 缺少必要字段".into());
    }
    choice(
        &value["transport"],
        &["unselected", "canfd", "ethercat", "ethernet", "jlink"],
        "operation.transport",
    )?;
    choice(
        &value["mode"],
        &[
            "disabled", "pp", "pv", "pt", "hm", "csp", "csv", "cst", "pd", "if", "vf", "asc",
        ],
        "operation.mode",
    )?;
    strings(value, &["adapter", "address"], "operation")?;
    if !integer(&value["nodeId"], true) {
        return Err("operation.nodeId 必须为安全整数或 null".into());
    }
    for key in [
        "periodMs",
        "speedKHz",
        "positionRad",
        "speedRadS",
        "currentA",
        "torqueNm",
        "kp",
        "kd",
    ] {
        if value
            .get(key)
            .is_some_and(|v| !v.is_null() && v.as_f64().is_none())
        {
            return Err(format!("operation.{key} 必须为有限数字或 null"));
        }
    }
    if let Some(request) = value.get("enableRequest") {
        choice(request, &["enabled", "disabled"], "使能请求")?;
    }
    if let Some(connection) = value.get("bench") {
        bench(connection)?;
    }
    if let Some(pid) = value.get("pid") {
        super::shape::exact(pid, &["position", "speed", "torque"], "PID 环路")?;
        for gains in pid.as_object().unwrap().values() {
            super::shape::exact(gains, &["kp", "ki", "kd"], "PID 参数")?;
            if gains
                .as_object()
                .unwrap()
                .values()
                .any(|v| !v.is_null() && !v.as_f64().is_some_and(|n| (0.0..=1000.0).contains(&n)))
            {
                return Err("PID 增益必须是 0–1000 的有限数字或留空".into());
            }
        }
    }
    if let Some(scopes) = value.get("scopes") {
        super::shape::unique_rows(scopes, 16, "示波器")?;
        for scope in array(scopes) {
            required(scope, &["id", "name", "variables"], "示波器")?;
            let id = text(&scope["id"]);
            if id.len() > 80
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                || !length(&scope["name"], 80, true)
            {
                return Err("示波器标识或名称无效".into());
            }
            let variables = scope["variables"]
                .as_array()
                .filter(|v| v.len() <= 7)
                .ok_or("示波器变量无效")?;
            for (index, v) in variables.iter().enumerate() {
                if variables[..index].contains(v)
                    || !matches!(
                        text(v),
                        "joint.positionRad"
                            | "joint.speedRadS"
                            | "joint.currentA"
                            | "joint.electromagneticTorqueNm"
                            | "joint.loadTorqueNm"
                            | "bench.speedRadS"
                            | "bench.torqueNm"
                    )
                {
                    return Err("示波器变量无效或重复".into());
                }
            }
        }
    }
    Ok(())
}
fn compatibility(value: &Value) -> Result<(), String> {
    super::shape::exact(value, &["focSafety", "driverClockPolicy", "temperatureFilterPolicy"], "compatibility")?;
    if value.get("temperatureFilterPolicy").is_some_and(|policy| policy != "configurable-v1") {
        return Err("compatibility.temperatureFilterPolicy 无效".into());
    }
    if value
        .get("driverClockPolicy")
        .is_some_and(|policy| policy != "driver-profile-v1")
    {
        return Err("compatibility.driverClockPolicy 无效".into());
    }
    if let Some(rows) = value.get("focSafety") {
        let rows = rows.as_array().ok_or("兼容保护记录必须是数组")?;
        for row in rows {
            super::shape::exact(
                row,
                &[
                    "instance",
                    "provenance",
                    "optimization",
                    "core",
                    "conflicts",
                ],
                "兼容保护记录",
            )?;
            if let Some(instance) = row.get("instance") {
                super::shape::exact(
                    instance,
                    &["enabled", "runtimeEnabled", "parameters"],
                    "旧保护模块",
                )?;
                if !instance["enabled"].is_boolean()
                    || instance
                        .get("runtimeEnabled")
                        .is_some_and(|v| !v.is_boolean())
                {
                    return Err("旧保护开关无效".into());
                }
                super::shape::exact(
                    &instance["parameters"],
                    &["referenceTimeoutMs", "maxCurrentA"],
                    "旧保护参数",
                )?;
                if instance["parameters"]
                    .as_object()
                    .unwrap()
                    .values()
                    .any(|v| !v.is_null() && v.as_f64().is_none())
                {
                    return Err("旧保护数值参数无效".into());
                }
            }
            super::shape::exact(
                &row["provenance"],
                &["referenceTimeoutMs", "maxCurrentA"],
                "旧保护来源",
            )?;
            if row["provenance"]
                .as_object()
                .unwrap()
                .values()
                .any(|v| v != "user" && v != "example")
            {
                return Err("旧保护参数来源无效".into());
            }
            if let Some(optimization) = row.get("optimization") {
                choice(optimization, OPTIMIZATIONS, "旧优化等级")?;
            }
            if row.get("core").is_some_and(|v| !v.is_string()) {
                return Err("旧内核标识无效".into());
            }
            let conflicts = row["conflicts"]
                .as_array()
                .ok_or("旧保护冲突必须是数组")?;
            for (index, c) in conflicts.iter().enumerate() {
                if conflicts[..index].contains(c)
                    || !matches!(
                        text(c),
                        "enabled"
                            | "runtimeEnabled"
                            | "optimization"
                            | "core"
                            | "parameters.referenceTimeoutMs"
                            | "parameters.maxCurrentA"
                            | "provenance.referenceTimeoutMs"
                            | "provenance.maxCurrentA"
                    )
                {
                    return Err("旧保护冲突名称无效或重复".into());
                }
            }
        }
    }
    Ok(())
}
fn performance(value: &Value) -> Result<(), String> {
    fn visit(v: &Value, depth: usize, count: &mut usize) -> Result<(), String> {
        *count += 1;
        if *count > 300_000
            || depth > 24
            || v.as_str()
                .is_some_and(|s| s.encode_utf16().count() > 16_000)
        {
            return Err("测试记录结构过大或嵌套过深".into());
        }
        if let Some(map) = v.as_object() {
            for (k, v) in map {
                if matches!(k.as_str(), "__proto__" | "prototype" | "constructor") {
                    return Err("测试记录含不允许的字段".into());
                }
                visit(v, depth + 1, count)?;
            }
        }
        if let Some(rows) = v.as_array() {
            for row in rows {
                visit(row, depth + 1, count)?;
            }
        }
        Ok(())
    }
    visit(value, 0, &mut 0)?;
    if value.to_string().encode_utf16().count() > 8_000_000 {
        return Err("测试记录超过保存容量".into());
    }
    required(value, &["records"], "performance")?;
    super::shape::unique_rows(&value["records"], 100, "测试记录")?;
    let mut total = 0;
    for record in array(&value["records"]) {
        required(
            record,
            &[
                "id",
                "name",
                "assemblyId",
                "kind",
                "measuredAt",
                "measurementSide",
                "currentBasis",
                "firmwareId",
                "conditions",
                "samples",
                "snapshot",
            ],
            "测试记录",
        )?;
        for key in ["id", "name", "assemblyId"] {
            if !length(&record[key], 300, true) {
                return Err("测试记录名称或标识无效".into());
            }
        }
        if !length(&record["firmwareId"], 300, false) || !length(&record["measuredAt"], 50, true) {
            return Err("测试日期或固件标识无效".into());
        }
        let date = text(&record["measuredAt"]);
        let day = date.get(..10).ok_or("测量日期无效")?;
        chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| "测量日期不存在")?;
        if date.len() > 10 {
            chrono::DateTime::parse_from_rfc3339(date)
                .map_err(|_| "测量时间必须为有效 ISO 日期时间")?;
        }
        choice(&record["kind"], &["kt", "tn_curve"], "测试类型")?;
        choice(&record["measurementSide"], &["output", "motor"], "测量侧")?;
        choice(&record["currentBasis"], &["iq", "phase_rms"], "电流口径")?;
        let c = &record["conditions"];
        required(
            c,
            &[
                "busVoltageV",
                "ambientTemperatureC",
                "windingTemperatureC",
                "durationS",
                "notes",
            ],
            "测试条件",
        )?;
        for key in [
            "busVoltageV",
            "ambientTemperatureC",
            "windingTemperatureC",
            "durationS",
        ] {
            if !c[key].is_null() {
                let n = c[key].as_f64().ok_or("测试条件必须为有限数字或 null")?;
                if matches!(key, "busVoltageV" | "durationS") && n <= 0.0
                    || matches!(key, "ambientTemperatureC" | "windingTemperatureC") && n < -273.15
                {
                    return Err("测试条件超出允许范围".into());
                }
            }
        }
        if !length(&c["notes"], 3000, false) {
            return Err("测试备注过长".into());
        }
        let samples = record["samples"]
            .as_array()
            .filter(|r| !r.is_empty() && r.len() <= 2000)
            .ok_or("测试样本必须为 1 至 2000 个点")?;
        total += samples.len();
        let axis = if record["kind"] == "kt" {
            "currentA"
        } else {
            "speedRpm"
        };
        for sample in samples {
            required(sample, &[axis, "torqueNm", "series"], "测试样本")?;
            if sample[axis].as_f64().is_none()
                || sample["torqueNm"].as_f64().is_none()
                || !length(&sample["series"], 80, false)
                || text(&sample["series"]).contains(['\r', '\n', '\0'])
                || axis == "currentA"
                    && record["currentBasis"] == "phase_rms"
                    && sample[axis].as_f64().unwrap() < 0.0
            {
                return Err("测试样本数值或分组格式无效".into());
            }
        }
        let snapshot = &record["snapshot"];
        required(
            snapshot,
            &[
                "assembly",
                "actuator",
                "driver",
                "layers",
                "build",
                "target",
                "projectId",
                "projectRevision",
            ],
            "测试快照",
        )?;
        if snapshot["assembly"]["id"] != record["assemblyId"]
            || snapshot["assembly"]["actuatorId"] != snapshot["actuator"]["id"]
            || snapshot["assembly"]["driverId"] != snapshot["driver"]["id"]
            || !length(&snapshot["projectId"], 300, true)
            || !snapshot["projectRevision"]
                .as_u64()
                .is_some_and(|n| n > 0 && n <= 9_007_199_254_740_991)
        {
            return Err("测试快照组件引用或项目标识无效".into());
        }
        build(&snapshot["build"])?;
        required(&snapshot["target"], &["vendor", "mcu", "board"], "快照目标")?;
        for field in array(&metadata()["targetFields"]) {
            super::shape::parameter(&snapshot["target"][text(&field["key"])], field, "快照目标")?;
        }
        required(&snapshot["layers"], &["hw", "algo", "app"], "快照层")?;
        for layer in ["hw", "algo", "app"] {
            let entry = &snapshot["layers"][layer];
            required(
                entry,
                &["releaseId", "version", "interfaceVersion", "configuration"],
                "快照层",
            )?;
            for key in ["releaseId", "version", "interfaceVersion"] {
                if !length(&entry[key], 300, false) {
                    return Err("快照版本标签无效".into());
                }
            }
            let modules = array(&catalog()["modules"])
                .iter()
                .filter(|m| m["layer"] == layer)
                .collect::<Vec<_>>();
            super::shape::exact(
                &entry["configuration"],
                &modules.iter().map(|m| text(&m["id"])).collect::<Vec<_>>(),
                "快照模块",
            )?;
            for m in modules {
                let id = text(&m["id"]);
                if id == "algo-filter" && entry["configuration"].get(id).is_none() {
                    continue;
                }
                let instance = &entry["configuration"][id];
                required(
                    instance,
                    &["enabled", "runtimeEnabled", "parameters"],
                    "快照模块",
                )?;
                if !instance["enabled"].is_boolean() || !instance["runtimeEnabled"].is_boolean() {
                    return Err("快照模块开关无效".into());
                }
                let fields = array(&m["params"]);
                super::shape::exact(
                    &instance["parameters"],
                    &fields.iter().map(|f| text(&f["key"])).collect::<Vec<_>>(),
                    "快照参数",
                )?;
                for f in fields {
                    if let Some(value) = instance["parameters"].get(text(&f["key"])) {
                        super::shape::parameter(value, f, &format!("{id}.{}", text(&f["key"])))?;
                    }
                }
            }
        }
    }
    if total > 20_000 {
        return Err("测试样本总数不能超过 20000".into());
    }
    Ok(())
}
pub(super) fn check(project: &Value) -> Result<(), String> {
    build(&project["build"])?;
    if let Some(value) = project.get("operation") {
        operation(value)?;
    }
    for bench in array(&project["catalog"]["benches"]) {
        self::bench(&bench["connection"])?;
    }
    if let Some(value) = project.get("compatibility") {
        compatibility(value)?;
    }
    if let Some(value) = project.get("performance") {
        performance(value)?;
    }
    crate::generator::schedule::scheduled_tasks(project)?;
    Ok(())
}
