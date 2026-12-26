use super::*;
use crate::model::active_equipment;
const MOTOR: &[&str] = &[
    "polePairs",
    "statorSlots",
    "resistanceOhm",
    "inductanceDH",
    "inductanceQH",
    "fluxWb",
    "torqueConstantNmA",
    "ratedCurrentA",
    "maxCurrentA",
    "ratedVelocityRpm",
    "maxVelocityRpm",
    "ntcModel",
    "inertiaKgM2",
    "ratedTorqueNm",
    "maxTorqueNm",
    "warningTemperatureC",
    "maxTemperatureC",
];
const REDUCER: &[&str] = &[
    "ratio",
    "efficiency",
    "backlashArcmin",
    "ratedOutputTorqueNm",
    "maxOutputTorqueNm",
    "peakTorqueMargin",
];
const DRIVER: &[&str] = &[
    "busVoltageV",
    "busVoltageMinV",
    "busVoltageMaxV",
    "ratedCurrentA",
    "maxCurrentA",
    "pwmHz",
    "adcBits",
    "adcClockHz",
    "deadtimeNs",
    "flashKiB",
    "eraseKiB",
    "firmwareReserveKiB",
    "phaseCurrentScale",
    "shuntResistanceOhm",
    "currentAmplifierGain",
    "terminalVoltageScale",
    "busVoltageScale",
];
fn numbers(value: &Value, keys: &[&str]) -> Result<(), String> {
    if keys.iter().any(|key| {
        value
            .get(*key)
            .is_some_and(|v| !v.is_null() && v.as_f64().is_none())
    }) {
        Err("组件数值必须为有效数值或留空".into())
    } else {
        Ok(())
    }
}
pub(super) fn check_shape(project: &Value) -> Result<(), String> {
    let c = &project["catalog"];
    super::super::shape::exact(
        c,
        &[
            "actuators",
            "actuatorInstances",
            "assemblyReports",
            "drivers",
            "assemblies",
            "benches",
            "activeBenchId",
            "activeAssemblyId",
            "activeActuatorId",
            "activeDriverId",
            "appliedFingerprint",
        ],
        "catalog",
    )?;
    strings(c, &["activeAssemblyId", "appliedFingerprint"], "组件库")?;
    crate::assembly_reports::validate(c)?;
    for key in ["activeBenchId", "activeActuatorId", "activeDriverId"] {
        if c.get(key).is_some_and(|v| !v.is_string()) {
            return Err("组件选择标识必须是文本".into());
        }
    }
    for key in [
        "actuators",
        "drivers",
        "assemblies",
        "actuatorInstances",
        "benches",
    ] {
        if let Some(value) = c.get(key) {
            super::super::shape::unique_rows(value, 100_000, key)?;
        } else if matches!(key, "actuators" | "drivers" | "assemblies") {
            return Err("组件库缺少必要列表".into());
        }
    }
    for actuator in array(&c["actuators"]) {
        let mut keys = vec!["id", "name", "motor", "reducer"];
        if actuator.get("torqueCalibration").is_some() {
            keys.push("torqueCalibration");
        }
        if let Some(enabled) = actuator.get("torqueCalibrationEnabled") {
            if !enabled.is_boolean() {
                return Err("力矩标定启用状态必须是布尔值".into());
            }
            keys.push("torqueCalibrationEnabled");
        }
        if actuator.get("stallCurve").is_some() {
            keys.push("stallCurve");
        }
        for optional in ["sensors", "source"] {
            if actuator.get(optional).is_some() {
                keys.push(optional);
            }
        }
        required(actuator, &keys, "执行器")?;
        if let Some(table) = actuator.get("stallCurve") {
            let rows = table.as_array().ok_or("堵转数据必须是表格")?;
            if rows.len() > crate::actuator::MAX_STALL_POINTS {
                return Err("堵转数据最多 32 行".into());
            }
        }
        if let Some(table) = actuator.get("torqueCalibration") {
            let rows = table.as_array().ok_or("力矩标定必须是表格")?;
            if rows.len() > crate::actuator::MAX_TORQUE_POINTS {
                return Err("力矩标定最多 32 行".into());
            }
            for row in rows {
                required(row, &["currentA", "torqueNm"], "力矩标定行")?;
                numbers(row, &["currentA", "torqueNm"])?;
            }
        }
        strings(actuator, &["name"], "执行器")?;
        for (key, fields, optional) in [
            (
                "motor",
                MOTOR,
                &[
                    "statorSlots",
                    "ratedVelocityRpm",
                    "ntcModel",
                    "inertiaKgM2",
                    "ratedTorqueNm",
                    "maxTorqueNm",
                    "warningTemperatureC",
                    "maxTemperatureC",
                ][..],
            ),
            (
                "reducer",
                REDUCER,
                &["ratedOutputTorqueNm", "peakTorqueMargin"][..],
            ),
        ] {
            super::super::shape::exact(&actuator[key], fields, key)?;
            if fields
                .iter()
                .any(|field| !optional.contains(field) && actuator[key].get(*field).is_none())
            {
                return Err("组件参数缺少字段".into());
            }
            numbers(
                &actuator[key],
                &fields
                    .iter()
                    .copied()
                    .filter(|field| *field != "ntcModel")
                    .collect::<Vec<_>>(),
            )?;
        }
    }
    for row in array(&c["actuatorInstances"]) {
        required(
            row,
            &[
                "id",
                "actuatorId",
                "name",
                "startupCurrentA",
                "backdriveTorqueNm",
            ],
            "执行器实例",
        )?;
        strings(row, &["name", "actuatorId"], "执行器实例")?;
        numbers(row, &["startupCurrentA", "backdriveTorqueNm"])?;
    }
    for driver in array(&c["drivers"]) {
        let mut keys = vec![
            "id",
            "name",
            "vendor",
            "mcu",
            "board",
            "bindings",
            "hardware",
            "memoryLayout",
        ];
        keys.extend(DRIVER);
        super::super::shape::exact(driver, &keys, "驱动器")?;
        strings(driver, &["name", "vendor", "mcu", "board"], "驱动器")?;
        if !["unselected", "other"].contains(&text(&driver["vendor"]))
            && !array(&catalog()["mcus"])
                .iter()
                .any(|m| m["vendor"] == driver["vendor"])
        {
            return Err("驱动板厂商未在 MCU 能力定义中注册".into());
        }
        numbers(driver, DRIVER)?;
        super::super::shape::unique_rows(&driver["bindings"], 100_000, "外设绑定")?;
        for b in array(&driver["bindings"]) {
            required(
                b,
                &["id", "signal", "peripheral", "pin", "mode", "notes"],
                "绑定",
            )?;
            strings(b, &["signal", "peripheral", "pin", "mode", "notes"], "绑定")?;
            choice(
                &b["mode"],
                &["analog", "alternate", "input", "output"],
                "绑定模式",
            )?;
        }
        if let Some(h) = driver.get("hardware") {
            let cat = catalog();
            let modules = array(&cat["modules"])
                .iter()
                .filter(|m| m["layer"] == "hw")
                .collect::<Vec<_>>();
            required(
                h,
                &modules.iter().map(|m| text(&m["id"])).collect::<Vec<_>>(),
                "驱动器.hardware",
            )?;
            for module in modules {
                let id = text(&module["id"]);
                super::super::shape::exact(
                    &h[id],
                    &array(&module["params"])
                        .iter()
                        .map(|p| text(&p["key"]))
                        .collect::<Vec<_>>(),
                    "驱动器参数",
                )?;
                for field in array(&module["params"]) {
                    if let Some(value) = h[id].get(text(&field["key"])) {
                        super::super::shape::parameter(
                            value,
                            field,
                            &format!("{id}.{}", text(&field["key"])),
                        )?;
                    }
                }
            }
        }
    }
    for assembly in array(&c["assemblies"]) {
        super::super::shape::exact(
            assembly,
            &[
                "id",
                "name",
                "actuatorId",
                "driverId",
                "firmwareId",
                "manufacturer",
            ],
            "组合",
        )?;
        strings(assembly, &["name", "actuatorId", "driverId"], "组合")?;
        if assembly.get("manufacturer").is_some_and(|v| !v.is_string()) {
            return Err("组合厂家必须是文本".into());
        }
        if assembly.get("firmwareId").is_some_and(|v| !v.is_string()) {
            return Err("组合固件 ID 必须是文本".into());
        }
    }
    for bench in array(&c["benches"]) {
        required(
            bench,
            &[
                "id",
                "name",
                "torqueRangeNm",
                "maxVelocityRpm",
                "notes",
                "connection",
            ],
            "台架",
        )?;
        strings(bench, &["name", "notes"], "台架")?;
        numbers(bench, &["torqueRangeNm", "maxVelocityRpm"])?;
        if ["torqueRangeNm", "maxVelocityRpm"]
            .iter()
            .any(|key| bench[*key].as_f64().is_some_and(|n| n < 0.0))
        {
            return Err("台架量程和最高转速不能为负数".into());
        }
    }
    Ok(())
}
fn report(issues: &mut Vec<Value>, id: &str, level: &str, title: &str, message: &str, item: &str) {
    add(
        issues,
        "equipment",
        id,
        level,
        title,
        message,
        "equipment",
        "",
        item,
    );
}
fn range(
    issues: &mut Vec<Value>,
    value: &Value,
    key: &str,
    owner: &str,
    min: f64,
    max: f64,
    integral: bool,
) {
    if value[key].as_f64().is_some_and(|v| {
        v < min || v > max || integral && (v.fract() != 0.0 || v.abs() > 9_007_199_254_740_991.0)
    }) {
        report(
            issues,
            &format!("range-{owner}-{key}"),
            "error",
            crate::terminal::tr("Parameter out of range", "组件参数超出范围"),
            &crate::core_diagnostics::number_requirement(key, min, max, false, integral),
            owner,
        );
    }
}
fn stable(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys = map.keys().collect::<Vec<_>>();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), stable(&map[key])))
                    .collect(),
            )
        }
        Value::Array(rows) => rows.iter().map(stable).collect(),
        _ => value.clone(),
    }
}
fn hardware(driver: &Value) -> Value {
    let mut h = json!({});
    for module in array(&catalog()["modules"])
        .iter()
        .filter(|m| m["layer"] == "hw")
    {
        let id = text(&module["id"]);
        h[id] = json!({});
        for param in array(&module["params"]) {
            let key = text(&param["key"]);
            h[id][key] = driver["hardware"][id]
                .get(key)
                .cloned()
                .unwrap_or_else(|| param["defaultValue"].clone());
        }
    }
    for (module, keys) in [
        (
            "hw-peripherals",
            &[
                "busVoltageV",
                "pwmHz",
                "adcBits",
                "adcClockHz",
                "deadtimeNs",
            ][..],
        ),
        (
            "hw-platform",
            &["flashKiB", "eraseKiB", "firmwareReserveKiB"][..],
        ),
    ] {
        for key in keys {
            h[module][*key] = driver[*key].clone();
        }
    }
    h
}
pub(super) fn validate_with_hardware(
    project: &Value,
    precomputed_hw: Option<&[Value]>,
) -> Vec<Value> {
    let mut issues = Vec::new();
    let c = &project["catalog"];
    let active_a = active_equipment(project, "actuators");
    let active_a = (!active_a.is_null()).then_some(active_a);
    let active_d = active_equipment(project, "drivers");
    let active_d = (!active_d.is_null()).then_some(active_d);
    let selected: HashSet<_> = [
        text(&c["activeAssemblyId"]),
        active_a.map(|a| text(&a["id"])).unwrap_or(""),
        active_d.map(|d| text(&d["id"])).unwrap_or(""),
    ]
    .into_iter()
    .collect();
    for actuator in array(&c["actuators"])
        .iter()
        .filter(|a| selected.contains(text(&a["id"])))
    {
        let id = text(&actuator["id"]);
        if text(&actuator["name"]).trim().is_empty() {
            report(
                &mut issues,
                &format!("name-{id}"),
                "pending",
                "执行器名称待填写",
                "填写可区分的名称",
                id,
            );
        }
        for key in MOTOR {
            if *key == "ntcModel" {
                continue;
            }
            range(
                &mut issues,
                &actuator["motor"],
                key,
                id,
                f64::from_bits(1),
                f64::INFINITY,
                matches!(*key, "polePairs" | "statorSlots"),
            );
        }
        for (key, min, max) in [
            ("ratio", 1.0, f64::INFINITY),
            ("efficiency", f64::from_bits(1), 1.0),
            ("backlashArcmin", 0.0, f64::INFINITY),
            ("ratedOutputTorqueNm", f64::from_bits(1), f64::INFINITY),
            ("maxOutputTorqueNm", f64::from_bits(1), f64::INFINITY),
        ] {
            range(&mut issues, &actuator["reducer"], key, id, min, max, false);
        }
        for (group, lower, upper, prefix) in [
            (
                "reducer",
                "ratedOutputTorqueNm",
                "maxOutputTorqueNm",
                "torque-rating",
            ),
            ("motor", "ratedCurrentA", "maxCurrentA", "current"),
            (
                "motor",
                "ratedVelocityRpm",
                "maxVelocityRpm",
                "velocity-rating",
            ),
        ] {
            if positive(&actuator[group][lower])
                && positive(&actuator[group][upper])
                && actuator[group][lower].as_f64() > actuator[group][upper].as_f64()
            {
                report(
                    &mut issues,
                    &format!("{prefix}-{id}"),
                    "error",
                    "执行器额定值冲突",
                    "额定值不能大于峰值",
                    id,
                );
            }
        }
    }
    let cat = catalog();
    let hw_modules: Vec<&Value> = array(&cat["modules"])
        .iter()
        .filter(|m| m["layer"] == "hw")
        .collect();
    let comm_isolated = !crate::communication::enabled(project, "ethercat")
        && !crate::communication::enabled(project, "canfd");
    for driver in array(&c["drivers"])
        .iter()
        .filter(|d| selected.contains(text(&d["id"])))
    {
        let id = text(&driver["id"]);
        let detailed = !array(&driver["memoryLayout"]["banks"]).is_empty();
        let h = hardware(driver);
        let can_reuse_hw = comm_isolated
            && precomputed_hw.is_some()
            && driver["mcu"] == project["target"]["mcu"]
            && ["hw-platform", "hw-peripherals", "hw-drivers"]
                .iter()
                .all(|m| {
                    project["instances"][*m]["enabled"] == true
                        && project["instances"][*m]["parameters"] == h[*m]
                });
        let owned_hw_issues;
        let driver_hw_issues: &[Value] = if can_reuse_hw {
            precomputed_hw.unwrap_or(&[])
        } else {
            let mut snapshot = json!({"target":{"mcu":driver["mcu"]},"instances":{}});
            for (module, params) in h.as_object().expect("hardware module map") {
                snapshot["instances"][module] = json!({"enabled":true,"parameters":params});
            }
            owned_hw_issues = super::super::hardware::validate(&snapshot);
            &owned_hw_issues
        };
        for diagnostic in driver_hw_issues {
            let mut diagnostic = diagnostic.clone();
            if diagnostic["code"] == "driver-resource-conflict"
                || diagnostic["level"] != "error" && driver["id"] != c["activeDriverId"]
            {
                continue;
            }
            let diagnostic_id = text(&diagnostic["id"]);
            let category = if diagnostic_id.starts_with("sensor-") {
                "sensor"
            } else {
                "hardware"
            };
            diagnostic["id"] = format!("equipment-{category}-{id}-{diagnostic_id}").into();
            diagnostic["designPage"] = "equipment".into();
            diagnostic["itemId"] = id.into();
            if let Some(object) = diagnostic.as_object_mut() {
                object.remove("moduleId");
                object.remove("paramKey");
            }
            issues.push(diagnostic);
        }
        if text(&driver["name"]).trim().is_empty() {
            report(
                &mut issues,
                &format!("name-{id}"),
                "pending",
                "驱动器名称待填写",
                "填写可区分的名称",
                id,
            );
        }
        for key in DRIVER {
            if matches!(*key, "shuntResistanceOhm" | "currentAmplifierGain")
                && driver.get(*key).is_none()
                || matches!(*key, "adcBits" | "adcClockHz")
                || detailed && matches!(*key, "flashKiB" | "eraseKiB" | "firmwareReserveKiB")
            {
                continue;
            }
            range(
                &mut issues,
                driver,
                key,
                id,
                if matches!(*key, "deadtimeNs" | "firmwareReserveKiB" | "busVoltageMinV") {
                    0.0
                } else {
                    f64::from_bits(1)
                },
                f64::INFINITY,
                false,
            );
        }
        if let (Some(min), Some(max)) = (
            driver["busVoltageMinV"].as_f64(),
            driver["busVoltageMaxV"].as_f64(),
        ) && max <= min
        {
            report(
                &mut issues,
                &format!("voltage-range-{id}"),
                "error",
                "驱动器母线电压范围无效",
                "最大母线电压必须大于最小母线电压",
                id,
            );
        }
        for module in &hw_modules {
            let mid = text(&module["id"]);
            for field in array(&module["params"]) {
                if field["hidden"] == true
                    || field
                        .get("architectureOnly")
                        .is_some_and(|v| *v != h["hw-platform"]["architecture"])
                    || detailed && mid == "hw-platform" && field["group"] == "memory"
                    || mid == "hw-drivers"
                        && !crate::runtime_configuration::sensor_field_visible(field, &h[mid])
                {
                    continue;
                }
                if matches!(text(&field["type"]), "number" | "integer") {
                    range(
                        &mut issues,
                        &h[mid],
                        text(&field["key"]),
                        id,
                        field["min"].as_f64().unwrap_or(f64::NEG_INFINITY),
                        field["max"].as_f64().unwrap_or(f64::INFINITY),
                        field["type"] == "integer",
                    );
                }
            }
        }
        if h["hw-peripherals"]["resetOutputDisabled"] != true {
            report(
                &mut issues,
                &format!("reset-{id}"),
                "error",
                "驱动器复位必须保持输出关闭",
                "硬件配置需要保留复位门控约束",
                id,
            );
        }
        if !detailed {
            if positive(&driver["flashKiB"])
                && driver["firmwareReserveKiB"].as_f64() > driver["flashKiB"].as_f64()
            {
                report(
                    &mut issues,
                    &format!("flash-{id}"),
                    "error",
                    "驱动器 Flash 预留超过容量",
                    "代码与升级预留不得超过总容量",
                    id,
                );
            }
            if let (Some(erase), Some(reserve)) = (
                driver["eraseKiB"].as_f64(),
                driver["firmwareReserveKiB"].as_f64(),
            ) && erase > 0.0
                && (reserve / erase - (reserve / erase).round()).abs() > 1e-8
            {
                report(
                    &mut issues,
                    &format!("erase-{id}"),
                    "error",
                    "驱动器存储预留未对齐",
                    "代码与升级预留需要按擦除粒度对齐",
                    id,
                );
            }
        }
        for key in ["pin", "signal"] {
            let mut seen = HashSet::new();
            for binding in array(&driver["bindings"]) {
                let value = text(&binding[key]).trim().to_lowercase();
                if !value.is_empty() && !seen.insert(value) {
                    report(
                        &mut issues,
                        &format!("duplicate-{id}-{key}-{}", text(&binding["id"])),
                        "error",
                        "引脚或信号重复分配",
                        "同一驱动器中不能重复使用",
                        id,
                    );
                }
            }
        }
        for b in array(&driver["bindings"]) {
            if ["signal", "peripheral", "pin"]
                .iter()
                .any(|key| text(&b[*key]).trim().is_empty())
            {
                report(
                    &mut issues,
                    &format!("binding-{}", text(&b["id"])),
                    "pending",
                    "外设绑定待补齐",
                    "每条绑定需要信号名, 外设和引脚",
                    id,
                );
            }
        }
    }
    for (kind, list) in [("actuator", "actuators"), ("driver", "drivers")] {
        let key = if kind == "actuator" {
            "activeActuatorId"
        } else {
            "activeDriverId"
        };
        if !text(&c[key]).is_empty() && !array(&c[list]).iter().any(|a| a["id"] == c[key]) {
            report(
                &mut issues,
                &format!("{kind}-reference"),
                "error",
                "当前组件不存在",
                "请重新选型或恢复已移除的组件",
                "",
            );
        }
    }
    if active_a.is_none() {
        report(
            &mut issues,
            "actuator-selection",
            "pending",
            "执行器待选择",
            "在工程中先选择执行器, 再配置硬件, 算法与应用",
            "",
        );
    }
    let assembly = array(&c["assemblies"])
        .iter()
        .find(|a| a["id"] == c["activeAssemblyId"]);
    if let Some(assembly) = assembly {
        let id = text(&assembly["id"]);
        let saved_a = array(&c["actuators"])
            .iter()
            .find(|a| a["id"] == assembly["actuatorId"]);
        let saved_d = array(&c["drivers"])
            .iter()
            .find(|d| d["id"] == assembly["driverId"]);
        for (key, found) in [("actuatorId", saved_a), ("driverId", saved_d)] {
            if text(&assembly[key]).is_empty() {
                report(
                    &mut issues,
                    &format!("selection-{id}-{key}"),
                    "pending",
                    "组合尚未完成选择",
                    "应用组合前需要完成选择",
                    id,
                );
            } else if found.is_none() {
                report(
                    &mut issues,
                    &format!("reference-{id}-{key}"),
                    "error",
                    "组合引用的组件不存在",
                    "请重新选择, 原引用不会自动替换",
                    id,
                );
            }
        }
        if let (Some(a), Some(d)) = (saved_a, saved_d) {
            if positive(&a["motor"]["ratedCurrentA"])
                && positive(&d["maxCurrentA"])
                && a["motor"]["ratedCurrentA"].as_f64() > d["maxCurrentA"].as_f64()
            {
                report(
                    &mut issues,
                    &format!("rating-{id}"),
                    "warning",
                    "驱动器不能覆盖执行器额定相电流",
                    "组合需要降额",
                    id,
                );
            }
            let efficiency = if a["reducer"]["ratio"].as_f64() == Some(1.0) {
                Some(1.0)
            } else {
                a["reducer"]["efficiency"].as_f64()
            };
            let torque = [
                a["motor"]["torqueConstantNmA"].as_f64(),
                a["motor"]["ratedCurrentA"].as_f64(),
                a["reducer"]["ratio"].as_f64(),
                efficiency,
            ]
            .into_iter()
            .try_fold(1.0, |product, n| {
                n.filter(|n| *n > 0.0).map(|n| product * n)
            });
            if torque
                .zip(a["reducer"]["maxOutputTorqueNm"].as_f64())
                .is_some_and(|(t, max)| max > 0.0 && t > max)
            {
                report(
                    &mut issues,
                    &format!("torque-{id}"),
                    "warning",
                    "估算输出力矩超过减速器上限",
                    "需要限制电流或调整选型",
                    id,
                );
            }
            if (!text(&c["activeActuatorId"]).is_empty()
                && c["activeActuatorId"] != assembly["actuatorId"])
                || (!text(&c["activeDriverId"]).is_empty()
                    && c["activeDriverId"] != assembly["driverId"])
            {
                report(
                    &mut issues,
                    "active-selection",
                    "error",
                    "当前组合与独立选型不一致",
                    "重新选择组件或应用该组合",
                    id,
                );
            }
            let fingerprint = format!(
                "assembly-v1:{}",
                stable(
                    &json!({"assembly":crate::model::assembly_configuration(assembly),"actuator":a,"driver":d})
                )
            );
            if c["appliedFingerprint"] != fingerprint {
                report(
                    &mut issues,
                    "active-stale",
                    "warning",
                    "当前组合需要重新应用",
                    "组件变化后项目参数不会自动覆盖, 请核对并重新应用",
                    id,
                );
            }
        }
    } else if !text(&c["activeAssemblyId"]).is_empty() {
        report(
            &mut issues,
            "active-reference",
            "error",
            "当前组合不存在",
            "选择现有组合并重新应用",
            "",
        );
    }
    let current_pair = if let Some(assembly) = assembly {
        let actuator = array(&c["actuators"])
            .iter()
            .find(|a| a["id"] == assembly["actuatorId"]);
        let driver = array(&c["drivers"])
            .iter()
            .find(|d| d["id"] == assembly["driverId"]);
        actuator
            .zip(driver)
            .map(|(a, d)| (a, Some(d), text(&assembly["id"])))
    } else if text(&c["activeAssemblyId"]).is_empty() {
        active_a.map(|a| (a, active_d, text(&a["id"])))
    } else {
        None
    };
    if let Some((actuator, driver, owner)) = current_pair
        && (!positive(&actuator["motor"]["maxCurrentA"])
            || driver.is_none_or(|d| !positive(&d["maxCurrentA"])))
    {
        report(
            &mut issues,
            "current-unknown",
            "pending",
            "组件电流边界待确定",
            "核对执行器和驱动器最大允许电流",
            owner,
        );
    }
    issues
}
