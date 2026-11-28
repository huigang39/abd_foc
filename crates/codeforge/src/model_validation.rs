mod algorithms;
mod contracts;
mod control;
mod deployment;
mod foc;
mod hardware;
mod host;
mod shape;
use crate::runtime_configuration::{
    array, catalog, known, mcu, metadata, parameter_visible, parameters, text,
};
pub(crate) use foc::capabilities as foc_capabilities;
use serde_json::{Value, json};
pub(crate) fn algorithm_signal_available(project: &Value, reference: &str) -> bool {
    algorithms::available(project, reference, &mut std::collections::HashSet::new())
}

pub(crate) fn issue(
    id: &str,
    level: &str,
    title: &str,
    message: impl Into<String>,
    module: &str,
    key: &str,
) -> Value {
    let mut value = json!({"id":id,"level":level,"title":title,"message":message.into()});
    if !module.is_empty() {
        value["moduleId"] = module.into();
    }
    if !key.is_empty() {
        value["paramKey"] = key.into();
    }
    value
}
pub(crate) fn enabled(project: &Value, module: &str) -> bool {
    project["instances"][module]["enabled"] == true
}
pub(crate) fn running(project: &Value, module: &str) -> bool {
    enabled(project, module) && project["instances"][module]["runtimeEnabled"] == true
}
pub(crate) fn positive(value: &Value) -> bool {
    value.as_f64().is_some_and(|v| v.is_finite() && v > 0.0)
}
pub(crate) fn fast_hz(project: &Value) -> Option<f64> {
    if ![
        "bsp-safety",
        "alg-lifecycle",
        "alg-feedback",
        "alg-modulation",
        "bsp-peripherals",
        "alg-current",
    ]
    .iter()
    .all(|id| running(project, id))
    {
        return None;
    }
    sample_hz(project)
}
pub(crate) fn sample_hz(project: &Value) -> Option<f64> {
    let params = parameters(project, "bsp-peripherals");
    let pwm = params["pwmHz"].as_f64().filter(|v| *v > 0.0)?;
    let divider = params["currentLoopDivider"]
        .as_u64()
        .filter(|v| *v > 0 && *v <= 9007199254740991)?;
    let rate = pwm / divider as f64;
    if rate.is_finite() && rate > 0.0 && (1e6 / rate).is_finite() {
        Some(rate)
    } else {
        None
    }
}

