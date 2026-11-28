use serde_json::{Value, json};
use std::sync::OnceLock;

pub(crate) fn metadata() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut metadata: Value = serde_json::from_str(include_str!("model_metadata.json"))
            .expect("bundled model metadata");
        let catalog = catalog();
        let tuple_fields = |fields: &Value| -> Value {
            json!(
                array(fields)
                    .iter()
                    .map(|field| {
                        let mut constraints = field.clone();
                        for key in ["key", "label", "unit"] {
                            constraints.as_object_mut().unwrap().remove(key);
                        }
                        json!([field["key"], field["label"], field["unit"], constraints])
                    })
                    .collect::<Vec<_>>()
            )
        };
        metadata["mcuFamilies"] = catalog["mcus"].clone();
        metadata["childTypes"] = catalog["children"].clone();
        let mut fixed = Vec::new();
        for (_, children) in metadata["childTypes"].as_object_mut().unwrap() {
            for child in children.as_array_mut().unwrap() {
                child["fields"] = tuple_fields(&child["fields"]);
                if child["fixedFunction"] == true {
                    fixed.push(child.clone());
                }
            }
        }
        metadata["fixedFunctions"] = json!(fixed);
        metadata["calibrationDrives"] = catalog["calibrationDrives"].clone();
        let mut faults = array(&metadata["legacyFaultPresets"]).to_vec();
        faults.extend(array(&catalog["faults"]).iter().map(|preset| {
            json!({"id":preset["id"],"title":preset["title"],"source":preset["source"],
                "fields":preset["fields"]})
        }));
        metadata["faultPresets"] = json!(faults);
        metadata
    })
}
/// The UI owns field definitions; this projection only adds C ABI/entry metadata.
pub(crate) fn catalog() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut catalog =
            rtcore::configuration::localized(rtcore::configuration::catalog().clone());
        let contracts: Value = serde_json::from_str(include_str!("generator/contracts.json"))
            .expect("bundled C contracts");
        for module in catalog["modules"].as_array_mut().unwrap() {
            let id = text(&module["id"]).to_owned();
            if let Some(extra) = contracts["modules"][&id].as_object() {
                module.as_object_mut().unwrap().extend(extra.clone());
            }
        }
        catalog["entries"] = contracts["entries"].clone();
        catalog["sensorParams"] = catalog["modules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == "bsp-drivers")
            .unwrap()["params"]
            .clone();
        catalog
    })
}

