use super::*;
use std::collections::{HashMap, HashSet};
#[path = "equipment.rs"]
mod equipment;
#[path = "versions.rs"]
mod versions;

pub(super) fn required(value: &Value, keys: &[&str], path: &str) -> Result<(), String> {
    super::shape::exact(value, keys, path)?;
    if keys.iter().any(|key| value.get(*key).is_none()) {
        Err(format!("{path} 缺少字段"))
    } else {
        Ok(())
    }
}
pub(super) fn strings(value: &Value, keys: &[&str], path: &str) -> Result<(), String> {
    if keys.iter().any(|key| !value[key].is_string()) {
        Err(format!("{path} 文本字段无效"))
    } else {
        Ok(())
    }
}
pub(super) fn choice(value: &Value, choices: &[&str], path: &str) -> Result<(), String> {
    if choices.contains(&text(value)) {
        Ok(())
    } else {
        Err(format!("{path} 不是允许的选项"))
    }
}
pub(super) fn integer(value: &Value, nullable: bool) -> bool {
    nullable && value.is_null()
        || value
            .as_f64()
            .is_some_and(|v| v.fract() == 0.0 && v.abs() <= 9_007_199_254_740_991.0)
}
fn rows<'a>(value: &'a Value, path: &str) -> Result<&'a [Value], String> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{path} 必须是数组"))
}
pub(super) fn native(project: &Value) -> bool {
    project["build"]["firmwareTarget"] == "neo75h-kw-v1"
        && crate::configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
            == "STM32H745"
        && project["target"]["board"] == "NEO"
}
pub(super) fn check_shape(project: &Value) -> Result<(), String> {
    let design = &project["design"];
    required(
        design,
        &[
            "structures",
            "faults",
            "protocol",
            "moduleContracts",
            "layerInterfaces",
            "privateStructures",
            "schedule",
        ],
        "design",
    )?;
    let ids = array(&catalog()["modules"])
        .iter()
        .map(|m| text(&m["id"]))
        .collect::<Vec<_>>();
    required(&design["moduleContracts"], &ids, "design.moduleContracts")?;
    for id in ids {
        let refs = &design["moduleContracts"][id];
        required(refs, &["input", "output", "state"], "模块结构绑定")?;
        strings(refs, &["input", "output", "state"], "模块结构绑定")?;
    }
    let mut private = HashSet::new();
    for id in rows(&design["privateStructures"], "私有结构")? {
        if text(id).trim().is_empty() || !private.insert(text(id)) {
            return Err("私有结构必须包含互不重复的结构 ID".into());
        }
    }
    for item in rows(&design["structures"], "design.structures")? {
        required(
            item,
            &[
                "id",
                "name",
                "owner",
                "consumers",
                "description",
                "rate",
                "fields",
            ],
            "结构",
        )?;
        strings(item, &["id", "name", "owner", "description"], "结构")?;
        choice(&item["rate"], &["fast", "control", "event"], "结构时序")?;
        if rows(&item["consumers"], "消费模块")?
            .iter()
            .any(|v| !v.is_string())
        {
            return Err("消费模块必须是文本".into());
        }
        for field in rows(&item["fields"], "结构字段")? {
            required(
                field,
                &["id", "name", "type", "count", "unit", "meaning"],
                "结构字段",
            )?;
            strings(field, &["id", "name", "unit", "meaning"], "结构字段")?;
            choice(
                &field["type"],
                &["u8", "i8", "u16", "i16", "u32", "i32", "f32", "bool"],
                "字段类型",
            )?;
            if !integer(&field["count"], false) {
                return Err("字段数量必须是安全整数".into());
            }
        }
    }
    for fault in rows(&design["faults"], "故障表")? {
        let mut keys = vec![
            "id",
            "code",
            "name",
            "source",
            "severity",
            "action",
            "latched",
            "recovery",
            "description",
        ];
        if fault.get("detection").is_some() {
            keys.push("detection");
            let d = &fault["detection"];
            let preset = array(&metadata()["faultPresets"])
                .iter()
                .find(|p| p["id"] == d["kind"])
                .ok_or("故障检测类型无效")?;
            let fields = array(&preset["fields"]);
            let mut keys = vec!["kind"];
            keys.extend(fields.iter().map(|f| text(&f["key"])));
            required(d, &keys, "故障检测")?;
            for field in fields {
                let value = &d[text(&field["key"])];
                if field["type"] == "select" {
                    if !value.is_string() {
                        return Err("故障检测引用格式无效".into());
                    }
                } else if !value.is_null() && value.as_f64().is_none() {
                    return Err("故障检测数值格式无效".into());
                }
            }
        }
        required(fault, &keys, "故障")?;
        strings(fault, &["id", "name", "source", "description"], "故障")?;
        if !integer(&fault["code"], false) || !fault["latched"].is_boolean() {
            return Err("故障码或锁存参数无效".into());
        }
        choice(
            &fault["severity"],
            &["info", "warning", "error", "critical"],
            "故障等级",
        )?;
        choice(
            &fault["action"],
            &["report", "derate", "stop", "brake", "none"],
            "故障动作",
        )?;
        choice(
            &fault["recovery"],
            &["automatic", "command", "power_cycle"],
            "故障恢复",
        )?;
    }
    let p = &design["protocol"];
    super::shape::exact(
        p,
        &[
            "transport",
            "version",
            "byteOrder",
            "nodeId",
            "bitrate",
            "dataBitrate",
            "timeoutMs",
            "integrity",
            "messages",
        ],
        "应用协议",
    )?;
    for req_key in [
        "transport",
        "version",
        "byteOrder",
        "nodeId",
        "bitrate",
        "timeoutMs",
        "integrity",
        "messages",
    ] {
        if p.get(req_key).is_none() {
            return Err("应用协议 缺少字段".into());
        }
    }
    if let Some(db) = p.get("dataBitrate")
        && !integer(db, true)
    {
        return Err("协议数值参数无效".into());
    }
    choice(
        &p["transport"],
        &["unselected", "can", "canfd", "uart", "ethercat", "ethernet", "shared_memory"],
        "传输方式",
    )?;
    choice(&p["byteOrder"], &["little", "big"], "字节序")?;
    choice(
        &p["integrity"],
        &["unselected", "transport_crc", "crc16_ccitt"],
        "完整性",
    )?;
    if !integer(&p["version"], false)
        || !integer(&p["nodeId"], true)
        || !integer(&p["bitrate"], true)
        || !p["timeoutMs"].is_null() && p["timeoutMs"].as_f64().is_none()
    {
        return Err("协议数值参数无效".into());
    }
    for item in rows(&p["messages"], "消息表")? {
        required(
            item,
            &[
                "id",
                "opcode",
                "name",
                "direction",
                "payload",
                "periodMs",
                "ack",
                "description",
            ],
            "消息",
        )?;
        strings(item, &["id", "name", "payload", "description"], "消息")?;
        choice(
            &item["direction"],
            &["command", "telemetry", "response"],
            "消息方向",
        )?;
        if !integer(&item["opcode"], false)
            || !item["ack"].is_boolean()
            || !item["periodMs"].is_null() && item["periodMs"].as_f64().is_none()
        {
            return Err("消息数值或确认参数无效".into());
        }
    }
    for item in rows(&design["layerInterfaces"], "层间接口")? {
        required(
            item,
            &[
                "id",
                "name",
                "fromModule",
                "toModule",
                "sourceStructure",
                "targetStructure",
                "rate",
                "handoff",
                "version",
                "notes",
                "fieldMap",
            ],
            "层间接口",
        )?;
        strings(
            item,
            &[
                "id",
                "name",
                "fromModule",
                "toModule",
                "sourceStructure",
                "targetStructure",
                "version",
                "notes",
            ],
            "层间接口",
        )?;
        choice(
            &item["rate"],
            &["unselected", "fast", "control", "background", "event"],
            "接口时序",
        )?;
        choice(
            &item["handoff"],
            &["unselected", "snapshot", "queue", "call"],
            "接口交接",
        )?;
        for mapping in rows(&item["fieldMap"], "接口映射")? {
            required(mapping, &["id", "sourceField", "targetField"], "接口映射")?;
            strings(mapping, &["id", "sourceField", "targetField"], "接口映射")?;
        }
    }
    let commissioning = &project["commissioning"];
    required(commissioning, &["checks"], "commissioning")?;
    super::shape::exact(
        &commissioning["checks"],
        &["build", "timing", "trip", "calibration", "closed_loop"],
        "commissioning.checks",
    )?;
    for record in commissioning["checks"].as_object().unwrap().values() {
        required(
            record,
            &["status", "note", "fingerprint", "updatedAt"],
            "检查记录",
        )?;
        strings(record, &["note", "fingerprint", "updatedAt"], "检查记录")?;
        choice(
            &record["status"],
            &["pending", "passed", "failed"],
            "检查状态",
        )?;
    }
    equipment::check_shape(project)?;
    versions::check_shape(project)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add(
    issues: &mut Vec<Value>,
    prefix: &str,
    id: &str,
    level: &str,
    title: &str,
    message: impl Into<String>,
    page: &str,
    module: &str,
    item: &str,
) {
    let mut value = issue(&format!("{prefix}-{id}"), level, title, message, module, "");
    value["designPage"] = page.into();
    if !item.is_empty() {
        value["itemId"] = item.into();
    }
    issues.push(value);
}
fn duplicate(
    issues: &mut Vec<Value>,
    items: &[Value],
    key: &str,
    page: &str,
    label: &str,
    prefix: &str,
    owner: &str,
) {
    let mut seen = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let value = if item[key].is_string() {
            text(&item[key]).trim().to_owned()
        } else {
            item[key].to_string()
        };
        let target = if owner.is_empty() {
            text(&item["id"])
        } else {
            owner
        };
        if value.is_empty() {
            add(
                issues,
                "design",
                &format!("{prefix}-{key}-empty-{index}"),
                "pending",
                &format!("{label}待填写"),
                "空白字段表示设计尚未完成",
                page,
                "",
                target,
            );
        } else if !seen.insert(value.clone()) {
            add(
                issues,
                "design",
                &format!("{prefix}-{key}-duplicate-{index}"),
                "error",
                &format!("{label}重复"),
                format!("重复值: {value}. 请分配唯一值"),
                page,
                "",
                target,
            );
        }
    }
}
fn module_ref(
    issues: &mut Vec<Value>,
    value: &str,
    label: &str,
    page: &str,
    id: &str,
    suffix: &str,
) {
    if value.is_empty() {
        add(
            issues,
            "design",
            &format!("{suffix}-missing"),
            "pending",
            &format!("{label}待确定"),
            "请选择已定义的模块",
            page,
            "",
            id,
        );
    } else if !array(&catalog()["modules"])
        .iter()
        .any(|m| m["id"] == value)
    {
        add(
            issues,
            "design",
            &format!("{suffix}-unknown"),
            "error",
            &format!("{label}不存在"),
            format!("未定义模块: {value}"),
            page,
            "",
            id,
        );
    }
}
fn structure_size(structure: &Value) -> Option<u64> {
    let fields = structure["fields"].as_array()?;
    let mut size = 0u64;
    for field in fields {
        let bytes = match text(&field["type"]) {
            "u8" | "i8" | "bool" => 1,
            "u16" | "i16" => 2,
            "u32" | "i32" | "f32" => 4,
            _ => return None,
        };
        let count = field["count"].as_u64().filter(|v| *v > 0)?;
        size = size.checked_add(count.checked_mul(bytes)?)?;
        if size > 9_007_199_254_740_991 {
            return None;
        }
    }
    Some(size)
}
fn design(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let design = &project["design"];
    let structures = array(&design["structures"]);
    let faults = array(&design["faults"]);
    let protocol = &design["protocol"];
    let mut module_ids: HashSet<&str> = design["moduleContracts"]
        .as_object()
        .into_iter()
        .flat_map(|map| map.values())
        .flat_map(|refs| ["input", "output", "state"].map(|role| text(&refs[role])))
        .collect();
    module_ids.extend(array(&design["privateStructures"]).iter().map(text));
    if structures.is_empty() {
        add(
            &mut issues,
            "design",
            "structures-empty",
            "pending",
            "接口结构尚未设计",
            "至少明确层间传递的数据及所有权",
            "structures",
            "",
            "",
        );
    }
    duplicate(
        &mut issues,
        structures,
        "id",
        "structures",
        "结构 ID",
        "structure",
        "",
    );
    duplicate(
        &mut issues,
        structures,
        "name",
        "structures",
        "结构名称",
        "structure",
        "",
    );
    for (i, s) in structures.iter().enumerate() {
        let prefix = format!("structure-{i}");
        let id = text(&s["id"]);
        module_ref(
            &mut issues,
            text(&s["owner"]),
            "结构所有者",
            "structures",
            id,
            &format!("{prefix}-owner"),
        );
        for (n, c) in array(&s["consumers"]).iter().enumerate() {
            module_ref(
                &mut issues,
                text(c),
                "消费模块",
                "structures",
                id,
                &format!("{prefix}-consumer-{n}"),
            );
        }
        if array(&s["consumers"])
            .iter()
            .map(text)
            .collect::<HashSet<_>>()
            .len()
            != array(&s["consumers"]).len()
        {
            add(
                &mut issues,
                "design",
                &format!("{prefix}-consumers-duplicate"),
                "warning",
                "消费模块重复",
                "同一结构不需要重复列出相同消费模块",
                "structures",
                "",
                id,
            );
        }
        let fields = array(&s["fields"]);
        if fields.is_empty() && !module_ids.contains(id) {
            add(
                &mut issues,
                "design",
                &format!("{prefix}-fields-empty"),
                "pending",
                "结构字段待设计",
                "空结构无法估算载荷或约定数据语义",
                "structures",
                "",
                id,
            );
        }
        duplicate(
            &mut issues,
            fields,
            "id",
            "structures",
            "字段 ID",
            &format!("{prefix}-field"),
            id,
        );
        duplicate(
            &mut issues,
            fields,
            "name",
            "structures",
            "字段名称",
            &format!("{prefix}-field"),
            id,
        );
        for (n, f) in fields.iter().enumerate() {
            if f["count"].as_i64().unwrap_or(0) < 1 {
                add(
                    &mut issues,
                    "design",
                    &format!("{prefix}-field-{n}-count"),
                    "error",
                    "字段数量必须为正整数",
                    "字段的元素数量无效",
                    "structures",
                    "",
                    id,
                );
            }
            if text(&f["meaning"]).trim().is_empty() {
                add(
                    &mut issues,
                    "design",
                    &format!("{prefix}-field-{n}-meaning"),
                    "pending",
                    "字段含义待说明",
                    format!("请说明 {} 的有效性, 坐标或数值含义", text(&f["name"])),
                    "structures",
                    "",
                    id,
                );
            }
        }
        if structure_size(s).is_none() {
            add(
                &mut issues,
                "design",
                &format!("{prefix}-size"),
                "error",
                "载荷大小无法估算",
                "请检查字段数量及总量是否为安全整数",
                "structures",
                "",
                id,
            );
        }
    }
    for (key, label) in [("id", "故障 ID"), ("code", "错误码"), ("name", "故障名称")] {
        duplicate(&mut issues, faults, key, "faults", label, "fault", "");
    }
    for (i, f) in faults.iter().enumerate() {
        let prefix = format!("fault-{i}");
        let id = text(&f["id"]);
        module_ref(
            &mut issues,
            text(&f["source"]),
            "故障来源",
            "faults",
            id,
            &format!("{prefix}-source"),
        );
        if f["code"].as_i64().is_some_and(|n| n < 0) {
            add(
                &mut issues,
                "design",
                &format!("{prefix}-code-negative"),
                "error",
                "错误码不能为负数",
                "请使用非负整数错误码",
                "faults",
                "",
                id,
            );
        }
        if f["severity"] == "critical" && f["action"] == "report" {
            add(
                &mut issues,
                "design",
                &format!("{prefix}-critical-report"),
                "error",
                "关键故障不能仅上报",
                "关键故障需要明确停止或关断动作",
                "faults",
                "",
                id,
            );
        }
    }
    let comms = parameters(project, "app-communication");
    if native(project)
        || !enabled(project, "app-communication")
        || !array(&comms["buses"])
            .iter()
            .any(|bus| bus["id"] == comms["protocolBusId"])
    {
        return issues;
    }
    let mut report = |id: &str, level: &str, title: &str, message: String| {
        add(
            &mut issues,
            "design",
            id,
            level,
            title,
            message,
            "protocol",
            "",
            "",
        )
    };
    if protocol["transport"] == "unselected" {
        report(
            "protocol-transport",
            "pending",
            "通信传输方式待确定",
            "通信模块启用后, 需要选择传输方式并定义总线帧与传输适配".into(),
        );
    } else {
        if !known(&comms["bus"]) {
            report(
                "protocol-module-bus",
                "pending",
                "应用总线选择待确定",
                "协议传输方式与应用通信配置须保持一致".into(),
            );
        } else if comms["bus"] != protocol["transport"] {
            report(
                "protocol-bus-mismatch",
                "error",
                "通信传输方式不一致",
                "协议传输方式与应用总线不一致".into(),
            );
        }
        for key in ["nodeId", "bitrate", "timeoutMs"] {
            if protocol[key].is_null() {
                report(
                    &format!("protocol-{key}"),
                    "pending",
                    "通信参数待确定",
                    format!("{key} 尚未定义; 不会以零代替未知值"),
                );
            }
        }
        if protocol["integrity"] == "unselected" {
            report(
                "protocol-integrity",
                "pending",
                "完整性策略待确定",
                "需定义传输层 CRC 或应用校验".into(),
            );
        }
        if protocol["transport"] == "uart" && protocol["integrity"] == "transport_crc" {
            report(
                "protocol-uart-integrity",
                "error",
                "UART 需要应用完整性方案",
                "普通 UART 不提供整条应用消息 CRC".into(),
            );
        }
        if let (Some(c_ms), Some(p_ms)) = (comms["timeoutMs"].as_f64(), protocol["timeoutMs"].as_f64())
            && (c_ms - p_ms).abs() > 1e-6
        {
            report(
                "protocol-timeout-mismatch",
                "error",
                "命令超时定义不一致",
                "协议命令超时与应用通信模块应一致".into(),
            );
        }
    }
    if protocol["version"].as_i64().unwrap_or(0) < 1 {
        report(
            "protocol-version",
            "error",
            "协议版本应为正整数",
            "协议版本是应用格式标识".into(),
        );
    }
    if protocol["nodeId"].as_i64().is_some_and(|n| n < 0) {
        report(
            "protocol-node-negative",
            "error",
            "节点编号不能为负数",
            "节点编号须为非负整数".into(),
        );
    }
    for key in ["bitrate", "timeoutMs"] {
        if protocol[key].as_f64().is_some_and(|n| n <= 0.0) {
            report(
                &format!("protocol-{key}-positive"),
                "error",
                "通信参数必须大于零",
                format!("{key} 的零值不能代表尚未确定"),
            );
        }
    }
    if protocol["integrity"] == "crc16_ccitt" {
        report(
            "protocol-crc-definition",
            "pending",
            "CRC 参数与覆盖范围待约定",
            "需明确初值, 反射, 异或输出, 字节序及覆盖范围".into(),
        );
    }
    if array(&protocol["messages"]).is_empty() {
        report(
            "messages-empty",
            "pending",
            "应用消息尚未设计",
            "请定义命令, 反馈或事件载荷".into(),
        );
    }
    for (key, label) in [
        ("id", "消息 ID"),
        ("opcode", "操作码"),
        ("name", "消息名称"),
    ] {
        duplicate(
            &mut issues,
            array(&protocol["messages"]),
            key,
            "protocol",
            label,
            "message",
            "",
        );
    }
    for (i, msg) in array(&protocol["messages"]).iter().enumerate() {
        let mut report = |suffix: &str, level: &str, title: &str, message: &str| {
            add(
                &mut issues,
                "design",
                &format!("message-{i}-{suffix}"),
                level,
                title,
                message,
                "protocol",
                "",
                text(&msg["id"]),
            )
        };
        if msg["opcode"].as_i64().is_some_and(|n| n < 0) {
            report(
                "opcode-negative",
                "error",
                "操作码不能为负数",
                "操作码编码宽度需在传输适配中约定",
            );
        }
        let payload = structures.iter().find(|s| s["id"] == msg["payload"]);
        if text(&msg["payload"]).is_empty() {
            report(
                "payload-missing",
                "pending",
                "消息载荷待确定",
                "请引用一个数据结构",
            );
        } else if payload.is_none() {
            report(
                "payload-unknown",
                "error",
                "消息引用了不存在的结构",
                "恢复或重新指定载荷结构",
            );
        }
        if msg["periodMs"].as_f64().is_some_and(|n| n <= 0.0) {
            report(
                "period-positive",
                "error",
                "消息周期必须大于零",
                "未知周期保留 null",
            );
        }
        let limit = match text(&protocol["transport"]) {
            "can" => Some(8),
            "canfd" => Some(64),
            _ => None,
        };
        if let (Some(limit), Some(size)) = (limit, payload.and_then(structure_size))
            && size > limit
        {
            report(
                "payload-limit",
                "error",
                "应用载荷超过单帧数据容量",
                "需要拆分消息或设计分片",
            );
        }
    }
    add(
        &mut issues,
        "design",
        "protocol-draft",
        "info",
        "应用消息草案, 尚无传输实现",
        "字节数按紧凑字段估计, 不代表 C 内存布局或标准 CAN 帧",
        "protocol",
        "",
        "",
    );
    issues
}

