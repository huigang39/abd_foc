use super::{enabled, issue};
use crate::runtime_configuration::{
    array, builtin_interface, catalog, known, mcu, metadata, parameters, sensor_field_visible, text,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
#[path = "hardware_drivers.rs"]
mod drivers;
#[path = "hardware_resources.rs"]
mod resources;
const LEVELS: [&str; 5] = ["emergency", "realtime", "high", "normal", "background"];
fn exact(value: &Value, allowed: &[&str]) -> Result<(), String> {
    super::shape::exact(value, allowed, "硬件配置")
}
fn string(value: &Value, max: usize) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.encode_utf16().count() <= max)
}
fn integer(value: &Value, min: f64, max: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|n| n.fract() == 0.0 && (min..=max).contains(&n))
}
fn numeric(value: &Value) -> bool {
    value.is_null() || value.as_f64().is_some_and(f64::is_finite)
}
fn pwm(resource: &Value) -> bool {
    resource["kind"] == "pwm"
        || resource["kind"] == "timer" && resource["settings"]["mode"] == "pwm"
}
fn routes(project: &Value) -> &'static [Value] {
    if matches!(
        text(&project["target"]["mcu"]),
        "STM32H745" | "STM32H745IIK6"
    ) {
        array(&metadata()["resources"])
    } else {
        array(&rtcore::configuration::mcu_definition(text(&project["target"]["mcu"]))["routes"])
    }
}
pub(super) fn check_shape(project: &Value) -> Result<(), String> {
    resources::check_shape(
        parameters(project, "bsp-peripherals")
            .get("resources")
            .unwrap_or(&Value::Null),
    )?;
    drivers::check_shape(parameters(project, "bsp-drivers"))?;
    let configs = parameters(project, "bsp-platform")["coreConfigs"]
        .as_object()
        .filter(|map| map.len() <= 16)
        .ok_or("各核配置必须是最多 16 个内核的对象。")?;
    let fields = [
        "clockHz",
        "systemTickHz",
        "irqPriorityBits",
        "controlIrqPriority",
        "communicationIrqPriority",
        "floatAbi",
        "instructionCache",
        "dataCache",
    ];
    for (id, config) in configs {
        if id.is_empty()
            || id.len() > 40
            || !id.as_bytes()[0].is_ascii_lowercase()
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
        {
            return Err("内核配置标识无效。".into());
        }
        exact(config, &fields)?;
        for key in fields {
            let value = config.get(key).ok_or("内核配置缺少字段。")?;
            if value.is_null() {
                continue;
            }
            let valid = match key {
                "clockHz" | "systemTickHz" => numeric(value),
                "irqPriorityBits" => {
                    integer(value, -9_007_199_254_740_991.0, 9_007_199_254_740_991.0)
                }
                "controlIrqPriority" | "communicationIrqPriority" => LEVELS.contains(&text(value)),
                "floatAbi" => matches!(text(value), "unselected" | "hard" | "softfp" | "soft"),
                _ => matches!(text(value), "unselected" | "enabled" | "disabled"),
            };
            if !valid {
                return Err(format!("内核 {id} 的 {key} 配置无效。"));
            }
        }
    }
    let paths = &parameters(project, "bsp-safety")["tripPaths"];
    super::shape::unique_rows(paths, 32, "保护路径")?;
    for path in array(paths) {
        exact(
            path,
            &[
                "id",
                "source",
                "inputResource",
                "pwmResource",
                "route",
                "activeLevel",
                "filterCycles",
                "priority",
                "latch",
                "compiled",
                "enabled",
            ],
        )?;
        if [
            "id",
            "source",
            "inputResource",
            "pwmResource",
            "route",
            "activeLevel",
        ]
        .iter()
        .any(|key| !path[key].is_string())
            || !matches!(text(&path["source"]), "comparator" | "external")
            || !matches!(text(&path["route"]), "break" | "interrupt")
            || !matches!(text(&path["activeLevel"]), "low" | "high")
            || !LEVELS.contains(&text(&path["priority"]))
            || !integer(&path["filterCycles"], 0.0, 9_007_199_254_740_991.0)
            || !path["latch"].is_boolean()
            || ["compiled", "enabled"]
                .iter()
                .any(|key| path.get(*key).is_some_and(|value| !value.is_boolean()))
        {
            return Err("保护路径字段类型或选项无效。".into());
        }
    }
    Ok(())
}
fn core_issues(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let platform = parameters(project, "bsp-platform");
    let family = mcu(project);
    let prefix = family.map(|m| text(&m["prefix"])).unwrap_or("");
    let source = text(&platform["clockSource"]);
    let oscillator = platform["oscillatorHz"].as_f64();
    if let Some(value) = oscillator {
        let (low, high, nominal) = match prefix {
            "STM32H745" => match source {
                "external" => (4e6, 48e6, &[][..]),
                "bypass" => (4e6, 50e6, &[][..]),
                "internal" => (4e6, 64e6, &[4e6, 64e6][..]),
                _ => (1.0, 64e6, &[][..]),
            },
            "STM32G474" => match source {
                "external" => (4e6, 48e6, &[][..]),
                "bypass" => (1.0, 48e6, &[][..]),
                "internal" => (16e6, 16e6, &[16e6][..]),
                _ => (1.0, 48e6, &[][..]),
            },
            "HPM5361" | "HPM5331" | "HPM5321" | "HPM5301" => {
                if matches!(source, "external" | "bypass" | "internal") {
                    (24e6, 24e6, &[24e6][..])
                } else {
                    (1.0, 24e6, &[][..])
                }
            }
            _ => (1.0, f64::MAX, &[][..]),
        };
        if !value.is_finite()
            || value <= 0.0
            || value < low
            || value > high
            || !nominal.is_empty() && !nominal.contains(&value)
        {
            issues.push(issue(
                "clock-oscillator-range",
                "error",
                "输入时钟不符合当前时钟源",
                "请核对晶振/有源输入的允许范围与内部振荡器标称频率；此处不填写 PLL 输出。",
                "bsp-platform",
                "oscillatorHz",
            ));
        }
    }
    let cores = family.map(|m| array(&m["cores"])).unwrap_or(&[]);
    let configs = &platform["coreConfigs"];
    let mut add = |id: &str, level: &str, message: &str, core: &str, key: &str| {
        let mut v = issue(
            &format!("core-{id}"),
            level,
            "内核配置",
            message,
            "bsp-platform",
            "coreConfigs",
        );
        v["coreId"] = core.into();
        v["coreKey"] = key.into();
        issues.push(v);
    };
    if let Some(configs) = configs.as_object() {
        for id in configs.keys() {
            if !cores.iter().any(|core| core["id"] == *id) {
                add(
                    &format!("{id}-target"),
                    "error",
                    "此内核不属于当前 MCU。",
                    id,
                    "",
                );
            }
        }
    }
    for core in cores {
        let id = text(&core["id"]);
        let p = &configs[id];
        if !matches!(prefix, "STM32H745" | "HPM5E3Y") {
            add(
                &format!("{id}-priority-capability"),
                "pending",
                "此 MCU 的逻辑中断优先级映射尚未适配。",
                id,
                "",
            );
        }
        if p.is_null() {
            add(
                &format!("{id}-missing"),
                "pending",
                "此内核尚未配置。",
                id,
                "",
            );
            continue;
        }
        let (max, cache, bus_link) = match prefix {
            "STM32H745" => (
                if id == "cm7" { 480e6 } else { 240e6 },
                id == "cm7",
                id == "cm4",
            ),
            "STM32G474" => (170e6, false, true),
            "HPM5301" => (360e6, true, false),
            _ if family.is_some_and(|f| f["vendor"] == "hpmicro") => (480e6, true, false),
            _ => (f64::MAX, true, false),
        };
        let arm = family.is_some_and(|f| f["architecture"] == "arm");
        for key in [
            "clockHz",
            "systemTickHz",
            "floatAbi",
            "instructionCache",
            "dataCache",
        ] {
            if key == "floatAbi" && !arm || key.ends_with("Cache") && !cache {
                continue;
            }
            if !known(&p[key]) {
                add(
                    &format!("{id}-{key}-empty"),
                    "pending",
                    "请补充该内核的必要配置。",
                    id,
                    key,
                );
                continue;
            }
            if let Some(value) = p[key].as_f64()
                && (value < 1.0 || key == "clockHz" && value > max)
            {
                add(
                    &format!("{id}-{key}-range"),
                    "error",
                    "配置超出当前内核支持范围。",
                    id,
                    key,
                );
            }
        }
        if !cache
            && ["instructionCache", "dataCache"]
                .iter()
                .any(|key| known(&p[key]) && p[key] != "disabled")
        {
            add(
                &format!("{id}-cache"),
                "error",
                "此内核没有独立指令/数据缓存，不能启用缓存。",
                id,
                "",
            );
        }
        if let (Some(clock), Some(bus)) = (
            p["clockHz"].as_f64().filter(|v| *v > 0.0),
            platform["busClockHz"].as_f64().filter(|v| *v > 0.0),
        ) {
            if bus_link && clock != bus {
                add(
                    &format!("{id}-clock-link"),
                    "error",
                    "此内核时钟必须等于公共总线时钟。",
                    id,
                    "clockHz",
                );
            }
            if !bus_link && bus > clock {
                add(
                    &format!("{id}-clock-order"),
                    "error",
                    "内核时钟低于总线时钟，请核对时钟树。",
                    id,
                    "clockHz",
                );
            }
        }
        if prefix == "STM32H745"
            && id == "cm4"
            && let (Some(clock), Some(m7)) = (
                p["clockHz"].as_f64().filter(|v| *v > 0.0),
                configs["cm7"]["clockHz"].as_f64().filter(|v| *v > 0.0),
            )
            && ![1.0, 2.0, 4.0, 8.0, 16.0, 64.0, 128.0, 256.0, 512.0]
                .iter()
                .any(|divider| (m7 / divider - clock).abs() <= 4.0 * f64::EPSILON * clock.max(1.0))
        {
            add(
                &format!("{id}-clock-divider"),
                "error",
                "Cortex-M4 时钟须由 M7 按有效 AHB 分频得到。",
                id,
                "clockHz",
            );
        }
    }
    issues
}
fn trip_issues(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let paths = array(&parameters(project, "bsp-safety")["tripPaths"]);
    let resources = array(&parameters(project, "bsp-peripherals")["resources"]);
    let mut add = |id: &str, level: &str, message: &str| {
        issues.push(issue(
            &format!("hardware-trip-{id}"),
            level,
            "硬件保护路径",
            message,
            "bsp-safety",
            "tripPaths",
        ))
    };
    if paths.is_empty() && parameters(project, "bsp-safety")["hardwareTripCapability"] != "absent" {
        add(
            "empty",
            "pending",
            "硬件关断路径待确认；门极使能输出不代表独立故障关断。",
        );
    }
    for path in paths {
        if path["compiled"] == false || path["enabled"] == false {
            continue;
        }
        let id = text(&path["id"]);
        let input = resources.iter().find(|r| r["id"] == path["inputResource"]);
        let output = resources.iter().find(|r| r["id"] == path["pwmResource"]);
        if let Some(input) = input {
            if !matches!(text(&input["kind"]), "gpio" | "comparator")
                || input["kind"] == "gpio" && input["settings"]["direction"] != "input"
            {
                add(
                    &format!("{id}-input-type"),
                    "error",
                    "故障输入必须是 GPIO 输入或比较器输出。",
                );
            }
        } else {
            add(
                &format!("{id}-input"),
                if text(&path["inputResource"]).is_empty() {
                    "pending"
                } else {
                    "error"
                },
                "保护输入未绑定。",
            );
        }
        if !output.is_some_and(pwm) {
            add(
                &format!("{id}-pwm"),
                if text(&path["pwmResource"]).is_empty() {
                    "pending"
                } else {
                    "error"
                },
                "关断目标须绑定 PWM 发波定时器。",
            );
        }
        if path["source"] == "external" && path["activeLevel"] != "low" {
            add(
                &format!("{id}-polarity"),
                "error",
                "外部 nFAULT 故障输入必须低有效。",
            );
        }
        if path["latch"] != true {
            add(
                &format!("{id}-latch"),
                "error",
                "故障后必须锁存关断，不能自动恢复输出。",
            );
        }
        if path["route"] == "interrupt" {
            if path["filterCycles"] != 0 {
                add(
                    &format!("{id}-filter"),
                    "error",
                    "中断路径不支持 PWM 滤波周期。",
                );
            }
        } else {
            add(
                &format!("{id}-routing"),
                "pending",
                "硬件刹车输入路由、极性和滤波尚待适配。",
            );
        }
    }
    issues
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let board = parameters(project, "bsp-peripherals");
    if let Err(error) = check_shape(project) {
        return vec![issue(
            "hardware-format",
            "error",
            "硬件配置格式无效",
            error,
            "bsp-platform",
            "",
        )];
    }
    let mut result = core_issues(project);
    if board["adcOffsetDurationMs"]
        .as_f64()
        .is_some_and(|duration| {
            duration <= 0.0
                || board["pwmHz"]
                    .as_f64()
                    .is_some_and(|hz| hz.is_finite() && hz > 0.0)
        })
        && let Err(error) = crate::generator::timing::adc_offset_samples(project)
    {
        result.push(issue(
            "hardware-adc-offset-duration",
            "error",
            "零偏采样时长无效",
            error,
            "bsp-peripherals",
            "adcOffsetDurationMs",
        ));
    }
    result.extend(resources::validate(project));
    result.extend(drivers::validate(project));
    result.extend(trip_issues(project));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn hardware_and_deployment_match_fault_injection_fixtures() {
        let base: Value =
            serde_json::from_str(include_str!("../generator/neo75h-kw.json")).unwrap();
        let fixtures: Value =
            serde_json::from_str(include_str!("hardware_deployment_fixtures.json")).unwrap();
        let mut failures = Vec::new();
        for fixture in array(&fixtures) {
            let mut project = base.clone();
            for patch in array(&fixture["patches"]) {
                let (parent, key) = text(&patch[0]).rsplit_once('/').unwrap();
                let parent = project.pointer_mut(parent).unwrap();
                if parent.is_array() {
                    parent[key.parse::<usize>().unwrap()] = patch[1].clone();
                } else {
                    parent[key] = patch[1].clone();
                }
            }
            let before = project.clone();
            let actual = if fixture["group"] == "hardware" {
                validate(&project)
            } else {
                super::super::deployment::validate(&project)
            };
            assert_eq!(project, before, "validation must be read only");
            let actual: BTreeSet<_> = actual
                .iter()
                .map(|i| format!("{}:{}", text(&i["level"]), text(&i["id"])))
                .collect();
            let expected: BTreeSet<_> = array(&fixture["expected"])
                .iter()
                .map(|v| text(v).to_owned())
                .collect();
            if actual != expected {
                failures.push(format!(
                    "{} missing={:?} extra={:?}",
                    text(&fixture["name"]),
                    expected.difference(&actual).collect::<Vec<_>>(),
                    actual.difference(&expected).collect::<Vec<_>>()
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