pub(crate) fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
pub(crate) fn parameters<'a>(project: &'a Value, module: &str) -> &'a Value {
    &project["instances"][module]["parameters"]
}
pub(crate) fn known(value: &Value) -> bool {
    !value.is_null() && !matches!(value.as_str(), Some("" | "unselected" | "unconfirmed"))
}
pub(crate) fn mcu(project: &Value) -> Option<&'static Value> {
    let model = text(&project["target"]["mcu"]).trim().to_ascii_uppercase();
    array(&metadata()["mcuFamilies"]).iter().find(|item| {
        let prefix = text(&item["prefix"]);
        model == prefix
            || model.strip_prefix(prefix).is_some_and(|tail| {
                !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_alphanumeric())
            })
    })
}
pub(crate) fn builtin_interface(prefix: &str, model: &str) -> String {
    if let Some(value) = metadata()["builtinInterfaces"][prefix][model]
        .as_str()
        .filter(|s| !s.is_empty())
    {
        return value.into();
    }
    if matches!(prefix, "motorEncoder" | "outputEncoder")
        && [
            "MC_ENCODER_GW_OUTER",
            "MC_ENCODER_GW_INNER",
            "GW 外圈",
            "GW 内圈",
            "GW Outer",
            "GW Inner",
            "gongwang",
            "弓望",
            "MC_ENCODER_JG",
            "jingang",
            "金刚",
            "MC_ENCODER_DPT_OUTER",
            "MC_ENCODER_DPT_INNER",
        ]
        .contains(&model)
    {
        return "rs485".into();
    }
    if prefix == "gateDriver" && model.eq_ignore_ascii_case("DRV8353") {
        return "spi".into();
    }
    String::new()
}
pub(crate) fn sensor_field_visible(field: &Value, params: &Value) -> bool {
    if field["hidden"] == true {
        return false;
    }
    let Some(role) = array(&catalog()["sensorRoles"])
        .iter()
        .find(|r| r["id"] == field["sensorRole"])
    else {
        return true;
    };
    let prefix = text(&role["prefix"]);
    let key = text(&field["key"]);
    if field["key"] == role["capability"] {
        return true;
    }
    if params[text(&role["capability"])] != "present" {
        return false;
    }
    if field["when"] == "drv8353" {
        return text(&params["gateDriverModel"]).eq_ignore_ascii_case("DRV8353");
    }
    if key == format!("{prefix}Interface")
        && !builtin_interface(prefix, text(&params[format!("{prefix}Model")])).is_empty()
    {
        return false;
    }
    if role["id"] == "gate"
        && params["gateDriverModel"] == "discrete"
        && ["Interface", "Resource", "Commands", "TimeoutUs", "Bitrate"]
            .iter()
            .any(|suffix| key == format!("{prefix}{suffix}"))
    {
        return false;
    }
    match text(&field["when"]) {
        "hall" => params[format!("{prefix}Type")] == "hall",
        "linear_hall" => {
            params[format!("{prefix}Type")] == "hall"
                && params[format!("{prefix}HallMode")] == "linear"
        }
        kind @ ("absolute" | "incremental") => params[format!("{prefix}Type")] == kind,
        "periodic" => params[format!("{prefix}Timing")] == "periodic",
        "serial" => ["spi", "i2c", "uart", "rs485", "ssi", "biss", "can"]
            .contains(&text(&params[format!("{prefix}Interface")])),
        "raw_torque" => params[format!("{prefix}Unit")] == "raw",
        _ => true,
    }
}
pub(crate) fn motion_loop_ids(params: &Value) -> Vec<String> {
    array(&catalog()["motionLoops"])
        .iter()
        .filter(|item| {
            if params["controlLoops"].is_array() {
                array(&params["controlLoops"]).contains(&item["id"])
            } else {
                array(&params["supportedModes"]).contains(&item["mode"])
                    || params["activeMode"] == item["mode"]
                    || array(&item["keys"])
                        .iter()
                        .any(|key| !params[text(key)].is_null())
            }
        })
        .map(|item| text(&item["id"]).to_string())
        .collect()
}
pub(crate) fn parameter_visible(project: &Value, module: &str, field: &Value) -> bool {
    if field["hidden"] == true {
        return false;
    }
    if let Some(core) = field["exceptionCore"].as_str() {
        return mcu(project)
            .is_some_and(|m| array(&m["cores"]).iter().any(|item| item["id"] == core));
    }
    let params = parameters(project, module);
    let key = text(&field["key"]);
    if module == "app-control"
        && let Some(item) = array(&catalog()["motionLoops"]).iter().find(|item| {
            array(&item["fields"])
                .iter()
                .any(|candidate| candidate["key"] == field["key"])
        })
    {
        if !motion_loop_ids(params).contains(&text(&item["id"]).to_string()) {
            return false;
        }
        return field["enabledBy"]
            .as_str()
            .is_none_or(|key| params[key] == true);
    }
    if field.get("architectureOnly").is_some()
        && field["architectureOnly"] != parameters(project, "bsp-platform")["architecture"]
    {
        return false;
    }
    match module {
        "alg-feedback" if key == "forcedAngleRad" => params["angleSource"] == "forced",
        "bsp-drivers" => sensor_field_visible(field, params),
        "app-state" if key.starts_with("cia402") || key.starts_with("profile") => {
            params["stateMachine"] == "cia402"
                && (field["profileModes"].is_null()
                    || array(&field["profileModes"])
                        .iter()
                        .any(|mode| array(&params["cia402Modes"]).contains(mode)))
        }
        "alg-observer" if key == "startupStrategy" => observer_uses_model_angle(project),
        "app-params" if key == "zeroSamples" => !array(&params["zeroing"]).is_empty(),
        "app-calibration" if key == "maxCurrentA" => {
            array(&params["procedures"]).iter().any(|value| {
                matches!(
                    value.as_str(),
                    Some("electrical_zero" | "hall" | "friction")
                )
            })
        }
        _ => true,
    }
}
fn child_defaults(definition: &Value) -> Value {
    let mut defaults = json!({});
    for field in array(&definition["fields"]) {
        defaults[text(&field[0])] = field[3].get("defaultValue").cloned().unwrap_or(Value::Null);
    }
    defaults
}
pub(crate) fn fixed_children(project: &Value, module: &str) -> Vec<Value> {
    let instance = &project["instances"][module];
    let types = array(&metadata()["childTypes"][module]);
    if instance.is_null() || types.is_empty() {
        return vec![];
    }
    let saved = array(&instance["parameters"]["children"]);
    let mut result = Vec::new();
    for definition in types.iter().filter(|d| {
        d["repeatable"] != true
            && (d["fixedFunction"] != true || saved.iter().any(|child| child["type"] == d["id"]))
    }) {
        let id = text(&definition["id"]);
        let primary = module == "alg-compensator" && id == "friction";
        let old = saved.iter().find(|child| child["type"] == id);
        let mut child=old.cloned().unwrap_or_else(||json!({"id":id,"type":id,"name":definition["title"],"compiled":primary,"enabled":primary&&instance["runtimeEnabled"]==true}));
        let mut params = child_defaults(definition);
        if let Some(values) = child["parameters"].as_object() {
            for (key, value) in values {
                params[key] = value.clone();
            }
        }
        let mut routing = metadata()["childDesigns"][id]["defaults"].clone();
        if !routing.is_object() {
            routing = json!({});
        }
        if let Some(values) = child["routing"].as_object() {
            for (key, value) in values {
                routing[key] = value.clone();
            }
        }
        child["parameters"] = params;
        child["routing"] = routing;
        child["id"] = id.into();
        child["name"] = definition["title"].clone();
        result.push(child);
    }
    for old in saved.iter().filter(|child| {
        types
            .iter()
            .any(|kind| kind["id"] == child["type"] && kind["repeatable"] == true)
    }) {
        let mut child = old.clone();
        let mut routing = metadata()["childDesigns"][text(&child["type"])]["defaults"].clone();
        if !routing.is_object() {
            routing = json!({});
        }
        if let Some(values) = child["routing"].as_object() {
            for (key, value) in values {
                routing[key] = value.clone();
            }
        }
        child["routing"] = routing;
        result.push(child);
    }
    result
}
fn no_custom_outputs(child: &Value) -> bool {
    child["outputNames"]
        .as_object()
        .is_none_or(|values| values.values().all(|value| text(value).trim().is_empty()))
        && ["angleOutput", "speedOutput", "output"]
            .iter()
            .all(|key| child["routing"].get(key).is_none() || child["routing"][key] == "none")
}
pub(crate) fn fixed_function(child: &Value) -> Option<&'static Value> {
    let functions = array(&metadata()["fixedFunctions"]);
    if let Some(definition) = functions.iter().find(|d| d["id"] == child["type"]) {
        return Some(definition);
    }
    if !no_custom_outputs(child) {
        return None;
    }
    let source = text(&child["routing"]["source"]);
    let id = match (text(&child["type"]), source) {
        ("pll", "sensor.motor_angle") => "motor_pll",
        ("pll", "sensor.output_angle") => "output_pll",
        ("low_pass", "sensor.torque") => "load_torque_low_pass",
        ("notch", "sensor.torque") => "load_torque_notch",
        ("encoder_tracking_motor", "" | "sensor.motor_angle")
            if child["parameters"]["extraction"] == "pll" =>
        {
            "motor_pll"
        }
        ("encoder_tracking_output", "" | "sensor.output_angle")
            if child["parameters"]["extraction"] == "pll" =>
        {
            "output_pll"
        }
        _ => return None,
    };
    functions.iter().find(|d| d["id"] == id)
}
pub(crate) fn legacy_child(child: &Value) -> bool {
    if matches!(text(&child["type"]), "smo" | "flux") {
        return false;
    }
    if array(&metadata()["fixedFunctions"])
        .iter()
        .any(|d| d["id"] == child["type"])
    {
        return false;
    }
    let fixed = match text(&child["type"]) {
        "friction" => Some("feedback.speed"),
        "angle_delay" => Some("feedback.angle"),
        "current_calibration" => Some("sampling.current"),
        _ => None,
    };
    !fixed.is_some_and(|source| {
        (child["routing"].get("source").is_none() || child["routing"]["source"] == source)
            && no_custom_outputs(child)
    })
}
pub(crate) fn child_visible(child: &Value, field: &Value) -> bool {
    let options = &field[3];
    if options["hidden"] == true {
        return false;
    }
    if options["when"].is_array()
        && child["parameters"][text(&options["when"][0])] != options["when"][1]
    {
        return false;
    }
    if options["whenRoute"].is_array()
        && child["routing"][text(&options["whenRoute"][0])] != options["whenRoute"][1]
    {
        return false;
    }
    field[0] != "pwmDutyPercent" || child["parameters"]["pwmEnabled"] == true
}
pub(crate) fn signal_label(project: &Value, reference: &str) -> String {
    if let Some(signal) = array(&metadata()["signals"])
        .iter()
        .find(|signal| signal["id"] == reference)
    {
        return text(&signal["label"]).into();
    }
    if let Some(tail) = reference.strip_prefix("instance:")
        && let Some((id, port)) = tail.rsplit_once(':')
    {
        for module in ["alg-observer", "alg-filter", "alg-compensator"] {
            if let Some(child) = array(&parameters(project, module)["children"])
                .iter()
                .find(|child| child["id"] == id)
            {
                if let Some(name) = child["outputNames"][port]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                {
                    return name.trim().into();
                }
                return format!(
                    "{} · {}",
                    text(&child["name"]),
                    match port {
                        "angle" => "角度",
                        "speed" => "角速度",
                        _ => "输出",
                    }
                );
            }
        }
    }
    reference.into()
}
pub(crate) fn observer_uses_model_angle(project: &Value) -> bool {
    if matches!(
        text(&parameters(project, "alg-feedback")["angleSource"]),
        "smo" | "flux"
    ) {
        return true;
    }
    if parameters(project, "alg-feedback")["angleSource"] != "observer" {
        return false;
    }
    let nodes = ["alg-observer", "alg-filter", "alg-compensator"]
        .iter()
        .flat_map(|module| fixed_children(project, module))
        .collect::<Vec<_>>();
    fn trace(reference: &str, nodes: &[Value], seen: &mut Vec<String>) -> bool {
        if ["smo.angle", "flux.angle"].contains(&reference) {
            return true;
        }
        let id = if let Some(tail) = reference.strip_prefix("instance:") {
            tail.rsplit_once(':').map(|v| v.0).unwrap_or("")
        } else {
            array(&metadata()["signals"])
                .iter()
                .find(|signal| signal["id"] == reference)
                .map(|signal| text(&signal["child"]))
                .unwrap_or("")
        };
        if id.is_empty() || seen.iter().any(|value| value == id) {
            return false;
        }
        seen.push(id.into());
        nodes
            .iter()
            .find(|child| child["id"] == id || child["type"] == id)
            .is_some_and(|child| {
                ["source", "secondary"]
                    .iter()
                    .any(|key| trace(text(&child["routing"][key]), nodes, seen))
            })
    }
    if project["instances"]["alg-observer"]["enabled"] != true {
        return false;
    }
    let output = text(&project["design"]["moduleContracts"]["alg-observer"]["output"]);
    let Some(structure) = array(&project["design"]["structures"])
        .iter()
        .find(|s| s["id"] == output)
    else {
        return false;
    };
    let Some(angle) = array(&structure["fields"])
        .iter()
        .find(|f| f["id"] == "alg-observer-output-angle")
        .or_else(|| {
            array(&structure["fields"])
                .iter()
                .find(|f| f["name"] == "angle")
        })
    else {
        return false;
    };
    if trace(
        text(&parameters(project, "alg-observer")["angleOutput"]),
        &nodes,
        &mut vec![],
    ) {
        return true;
    }
    fixed_children(project, "alg-observer")
        .iter()
        .filter(|child| {
            child["compiled"] == true
                && matches!(text(&child["type"]), "pll" | "low_pass" | "notch")
        })
        .any(|child| {
            ["angleOutput", "speedOutput", "output"].iter().any(|key| {
                text(&child["routing"][key])
                    .strip_prefix("field:")
                    .and_then(|r| r.split_once(':'))
                    .is_some_and(|(sid, fid)| {
                        percent_encoding::percent_decode_str(sid)
                            .decode_utf8()
                            .is_ok_and(|s| s == output)
                            && percent_encoding::percent_decode_str(fid)
                                .decode_utf8()
                                .is_ok_and(|f| f == text(&angle["id"]))
                    })
            }) && ["source", "secondary"]
                .iter()
                .any(|key| trace(text(&child["routing"][key]), &nodes, &mut vec![]))
        })
}
pub(crate) fn legacy_consumers(project: &Value) -> Vec<Value> {
    array(&metadata()["consumerSignals"]).iter().filter_map(|spec|{let reference=&parameters(project,text(&spec["moduleId"]))[text(&spec["paramKey"])];if reference.is_null()||matches!(reference.as_str(),Some(""|"default")){None}else{Some(json!({"moduleId":spec["moduleId"],"paramKey":spec["paramKey"],"label":spec["label"],"reference":reference,"signalLabel":signal_label(project,text(reference))}))}}).collect()
}
pub(crate) fn legacy_observer(project: &Value) -> Vec<Value> {
    array(&metadata()["observerOutputs"]).iter().filter_map(|field|{let reference=&parameters(project,"alg-observer")[text(&field[0])];if reference.is_null()||matches!(reference.as_str(),Some(""|"none")){None}else{Some(json!({"moduleId":"alg-observer","key":field[0],"label":field[1],"reference":reference,"signalLabel":signal_label(project,text(reference))}))}}).collect()
}