fn field_reference(structure: &Value, reference: &str) -> Option<Value> {
    let (id, index) = if let Some((id, tail)) = reference.rsplit_once('[') {
        (id, Some(tail.strip_suffix(']')?.parse::<u64>().ok()?))
    } else {
        (reference, None)
    };
    let matches = array(&structure["fields"])
        .iter()
        .filter(|f| f["id"] == id)
        .collect::<Vec<_>>();
    if matches.len() != 1 {
        return None;
    }
    let mut field = matches[0].clone();
    if let Some(index) = index {
        let count = field["count"].as_u64()?;
        if count <= 1 || index >= count {
            return None;
        }
        field["elementOf"] = id.into();
        field["index"] = index.into();
        field["id"] = reference.into();
        field["name"] = format!("{}[{index}]", text(&field["name"])).into();
        field["count"] = 1.into();
        if structure["owner"] == "hw-drivers" && matches[0]["name"] == "value" && index < 2 {
            field["unit"] = "rad".into();
        }
    }
    Some(field)
}
fn external_input(project: &Value, module: &str, field: &str) -> bool {
    metadata()["externalInputs"][module].get(field).is_some()
        || matches!(module, "app-control" | "app-fault")
            && parameters(project, "app-control")["commandSource"] == "local"
            && matches!(field, "requested_iq" | "command_valid")
        || native(project)
            && (module == "app-state" && field == "controlword"
                || module == "app-control"
                    && (matches!(
                        field,
                        "dynamic_pid"
                            | "dynamic_pd"
                            | "pd_kp"
                            | "pd_kd"
                            | "mode"
                            | "requested_position"
                            | "requested_torque"
                            | "joint_position"
                            | "load_torque"
                            | "torque_valid"
                    ) || ["speed_", "position_", "torque_"].iter().any(|prefix| {
                        field
                            .strip_prefix(prefix)
                            .is_some_and(|s| matches!(s, "kp" | "ki" | "kd"))
                    })))
}
fn module_contracts(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let design = &project["design"];
    let modules = array(&catalog()["modules"]);
    let structures: HashMap<_, _> = array(&design["structures"])
        .iter()
        .map(|s| (text(&s["id"]), s))
        .collect();
    let state: HashSet<_> = modules
        .iter()
        .map(|m| text(&design["moduleContracts"][text(&m["id"])]["state"]))
        .chain(array(&design["privateStructures"]).iter().map(text))
        .collect();
    let mut claimed = HashSet::new();
    for module in modules {
        let id = text(&module["id"]);
        let mut empty = Vec::new();
        for role in ["input", "output", "state"] {
            let reference = text(&design["moduleContracts"][id][role]);
            let prefix = format!("{id}-{role}");
            let mut report = |suffix: &str, level: &str, title: &str, message: &str| {
                add(
                    &mut issues,
                    "contract",
                    &format!("{prefix}-{suffix}"),
                    level,
                    title,
                    message,
                    "structures",
                    id,
                    reference,
                )
            };
            if reference.trim().is_empty() {
                report(
                    "missing",
                    "pending",
                    "模块结构待指定",
                    "请引用本模块拥有的独立结构",
                );
                continue;
            }
            if !claimed.insert(reference) {
                report(
                    "shared",
                    "error",
                    "模块角色不能共用同一结构",
                    "每个模块的输入, 输出和状态需要独立定义",
                );
            }
            let Some(s) = structures.get(reference) else {
                report(
                    "unknown",
                    "error",
                    "模块结构不存在",
                    "保留引用已失效, 请恢复或重新指定",
                );
                continue;
            };
            if s["owner"] != id {
                report(
                    "owner",
                    "error",
                    "模块结构所有者不一致",
                    "结构必须由该模块拥有",
                );
            }
            if array(&s["fields"]).is_empty() {
                empty.push(role);
            }
            if role == "state" && array(&s["consumers"]).iter().any(|c| c != id) {
                report(
                    "exposed",
                    "error",
                    "内部状态不能跨模块暴露",
                    "通过本模块输出结构发布数据",
                );
            }
        }
        if !empty.is_empty() && enabled(project, id) {
            add(
                &mut issues,
                "contract",
                &format!("{id}-fields"),
                "pending",
                "模块结构字段待设计",
                "请载入模块字段或完成数据定义",
                "structures",
                id,
                text(&design["moduleContracts"][id][empty[0]]),
            );
        }
    }
    for (i, reference) in array(&design["privateStructures"]).iter().enumerate() {
        let id = text(reference);
        let mut report = |suffix: &str, message: &str, module: &str| {
            add(
                &mut issues,
                "contract",
                &format!("private-{i}-{suffix}"),
                "error",
                "兼容状态结构检查",
                message,
                "structures",
                module,
                id,
            )
        };
        let Some(s) = structures.get(id) else {
            report("unknown", "保留的私有结构引用已失效", "");
            continue;
        };
        let owner = text(&s["owner"]);
        if !modules.iter().any(|m| m["id"] == owner) {
            report("owner", "私有状态需要归属于现有模块", owner);
        }
        if array(&s["consumers"]).iter().any(|c| c != owner) {
            report("exposed", "旧状态结构仅供所属模块内部使用", owner);
        }
        if modules.iter().any(|m| {
            ["input", "output"]
                .iter()
                .any(|role| design["moduleContracts"][text(&m["id"])][*role] == id)
        }) {
            report("role", "私有状态不能同时绑定输入或输出", owner);
        }
    }
    for (i, message) in array(&design["protocol"]["messages"]).iter().enumerate() {
        if state.contains(text(&message["payload"])) {
            add(
                &mut issues,
                "contract",
                &format!("message-{i}-state"),
                "error",
                "内部状态不能作为通信载荷",
                "通过模块输出结构发布需要传输的数据",
                "protocol",
                "",
                text(&message["id"]),
            );
        }
    }
    let mut ids = HashSet::new();
    let mut writers: HashMap<String, Vec<Option<u64>>> = HashMap::new();
    for (i, item) in array(&design["layerInterfaces"]).iter().enumerate() {
        let mut report = |suffix: &str, level: &str, title: &str, message: String| {
            add(
                &mut issues,
                "contract",
                &format!("interface-{i}-{suffix}"),
                level,
                title,
                message,
                "interfaces",
                "",
                text(&item["id"]),
            )
        };
        let id = text(&item["id"]);
        if id.trim().is_empty() {
            report(
                "id",
                "pending",
                "接口 ID 待填写",
                "接口需要唯一的引用标识".into(),
            );
        } else if !ids.insert(id) {
            report(
                "id",
                "error",
                "接口 ID 重复",
                format!("重复接口 ID: {id}"),
            );
        }
        for (key, label) in [("name", "接口名称"), ("version", "接口版本")] {
            if text(&item[key]).trim().is_empty() {
                report(
                    key,
                    "pending",
                    &format!("{label}待填写"),
                    "填写可区分此数据交接的标识".into(),
                );
            }
        }
        for key in ["rate", "handoff"] {
            if item[key] == "unselected" {
                report(
                    key,
                    "pending",
                    "接口交接参数待配置",
                    "明确更新时序和交接方式".into(),
                );
            }
        }
        let from = text(&item["fromModule"]);
        let to = text(&item["toModule"]);
        for (key, id) in [("fromModule", from), ("toModule", to)] {
            if id.trim().is_empty() {
                report(
                    key,
                    "pending",
                    "接口模块待选择",
                    "请选择已定义的模块".into(),
                );
            } else if !modules.iter().any(|m| m["id"] == id) {
                report(
                    key,
                    "error",
                    "接口模块不存在",
                    format!("未定义模块: {id}"),
                );
            } else if key == "fromModule" && !enabled(project, id) && enabled(project, to) {
                report(
                    "fromModule-excluded",
                    "warning",
                    "源模块未编译包含",
                    "启用源模块或调整接口".into(),
                );
            }
        }
        if !from.is_empty() && from == to && modules.iter().any(|m| m["id"] == from) {
            report(
                "same-module",
                "error",
                "接口需要连接不同模块",
                "同一模块内部使用本地状态与调用".into(),
            );
        }
        for (side, module, role, key) in [
            ("source", from, "output", "sourceStructure"),
            ("target", to, "input", "targetStructure"),
        ] {
            let reference = text(&item[key]);
            if reference.trim().is_empty() {
                report(
                    &format!("{side}-missing"),
                    "pending",
                    "接口结构待选择",
                    "请选择对应模块结构".into(),
                );
            } else if !structures.contains_key(reference) {
                report(
                    &format!("{side}-unknown"),
                    "error",
                    "接口结构不存在",
                    "恢复或重新指定结构".into(),
                );
            }
            if state.contains(reference) && !reference.is_empty() {
                report(
                    &format!("{side}-state"),
                    "error",
                    "内部状态不能作为层间端点",
                    "源模块输出交给目标模块输入".into(),
                );
            }
            if !reference.is_empty()
                && modules.iter().any(|m| m["id"] == module)
                && design["moduleContracts"][module][role] != reference
            {
                report(
                    &format!("{side}-role"),
                    "error",
                    "接口结构不属于所选角色",
                    "使用模块已定义的输入或输出结构".into(),
                );
            }
        }
        let mut mapping_ids = HashSet::new();
        let mut targets = HashSet::new();
        for (n, mapping) in array(&item["fieldMap"]).iter().enumerate() {
            let at = format!("map-{n}");
            let mid = text(&mapping["id"]);
            if mid.trim().is_empty() {
                report(
                    &format!("{at}-id"),
                    "pending",
                    "字段映射 ID 待填写",
                    "每条字段映射需要唯一标识".into(),
                );
            } else if !mapping_ids.insert(mid) {
                report(
                    &format!("{at}-id"),
                    "error",
                    "字段映射 ID 重复",
                    "请使用唯一标识".into(),
                );
            }
            let mut found = [None, None];
            for (index, side, key, structure_key) in [
                (0, "source", "sourceField", "sourceStructure"),
                (1, "target", "targetField", "targetStructure"),
            ] {
                let reference = text(&mapping[key]);
                if reference.trim().is_empty() {
                    report(
                        &format!("{at}-{side}-missing"),
                        "pending",
                        "映射字段待选择",
                        "字段按 ID 精确引用".into(),
                    );
                    continue;
                }
                let Some(structure) = structures.get(text(&item[structure_key])) else {
                    continue;
                };
                found[index] = field_reference(structure, reference);
                let Some(field) = &found[index] else {
                    report(
                        &format!("{at}-{side}-unknown"),
                        "error",
                        "字段引用无效",
                        format!("{reference} 不存在, ID 重复或数组下标越界"),
                    );
                    continue;
                };
                if index == 1 {
                    if !targets.insert(reference) {
                        report(
                            &format!("{at}-duplicate-target"),
                            "error",
                            "目标字段被重复映射",
                            "目标字段需要唯一数据来源".into(),
                        );
                    }
                    if enabled(project, from) && enabled(project, to) {
                        let key = format!(
                            "{}:{}",
                            text(&item["targetStructure"]),
                            field
                                .get("elementOf")
                                .map(text)
                                .unwrap_or_else(|| text(&field["id"]))
                        );
                        let existing = writers.entry(key).or_default();
                        let index = field["index"].as_u64();
                        if existing
                            .iter()
                            .any(|other| other.is_none() || index.is_none() || *other == index)
                        {
                            report(
                                &format!("{at}-multiple-writers"),
                                "error",
                                "目标字段有多个数据来源",
                                "请明确唯一来源或先进行仲裁".into(),
                            );
                        }
                        existing.push(index);
                    }
                }
            }
            if let (Some(source), Some(target)) = (&found[0], &found[1]) {
                for (key, label) in [("type", "类型"), ("count", "数量")] {
                    if source[key] != target[key] {
                        report(
                            &format!("{at}-{key}"),
                            "error",
                            &format!("映射字段{label}不一致"),
                            "需要显式匹配字段格式".into(),
                        );
                    }
                }
                let canon = |v: &Value| {
                    let s = text(v);
                    if matches!(s, "μs" | "µs") {
                        "us".to_owned()
                    } else {
                        s.to_owned()
                    }
                };
                if canon(&source["unit"]) != canon(&target["unit"]) {
                    report(
                        &format!("{at}-unit"),
                        "warning",
                        "映射字段单位不一致",
                        "需确认单位并明确换算".into(),
                    );
                }
            }
        }
        if array(&item["fieldMap"]).is_empty() {
            report(
                "unmapped",
                "pending",
                "接口尚未映射字段",
                "选择需要传递的字段".into(),
            );
        }
    }
    for module in modules {
        let id = text(&module["id"]);
        if !enabled(project, id) {
            continue;
        }
        let reference = text(&design["moduleContracts"][id]["input"]);
        let Some(input) = structures.get(reference) else {
            continue;
        };
        let missing = array(&input["fields"])
            .iter()
            .filter(|field| {
                if external_input(project, id, text(&field["name"])) {
                    return false;
                }
                let refs = writers.get(&format!("{reference}:{}", text(&field["id"])));
                !refs.is_some_and(|refs| {
                    refs.iter().any(Option::is_none)
                        || refs.iter().filter_map(|v| *v).collect::<HashSet<_>>().len()
                            >= field["count"].as_u64().unwrap_or(0) as usize
                })
            })
            .map(|field| text(&field["name"]))
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            add(
                &mut issues,
                "contract",
                &format!("{id}-unmapped"),
                "pending",
                &format!("{}输入来源待配置", text(&module["title"])),
                format!(
                    "待连接: {}. 输入可以来自多个模块, 各字段需要明确来源",
                    missing.join(",")
                ),
                "structures",
                id,
                reference,
            );
        }
    }
    issues
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let mut issues = design(project);
    issues.extend(module_contracts(project));
    issues.extend(equipment::validate(project));
    issues.extend(versions::validate(project));
    issues
}
