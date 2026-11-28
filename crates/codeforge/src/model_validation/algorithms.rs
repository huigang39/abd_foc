use super::*;
use crate::runtime_configuration::{
    child_visible, fixed_children, fixed_function, legacy_child, legacy_consumers,
};
use std::collections::{HashMap, HashSet};
const MODULES: &[&str] = &["alg-observer", "alg-filter", "alg-compensator"];
fn repeatable(child: &Value) -> bool {
    matches!(text(&child["type"]), "pll" | "low_pass" | "notch")
}
fn nodes(project: &Value) -> Vec<(&'static str, Value)> {
    MODULES
        .iter()
        .flat_map(|module| {
            fixed_children(project, module)
                .into_iter()
                .map(|child| (*module, child))
        })
        .collect()
}
fn saved(project: &Value) -> Vec<(&'static str, &Value)> {
    MODULES
        .iter()
        .flat_map(|module| {
            array(&parameters(project, module)["children"])
                .iter()
                .map(|child| (*module, child))
        })
        .collect()
}
fn fixed_definition(child: &Value) -> Option<&'static Value> {
    array(&metadata()["fixedFunctions"])
        .iter()
        .find(|d| d["id"] == child["type"])
}
fn inputs(child: &Value) -> Vec<Value> {
    if let Some(definition) = fixed_definition(child) {
        return array(&definition["inputs"]).to_vec();
    }
    let defaults = &metadata()["childDesigns"][text(&child["type"])]["defaults"];
    ["source", "secondary"]
        .iter()
        .filter_map(|key| {
            child["routing"]
                .get(*key)
                .or_else(|| defaults.get(*key))
                .map(|value| json!({"key":key,"reference":value}))
        })
        .collect()
}
fn resolve(project: &Value, reference: &str, visited: &mut HashSet<String>) -> Option<Value> {
    if let Some(s) = array(&metadata()["signals"])
        .iter()
        .find(|s| s["id"] == reference)
    {
        let mut signal = s.clone();
        signal["type"] = "f32".into();
        signal["count"] = s.get("count").cloned().unwrap_or(1.into());
        if signal.get("module").is_none() && !signal["child"].is_null() {
            signal["module"] = "alg-observer".into();
        }
        signal["childId"] = if let Some(function) = s["fixedFunction"].as_str() {
            saved(project)
                .into_iter()
                .find(|(module, child)| {
                    *module == text(&s["module"])
                        && child["compiled"] == true
                        && fixed_function(child).is_some_and(|d| d["id"] == function)
                })
                .map(|(_, child)| child["id"].clone())
                .unwrap_or_else(|| s["child"].clone())
        } else {
            s["child"].clone()
        };
        return Some(signal);
    }
    let (id, port) = reference.strip_prefix("instance:")?.rsplit_once(':')?;
    let (module, child) = saved(project)
        .into_iter()
        .find(|(_, c)| c["id"] == id && repeatable(c))?;
    if !(if child["type"] == "pll" {
        matches!(port, "angle" | "speed")
    } else {
        port == "output"
    }) {
        return None;
    }
    let mut result = json!({"id":reference,"module":module,"childId":id,"childType":child["type"],"type":"f32","count":1,"quantity":null,"unit":""});
    if !visited.insert(id.into()) {
        result["cycle"] = true.into();
        return Some(result);
    }
    let source = resolve(project, text(&child["routing"]["source"]), visited);
    visited.remove(id);
    let Some(source) = source else {
        return Some(result);
    };
    if source["cycle"] == true {
        result["cycle"] = true.into();
        return Some(result);
    }
    if source["quantity"].is_null() || source["count"] != 1 {
        return Some(result);
    }
    let speed = match text(&source["quantity"]) {
        "motor-angle" => "motor-speed",
        "output-angle" => "output-speed",
        "electrical-angle" => "electrical-speed",
        _ => "",
    };
    if child["type"] == "pll" && speed.is_empty() {
        return Some(result);
    }
    result["quantity"] = if port == "speed" {
        speed.into()
    } else {
        source["quantity"].clone()
    };
    result["unit"] = if port == "speed" {
        "rad/s".into()
    } else {
        source["unit"].clone()
    };
    Some(result)
}
fn signal(project: &Value, reference: &str) -> Option<Value> {
    resolve(project, reference, &mut HashSet::new())
}
fn compatible(signal: &Value, child: &Value, input: &Value) -> bool {
    if signal["quantity"].is_null() || signal["cycle"] == true {
        return false;
    }
    if input.get("quantity").is_some() {
        return signal["id"] == input["reference"]
            && signal["type"] == "f32"
            && signal["count"] == 1
            && signal["quantity"] == input["quantity"]
            && signal["unit"] == input["unit"];
    }
    let spec = &metadata()["childDesigns"][text(&child["type"])];
    if spec.is_null() {
        return false;
    }
    if (spec["scalar"] == true || child["type"] == "pll") && signal["count"] != 1 {
        return false;
    }
    if spec["scalar"] == true
        && matches!(
            text(&signal["quantity"]),
            "motor-angle" | "output-angle" | "electrical-angle"
        )
    {
        return false;
    }
    (spec["scalar"] == true
        || array(&spec["quantities"]).contains(&signal["quantity"])
        || spec["quantity"] == signal["quantity"])
        && (spec.get("sourceIds").is_none() || array(&spec["sourceIds"]).contains(&signal["id"]))
}
fn receiving(resource: &Value) -> bool {
    let pins = &resource["pins"];
    let configured = |value: &Value| known(value) && value != "none";
    if resource["kind"] == "adc" {
        return pins.as_object().is_some_and(|pins| {
            pins.iter().any(|(key, value)| {
                (key.starts_with("INP") || key.starts_with("INN"))
                    && key[3..].bytes().all(|b| b.is_ascii_digit())
                    && configured(value)
            })
        });
    }
    let keys: &[&str] = match text(&resource["kind"]) {
        "uart" => &["RX"],
        "spi" => &["SCK", "MISO"],
        "i2c" => &["SCL", "SDA"],
        "can" => &["RX"],
        "timer" => &["CH1", "CH2"],
        _ => &[],
    };
    !keys.is_empty() && keys.iter().all(|key| configured(&pins[*key]))
}
fn sensor_configured(project: &Value, role: &str) -> bool {
    if !running(project, "bsp-drivers") || !enabled(project, "bsp-peripherals") {
        return false;
    }
    let (prefix, capability) = match role {
        "motor" => ("motorEncoder", "encoderCapability"),
        "output" => ("outputEncoder", "outputEncoderCapability"),
        "torque" => ("torqueSensor", "torqueCapability"),
        _ => return false,
    };
    let p = parameters(project, "bsp-drivers");
    if p[capability] != "present"
        || !known(&p[format!("{prefix}Model")])
        || role != "torque" && p[format!("{prefix}AngleDomain")] == "electrical"
    {
        return false;
    }
    let builtin =
        crate::runtime_configuration::builtin_interface(prefix, text(&p[format!("{prefix}Model")]));
    let interface = if builtin.is_empty() {
        text(&p[format!("{prefix}Interface")])
    } else {
        &builtin
    };
    array(&parameters(project, "bsp-peripherals")["resources"])
        .iter()
        .any(|r| {
            r["id"] == p[format!("{prefix}Resource")]
                && match interface {
                    "rs485" => r["kind"] == "uart",
                    "ssi" | "biss" => r["kind"] == "spi",
                    _ => r["kind"] == interface,
                }
                && receiving(r)
        })
}
fn sampling_configured(project: &Value, preset: &str) -> bool {
    if !running(project, "bsp-peripherals") {
        return false;
    }
    let resources = array(&parameters(project, "bsp-peripherals")["resources"])
        .iter()
        .filter(|r| r["kind"] == "adc" && r["preset"] == preset)
        .collect::<Vec<_>>();
    !resources.is_empty()
        && if preset == "phase-current" {
            resources
                .iter()
                .all(|r| known(&r["instance"]) && receiving(r))
        } else {
            resources
                .iter()
                .any(|r| known(&r["instance"]) && receiving(r))
        }
}
pub(super) fn available(project: &Value, reference: &str, visited: &mut HashSet<String>) -> bool {
    if !visited.insert(reference.into()) {
        return false;
    }
    let result = (|| {
        let s = signal(project, reference)?;
        if s["quantity"].is_null() || s["cycle"] == true || !running(project, text(&s["module"])) {
            return None;
        }
        if let Some(id) = s["childId"].as_str() {
            let (_, child) = saved(project).into_iter().find(|(module, c)| {
                *module == text(&s["module"])
                    && (c["id"] == id || !repeatable(c) && c["type"] == id)
            })?;
            if child["compiled"] != true || child["enabled"] != true {
                return None;
            }
            return inputs(child)
                .iter()
                .all(|input| {
                    signal(project, text(&input["reference"]))
                        .is_some_and(|s| compatible(&s, child, input))
                        && available(project, text(&input["reference"]), visited)
                })
                .then_some(());
        }
        let ok = match reference {
            "sensor.motor_angle" | "feedback.speed" => sensor_configured(project, "motor"),
            "sensor.output_angle" => sensor_configured(project, "output"),
            "sensor.torque" => sensor_configured(project, "torque"),
            "sampling.bus_voltage" => sampling_configured(project, "bus-voltage"),
            "sampling.current" | "sampling.current_u" | "sampling.current_v"
            | "sampling.current_w" => sampling_configured(project, "phase-current"),
            "feedback.angle" => match text(&parameters(project, "alg-feedback")["angleSource"]) {
                "encoder" => sensor_configured(project, "motor"),
                "forced" => parameters(project, "alg-feedback")["forcedAngleRad"].is_number(),
                "observer" => writers(project)
                    .iter()
                    .filter(|w| is_angle_writer(project, w))
                    .any(|w| available(project, text(&w["signal"]["id"]), visited)),
                _ => false,
            },
            _ => false,
        };
        ok.then_some(())
    })();
    visited.remove(reference);
    result.is_some()
}
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let input = text.as_bytes();
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%' {
            if i + 2 >= input.len() {
                return None;
            }
            bytes.push(
                u8::from_str_radix(std::str::from_utf8(&input[i + 1..i + 3]).ok()?, 16).ok()?,
            );
            i += 3;
        } else {
            bytes.push(input[i]);
            i += 1;
        }
    }
    String::from_utf8(bytes).ok()
}
pub(super) fn field_ref(reference: &str) -> Option<(String, String)> {
    let (a, b) = reference.strip_prefix("field:")?.split_once(':')?;
    if a.is_empty() || b.is_empty() || b.contains(':') {
        return None;
    }
    Some((decode(a)?, decode(b)?))
}
fn output_field(project: &Value, module: &str, reference: &str) -> Option<Value> {
    let (sid, fid) = field_ref(reference)?;
    let design = &project["design"];
    let s = array(&design["structures"])
        .iter()
        .find(|s| s["id"] == sid && s["owner"] == module)?;
    let own = design["moduleContracts"][module]["output"] == sid;
    if !own
        && (array(&design["privateStructures"]).contains(&Value::String(sid.clone()))
            || array(&catalog()["modules"]).iter().any(|m| {
                ["input", "output", "state"]
                    .iter()
                    .any(|role| design["moduleContracts"][text(&m["id"])][*role] == sid)
            }))
    {
        return None;
    }
    let f = array(&s["fields"]).iter().find(|f| f["id"] == fid)?;
    let semantic = text(&f["id"])
        .strip_prefix(&format!("{module}-output-"))
        .unwrap_or_else(|| text(&f["name"]));
    let quantity = if own {
        match (module, semantic) {
            ("alg-observer", "angle") => "electrical-angle",
            ("alg-observer", "electrical_velocity") => "electrical-speed",
            ("alg-observer", "motor_angle") => "motor-angle",
            ("alg-observer", "output_angle") => "output-angle",
            (_, "motor_velocity") => "motor-speed",
            (_, "output_velocity") => "output-speed",
            ("alg-observer", "disturbance_torque") => "motor-disturbance-torque",
            ("alg-filter", "bus_voltage") => "bus-voltage",
            ("alg-filter", "torque") => "sensor-torque",
            ("alg-filter", "phase_current_u") => "phase-current-u",
            ("alg-filter", "phase_current_v") => "phase-current-v",
            ("alg-filter", "phase_current_w") => "phase-current-w",
            _ => "",
        }
    } else {
        ""
    };
    let mut inherited = HashSet::new();
    if quantity.is_empty() {
        for (_, c) in saved(project)
            .into_iter()
            .filter(|(_, c)| c["compiled"] == true && repeatable(c))
        {
            for (key, port) in output_ports(c) {
                if field_ref(text(&c["routing"][key])) == Some((sid.clone(), fid.clone()))
                    && let Some(signal) =
                        signal(project, &format!("instance:{}:{port}", text(&c["id"])))
                    && let Some(q) = signal["quantity"].as_str()
                {
                    inherited.insert(q.to_owned());
                }
            }
        }
    }
    Some(
        json!({"structureId":sid,"fieldId":fid,"type":f["type"],"count":f["count"],"unit":f["unit"],"quantity":if !quantity.is_empty(){Some(quantity.to_owned())}else if inherited.len()==1{inherited.iter().next().cloned()}else{None},"quantityConflict":inherited.len()>1}),
    )
}
fn output_ports(child: &Value) -> Vec<(&'static str, &'static str)> {
    if child["type"] == "pll" {
        vec![("angleOutput", "angle"), ("speedOutput", "speed")]
    } else {
        vec![("output", "output")]
    }
}
fn writers(project: &Value) -> Vec<Value> {
    let mut result = Vec::new();
    for (module, c) in saved(project)
        .into_iter()
        .filter(|(m, c)| enabled(project, m) && c["compiled"] == true && repeatable(c))
    {
        for (key, port) in output_ports(c) {
            if let Some(field) = output_field(project, module, text(&c["routing"][key])) {
                result.push(json!({"moduleId":module,"childId":c["id"],"key":key,"target":field,"signal":signal(project,&format!("instance:{}:{port}",text(&c["id"])))}));
            }
        }
    }
    if enabled(project, "alg-observer") {
        let p = parameters(project, "alg-observer");
        let sid = &project["design"]["moduleContracts"]["alg-observer"]["output"];
        if let Some(s) = array(&project["design"]["structures"])
            .iter()
            .find(|s| s["id"] == *sid)
        {
            for (key, name) in [
                ("angleOutput", "angle"),
                ("speedOutput", "motor_velocity"),
                ("motorAngleOutput", "motor_angle"),
                ("outputAngleOutput", "output_angle"),
                ("outputSpeedOutput", "output_velocity"),
                ("torqueOutput", "disturbance_torque"),
            ] {
                if !known(&p[key]) || p[key] == "none" {
                    continue;
                }
                if let Some(f) = array(&s["fields"])
                    .iter()
                    .find(|f| f["id"] == format!("alg-observer-output-{name}"))
                    .or_else(|| array(&s["fields"]).iter().find(|f| f["name"] == name))
                {
                    let target = json!({"structureId":sid,"fieldId":f["id"]});
                    result.push(json!({"moduleId":"alg-observer","childId":null,"key":key,"target":target,"signal":signal(project,text(&p[key]))}));
                }
            }
        }
    }
    result
}
fn is_angle_writer(project: &Value, writer: &Value) -> bool {
    let sid = &project["design"]["moduleContracts"]["alg-observer"]["output"];
    let Some(s) = array(&project["design"]["structures"])
        .iter()
        .find(|s| s["id"] == *sid)
    else {
        return false;
    };
    let field = array(&s["fields"])
        .iter()
        .find(|f| f["id"] == "alg-observer-output-angle")
        .or_else(|| array(&s["fields"]).iter().find(|f| f["name"] == "angle"));
    writer["target"]["structureId"] == *sid
        && field.is_some_and(|f| writer["target"]["fieldId"] == f["id"])
}
fn child_issue(
    issues: &mut Vec<Value>,
    id: &str,
    level: &str,
    title: &str,
    message: impl Into<String>,
    module: &str,
    child: &Value,
) {
    let (module, key) = match text(&child["type"]) {
        "current_calibration" => ("bsp-peripherals", "resources"),
        "angle_delay" => ("alg-current", "children"),
        _ => (module, "children"),
    };
    let mut value = issue(id, level, title, message, module, key);
    value["childId"] = child["id"].clone();
    issues.push(value);
}
fn child_issues(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let all = nodes(project);
    let mut fixed_roles = HashSet::new();
    let mut counts = HashMap::new();
    for (_, child) in &all {
        *counts.entry(text(&child["id"])).or_insert(0) += 1;
    }
    for (module, child) in &all {
        let id = text(&child["id"]);
        if child["compiled"] == true && matches!(*module, "alg-observer" | "alg-filter") {
            if let Some(definition) = fixed_function(child) {
                if !fixed_roles.insert(text(&definition["id"])) {
                    child_issue(
                        &mut issues,
                        &format!("algorithm-fixed-duplicate-{id}"),
                        "error",
                        "固定功能重复",
                        "固定功能已存在，请仅保留一个实例。",
                        module,
                        child,
                    );
                }
            } else if !matches!(text(&child["type"]), "smo" | "flux") {
                child_issue(
                    &mut issues,
                    &format!("algorithm-legacy-function-{id}"),
                    "pending",
                    "旧功能待替换",
                    "此旧配置不能等价映射到现有固定功能，配置已保留，请替换或移除。",
                    module,
                    child,
                );
            }
        }
        if *module == "alg-compensator" && child["compiled"] == true && legacy_child(child) {
            child_issue(
                &mut issues,
                &format!("algorithm-legacy-compensation-{id}"),
                "pending",
                "旧补偿连接待替换",
                "补偿器使用固定输入，旧自定义连接已保留，请替换或移除。",
                module,
                child,
            );
        }
        if counts[id] > 1 {
            child_issue(
                &mut issues,
                &format!("algorithm-instance-id-{module}-{id}"),
                "error",
                "实例标识重复",
                "不同模块的算法实例不能使用相同标识。",
                module,
                child,
            );
        }
        if !enabled(project, module)
            || child["compiled"] != true
            || *module == "alg-compensator"
                && array(&parameters(project, module)["children"]).is_empty()
        {
            continue;
        }
        let mut report = |key: &str, message: String| {
            child_issue(
                &mut issues,
                &format!("algorithm-routing-{id}-{key}"),
                "error",
                "子模块连接检查",
                format!("{}：{message}", text(&child["name"])),
                module,
                child,
            )
        };
        for input in inputs(child) {
            let reference = text(&input["reference"]);
            let key = text(&input["key"]);
            if reference.is_empty() {
                if repeatable(child) && key == "source" {
                    report(key, "请选择输入数据。".into());
                }
                continue;
            }
            let Some(s) = signal(project, reference) else {
                report(key, "输入数据不存在或物理量不匹配。".into());
                continue;
            };
            if !compatible(&s, child, &input)
                || s["childId"] == child["id"]
                || s["child"] == child["type"] && fixed_definition(child).is_none()
            {
                report(
                    key,
                    if s["cycle"] == true {
                        "输入连接形成循环。"
                    } else {
                        "输入数据不存在或物理量不匹配。"
                    }
                    .into(),
                );
                continue;
            }
            if let Some(role) = s["sensorRole"].as_str() {
                let capability = match role {
                    "motor" => "encoderCapability",
                    "output" => "outputEncoderCapability",
                    _ => "torqueCapability",
                };
                if parameters(project, "bsp-drivers")[capability] != "present" {
                    report(
                        &format!(
                            "{key}-{}",
                            if role == "torque" {
                                "sensor"
                            } else {
                                "encoder"
                            }
                        ),
                        "此输入需要已配置的传感器。".into(),
                    );
                }
            }
            let producer = all.iter().find(|(_, c)| {
                c["id"] == s["childId"] || !repeatable(c) && c["type"] == s["childId"]
            });
            let owner = producer.map(|p| p.0).unwrap_or_else(|| text(&s["module"]));
            if !enabled(project, owner)
                || s["childId"].is_string() && producer.is_none_or(|(_, c)| c["compiled"] != true)
            {
                report(key, "输入来源没有编译。".into());
            } else if running(project, module)
                && child["enabled"] == true
                && (!running(project, owner) || producer.is_some_and(|(_, c)| c["enabled"] != true))
            {
                report(key, "输入来源未启用运行。".into());
            } else if (repeatable(child) || fixed_definition(child).is_some())
                && !available(project, reference, &mut HashSet::new())
            {
                report(key, "输入来源尚未完成配置或上游不可用。".into());
            }
        }
        let routing = &child["routing"];
        if known(&routing["secondary"]) && routing["secondary"] == routing["source"] {
            report("duplicate", "融合的两个来源不能相同。".into());
        }
        if text(&child["type"]).ends_with("_fusion")
            && routing["method"] == "weighted"
            && !child["parameters"]["weight"]
                .as_f64()
                .is_some_and(|n| (0.0..=1.0).contains(&n))
        {
            report("weight", "主来源权重应在 0～1 之间。".into());
        }
        let kind = array(&metadata()["childTypes"][*module])
            .iter()
            .find(|kind| kind["id"] == child["type"]);
        if let Some(kind) = kind {
            for field in array(&kind["fields"]) {
                if !child_visible(child, field)
                    || matches!(text(&field[3]["type"]), "boolean" | "select")
                    || *module == "alg-compensator" && child["type"] == "friction"
                {
                    continue;
                }
                let key = text(&field[0]);
                let label = text(&field[1]);
                let value = &child["parameters"][key];
                if field[3]["optional"] == true && value.is_null() {
                    continue;
                }
                if let Some(n) = value.as_f64() {
                    if field[3]["min"].as_f64().is_some_and(|min| n < min)
                        || field[3]["max"].as_f64().is_some_and(|max| n > max)
                        || (field[3]["exclusiveMin"] == true || key == "durationMs") && n <= 0.0
                        || ["bandwidth", "inertia", "Gain"]
                            .iter()
                            .any(|word| key.contains(word))
                            && n <= 0.0
                        || ["delay", "transition", "limit"]
                            .iter()
                            .any(|word| key.contains(word))
                            && n < 0.0
                    {
                        report(key, format!("{label}超出允许范围。"));
                    }
                } else {
                    report(key, format!("{label}尚未配置。"));
                }
            }
            for field in array(&kind["fields"]) {
                if field[3]["rateLimited"] == true
                    && child_visible(child, field)
                    && sample_hz(project)
                        .zip(child["parameters"][text(&field[0])].as_f64())
                        .is_some_and(|(rate, n)| n >= rate / 2.0)
                {
                    report(
                        &format!("{}-rate", text(&field[0])),
                        format!("{}必须低于电流环采样频率的一半。", text(&field[1])),
                    );
                }
            }
        }
        if let Some(definition) = fixed_definition(child)
            && definition.get("frequencyTracking").is_some()
            && !array(&definition["frequencyTracking"]["multiplierKeys"])
                .iter()
                .any(|key| positive(&child["parameters"][text(key)]))
        {
            report(
                "multipliers",
                "至少填写一个正倍频系数；留空的级不启用。".into(),
            );
        }
        if child["type"] == "angle_delay"
            && !child["parameters"]["delayUs"].is_null()
            && child["parameters"]["delayCycles"].is_null()
        {
            report("legacy-delay", "旧延迟需要有效采样周期后才能换算。".into());
        }
        if repeatable(child) {
            for (key, port) in output_ports(child) {
                let target = text(&routing[key]);
                if target.is_empty() || target == "none" {
                    continue;
                }
                if let Some(field) = output_field(project, module, target) {
                    let output = signal(project, &format!("instance:{id}:{port}"));
                    if field["quantityConflict"] == true
                        || field["type"] != "f32"
                        || field["count"] != 1
                        || output.is_none_or(|s| {
                            s["quantity"].is_null()
                                || field["unit"] != s["unit"]
                                || !field["quantity"].is_null()
                                    && field["quantity"] != s["quantity"]
                        })
                    {
                        report(key, "输出字段的类型、单位或角度域不匹配。".into());
                    }
                } else {
                    report(key, "输出字段不存在或不属于本模块可写结构。".into());
                }
            }
        }
        if !(project["build"]["firmwareTarget"] == "foc-v1"
            && matches!(text(&child["type"]), "motor_pll" | "output_pll")
            && child["id"] == child["type"])
        {
            child_issue(
                &mut issues,
                &format!("algorithm-child-{id}"),
                "pending",
                "子模块实现待接入",
                format!(
                    "{} 的独立实例与执行连接尚未接入固件生成。",
                    text(&child["name"])
                ),
                module,
                child,
            );
        }
    }
    let writers = writers(project);
    for (index, w) in writers.iter().enumerate() {
        if writers.iter().enumerate().any(|(i, other)| {
            i != index
                && other["target"]["structureId"] == w["target"]["structureId"]
                && other["target"]["fieldId"] == w["target"]["fieldId"]
        }) {
            let mut value = issue(
                &format!(
                    "algorithm-output-conflict-{}-{}",
                    w["childId"].as_str().unwrap_or("legacy"),
                    text(&w["key"])
                ),
                "error",
                "输出字段重复写入",
                "同一输出字段需要唯一写入来源。",
                text(&w["moduleId"]),
                if w["childId"].is_null() {
                    text(&w["key"])
                } else {
                    "children"
                },
            );
            if !w["childId"].is_null() {
                value["childId"] = w["childId"].clone();
            }
            issues.push(value);
        }
    }
    if enabled(project, "alg-observer") {
        let children = fixed_children(project, "alg-observer");
        let p = parameters(project, "alg-observer");
        let mut report = |key: &str, message: &str| {
            issues.push(issue(
                &format!("observer-output-{key}"),
                "error",
                "观测结果检查",
                message,
                "alg-observer",
                key,
            ))
        };
        if !children.iter().any(|c| c["compiled"] == true) {
            report("children", "尚未包含观测链路。");
        }
        for field in array(&metadata()["observerOutputs"]) {
            let key = text(&field[0]);
            if !known(&p[key]) || p[key] == "none" {
                continue;
            }
            let s = signal(project, text(&p[key]));
            let c = s.as_ref().and_then(|s| {
                children
                    .iter()
                    .find(|c| c["id"] == s["childId"] || c["type"] == s["child"])
            });
            if s.as_ref().is_none_or(|s| s["quantity"] != field[2])
                || c.is_none_or(|c| c["compiled"] != true)
            {
                report(key, "所选结果与当前角度域、轴侧或编译链路不匹配。");
            } else if running(project, "alg-observer") && c.is_some_and(|c| c["enabled"] != true) {
                report(key, "所选观测结果的链路未启用运行。");
            }
        }
        if parameters(project, "alg-feedback")["angleSource"] == "observer" {
            let publishers = writers
                .iter()
                .filter(|w| is_angle_writer(project, w))
                .filter_map(|w| {
                    children.iter().find(|c| {
                        c["id"] == w["childId"]
                            || w["childId"].is_null() && c["id"] == w["signal"]["childId"]
                    })
                })
                .filter(|c| c["compiled"] == true)
                .collect::<Vec<_>>();
            if publishers.is_empty() {
                report(
                    "angleOutput",
                    "电角度源使用观测器时必须选择写入电角度字段的链路。",
                );
            } else if running(project, "alg-observer")
                && publishers.iter().any(|c| c["enabled"] != true)
            {
                report("angleOutput", "发布电角度的链路未启用运行。");
            }
        }
    }
    fn visit(
        id: &str,
        project: &Value,
        all: &[(&str, Value)],
        writers: &[Value],
        visiting: &mut HashSet<String>,
        done: &mut HashSet<String>,
    ) -> bool {
        if done.contains(id) {
            return false;
        }
        if !visiting.insert(id.into()) {
            return true;
        }
        let Some((_, c)) = all.iter().find(|(_, c)| c["id"] == id) else {
            return false;
        };
        for input in inputs(c) {
            let reference = text(&input["reference"]);
            if let Some(s) = signal(project, reference)
                && let Some(producer) = s["childId"].as_str()
                && all.iter().any(|(_, c)| c["id"] == producer)
                && visit(producer, project, all, writers, visiting, done)
            {
                return true;
            }
            if reference == "feedback.angle"
                && parameters(project, "alg-feedback")["angleSource"] == "observer"
            {
                for w in writers.iter().filter(|w| is_angle_writer(project, w)) {
                    let producer = w["childId"]
                        .as_str()
                        .or_else(|| w["signal"]["childId"].as_str());
                    if let Some(producer) = producer
                        && all.iter().any(|(_, c)| c["id"] == producer)
                        && visit(producer, project, all, writers, visiting, done)
                    {
                        return true;
                    }
                }
            }
        }
        visiting.remove(id);
        done.insert(id.into());
        false
    }
    let included = all
        .into_iter()
        .filter(|(m, c)| enabled(project, m) && c["compiled"] == true)
        .collect::<Vec<_>>();
    let mut done = HashSet::new();
    if included.iter().any(|(_, c)| {
        visit(
            text(&c["id"]),
            project,
            &included,
            &writers,
            &mut HashSet::new(),
            &mut done,
        )
    }) {
        issues.push(issue(
            "algorithm-routing-cycle",
            "error",
            "观测连接形成循环",
            "当前周期的数据连接存在循环，请更换输入来源。",
            "alg-observer",
            "children",
        ));
    }
    issues
}
pub(super) fn calibration_source_available(project: &Value, source: &str) -> bool {
    let Some((child_id, reference)) = source
        .strip_prefix("observer:")
        .and_then(|s| s.split_once(':'))
        .and_then(|(c, r)| Some((decode(c)?, decode(r)?)))
    else {
        return false;
    };
    let Some(s) = signal(project, &reference) else {
        return false;
    };
    if s["module"] != "alg-observer"
        || s["quantity"] != "electrical-angle"
        || s["childId"] != child_id
        || !available(project, &reference, &mut HashSet::new())
    {
        return false;
    }
    let issues = child_issues(project);
    if issues.iter().any(|i| i["id"] == "algorithm-routing-cycle") {
        return false;
    }
    let bad = issues
        .iter()
        .filter(|i| i["level"] == "error")
        .map(|i| text(&i["childId"]))
        .collect::<HashSet<_>>();
    fn independent(
        project: &Value,
        reference: &str,
        bad: &HashSet<&str>,
        visited: &mut HashSet<String>,
    ) -> bool {
        let Some(s) = signal(project, reference) else {
            return false;
        };
        let Some((_, c)) = saved(project).into_iter().find(|(m, c)| {
            *m == "alg-observer" && (c["id"] == s["childId"] || c["type"] == s["childId"])
        }) else {
            return false;
        };
        if bad.contains(text(&c["id"]))
            || bad.contains(text(&c["type"]))
            || !visited.insert(text(&c["id"]).into())
        {
            return false;
        }
        if matches!(text(&c["type"]), "smo" | "flux") {
            return sampling_configured(project, "phase-current")
                && sampling_configured(project, "bus-voltage");
        }
        if !matches!(text(&c["type"]), "pll" | "angle_fusion") {
            return false;
        }
        inputs(c).iter().all(|input| {
            independent(
                project,
                text(&input["reference"]),
                bad,
                &mut visited.clone(),
            )
        })
    }
    independent(project, &reference, &bad, &mut HashSet::new())
}
fn paths(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let paths = array(&parameters(project, "alg-lifecycle")["protectionPaths"]);
    let mut fields = HashMap::new();
    for s in array(&project["design"]["structures"])
        .iter()
        .filter(|s| enabled(project, text(&s["owner"])))
    {
        for f in array(&s["fields"]) {
            for n in 0..f["count"].as_u64().unwrap_or(1).min(256) {
                fields.insert(format!("{}:{}:{n}", text(&s["id"]), text(&f["id"])), f);
            }
        }
    }
    let mut add = |id: &str, level: &str, message: &str| {
        issues.push(issue(
            &format!("algorithm-path-{id}"),
            level,
            "算法保护路径",
            message,
            "alg-lifecycle",
            "protectionPaths",
        ))
    };
    for p in paths
        .iter()
        .filter(|p| p["compiled"] == true && p["enabled"] == true)
    {
        let id = text(&p["id"]);
        let left = fields.get(text(&p["field"]));
        if left.is_none() {
            add(
                &format!("{id}-field"),
                "pending",
                "选择已编译模块中的数据字段。",
            );
        }
        if p["operator"] != "invalid"
            && p["comparisonSource"] == "constant"
            && p["threshold"].is_null()
        {
            add(&format!("{id}-threshold"), "pending", "填写比较值。");
        }
        if left.is_some_and(|f| f["type"] == "bool") && !matches!(text(&p["operator"]), "eq" | "ne")
        {
            add(
                &format!("{id}-operator"),
                "error",
                "布尔字段使用等于或不等于条件。",
            );
        }
        if p["operator"] != "invalid" && p["comparisonSource"] == "field" {
            if let Some(right) = fields.get(text(&p["comparisonField"])) {
                if let Some(left) = left {
                    if left["unit"] != right["unit"] {
                        add(
                            &format!("{id}-unit"),
                            "error",
                            "两侧字段单位不一致，需先换算。",
                        );
                    }
                    if (left["type"] == "bool") != (right["type"] == "bool") {
                        add(
                            &format!("{id}-type"),
                            "error",
                            "布尔字段与数值字段不能直接比较。",
                        );
                    }
                }
            } else {
                add(
                    &format!("{id}-comparison"),
                    "pending",
                    "选择有效比较数据字段。",
                );
            }
        }
        if p["action"] == "asc" {
            add(
                &format!("{id}-asc"),
                "error",
                "三相短路制动尚未接入独立功率级适配和进入退出逻辑。",
            );
        }
    }
    if paths.iter().any(|p| p["compiled"] == true) {
        add(
            "implementation",
            "error",
            "自定义算法保护路径尚未接入生成器，不能生成可用保护代码。",
        );
    }
    issues
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let mut issues = child_issues(project);
    issues.extend(paths(project));
    for binding in legacy_consumers(project) {
        let key = text(&binding["paramKey"]);
        let mut value = issue(
            &format!("signal-consumer-{key}"),
            "pending",
            "旧连接待替换",
            format!(
                "{}仍保留旧信号连接“{}”。请在控制环中显式移除旧连接，再使用固定功能配置；旧连接不会自动执行。",
                text(&binding["label"]),
                text(&binding["signalLabel"])
            ),
            text(&binding["moduleId"]),
            key,
        );
        value["code"] = "legacy-consumer-binding".into();
        issues.push(value);
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_offset_duration_is_positive_without_a_user_sampling_interval() {
        let mut project = crate::generator::neo::expected().clone();
        project["instances"]["alg-compensator"]["enabled"] = json!(true);
        project["instances"]["alg-compensator"]["runtimeEnabled"] = json!(true);
        project["instances"]["alg-compensator"]["parameters"]["children"] = json!([{
            "id":"offset-test","type":"current_calibration","name":"电流零偏","compiled":true,"enabled":true,
            "parameters":{"captureOnEnable":false,"durationMs":0.01,"pwmEnabled":false,"pwmDutyPercent":null}
        }]);
        let issues = super::super::validate_project(&project);
        assert!(
            !issues.iter().any(|issue| issue["id"] == "project-format"),
            "{issues:?}"
        );
        assert!(
            !issues
                .iter()
                .any(|issue| text(&issue["id"]).ends_with("-durationMs")
                    || text(&issue["id"]).ends_with("-duration")),
            "{issues:?}"
        );
        for value in [json!(0), json!(-1)] {
            project["instances"]["alg-compensator"]["parameters"]["children"][0]["parameters"]["durationMs"] =
                value;
            assert!(
                child_issues(&project)
                    .iter()
                    .any(|issue| text(&issue["id"]).ends_with("-durationMs"))
            );
        }
        for key in ["sampleIntervalUs", "settlingMs"] {
            let mut legacy = project.clone();
            legacy["instances"]["alg-compensator"]["parameters"]["children"][0]["parameters"]
                [key] = json!(10);
            assert!(
                super::super::validate_project(&legacy)
                    .iter()
                    .any(|issue| issue["id"] == "project-format")
            );
        }
    }
}