pub fn runtime_configuration(project: &Value) -> Result<Value, String> {
    if !project["instances"].is_object() {
        return Err("项目缺少模块配置。".into());
    }
    let mut entries = Vec::new();
    let mut functions = Vec::new();
    let mut legacy = Vec::new();
    for module in array(&catalog()["modules"]) {
        let id = text(&module["id"]);
        let instance = &project["instances"][id];
        if instance["enabled"] != true {
            continue;
        }
        if module["required"] != true && module["runtimeSwitchable"] == true {
            entries.push(json!({"id":format!("{id}.runtimeEnabled"),"moduleId":id,"moduleTitle":module["title"],"kind":"switch","key":"runtimeEnabled","label":"启用","type":"boolean","value":instance["runtimeEnabled"]==true,"apply":"module-boundary","description":"在模块调度边界切换，仍需满足依赖与状态条件。"}));
        }
        for child in fixed_children(project, id)
            .iter()
            .filter(|child| child["compiled"] == true)
        {
            let definition = fixed_function(child);
            if let Some(definition) = definition {
                let mut function = json!({"moduleId":id,"childId":child["id"],"functionId":definition["id"],"source":definition["source"],"outputs":definition["outputs"]});
                for key in ["inputs", "frequencyTracking", "retired"] {
                    if let Some(value) = definition.get(key) {
                        function[key] = value.clone();
                    }
                }
                functions.push(function);
            }
            if legacy_child(child) {
                legacy.push(json!({"moduleId":id,"childId":child["id"],"type":child["type"],"routing":child["routing"],"outputNames":child.get("outputNames").cloned().unwrap_or(json!({}))}));
            }
            let base = json!({"moduleId":id,"moduleTitle":module["title"],"childId":child["id"],"childTitle":definition.map(|d|d["title"].clone()).unwrap_or_else(||child["name"].clone()),"apply":"control-boundary"});
            let mut switch = base.clone();
            for(key,value)in json!({"id":format!("{id}.children.{}.enabled",text(&child["id"])),"kind":"switch","key":"enabled","label":"启用","type":"boolean","value":child["enabled"],"slot":"parameter"}).as_object().unwrap(){switch[key]=value.clone();}
            entries.push(switch);
            if child["type"] == "friction" {
                continue;
            }
            let fields = definition.map(|d| array(&d["fields"])).unwrap_or_else(|| {
                array(&metadata()["childTypes"][id])
                    .iter()
                    .find(|d| d["id"] == child["type"])
                    .map(|d| array(&d["fields"]))
                    .unwrap_or(&[])
            });
            for source_field in fields {
                let mut field = source_field.clone();
                if definition.is_some()
                    && text(&child["type"]).starts_with("encoder_tracking_")
                    && field[0] == "bandwidthHz"
                {
                    field[0] = "pllBandwidthHz".into();
                }
                if !child_visible(child, &field) {
                    continue;
                }
                let key = text(&field[0]);
                let options = &field[3];
                let mut entry = base.clone();
                for(key,value)in json!({"id":format!("{id}.children.{}.parameters.{key}",text(&child["id"])),"kind":"parameter","key":key,"label":field[1],"unit":field[2],"type":options["type"].as_str().unwrap_or("number"),"value":child["parameters"][key],"description":options["description"].as_str().unwrap_or(""),"slot":"parameter"}).as_object().unwrap(){entry[key]=value.clone();}
                for key in ["min", "max", "optional"] {
                    if let Some(value) = options.get(key) {
                        entry[key] = value.clone();
                    }
                }
                if options["choices"].is_array() {
                    entry["options"] = array(&options["choices"])
                        .iter()
                        .map(|choice| json!({"value":choice[0],"label":choice[1]}))
                        .collect::<Vec<_>>()
                        .into();
                }
                entries.push(entry);
            }
        }
        for field in array(&module["params"]) {
            let key = text(&field["key"]);
            if id == "alg-observer"
                && array(&metadata()["observerOutputs"])
                    .iter()
                    .any(|row| row[0] == key)
            {
                continue;
            }
            if !parameter_visible(project, id, field)
                || field["computed"] == true
                || ![
                    "number",
                    "integer",
                    "boolean",
                    "select",
                    "multiselect",
                    "text",
                    "string",
                ]
                .contains(&text(&field["type"]))
                || !["runtime", "init"].contains(&text(&field["phase"]))
            {
                continue;
            }
            let mut entry = json!({"id":format!("{id}.{key}"),"moduleId":id,"moduleTitle":module["title"],"kind":"parameter","key":key,"label":field["label"],"type":field["type"],"unit":field["unit"].as_str().unwrap_or(""),"value":instance["parameters"].get(key).filter(|v|!v.is_null()).cloned().unwrap_or_else(||field.get("defaultValue").cloned().unwrap_or(Value::Null)),"apply":if field["phase"]=="init"{"reinitialize"}else{"control-boundary"},"description":field["description"].as_str().unwrap_or("")});
            for key in ["min", "max", "step", "options"] {
                if let Some(value) = field.get(key) {
                    entry[key] = value.clone();
                }
            }
            entries.push(entry);
        }
    }
    let mut motion = json!({});
    if let Some(module) = array(&catalog()["modules"])
        .iter()
        .find(|m| m["id"] == "app-control")
    {
        for field in array(&module["params"]).iter().filter(|field| {
            field["type"] != "signal-reference"
                && !entries
                    .iter()
                    .any(|entry| entry["moduleId"] == "app-control" && entry["key"] == field["key"])
        }) {
            if let Some(value) = parameters(project, "app-control").get(text(&field["key"])) {
                motion[text(&field["key"])] = value.clone();
            }
        }
    }
    Ok(
        json!({"schemaVersion":3,"kind":"runtime-configuration","deviceBinding":"pending","entries":entries,"functions":functions,"legacyConfiguration":{"motion":motion},"legacyBindings":{"consumers":legacy_consumers(project),"observer":legacy_observer(project),"algorithms":legacy}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiler_fields_are_the_ui_schema_without_private_copies() {
        let ui = rtcore::configuration::localized(rtcore::configuration::catalog().clone());
        for module in array(&ui["modules"]) {
            let compiled = array(&catalog()["modules"])
                .iter()
                .find(|m| m["id"] == module["id"])
                .unwrap();
            assert_eq!(compiled["params"], module["params"], "{}", module["id"]);
        }
        for preset in array(&ui["faults"]) {
            let compiled = array(&metadata()["faultPresets"])
                .iter()
                .find(|p| p["id"] == preset["id"])
                .unwrap();
            assert_eq!(compiled["fields"], preset["fields"], "{}", preset["id"]);
        }
        for (id, children) in ui["children"].as_object().unwrap() {
            for child in array(children) {
                let compiled = array(&metadata()["childTypes"][id])
                    .iter()
                    .find(|c| c["id"] == child["id"])
                    .unwrap();
                let keys: Vec<_> = array(&compiled["fields"])
                    .iter()
                    .map(|f| f[0].clone())
                    .collect();
                assert_eq!(
                    keys,
                    array(&child["fields"])
                        .iter()
                        .map(|f| f["key"].clone())
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    #[test]
    fn runtime_data_matches_existing_javascript_contract_fixtures() {
        let fixtures: Value = serde_json::from_str(include_str!("model_fixtures.json")).unwrap();
        for fixture in array(&fixtures) {
            let actual = runtime_configuration(&fixture["project"]).unwrap();
            fn difference(a: &Value, b: &Value, path: &str) -> Option<String> {
                match (a, b) {
                    (Value::Object(a), Value::Object(b)) => {
                        for key in a.keys().chain(b.keys()) {
                            if a.get(key) != b.get(key) {
                                if let (Some(a), Some(b)) = (a.get(key), b.get(key)) {
                                    if let Some(diff) = difference(a, b, &format!("{path}.{key}")) {
                                        return Some(diff);
                                    }
                                } else {
                                    return Some(format!(
                                        "{path}.{key}: {:?} != {:?}",
                                        a.get(key),
                                        b.get(key)
                                    ));
                                }
                            }
                        }
                        None
                    }
                    (Value::Array(a), Value::Array(b)) => {
                        if a.len() != b.len() {
                            return Some(format!(
                                "{path}: length {} != {}; actual IDs {:?}; expected IDs {:?}",
                                a.len(),
                                b.len(),
                                a.iter().map(|v| &v["id"]).collect::<Vec<_>>(),
                                b.iter().map(|v| &v["id"]).collect::<Vec<_>>()
                            ));
                        }
                        a.iter()
                            .zip(b)
                            .enumerate()
                            .find_map(|(i, (a, b))| difference(a, b, &format!("{path}[{i}]")))
                    }
                    _ => {
                        if a == b {
                            None
                        } else {
                            Some(format!("{path}: {a} != {b}"))
                        }
                    }
                }
            }
            assert!(
                difference(&actual, &fixture["runtime"], "runtime").is_none(),
                "fixture {}: {}",
                fixture["name"],
                difference(&actual, &fixture["runtime"], "runtime").unwrap_or_default()
            );
        }
    }
}
