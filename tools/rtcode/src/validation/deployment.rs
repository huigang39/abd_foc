use super::{enabled, issue};
use crate::generator::schedule::module_core;
use crate::runtime_configuration::{array, catalog, mcu, parameters, text};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
#[path = "deployment_ram.rs"]
mod ram;
const SAFE: u64 = 9_007_199_254_740_991;
const REGIONS: [(&str, &str, &str, &str); 6] = [
    ("hw", "硬件", "hw-platform", ""),
    ("algo", "算法", "algo-current", ""),
    ("app", "应用", "app-scheduler", ""),
    (
        "motion-calibration",
        "校准",
        "app-params",
        "motionCalibrationKiB",
    ),
    ("parameters", "参数", "app-params", "parametersKiB"),
    ("fault-records", "日志", "app-params", "runtimeRecordsKiB"),
];
pub(super) fn exact(value: &Value, keys: &[&str]) -> Result<(), String> {
    let map = value.as_object().ok_or("部署配置必须是对象")?;
    if map.len() != keys.len() || keys.iter().any(|key| !map.contains_key(*key)) {
        let missing: Vec<_> = keys
            .iter()
            .filter(|key| !map.contains_key(**key))
            .copied()
            .collect();
        let unknown: Vec<_> = map
            .keys()
            .filter(|key| !keys.contains(&key.as_str()))
            .map(String::as_str)
            .collect();
        return Err(format!(
            "部署配置字段不匹配: 缺少 [{}]; 未知 [{}]",
            missing.join(","),
            unknown.join(",")
        ));
    }
    Ok(())
}
pub(super) fn rows(value: &Value, max: usize) -> Result<(), String> {
    super::shape::unique_rows(value, max, "部署配置")
}
pub(super) fn strings(value: &Value, keys: &[&str]) -> Result<(), String> {
    if keys.iter().any(|key| !value[key].is_string()) {
        Err("部署配置文本字段无效".into())
    } else {
        Ok(())
    }
}
pub(super) fn numbers(value: &Value, keys: &[&str]) -> Result<(), String> {
    if keys
        .iter()
        .any(|key| !value[key].is_null() && value[key].as_f64().is_none())
    {
        Err("部署配置数值字段无效".into())
    } else {
        Ok(())
    }
}
pub(super) fn unique_strings(value: &Value, max: usize) -> Result<(), String> {
    let values = value
        .as_array()
        .filter(|values| values.len() <= max)
        .ok_or("部署配置引用列表无效")?;
    let mut ids = HashSet::new();
    if values
        .iter()
        .any(|v| text(v).trim().is_empty() || !ids.insert(text(v)))
    {
        return Err("部署配置引用为空或重复".into());
    }
    Ok(())
}
pub(super) fn check_shape(project: &Value) -> Result<(), String> {
    let plan = &project["execution"];
    exact(plan, &["mcu", "bootCore", "assignments", "ipc"])?;
    strings(plan, &["mcu", "bootCore"])?;
    let modules = array(&catalog()["modules"]);
    exact(
        &plan["assignments"],
        &modules.iter().map(|m| text(&m["id"])).collect::<Vec<_>>(),
    )?;
    if plan["assignments"]
        .as_object()
        .unwrap()
        .values()
        .any(|v| !v.is_string())
    {
        return Err("内核分配必须是文本".into());
    }
    let ipc = &plan["ipc"];
    exact(
        ipc,
        &[
            "transport",
            "notification",
            "cachePolicy",
            "sharedAddress",
            "sharedSizeKiB",
        ],
    )?;
    for (key, choices) in [
        ("transport", &["unselected", "shared_memory"][..]),
        ("notification", &["unselected", "hsem", "polling"][..]),
        (
            "cachePolicy",
            &["unselected", "noncacheable", "maintenance"][..],
        ),
    ] {
        if !choices.contains(&text(&ipc[key])) {
            return Err("跨核配置选项无效".into());
        }
    }
    numbers(ipc, &["sharedAddress", "sharedSizeKiB"])?;
    let memory = &project["memory"];
    let mut keys = vec!["layout", "placements"];
    if let Some(mode) = memory.get("placementMode") {
        keys.push("placementMode");
        if mode != "layers" && mode != "firmware" {
            return Err("Flash 分配模式无效".into());
        }
    }
    if memory.get("ram").is_some() {
        keys.push("ram");
        ram::check_shape(&memory["ram"])?;
    }
    if let Some(firmware) = memory.get("firmware") {
        keys.push("firmware");
        let entries = firmware.as_object().ok_or("固件分区必须按内核声明")?;
        if entries.is_empty() || entries.keys().any(|id| {
            !array(&crate::configuration::mcu_definition(text(&project["target"]["mcu"]))["cores"])
                .iter()
                .any(|core| core["id"] == *id)
        }) {
            return Err("固件分区内核无效".into());
        }
        for p in entries.values() {
            exact(p, &["bankId", "sectorIds", "budgetKiB"])?;
            strings(p, &["bankId"])?;
            numbers(p, &["budgetKiB"])?;
            unique_strings(&p["sectorIds"], 4096)?;
        }
    }
    exact(memory, &keys)?;
    let layout = &memory["layout"];
    exact(layout, &["mcu", "board", "banks"])?;
    strings(layout, &["mcu", "board"])?;
    rows(&layout["banks"], 64)?;
    for bank in array(&layout["banks"]) {
        exact(
            bank,
            &[
                "id",
                "name",
                "baseAddress",
                "sizeKiB",
                "executable",
                "sectors",
            ],
        )?;
        strings(bank, &["name"])?;
        numbers(bank, &["baseAddress", "sizeKiB"])?;
        if !bank["executable"].is_boolean() {
            return Err("Flash 可执行属性必须是布尔值".into());
        }
        rows(&bank["sectors"], 4096)?;
        for sector in array(&bank["sectors"]) {
            exact(sector, &["id", "name", "offsetKiB", "sizeKiB", "reserved"])?;
            strings(sector, &["name"])?;
            numbers(sector, &["offsetKiB", "sizeKiB"])?;
            if !sector["reserved"].is_boolean() {
                return Err("扇区保留属性必须是布尔值".into());
            }
        }
    }
    exact(
        &memory["placements"],
        &REGIONS.iter().map(|r| r.0).collect::<Vec<_>>(),
    )?;
    for (id, _, _, _) in REGIONS {
        let p = &memory["placements"][id];
        exact(p, &["bankId", "sectorIds", "budgetKiB"])?;
        strings(p, &["bankId"])?;
        numbers(p, &["budgetKiB"])?;
        unique_strings(&p["sectorIds"], 4096)?;
    }
    Ok(())
}
pub(super) fn address(value: &Value) -> Option<u64> {
    value
        .as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= SAFE as f64)
        .map(|n| n as u64)
}
pub(super) fn bytes(value: &Value, zero: bool) -> Option<u64> {
    let n = value.as_f64()?;
    let amount = n * 1024.0;
    if !n.is_finite()
        || n < 0.0
        || !zero && n == 0.0
        || amount.fract() != 0.0
        || amount > SAFE as f64
    {
        None
    } else {
        Some(amount as u64)
    }
}
pub(super) fn span(start: Option<u64>, size: Option<u64>) -> Option<(u64, u64)> {
    let start = start?;
    let end = start.checked_add(size?)?;
    if end > SAFE { None } else { Some((start, end)) }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn add(
    issues: &mut Vec<Value>,
    prefix: &str,
    id: &str,
    level: &str,
    title: &str,
    message: &str,
    module: &str,
    item: &str,
) {
    let mut value = issue(&format!("{prefix}-{id}"), level, title, message, module, "");
    value["designPage"] = if prefix == "execution" {
        "execution".into()
    } else {
        "memory".into()
    };
    if !item.is_empty() {
        value["itemId"] = item.into();
    }
    issues.push(value);
}
pub(super) fn overlaps(
    issues: &mut Vec<Value>,
    prefix: &str,
    id_prefix: &str,
    ranges: &mut Vec<(u64, u64, &Value)>,
) {
    ranges.sort_by_key(|range| range.0);
    let mut end = 0;
    for (start, limit, item) in ranges {
        if *start < end {
            add(
                issues,
                prefix,
                &format!("{id_prefix}-{}", text(&item["id"])),
                "error",
                "地址范围重叠",
                "多个区域使用了重叠的字节地址",
                "hw-platform",
                text(&item["id"]),
            );
        }
        end = end.max(*limit);
    }
}
fn execution(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let plan = &project["execution"];
    let family = mcu(project);
    let cores = family.map(|mcu| array(&mcu["cores"])).unwrap_or(&[]);
    let ids: HashSet<_> = cores.iter().map(|core| text(&core["id"])).collect();
    let selected = array(&catalog()["modules"])
        .iter()
        .filter(|m| enabled(project, text(&m["id"])))
        .collect::<Vec<_>>();
    let assigned = plan["assignments"]
        .as_object()
        .is_some_and(|map| map.values().any(|value| !text(value).is_empty()))
        || !text(&plan["bootCore"]).is_empty();
    let mut push = |id: &str, level: &str, message: &str, module: &str| {
        add(
            &mut issues,
            "execution",
            id,
            level,
            "内核与共享内存配置",
            message,
            module,
            "",
        )
    };
    if !text(&plan["mcu"]).trim().is_empty()
        && !text(&plan["mcu"])
            .trim()
            .eq_ignore_ascii_case(text(&project["target"]["mcu"]).trim())
    {
        push(
            "target-changed",
            "error",
            "内核分工绑定的 MCU 已改变, 请核对内核和共享内存后重新绑定",
            "hw-platform",
        );
    }
    if cores.is_empty() {
        if assigned {
            push(
                "cores-unknown",
                "pending",
                "当前 MCU 内核信息待补齐, 无法核对现有模块分配",
                "hw-platform",
            );
        }
        return issues;
    }
    if assigned && text(&plan["mcu"]).trim().is_empty() {
        push(
            "target-unbound",
            "pending",
            "内核分工尚未绑定 MCU",
            "hw-platform",
        );
    }
    if !text(&plan["bootCore"]).is_empty() && !ids.contains(text(&plan["bootCore"])) {
        push(
            "boot-core",
            "error",
            "启动管理内核不属于当前 MCU",
            "hw-platform",
        );
    }
    for module in array(&catalog()["modules"]) {
        let id = text(&module["id"]);
        let core = text(&plan["assignments"][id]);
        if !core.is_empty() && !ids.contains(core) {
            push(
                &format!("core-{id}"),
                if enabled(project, id) {
                    "error"
                } else {
                    "warning"
                },
                "模块内核分配不属于当前 MCU",
                id,
            );
        }
    }
    if cores.len() == 1 {
        return issues;
    }
    if text(&plan["bootCore"]).is_empty() {
        push(
            "boot-unselected",
            "pending",
            "启动管理内核待选择",
            "hw-platform",
        );
    }
    if selected
        .iter()
        .any(|module| text(&plan["assignments"][text(&module["id"])]).is_empty())
    {
        push(
            "modules-unassigned",
            "pending",
            "参与编译的模块尚未分配运行内核",
            "hw-platform",
        );
    }
    let fast: HashSet<_> = selected
        .iter()
        .filter(|module| {
            module["layer"] == "algo"
                || matches!(text(&module["id"]), "hw-peripherals" | "hw-drivers")
        })
        .map(|module| module_core(project, text(&module["id"])))
        .filter(|core| ids.contains(core.as_str()))
        .collect();
    let distributed = crate::generator::core_deployment::CoreDeployment::requested(project);
    if distributed
        && let Err(error) = crate::generator::core_deployment::CoreDeployment::parse(project) {
            push("core-deployment", "error", &error, "hw-platform");
        }
    if !distributed && fast.len() > 1 {
        push(
            "fast-loop-split",
            "error",
            "算法电流环, 传感器驱动及采样与 PWM 必须在同一内核执行",
            "algo-current",
        );
    }
    let different = |a: &str, b: &str| {
        if crate::configuration::canonical_mcu(text(&project["target"]["mcu"])) == "STM32H745"
            && (a == "app-communication" || b == "app-communication")
            && crate::generator::foc_policy::ethercat_enabled(project)
        {
            return false;
        }
        let left = module_core(project, a);
        let right = module_core(project, b);
        enabled(project, a)
            && enabled(project, b)
            && ids.contains(left.as_str())
            && ids.contains(right.as_str())
            && left != right
    };
    let links = array(&project["design"]["layerInterfaces"])
        .iter()
        .filter(|link| different(text(&link["fromModule"]), text(&link["toModule"])))
        .collect::<Vec<_>>();
    for link in &links {
        if !distributed && link["handoff"] == "call" {
            push(
                &format!("call-{}", text(&link["id"])),
                "error",
                "跨核连接不能使用直接函数调用, 需快照或消息队列",
                text(&link["toModule"]),
            );
        }
    }
    let cross = selected.iter().any(|module| {
        array(&module["dependencies"])
            .iter()
            .any(|dependency| different(text(&module["id"]), text(dependency)))
    });
    let ipc = &plan["ipc"];
    if (cross || !links.is_empty())
        && (["transport", "notification", "cachePolicy"]
            .iter()
            .any(|key| ipc[key] == "unselected")
            || ipc["sharedAddress"].is_null()
            || ipc["sharedSizeKiB"].is_null())
    {
        push(
            "ipc-incomplete",
            "pending",
            "跨核依赖需要数据通道, 通知, 缓存一致性及共享 RAM 地址容量",
            "app-scheduler",
        );
    }
    let start = address(&ipc["sharedAddress"]);
    let size = bytes(&ipc["sharedSizeKiB"], false);
    if !ipc["sharedAddress"].is_null() && start.is_none() {
        push(
            "shared-address",
            "error",
            "共享 RAM 起始地址必须是非负安全整数",
            "hw-platform",
        );
    }
    if !ipc["sharedSizeKiB"].is_null() && size.is_none() {
        push(
            "shared-size",
            "error",
            "共享 RAM 容量须为正且精确对应整数个字节",
            "hw-platform",
        );
    }
    if let (Some(start), Some(size)) = (start, size) {
        if let Some((_, end)) = span(Some(start), Some(size)) {
            if family.is_some_and(|m| m["prefix"] == "STM32H745")
                && ![
                    (0x30000000, 0x30020000),
                    (0x30020000, 0x30040000),
                    (0x30040000, 0x30048000),
                    (0x38000000, 0x38010000),
                ]
                .iter()
                .any(|(a, b)| start >= *a && end <= *b)
            {
                push(
                    "shared-range",
                    "error",
                    "共享 RAM 需完整位于 H745 D2 SRAM1/2/3 或 D3 SRAM4; TCM 不能作为跨核共享区",
                    "hw-platform",
                );
            }
        } else {
            push(
                "shared-overflow",
                "error",
                "共享 RAM 地址与容量之和超出安全整数范围",
                "hw-platform",
            );
        }
        if !start.is_multiple_of(32) || !size.is_multiple_of(32) {
            push(
                "shared-alignment",
                "error",
                "共享 RAM 地址与容量必须按 32 字节缓存行对齐",
                "hw-platform",
            );
        }
    }
    for layer in ["hw", "algo", "app"] {
        let occupied: HashSet<_> = selected
            .iter()
            .filter(|module| module["layer"] == layer)
            .map(|module| module_core(project, text(&module["id"])))
            .filter(|core| ids.contains(core.as_str()))
            .collect();
        if project["build"]["firmwareTarget"] != "neo75h-kw-v1"
            && occupied.len() > 1
            && !array(&project["memory"]["placements"][layer]["sectorIds"]).is_empty()
        {
            push(
                &format!("images-{layer}"),
                "pending",
                "同层多核镜像需要细分链接区, 向量表和启动入口",
                if layer == "hw" {
                    "hw-platform"
                } else if layer == "algo" {
                    "algo-current"
                } else {
                    "app-scheduler"
                },
            );
        }
    }
    issues
}
fn flash_regions(plan: &Value) -> Vec<(&str, &str, &str, &str, &Value)> {
    let mut regions = REGIONS
        .iter()
        .filter(|(_, _, _, param)| {
            plan["placementMode"] == "layers" || plan.get("firmware").is_none() || !param.is_empty()
        })
        .map(|(id, label, module, param)| (*id, *label, *module, *param, &plan["placements"][id]))
        .collect::<Vec<_>>();
    if plan["placementMode"] != "layers" {
        for (core, p) in plan["firmware"].as_object().into_iter().flatten() {
            let (id, label) = match core.as_str() {
                "cm7" => ("firmware:cm7", "Cortex-M7 固件"),
                "cm4" => ("firmware:cm4", "Cortex-M4 固件"),
                "rv32" => ("firmware:rv32", "RISC-V 固件"),
                _ => (core.as_str(), core.as_str()),
            };
            regions.push((id, label, "hw-platform", "", p));
        }
    }
    regions
}
fn flash(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let plan = &project["memory"];
    let layout = &plan["layout"];
    let banks = array(&layout["banks"]);
    let current = text(&project["target"]["mcu"]).trim().to_ascii_uppercase();
    if current.is_empty() {
        add(
            &mut issues,
            "memory",
            "target-missing",
            "pending",
            "先选择目标硬件",
            "按板卡实际 Flash 定义布局",
            "hw-platform",
            "",
        );
    }
    if banks.is_empty() {
        if !current.is_empty() {
            add(
                &mut issues,
                "memory",
                "layout-missing",
                "pending",
                "Flash 扇区尚未定义",
                "定义实际容量, 地址和擦除扇区",
                "hw-platform",
                "",
            );
        }
        for (id, label, module, _, p) in flash_regions(plan) {
            if !text(&p["bankId"]).is_empty() || !array(&p["sectorIds"]).is_empty() {
                add(
                    &mut issues,
                    "memory",
                    &format!("region-{id}-bank-dangling"),
                    "error",
                    label,
                    "引用的 Flash 不存在",
                    module,
                    id,
                );
            }
        }
        return issues;
    }
    if !current.is_empty()
        && (text(&layout["mcu"]).trim().to_ascii_uppercase() != current
            || text(&layout["board"]).trim() != text(&project["target"]["board"]).trim())
    {
        add(
            &mut issues,
            "memory",
            "target-mismatch",
            "error",
            "Flash 布局与目标硬件不一致",
            "请核对当前 MCU, 板卡和擦除方式",
            "hw-platform",
            "",
        );
    }
    let mut bank_spans = Vec::new();
    for bank in banks {
        let id = text(&bank["id"]);
        let prefix = format!("bank-{id}");
        if text(&bank["name"]).trim().is_empty() {
            add(
                &mut issues,
                "memory",
                &format!("{prefix}-name"),
                "pending",
                "Flash 名称待填写",
                "用名称区分实际 Flash 区域",
                "hw-platform",
                id,
            );
        }
        let size = bytes(&bank["sizeKiB"], false);
        if let Some((start, end)) = span(address(&bank["baseAddress"]), size) {
            bank_spans.push((start, end, bank));
        } else {
            let missing = bank["baseAddress"].is_null() || bank["sizeKiB"].is_null();
            add(
                &mut issues,
                "memory",
                &format!("{prefix}-geometry{}", if missing { "-missing" } else { "" }),
                if missing { "pending" } else { "error" },
                "Flash 地址或容量无效",
                "地址必须非负, 容量为正且对应整数个字节, 结束地址不能溢出",
                "hw-platform",
                id,
            );
        }
        if array(&bank["sectors"]).is_empty() {
            add(
                &mut issues,
                "memory",
                &format!("{prefix}-sectors-missing"),
                "pending",
                "Flash 扇区待定义",
                "每项必须代表一个实际最小擦除单元",
                "hw-platform",
                id,
            );
        }
        let mut spans = Vec::new();
        for sector in array(&bank["sectors"]) {
            let sid = text(&sector["id"]);
            let prefix = format!("{prefix}-sector-{sid}");
            if let Some((start, end)) = span(
                bytes(&sector["offsetKiB"], true),
                bytes(&sector["sizeKiB"], false),
            ) {
                if size.is_some_and(|size| end > size) {
                    add(
                        &mut issues,
                        "memory",
                        &format!("{prefix}-bounds"),
                        "error",
                        "扇区超出 Flash 容量",
                        "扇区结束偏移不能超过所属 Flash",
                        "hw-platform",
                        id,
                    );
                }
                spans.push((start, end, sector));
            } else {
                let missing = sector["offsetKiB"].is_null() || sector["sizeKiB"].is_null();
                add(
                    &mut issues,
                    "memory",
                    &format!("{prefix}-{}", if missing { "missing" } else { "geometry" }),
                    if missing { "pending" } else { "error" },
                    "扇区偏移或大小无效",
                    "偏移不能为负, 大小为正且对应整数个字节",
                    "hw-platform",
                    id,
                );
            }
        }
        overlaps(
            &mut issues,
            "memory",
            &format!("bank-{id}-overlap"),
            &mut spans,
        );
    }
    overlaps(&mut issues, "memory", "banks-overlap", &mut bank_spans);
    let mut occupied = HashSet::new();
    for (id, label, module, param, p) in flash_regions(plan) {
        let prefix = format!("region-{id}");
        let required = bytes(
            if param.is_empty() {
                &p["budgetKiB"]
            } else {
                &parameters(project, "app-params")[param]
            },
            !param.is_empty(),
        );
        let mut push = |suffix: &str, level: &str, message: &str| {
            add(
                &mut issues,
                "memory",
                &format!("{prefix}-{suffix}"),
                level,
                label,
                message,
                module,
                id,
            )
        };
        if !p["budgetKiB"].is_null() && bytes(&p["budgetKiB"], true).is_none() {
            push("budget", "error", "容量预算须非负且对应整数个字节");
        }
        if required.is_none()
            && plan["placementMode"] != "layers"
            && !id.starts_with("firmware:")
            && !(plan.get("firmware").is_some() && !param.is_empty())
        {
            push("budget-missing", "pending", "容量预算待填写");
        }
        let selected = array(&p["sectorIds"]);
        let single_sector_only = !param.is_empty()
            || (plan["placementMode"] == "layers"
                && banks
                    .iter()
                    .find(|bank| bank["id"] == p["bankId"])
                    .and_then(|bank| array(&bank["sectors"]).first())
                    .and_then(|sector| sector["sizeKiB"].as_f64())
                    .is_none_or(|kib| kib >= 64.0));
        if single_sector_only && selected.len() > 1 {
            push(
                "single-sector",
                "error",
                "每个固件层或备份用途只能选择一个扇区",
            );
        }
        if text(&p["bankId"]).is_empty() {
            if !selected.is_empty() {
                push("bank-missing", "error", "已选扇区但没有所属 Flash");
            } else if param.is_empty() || required != Some(0) {
                push("unassigned", "pending", "尚未分配一组连续完整擦除扇区");
            }
            continue;
        }
        let Some(bank) = banks.iter().find(|bank| bank["id"] == p["bankId"]) else {
            push("bank-dangling", "error", "引用的 Flash 不存在");
            continue;
        };
        if selected.is_empty() {
            if param.is_empty() || required != Some(0) {
                push("sectors-missing", "pending", "尚未选择连续完整擦除扇区");
            }
            continue;
        }
        let mut spans = Vec::new();
        let mut valid = true;
        for sid in selected {
            let Some(sector) = array(&bank["sectors"]).iter().find(|s| s["id"] == *sid) else {
                push(
                    &format!("sector-dangling-{}", text(sid)),
                    "error",
                    "引用的扇区不存在",
                );
                valid = false;
                continue;
            };
            if sector["reserved"] == true {
                push(
                    &format!("reserved-{}", text(sid)),
                    "error",
                    "占用了保留扇区",
                );
                valid = false;
            }
            if !occupied.insert((text(&bank["id"]), text(sid))) {
                push(
                    &format!("conflict-{}", text(sid)),
                    "error",
                    "多个用途共用了同一擦除扇区",
                );
            }
            if let Some(span) = span(
                bytes(&sector["offsetKiB"], true),
                bytes(&sector["sizeKiB"], false),
            ) {
                spans.push(span);
            } else {
                valid = false;
            }
        }
        spans.sort();
        let contiguous = spans.windows(2).all(|pair| pair[0].1 == pair[1].0);
        if valid && !contiguous {
            push(
                "discontinuous",
                "error",
                "所选扇区不连续, 不能产生一个有效链接区",
            );
        }
        if param.is_empty() && bank["executable"] != true {
            push(
                "not-executable",
                "error",
                "固件不能放入声明为不可执行的 Flash",
            );
        }
        if valid
            && contiguous
            && span(
                address(&bank["baseAddress"]),
                bytes(&bank["sizeKiB"], false),
            )
            .is_some()
            && spans
                .last()
                .is_some_and(|s| Some(s.1) <= bytes(&bank["sizeKiB"], false))
        {
            let capacity: Option<u64> = spans
                .iter()
                .try_fold(0u64, |sum, span| sum.checked_add(span.1 - span.0));
            if capacity
                .zip(required)
                .is_some_and(|(capacity, required)| capacity < required)
            {
                push("capacity", "error", "分区容量低于用途容量预算");
            }
        }
    }
    issues
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    if let Err(error) = check_shape(project) {
        return vec![issue(
            "deployment-format",
            "error",
            "部署配置结构不合法",
            error,
            "hw-platform",
            "",
        )];
    }
    let mut issues = execution(project);
    issues.extend(flash(project));
    issues.extend(ram::validate(project));
    issues
}