pub fn validate_project(project: &Value) -> Vec<Value> {
    if let Err(error) = shape::check(project) {
        return vec![issue(
            "project-format",
            "error",
            "配置结构不合法",
            error,
            "",
            "",
        )];
    }
    let mut issues = Vec::new();
    if array(&project["compatibility"]["focSafety"])
        .iter()
        .any(|record| !array(&record["conflicts"]).is_empty())
    {
        issues.push(issue("safety-merge-review","warning","旧保护配置合并后待核对","旧电流环保护与电流环已有配置不一致，已保留电流环设置；原保护配置随项目保留，可核对后调整。","alg-current",""));
    }
    for field in array(&metadata()["targetFields"]) {
        let key = text(&field["key"]);
        if !known(&project["target"][key]) {
            issues.push(issue(
                &format!("target-{key}"),
                "pending",
                &format!("{}待确定", text(&field["label"])),
                text(&field["description"]),
                if key == "board" {
                    "bsp-peripherals"
                } else {
                    "bsp-platform"
                },
                "",
            ));
        }
    }
    match mcu(project){None=>issues.push(issue("mcu-architecture-unknown","pending","MCU 架构待识别","当前型号尚未命中已维护的 MCU 元数据；填写受支持的完整型号后识别架构，外设与时序能力仍需另行确认。","bsp-platform","architecture")),Some(mcu)=>if parameters(project,"bsp-platform")["architecture"]!=mcu["architecture"]||project["target"]["vendor"]!=mcu["vendor"]{issues.push(issue("mcu-metadata-mismatch","error","MCU 型号与架构信息不一致","重新选择或确认 MCU 型号，以同步已维护的厂商和架构信息。","bsp-platform","architecture"));}}
    for module in array(&catalog()["modules"]) {
        let id = text(&module["id"]);
        let title = text(&module["title"]);
        let instance = &project["instances"][id];
        if module["required"] == true && !enabled(project, id) {
            issues.push(issue(
                &format!("required-{id}"),
                "error",
                "必需模块不能关闭",
                format!("“{title}”是该架构的必需模块。"),
                id,
                "",
            ));
        }
        if !enabled(project, id) && instance["runtimeEnabled"] == true {
            issues.push(issue(
                &format!("runtime-without-build-{id}"),
                "error",
                "未编译模块不能运行",
                format!("“{title}”未被编译包含，但运行开关为开启。"),
                id,
                "",
            ));
        }
        if module["runtimeSwitchable"] != true && instance["runtimeEnabled"] != true {
            issues.push(issue(
                &format!("required-runtime-{id}"),
                "error",
                "必需模块不能关闭运行",
                format!("“{title}”是必需模块，运行开关不能关闭。"),
                id,
                "",
            ));
        }
        if !enabled(project, id) {
            continue;
        }
        for dependency in array(&module["dependencies"]) {
            let dependency = text(dependency);
            let name = array(&catalog()["modules"])
                .iter()
                .find(|m| m["id"] == dependency)
                .map(|m| text(&m["title"]))
                .unwrap_or(dependency);
            if !enabled(project, dependency) {
                issues.push(issue(
                    &format!("dependency-{id}-{dependency}"),
                    "error",
                    "模块依赖未满足",
                    format!("“{title}”依赖“{name}”。"),
                    id,
                    "",
                ));
            } else if instance["runtimeEnabled"] == true && !running(project, dependency) {
                issues.push(issue(
                    &format!("runtime-dependency-{id}-{dependency}"),
                    "error",
                    "运行依赖未满足",
                    format!("“{title}”运行时依赖“{name}”。"),
                    id,
                    "",
                ));
            }
        }
        for field in array(&module["params"]) {
            let key = text(&field["key"]);
            let label = text(&field["label"]);
            let value = &instance["parameters"][key];
            // Some fields are edited by specialized forms, not the generic form.
            if (!parameter_visible(project, id, field) && field["validateHidden"] != true)
                || id == "alg-compensator"
                || id == "bsp-platform"
                    && field["group"] == "memory"
                    && !array(&project["memory"]["layout"]["banks"]).is_empty()
            {
                continue;
            }
            if field["required"] == true
                && !(id == "bsp-platform" && key == "architecture")
                && (!known(value) || value.as_array().is_some_and(Vec::is_empty))
            {
                let gap = if label
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                {
                    " "
                } else {
                    ""
                };
                issues.push(issue(
                    &format!("missing-{id}-{key}"),
                    "pending",
                    &format!("{label}待配置"),
                    format!("请设置{gap}{label}。"),
                    id,
                    key,
                ));
            }
            if let Some(number) = value.as_f64()
                && (field["min"].as_f64().is_some_and(|min| number < min)
                    || field["max"].as_f64().is_some_and(|max| number > max))
            {
                issues.push(issue(
                    &format!("range-{id}-{key}"),
                    "error",
                    &format!("{label}超出范围"),
                    format!(
                        "允许范围：{} 至 {}。",
                        field
                            .get("min")
                            .map(Value::to_string)
                            .unwrap_or("不限下界".into()),
                        field
                            .get("max")
                            .map(Value::to_string)
                            .unwrap_or("不限上界".into())
                    ),
                    id,
                    key,
                ));
            }
        }
    }
    issues.extend(control::validate(project));
    issues.extend(algorithms::validate(project));
    issues.extend(contracts::validate(project));
    issues.extend(deployment::validate(project));
    issues.extend(hardware::validate(project));
    issues.extend(crate::generator::schedule::validate(project));
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn driver_clock_ownership_marker_is_optional_and_strict() {
        let mut project = crate::example_document();
        assert!(shape::check(&project).is_ok());
        project["compatibility"]["driverClockPolicy"] = json!("driver-profile-v1");
        assert!(shape::check(&project).is_ok());
        for invalid in [Value::Null, json!(true), json!("future-policy")] {
            project["compatibility"]["driverClockPolicy"] = invalid;
            assert!(
                shape::check(&project)
                    .unwrap_err()
                    .contains("driverClockPolicy")
            );
        }
    }
    #[test]
    fn validation_matches_existing_contract_fixtures() {
        let fixtures: Value = serde_json::from_str(include_str!("model_fixtures.json")).unwrap();
        let mut differences = Vec::new();
        for fixture in array(&fixtures) {
            let actual = validate_project(&fixture["project"]);
            let signature = |issues: &[Value]| {
                issues
                    .iter()
                    .map(|i| format!("{}:{}", text(&i["level"]), text(&i["id"])))
                    .collect::<BTreeSet<_>>()
            };
            let actual_set = signature(&actual);
            let expected = signature(array(&fixture["issues"]));
            if actual_set != expected {
                differences.push(format!(
                    "{} missing={:?}\nextra={:?}\nformat={:?}",
                    text(&fixture["name"]),
                    expected.difference(&actual_set).collect::<Vec<_>>(),
                    actual_set.difference(&expected).collect::<Vec<_>>(),
                    actual.iter().find(|i| i["id"] == "project-format")
                ));
            }
        }
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
    #[test]
    fn validation_preserves_safety_boundaries_and_rejects_malformed_configuration() {
        let fixtures: Value = serde_json::from_str(include_str!("model_fixtures.json")).unwrap();
        let cases: Value =
            serde_json::from_str(include_str!("model_validation_cases.json")).unwrap();
        let signature = |issues: &[Value]| {
            issues
                .iter()
                .map(|i| format!("{}:{}", text(&i["level"]), text(&i["id"])))
                .collect::<BTreeSet<_>>()
        };
        let mut failures = Vec::new();
        for case in array(&cases) {
            let fixture = array(&fixtures)
                .iter()
                .find(|f| f["name"] == case["base"])
                .unwrap();
            let mut project = fixture["project"].clone();
            let mut expected = signature(array(&fixture["issues"]));
            for id in array(&case["removed"]) {
                expected.remove(text(id));
            }
            for id in array(&case["added"]) {
                expected.insert(text(id).to_owned());
            }
            for change in array(&case["changes"]) {
                let path = array(&change["path"]);
                let mut target = &mut project;
                for part in &path[..path.len() - 1] {
                    target = if let Some(index) = part.as_u64() {
                        &mut target[index as usize]
                    } else {
                        &mut target[text(part)]
                    };
                }
                let key = path.last().unwrap();
                if change["remove"] == true {
                    target.as_object_mut().unwrap().remove(text(key));
                } else if let Some(index) = key.as_u64() {
                    target[index as usize] = change["value"].clone();
                } else {
                    target[text(key)] = change["value"].clone();
                }
            }
            let actual = signature(&validate_project(&project));
            if actual != expected {
                failures.push(format!(
                    "{} missing={:?}; extra={:?}",
                    text(&case["name"]),
                    expected.difference(&actual).collect::<Vec<_>>(),
                    actual.difference(&expected).collect::<Vec<_>>()
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "{} cases differ:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
