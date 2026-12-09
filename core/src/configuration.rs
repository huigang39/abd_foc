#[path = "equipment_profiles.rs"]
mod equipment_profiles;
use crate::{
    AngleDomain, BoardPreset, ControlMode, Direction, EncoderProtocol, Modulation, Project,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::OnceLock;

static CATALOG: OnceLock<Value> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torque_filter_migration_preserves_configured_rates() {
        let mut document = json!({"instances": {
            "app-control": {"parameters": {}},
            "alg-filter": {"parameters": {"children": [
                {"type": "load_torque_low_pass", "parameters": {"cutoffHz": 400, "velocityCutoffHz": 50, "outputVelocityCutoffHz": 20}}
            ]}},
            "alg-observer": {"parameters": {"children": [
                {"type": "torque_dob", "parameters": {"gain": 1, "cutoffHz": 16, "limitNm": 6}}
            ]}}
        }});
        migrate_module_ids(&mut document);
        let filter = "/instances/app-control/parameters/torqueVelocityCutoffHz";
        let output_filter = "/instances/app-control/parameters/torqueOutputVelocityCutoffHz";
        let observer = "/instances/alg-observer/parameters/children/0/parameters/slewNmS";
        assert_eq!(document.pointer(filter), Some(&json!(50)));
        assert_eq!(document.pointer(output_filter), Some(&json!(20)));
        assert_eq!(
            document.pointer("/instances/alg-filter/parameters/children/0/parameters/velocityCutoffHz"),
            None
        );
        assert_eq!(document.pointer(observer), Some(&json!(0)));
        *document.pointer_mut(observer).unwrap() = json!(8);
        migrate_module_ids(&mut document);
        assert_eq!(document.pointer(filter), Some(&json!(50)));
        assert_eq!(document.pointer(output_filter), Some(&json!(20)));
        assert_eq!(document.pointer(observer), Some(&json!(8)));
    }

    #[test]
    fn normalized_platforms_mcus_and_external_presets_load_cleanly() {
        let cat = catalog();
        let mcu_options: Vec<&str> = items(&cat["modelOptions"]["mcu"])
            .iter()
            .filter_map(|o| o["value"].as_str())
            .collect();
        assert_eq!(mcu_options, vec!["HPM5E3Y", "PSC3M5", "STM32H745"]);

        let reg = crate::platforms::registry();
        let platform_ids: Vec<&str> = reg.platforms.iter().map(|p| p.id.as_str()).collect();
        assert!(platform_ids.contains(&"stm32h7"));
        assert!(platform_ids.contains(&"hpm5e"));
        assert!(platform_ids.contains(&"psc3"));
        assert_eq!(crate::platforms::for_mcu("STM32H745").map(|p| p.id.as_str()), Some("stm32h7"));
        assert_eq!(crate::platforms::for_mcu("HPM5E3Y").map(|p| p.id.as_str()), Some("hpm5e"));
        assert_eq!(crate::platforms::for_mcu("PSC3M5").map(|p| p.id.as_str()), Some("psc3"));

        let board_ids: Vec<&str> = items(&cat["boardPresets"])
            .iter()
            .filter_map(|b| b["id"].as_str())
            .collect();
        assert!(board_ids.contains(&"neo"));
        assert!(board_ids.contains(&"ytd-hpm5e3y"));
        assert!(board_ids.contains(&"psc3-igan"));
        assert_eq!(items(&cat["actuatorPresets"]).len(), 16);

        let mut legacy = json!({
            "target": {"vendor": "st", "mcu": "STM32H745IIK6", "board": "NEO"},
            "memory": {"layout": {"mcu": "HPM5E3YIGN1"}},
            "catalog": {"drivers": [{"mcu": "PSC3M5FDS2LGQ1"}]}
        });
        migrate_module_ids(&mut legacy);
        assert_eq!(legacy["target"]["mcu"], "STM32H745");
        assert_eq!(legacy["memory"]["layout"]["mcu"], "HPM5E3Y");
        assert_eq!(legacy["catalog"]["drivers"][0]["mcu"], "PSC3M5");
    }
}

pub fn module_aliases() -> impl Iterator<Item = (&'static str, &'static str)> {
    items(&catalog()["modules"]).iter().flat_map(|module| {
        module
            .get("legacyId")
            .into_iter()
            .chain(items(&module["legacyIds"]))
            .filter_map(move |legacy| Some((legacy.as_str()?, module["id"].as_str()?)))
    })
}

pub fn canonical_mcu(raw: &str) -> &str {
    match raw.trim() {
        "STM32H745IIK6" | "STM32H745II" | "STM32H745" => "STM32H745",
        "HPM5E3YIGN1" | "HPM5E3YxGNx" | "HPM5E3Y" => "HPM5E3Y",
        "PSC3M5FDS2LGQ1" | "PSC3M5" => "PSC3M5",
        other => other,
    }
}

pub fn load_presets(subdir: &str) -> Vec<Value> {
    let mut dirs = Vec::new();
    if let Some(custom) = std::env::var_os("ABD_FOC_PRESETS_DIR") {
        dirs.push(std::path::PathBuf::from(custom));
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("presets"));
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cursor = exe.parent();
        while let Some(dir) = cursor {
            dirs.push(dir.join("presets"));
            cursor = dir.parent();
        }
    }
    dirs.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../presets"));
    dirs.push(crate::paths::data_directory().join("presets"));

    let mut seen_dirs = std::collections::BTreeSet::new();
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for base in dirs {
        let target = base.join(subdir);
        let Ok(canon) = target.canonicalize() else {
            continue;
        };
        if !seen_dirs.insert(canon.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&canon) else {
            continue;
        };
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")))
            .collect();
        paths.sort();
        for path in paths {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(mut val) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            migrate_mcu_fields(&mut val);
            let id = val
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| val.pointer("/asset/id").and_then(Value::as_str))
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
            if seen_ids.insert(id) {
                out.push(val);
            }
        }
    }
    out
}

fn migrate_mcu_fields(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if k == "mcu"
                    && let Value::String(s) = v
                {
                    let next = canonical_mcu(s);
                    if next != s {
                        *s = next.to_owned();
                    }
                } else {
                    migrate_mcu_fields(v);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                migrate_mcu_fields(item);
            }
        }
        _ => {}
    }
}

pub fn canonical_module_id(id: &str) -> &str {
    module_aliases()
        .find(|(old, _)| *old == id)
        .map_or(id, |(_, new)| new)
}

pub fn phase_current_role<'a>(resource: &'a Value, index: usize) -> &'a str {
    let role = string(&resource["role"]);
    if matches!(role, "u" | "v" | "w") {
        return role;
    }
    match string(&resource["id"]) {
        "iu" | "u" => return "u",
        "iv" | "v" => return "v",
        "iw" | "w" => return "w",
        _ => {}
    }
    let name = string(&resource["name"]).trim_start();
    if let Some(first) = name.chars().next() {
        match first.to_ascii_lowercase() {
            'u' => return "u",
            'v' => return "v",
            'w' => return "w",
            _ => {}
        }
    }
    match index {
        0 => "u",
        1 => "v",
        _ => "w",
    }
}

pub fn is_drv8353_spi_resource(drivers_params: &Value, resource: &Value) -> bool {
    let model = string(&drivers_params["gateDriverModel"]);
    drivers_params["gateDriverCapability"] == "present"
        && model.starts_with("DRV8353")
        && !string(&drivers_params["gateDriverResource"]).is_empty()
        && resource["id"] == drivers_params["gateDriverResource"]
        && resource["kind"] == "spi"
}

pub fn migrate_module_ids(value: &mut Value) {
    fn renamed_identifier(id: &str) -> Option<String> {
        module_aliases().find_map(|(old, new)| {
            id.strip_prefix(old)
                .filter(|suffix| suffix.is_empty() || suffix.starts_with(['-', '.', ':']))
                .map(|suffix| format!("{new}{suffix}"))
        })
    }
    fn visit(value: &mut Value, role: &str) {
        match value {
            Value::Object(map) => {
                for key in map.keys().cloned().collect::<Vec<_>>() {
                    if let Some(renamed) = renamed_identifier(&key) {
                        let old_value = map.remove(&key).unwrap();
                        map.entry(renamed).or_insert(old_value);
                    }
                }
                for (key, entry) in map.iter_mut() {
                    visit(entry, key);
                }
            }
            Value::Array(entries) => entries.iter_mut().for_each(|entry| visit(entry, role)),
            Value::String(id)
                if matches!(
                    role,
                    "id" | "moduleId"
                        | "source"
                        | "owner"
                        | "consumers"
                        | "dependencies"
                        | "module"
                        | "fromModule"
                        | "toModule"
                        | "input"
                        | "output"
                        | "state"
                        | "fieldId"
                        | "sourceStructure"
                        | "targetStructure"
                        | "sourceField"
                        | "targetField"
                ) =>
            {
                let canonical = canonical_module_id(id);
                if canonical != id {
                    *id = canonical.to_owned();
                } else if (id.starts_with("bsp-safety-") || id.starts_with("hw-safety-"))
                    && let Some(canonical) = renamed_identifier(id)
                {
                    *id = canonical;
                }
            }
            Value::String(s) if role == "mcu" => {
                let next = canonical_mcu(s);
                if next != s {
                    *s = next.to_owned();
                }
            }
            _ => {}
        }
    }
    visit(value, "");
    crate::control_modes::migrate_configuration(value);
    crate::torque_sensor::migrate_configuration(value);
    crate::temperature_filters::initialize(value);
    crate::sensorless::migrate(value);
    if let Some(children) = value.pointer_mut("/instances/alg-observer/parameters/children").and_then(Value::as_array_mut) {
        for child in children {
            if child["type"] == "torque_dob"
                && let Some(parameters) = child["parameters"].as_object_mut()
            {
                parameters.remove("inertia");
                parameters.entry("slewNmS").or_insert(json!(0));
            }
        }
    }
    if let Some(children) = value.pointer_mut("/instances/alg-compensator/parameters/children").and_then(Value::as_array_mut) {
        for child in children {
            if child["type"] == "current_calibration" {
                if let Some(parameters) = child["parameters"].as_object_mut() {
                    parameters.remove("durationMs");
                }
            }
        }
    }
    crate::control_loops::initialize(value);
    let mut migrated_vel: Option<Value> = None;
    let mut migrated_out_vel: Option<Value> = None;
    if let Some(children) = value.pointer_mut("/instances/alg-filter/parameters/children").and_then(Value::as_array_mut) {
        for child in children {
            if child["type"] == "load_torque_low_pass"
                && let Some(parameters) = child["parameters"].as_object_mut()
            {
                if let Some(v) = parameters.remove("velocityCutoffHz") {
                    migrated_vel = Some(v);
                }
                if let Some(v) = parameters.remove("outputVelocityCutoffHz") {
                    migrated_out_vel = Some(v);
                }
            }
        }
    }
    if let Some(control_params) = value
        .pointer_mut("/instances/app-control/parameters")
        .and_then(Value::as_object_mut)
    {
        if let Some(v) = migrated_vel {
            control_params.entry("torqueVelocityCutoffHz").or_insert(v);
        }
        if let Some(v) = migrated_out_vel {
            control_params.entry("torqueOutputVelocityCutoffHz").or_insert(v);
        }
    }
    crate::actuator::initialize(value);
    crate::firmware_policy::migrate_configuration(value);
}

pub fn catalog() -> &'static Value {
    CATALOG.get_or_init(|| {
        let mut catalog: Value =
            serde_json::from_str(include_str!("../configuration/catalog.json")).unwrap();
        let providers = crate::platforms::registry();
        let mcus = crate::platforms::bundled::MCUS
            .iter()
            .map(|text| serde_json::from_str::<Value>(text).expect("bundled MCU"))
            .chain(
                providers
                    .platforms
                    .iter()
                    .flat_map(|p| p.mcus.iter().cloned()),
            );
        for mcu in mcus {
            let model = mcu["mcu"].as_str().unwrap_or(string(&mcu["prefix"]));
            if !items(&catalog["modelOptions"]["mcu"])
                .iter()
                .any(|o| o["value"] == model)
            {
                catalog["modelOptions"]["mcu"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"value":model,"label":model}));
            }
            let definitions = catalog["mcus"].as_array_mut().unwrap();
            definitions.retain(|existing| existing["prefix"] != mcu["prefix"]);
            definitions.push(mcu);
        }
        let mut board_presets = load_presets("boards");
        for board in providers.platforms.iter().flat_map(|p| p.boards.iter()) {
            if !board_presets.iter().any(|existing| existing["id"] == board["id"]) {
                board_presets.push(board.clone());
            }
        }
        catalog["boardPresets"] = json!(board_presets);
        catalog["actuatorPresets"] = json!(load_presets("actuators"));
        catalog
    })
}

pub fn function_available(project: &Value, module_id: &str, function: &str) -> bool {
    project["build"]["firmwareTarget"] != "foc-v1"
        || module(module_id)["firmware"]["functions"]
            .as_array()
            .is_none_or(|functions| functions.iter().any(|item| item == function))
}

pub fn firmware_field(project: &Value, module_id: &str, field: &Value) -> Value {
    let mut field = field.clone();
    if project["build"]["firmwareTarget"] == "foc-v1" {
        let allowed = &module(module_id)["firmware"]["options"][string(&field["key"])];
        if let Some(allowed) = allowed.as_array() {
            for option in field["options"].as_array_mut().into_iter().flatten() {
                if !matches!(string(&option["value"]), "" | "unselected")
                    && !allowed.contains(&option["value"])
                {
                    option["disabled"] = json!(true);
                }
            }
        }
    }
    if project["build"]["firmwareTarget"] == "foc-v1" {
        let encoder = crate::platforms::for_project(project).is_some_and(|p| p.supports("encoder"));
        let key = string(&field["key"]).to_owned();
        if !encoder {
            for option in field["options"].as_array_mut().into_iter().flatten() {
                if module_id == "bsp-drivers"
                    && matches!(
                        key.as_str(),
                        "encoderCapability" | "outputEncoderCapability"
                    )
                    && option["value"] == "present"
                    || module_id == "alg-feedback"
                        && key == "angleSource"
                        && option["value"] == "encoder"
                {
                    option["disabled"] = json!(true);
                }
            }
        }
    }
    if module_id == "app-state"
        && matches!(string(&field["key"]), "cia402Modes" | "cia402DefaultMode")
        && let Some(options) = field["options"].as_array_mut()
    {
        options.retain(|option| {
            crate::control_loops::mode_available(project, string(&option["value"]))
        });
    }
    crate::actuator::control_fields(project, &json!([field]))[0].take()
}

fn bus_voltage_range(value: &Value) -> (f64, f64) {
    value
        .as_str()
        .and_then(|text| {
            let (min, max) = text.split_once('-')?;
            Some((
                min.trim().parse::<f64>().ok()?,
                max.trim().parse::<f64>().ok()?,
            ))
        })
        .unwrap_or((0.0, 0.0))
}

pub fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub fn label(value: &Value) -> &str {
    let raw = string(value);
    raw.strip_prefix("$i18n:")
        .and_then(crate::i18n::lookup)
        .unwrap_or(raw)
}

pub fn localized(mut value: Value) -> Value {
    match &mut value {
        Value::String(text) => {
            if let Some(message) = text.strip_prefix("$i18n:").and_then(crate::i18n::lookup) {
                *text = message.to_owned();
            }
        }
        Value::Array(values) => values.iter_mut().for_each(|v| *v = localized(v.take())),
        Value::Object(values) => values.values_mut().for_each(|v| *v = localized(v.take())),
        _ => {}
    }
    value
}

pub fn module(id: &str) -> &'static Value {
    items(&catalog()["modules"])
        .iter()
        .find(|m| m["id"] == id)
        .unwrap_or(&Value::Null)
}

pub fn field(module_id: &str, key: &str) -> &'static Value {
    items(&module(module_id)["params"])
        .iter()
        .find(|f| f["key"] == key)
        .unwrap_or(&Value::Null)
}

pub fn mcu_definition(mcu: &str) -> &'static Value {
    items(&catalog()["mcus"])
        .iter()
        .find(|f| mcu.to_uppercase().starts_with(string(&f["prefix"])))
        .unwrap_or(&Value::Null)
}

pub fn child_definition(module_id: &str, kind: &str) -> &'static Value {
    items(&catalog()["children"][module_id])
        .iter()
        .find(|f| f["id"] == kind)
        .unwrap_or(&Value::Null)
}

pub fn peripheral_interface(resource: &Value) -> Option<&'static str> {
    match string(&resource["kind"]) {
        "uart" if resource["settings"]["physical"] == "rs485" => Some("rs485"),
        "uart" => Some("uart"),
        "spi" => Some("spi"),
        "i2c" => Some("i2c"),
        "can" => Some("can"),
        "adc" => Some("adc"),
        "timer" if resource["settings"]["mode"] == "encoder" => Some("abz"),
        _ => None,
    }
}

pub fn peripheral_rate_key(resource: &Value) -> Option<&'static str> {
    match peripheral_interface(resource) {
        Some("uart" | "rs485" | "can") => Some("bitrate"),
        Some("spi" | "i2c") => Some("clockHz"),
        _ => None,
    }
}

pub fn bind_driver(parameters: &mut Value, prefix: &str, resource: Option<&Value>) {
    let interface = declared_driver_interface(parameters, prefix)
        .or_else(|| resource.and_then(peripheral_interface));
    parameters[format!("{prefix}Resource")] =
        resource.map(|r| r["id"].clone()).unwrap_or(json!(""));
    parameters[format!("{prefix}Interface")] = json!(interface.unwrap_or("unselected"));
    parameters[format!("{prefix}Bitrate")] = resource
        .and_then(|r| peripheral_rate_key(r).map(|key| r["settings"][key].clone()))
        .unwrap_or(Value::Null);
}

fn declared_driver(parameters: &Value, prefix: &str) -> Option<&'static Value> {
    let model = string(&parameters[format!("{prefix}Model")]);
    items(&catalog()["devices"]).iter().find(|device| {
        items(&device["aliases"])
            .iter()
            .any(|alias| label(alias) == model)
    })
}

fn declared_driver_interface(parameters: &Value, prefix: &str) -> Option<&'static str> {
    let device = declared_driver(parameters, prefix)?;
    let declared = string(&device["prefix"]);
    match string(&device["parameters"][format!("{declared}Interface")]) {
        "rs485" => Some("rs485"),
        "uart" => Some("uart"),
        "spi" => Some("spi"),
        "i2c" => Some("i2c"),
        "can" => Some("can"),
        "adc" => Some("adc"),
        "abz" => Some("abz"),
        _ => None,
    }
}

fn declared_driver_physical(parameters: &Value, prefix: &str) -> Option<&'static str> {
    let device = declared_driver(parameters, prefix)?;
    let declared = string(&device["prefix"]);
    let resource = items(&device["resources"])
        .iter()
        .find(|r| r["id"] == device["parameters"][format!("{declared}Resource")])?;
    match string(&resource["settings"]["physical"]) {
        "uart" => Some("uart"),
        "rs485" => Some("rs485"),
        _ => None,
    }
}

pub fn shared_encoder(parameters: &Value, resources: &[Value]) -> bool {
    if parameters["encoderCapability"] != "present"
        || parameters["outputEncoderCapability"] != "present"
    {
        return false;
    }
    let motor = &parameters["motorEncoderResource"];
    let output = &parameters["outputEncoderResource"];
    let a = resources.iter().find(|r| r["id"] == *motor);
    let b = resources.iter().find(|r| r["id"] == *output);
    let same_port = motor == output
        || a.zip(b).is_some_and(|(a, b)| {
            !string(&a["instance"]).is_empty()
                && a["kind"] == "uart"
                && b["kind"] == "uart"
                && a["instance"] == b["instance"]
        });
    if !same_port {
        return false;
    }
    let model = |key: &str| {
        items(&catalog()["encoderModels"])
            .iter()
            .find(|m| label(&m["model"]) == string(&parameters[key]))
    };
    if model("motorEncoderModel")
        .zip(model("outputEncoderModel"))
        .is_some_and(|(a, b)| a["family"] == b["family"] && a["channel"] != b["channel"])
    {
        return true;
    }
    let first = items(&parameters["motorEncoderCommands"]);
    let second = items(&parameters["outputEncoderCommands"]);
    !string(motor).is_empty()
        && !first.is_empty()
        && first.len() == second.len()
        && first.iter().any(|c| c["purpose"] == "data")
        && first.iter().zip(second).all(|(a, b)| {
            [
                "purpose",
                "mode",
                "requestHex",
                "headerHex",
                "footerHex",
                "frameBytes",
                "checksum",
                "checksumStart",
                "periodUs",
                "startupDelayUs",
            ]
            .iter()
            .all(|key| a[*key] == b[*key])
        })
}

pub fn field_visible(field: &Value, parameters: &Value) -> bool {
    if field["hidden"] == true {
        return false;
    }
    if let Some(condition) = field["when"].as_array()
        && parameters[string(&condition[0])] != condition[1]
    {
        return false;
    }
    if let Some(key) = field["enabledBy"].as_str()
        && parameters[key] != true
    {
        return false;
    }
    let key = string(&field["key"]);
    if key == "pwmDutyPercent" && parameters["pwmEnabled"] != true {
        return false;
    }
    if key.starts_with("cia402") || key.starts_with("profile") || field["profileModes"].is_array() {
        if parameters["stateMachine"] != "cia402" {
            return false;
        }
        if let Some(modes) = field["profileModes"].as_array()
            && !modes
                .iter()
                .any(|mode| items(&parameters["cia402Modes"]).contains(mode))
        {
            return false;
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Configuration(pub Value);

impl Configuration {
    pub fn add_board_preset(&mut self, preset_id: &str) -> Result<(), String> {
        let preset = items(&catalog()["boardPresets"])
            .iter()
            .find(|p| p["id"] == preset_id)
            .ok_or("未知板型。")?;
        let mut driver = localized(preset["driver"].clone());
        let id = (1..)
            .map(|i| format!("{preset_id}-{i}"))
            .find(|id| {
                !items(&self.0["catalog"]["drivers"])
                    .iter()
                    .any(|d| d["id"] == *id)
            })
            .unwrap();
        driver["id"] = json!(id);
        let mut execution = Self::empty().0["execution"].clone();
        execution["mcu"] = driver["mcu"].clone();
        let boot = mcu_definition(string(&driver["mcu"]))["cores"][0]["id"].clone();
        execution["bootCore"] = boot.clone();
        for assignment in execution["assignments"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            *assignment = boot.clone();
        }
        driver["deployment"] = json!({"memory":mcu_definition(string(&driver["mcu"]))["memory"],"execution":execution});
        driver["deployment"]["memory"]["layout"]["board"] = driver["board"].clone();
        driver["deployment"]["memory"]["layout"]["mcu"] = driver["mcu"].clone();
        self.0["catalog"]["drivers"]
            .as_array_mut()
            .ok_or("驱动器列表无效。")?
            .push(driver);
        self.select_board(&id)?;
        self.0["build"]["compiler"] = json!("gcc");
        self.0["operation"]["transport"] = json!("jlink");
        Ok(())
    }

    pub fn select_board(&mut self, id: &str) -> Result<(), String> {
        let next = items(&self.0["catalog"]["drivers"])
            .iter()
            .find(|d| d["id"] == id)
            .ok_or("未知驱动器。")?
            .clone();
        if self.0["catalog"]["activeDriverId"] == id {
            return Ok(());
        }
        let previous = self.0["catalog"]["activeDriverId"].clone();
        let mut hardware = json!({});
        for module in [
            "bsp-platform",
            "bsp-peripherals",
            "bsp-drivers",
            "bsp-protection",
        ] {
            hardware[module] = self.parameters(module).clone();
        }

        if let Some(fields) = hardware["bsp-drivers"].as_object_mut() {
            fields.remove("motorEncoderCapability");
        }
        let deployment = json!({"memory":self.0["memory"],"execution":self.0["execution"]});
        if let Some(old) = self.0["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|d| d["id"] == previous))
        {
            old["hardware"] = hardware;
            old["deployment"] = deployment;
        }
        let changed_arch = mcu_definition(string(&self.0["target"]["mcu"]))["architecture"]
            != mcu_definition(string(&next["mcu"]))["architecture"];
        self.0["target"] = json!({"vendor":next["vendor"],"mcu":next["mcu"],"board":next["board"]});
        self.0["catalog"]["activeDriverId"] = json!(id);
        for module in [
            "bsp-platform",
            "bsp-peripherals",
            "bsp-drivers",
            "bsp-protection",
        ] {
            if next["hardware"][module].is_object() {
                *self.parameters_mut(module) = next["hardware"][module].clone();
            }
        }
        if next["deployment"].is_object() {
            self.0["memory"] = next["deployment"]["memory"].clone();
            self.0["execution"] = next["deployment"]["execution"].clone();
        } else {
            let mcu = mcu_definition(string(&next["mcu"]));
            let defaults = Self::empty();
            self.0["memory"] = if mcu["memory"].is_object() {
                localized(mcu["memory"].clone())
            } else {
                defaults.0["memory"].clone()
            };
            let mut execution = defaults.0["execution"].clone();
            let boot = json!(string(&mcu["cores"][0]["id"]));
            execution["mcu"] = next["mcu"].clone();
            execution["bootCore"] = boot.clone();
            for assignment in execution["assignments"]
                .as_object_mut()
                .unwrap()
                .values_mut()
            {
                *assignment = boot.clone();
            }
            self.0["execution"] = execution;
        }
        if changed_arch {
            self.0["build"]["toolchainId"] = json!("");
            self.0["build"]["version"] = json!("");
        }
        crate::cache_policy::initialize(&mut self.0);
        self.ensure_common_resources();
        Ok(())
    }

    pub fn empty() -> Self {
        let mut value =
            localized(serde_json::from_str(include_str!("../configuration/empty.json")).unwrap());
        migrate_module_ids(&mut value);
        crate::firmware_policy::initialize(&mut value);
        Self(value)
    }

    pub fn example() -> Self {
        let mut value: Value =
            serde_json::from_str(include_str!("../../projects/NEO_75H_KW/NEO_75H_KW.json"))
                .unwrap();

        if let Some(configuration) = value.get_mut("configuration") {
            value = configuration.take();
        }
        let mut value = localized(value);
        migrate_module_ids(&mut value);
        crate::firmware_policy::initialize(&mut value);
        crate::speed_feedback::migrate(&mut value);
        Self(value)
    }

    pub fn parse(mut value: Value) -> Result<Self, String> {
        migrate_module_ids(&mut value);
        crate::firmware_policy::initialize(&mut value);
        if value["schemaVersion"] != 2 {
            return Err(crate::tr!(
                "rtstore.unsupported_project_version",
                version = value["schemaVersion"]
            ));
        }

        if value["build"]["firmwareTarget"] == "minimum-foc-v1" {
            value["build"]["firmwareTarget"] = Value::String("foc-v1".into());
        }
        for fault in value["design"]["faults"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if fault["action"] == "trip" {
                fault["action"] = Value::String("stop".into());
            }
        }

        if let Some(drivers) = value["catalog"]["drivers"].as_array_mut() {
            for driver in drivers {
                if let Some(plan) = driver.get("deployment")
                    && (!plan["memory"].is_object()
                        || !plan["execution"].is_object()
                        || !plan["execution"]["assignments"].is_object())
                {
                    return Err("驱动器部署快照无效。".into());
                }
                if driver["busVoltageRangeV"].is_null()
                    && let (Some(min), Some(max)) = (
                        driver["busVoltageMinV"].as_f64(),
                        driver["busVoltageMaxV"].as_f64(),
                    )
                {
                    driver["busVoltageRangeV"] = json!(format!("{min}-{max}"));
                }
                if driver.get("busVoltageMinV").is_some() {
                    driver["busVoltageMinV"] = Value::Null;
                }
                if driver.get("busVoltageMaxV").is_some() {
                    driver["busVoltageMaxV"] = Value::Null;
                }
            }
        }
        for key in ["target", "instances", "catalog", "design", "build"] {
            if !value[key].is_object() {
                return Err(crate::tr!("configuration.invalid_section", section = key));
            }
        }
        for definition in items(&catalog()["modules"]) {
            let id = string(&definition["id"]);
            if !value["instances"][id]["parameters"].is_object() {
                return Err(crate::tr!("configuration.invalid_section", section = id));
            }
        }
        for path in [
            "/catalog/actuators",
            "/catalog/drivers",
            "/design/schedule/tasks",
            "/design/faults",
            "/instances/bsp-peripherals/parameters/resources",
        ] {
            if !value.pointer(path).is_some_and(Value::is_array) {
                return Err(crate::tr!("configuration.invalid_section", section = path));
            }
        }
        for path in [
            "/instances/alg-observer/parameters/children",
            "/instances/alg-filter/parameters/children",
            "/instances/alg-compensator/parameters/children",
            "/instances/app-communication/parameters/buses",
        ] {
            if !value.pointer(path).is_some_and(Value::is_array) {
                return Err(crate::tr!("configuration.invalid_section", section = path));
            }
        }
        for (path, objects) in [
            (
                "/instances/bsp-peripherals/parameters/resources",
                &["pins", "settings"][..],
            ),
            (
                "/instances/alg-observer/parameters/children",
                &["parameters"][..],
            ),
            (
                "/instances/alg-filter/parameters/children",
                &["parameters"][..],
            ),
            (
                "/instances/alg-compensator/parameters/children",
                &["parameters"][..],
            ),
            ("/catalog/actuators", &["motor", "reducer"][..]),
            ("/catalog/drivers", &[][..]),
            ("/design/schedule/tasks", &[][..]),
            ("/design/faults", &[][..]),
            ("/instances/app-communication/parameters/buses", &[][..]),
        ] {
            let mut ids = std::collections::BTreeSet::new();
            for row in items(value.pointer(path).unwrap_or(&Value::Null)) {
                if !row.is_object()
                    || string(&row["id"]).is_empty()
                    || !ids.insert(string(&row["id"]))
                    || objects.iter().any(|key| !row[*key].is_object())
                {
                    return Err(crate::tr!("configuration.invalid_section", section = path));
                }
            }
        }
        crate::speed_feedback::validate_shape(
            &value["instances"]["app-control"]["parameters"]["speedFeedback"],
        )?;
        crate::speed_feedback::migrate(&mut value);
        Ok(Self(value))
    }

    pub fn parameters(&self, id: &str) -> &Value {
        &self.0["instances"][id]["parameters"]
    }
    pub fn parameters_mut(&mut self, id: &str) -> &mut Value {
        &mut self.0["instances"][id]["parameters"]
    }
    pub fn selected(&self, kind: &str) -> &Value {
        let (collection, key) = if kind == "actuator" {
            ("actuators", "activeActuatorId")
        } else {
            ("drivers", "activeDriverId")
        };
        items(&self.0["catalog"][collection])
            .iter()
            .find(|item| item["id"] == self.0["catalog"][key])
            .unwrap_or(&Value::Null)
    }

    pub fn set_parameter(&mut self, id: &str, key: &str, value: Value) {
        self.parameters_mut(id)[key] = value;
    }

    pub fn derive_driver_interfaces(&mut self) {
        let mut parameters = self.parameters("bsp-drivers").clone();
        let mut resources = self.parameters("bsp-peripherals")["resources"].clone();
        let Some(list) = resources.as_array_mut() else {
            return;
        };
        for role in items(&catalog()["sensorRoles"]) {
            let prefix = string(&role["prefix"]);
            if parameters[string(&role["capability"])] != "present" {
                continue;
            }
            if let Some(interface) = declared_driver_interface(&parameters, prefix) {
                parameters[format!("{prefix}Interface")] = json!(interface);
                if let Some(physical) = declared_driver_physical(&parameters, prefix)
                    && let Some(resource) = list
                        .iter_mut()
                        .find(|r| r["id"] == parameters[format!("{prefix}Resource")])
                    && resource["kind"] == "uart"
                {
                    resource["settings"]["physical"] = json!(physical);
                }
            }
        }
        for driver in items(&parameters["customDrivers"]) {
            let interface = string(&driver["physical"]);
            if matches!(interface, "uart" | "rs485")
                && let Some(resource) = list.iter_mut().find(|r| r["id"] == driver["resource"])
                && resource["kind"] == "uart"
            {
                resource["settings"]["physical"] = json!(interface);
            }
        }
        *self.parameters_mut("bsp-drivers") = parameters;
        self.set_parameter("bsp-peripherals", "resources", resources);
    }

    pub fn ensure_common_resources(&mut self) {
        let board = self.parameters_mut("bsp-peripherals");
        let topology = string(&board["currentTopology"]).to_owned();
        let list = board["resources"].as_array_mut().unwrap();
        let mut missing = Vec::new();
        if !list.iter().any(|r| r["preset"] == "phase-current") {
            let count = match topology.as_str() {
                "single_shunt" => 1,
                "two_shunt" => 2,
                _ => 3,
            };
            missing.extend(std::iter::repeat_n("phase-current", count));
        }
        for preset in ["bus-voltage", "temperature", "pwm"] {
            if !list.iter().any(|r| r["preset"] == preset) {
                missing.push(preset);
            }
        }
        for preset in missing {
            let definition = items(&catalog()["resourcePresets"])
                .iter()
                .find(|p| p["id"] == preset)
                .unwrap();
            let mut resource = localized(definition["template"].clone());
            resource["id"] = json!(
                (1..)
                    .map(|i| format!("common-{preset}-{i}"))
                    .find(|id| !list.iter().any(|r| r["id"] == *id))
                    .unwrap()
            );
            list.push(resource);
        }
    }

    pub fn from_legacy(project: &Project) -> Self {
        let mut c = Self::empty();
        c.0["name"] = json!(project.name);
        c.0["revision"] = json!(project.revision);
        c.0["target"] = json!({"vendor":"st","mcu":project.target.mcu,"board":if project.target.preset == BoardPreset::NeoH745 {"NEO"} else {""}});
        let mut actuator = localized(catalog()["equipment"]["actuatorTemplate"].clone());
        actuator["name"] = json!(project.motor.name);
        for (key, value) in [
            ("polePairs", project.motor.pole_pairs as f64),
            ("resistanceOhm", project.motor.resistance_ohm),
            ("inductanceDH", project.motor.ld_mh / 1000.0),
            ("inductanceQH", project.motor.lq_mh / 1000.0),
            ("ratedCurrentA", project.motor.rated_current_a),
            ("maxCurrentA", project.motor.peak_current_a),
            ("maxSpeedRpm", project.motor.max_speed_rpm),
        ] {
            actuator["motor"][key] = json!(value);
        }
        actuator["reducer"]["ratio"] = json!(project.motor.gear_ratio);
        c.0["catalog"]["activeActuatorId"] = actuator["id"].clone();
        c.0["catalog"]["actuators"] = json!([actuator]);
        let mut driver = localized(catalog()["equipment"]["driverTemplate"].clone());
        driver["name"] = json!(project.target.mcu);
        driver["mcu"] = json!(project.target.mcu);
        driver["board"] = c.0["target"]["board"].clone();
        for (key, value) in [
            ("busVoltageV", project.power.nominal_bus_v),
            ("maxCurrentA", project.protection.overcurrent_a),
            ("shuntResistanceOhm", project.power.shunt_mohm / 1000.0),
            ("currentAmplifierGain", project.power.amplifier_gain),
            ("busVoltageScale", project.power.bus_divider),
        ] {
            driver[key] = json!(value);
        }
        driver["busVoltageRangeV"] = json!(format!(
            "{}-{}",
            project.power.min_bus_v, project.power.max_bus_v
        ));
        c.0["catalog"]["activeDriverId"] = driver["id"].clone();
        c.0["catalog"]["drivers"] = json!([driver]);
        for (key, value) in [
            ("pwmHz", project.power.pwm_hz as f64),
            ("deadtimeNs", project.power.deadtime_ns as f64),
            ("currentLoopDivider", project.control.current_divider as f64),
            ("adcReferenceV", project.power.adc_reference_v),
            (
                "adcOffsetDurationMs",
                project.protection.offset_duration_ms as f64,
            ),
        ] {
            c.set_parameter("bsp-peripherals", key, json!(value));
        }
        c.set_parameter(
            "bsp-platform",
            "oscillatorHz",
            json!(project.target.hse_mhz * 1e6),
        );
        c.set_parameter("bsp-platform", "clockSource", json!("external"));
        c.set_parameter("bsp-platform","coreConfigs",json!({"cm7":{"clockHz":project.target.core_mhz*1e6},"cm4":{"clockHz":project.target.core_mhz*0.5e6}}));
        c.set_parameter("bsp-platform", "flashKiB", json!(project.target.flash_kib));
        c.set_parameter("alg-current", "kpD", json!(project.control.current_kp));
        c.set_parameter("alg-current", "kpQ", json!(project.control.current_kp));
        c.set_parameter("alg-current", "kiD", json!(project.control.current_ki));
        c.set_parameter("alg-current", "kiQ", json!(project.control.current_ki));
        c.set_parameter(
            "alg-modulation",
            "method",
            json!(if project.control.modulation == Modulation::Svpwm {
                "svpwm"
            } else {
                "spwm"
            }),
        );
        c.set_parameter("alg-modulation", "dutyMin", json!(project.control.duty_min));
        c.set_parameter("alg-modulation", "dutyMax", json!(project.control.duty_max));
        c.set_parameter("app-control", "speedKp", json!(project.control.speed_kp));
        c.set_parameter("app-control", "speedKi", json!(project.control.speed_ki));
        if let Some(task) = c.0["design"]["schedule"]["tasks"]
            .as_array_mut()
            .and_then(|tasks| tasks.iter_mut().find(|t| t["id"] == "control"))
        {
            task["frequencyHz"] = json!(project.speed_hz());
        }
        c.set_parameter(
            "app-control",
            "activeMode",
            json!(project.control.mode.design_mode()),
        );
        c.0["operation"]["mode"] = json!(project.control.mode.key());
        c.set_parameter("app-control", "controlLoops", json!(["speed"]));
        c.set_parameter(
            "app-calibration",
            "electricalZeroCurrentA",
            json!(project.protection.calibration_current_a),
        );
        c.set_parameter("app-calibration", "electricalZeroSource", json!("forced"));
        c.set_parameter("app-calibration", "procedures", json!(["electrical_zero"]));
        c.set_parameter("bsp-drivers", "encoderCapability", json!("present"));
        c.set_parameter("bsp-drivers", "motorEncoderModel", json!("legacy-encoder"));
        c.set_parameter(
            "bsp-drivers",
            "motorEncoderInterface",
            json!(match project.feedback.protocol {
                EncoderProtocol::Rs485 => "rs485",
                EncoderProtocol::Spi => "spi",
                EncoderProtocol::Abi => "abz",
            }),
        );
        c.set_parameter("bsp-drivers", "encoderBits", json!(project.feedback.bits));
        c.set_parameter(
            "bsp-drivers",
            "motorEncoderBitrate",
            json!(project.feedback.baud),
        );
        c.set_parameter(
            "bsp-drivers",
            "motorEncoderTimeoutUs",
            json!(project.feedback.timeout_us),
        );
        c.set_parameter(
            "bsp-drivers",
            "motorEncoderAngleDomain",
            json!(if project.feedback.domain == AngleDomain::Electrical {
                "electrical"
            } else {
                "mechanical"
            }),
        );
        c.set_parameter(
            "bsp-drivers",
            "gateDriverEnablePin",
            json!(project.power.gate_pin),
        );
        let mut resources = Vec::new();
        for i in 0..project.peripherals.current_count.min(3) as usize {
            resources.push(json!({"id":format!("current-{i}"),"name":format!("ADC {}",i+1),"preset":"phase-current","kind":"adc","instance":project.peripherals.current_adc[i].instance,"pins":{project.peripherals.current_adc[i].channel.clone():project.power.current_pins[i]},"settings":{"sampleCycles":project.peripherals.current_adc[i].sample_cycles,"adcBits":project.power.adc_bits}}));
        }
        resources.push(json!({"id":"bus-voltage","name":"Bus voltage","kind":"adc","preset":"bus-voltage","instance":project.peripherals.voltage_adc.instance,"pins":{project.peripherals.voltage_adc.channel.clone():project.power.bus_pin},"settings":{"sampleCycles":project.peripherals.voltage_adc.sample_cycles,"adcBits":project.power.adc_bits}}));
        let signals = if project.peripherals.pwm_instance.starts_with("HRTIM") {
            ["A1", "A2", "B1", "B2", "C1", "C2"]
        } else {
            ["CH1", "CH1N", "CH2", "CH2N", "CH3", "CH3N"]
        };
        resources.push(json!({"id":"pwm","name":"PWM","kind":"pwm","preset":"pwm","instance":project.peripherals.pwm_instance,"pins":signals.into_iter().zip(project.power.pwm_pins.iter()).map(|(signal,pin)|(signal.to_owned(),json!(pin))).collect::<serde_json::Map<_,_>>(),"settings":{"mode":"pwm","alignment":"center","polarity":"high"}}));
        resources.push(json!({"id":"encoder","name":"Encoder","kind":"uart","instance":project.peripherals.uart_instance,"pins":{"TX":project.feedback.tx_pin,"RX":project.feedback.rx_pin,"DE":project.feedback.de_pin},"settings":{"bitrate":project.feedback.baud,"physical":"rs485","parity":project.peripherals.uart_parity,"stopBits":project.peripherals.uart_stop_bits.to_string()}}));
        c.set_parameter("bsp-drivers", "motorEncoderResource", json!("encoder"));
        c.set_parameter("bsp-peripherals", "resources", json!(resources));
        c
    }
}

impl Project {
    pub fn reference_example() -> Self {
        Self::from_configuration(Configuration::example())
    }
    pub fn reference_new() -> Self {
        let mut c = Configuration::empty();
        c.0["name"] = json!(crate::tr!("model.new_project_name"));
        let mut project = Self::from_configuration(c);
        project.example = false;
        project
    }
    pub fn from_configuration(c: Configuration) -> Self {
        let mut project = Self::example();
        project.name = string(&c.0["name"]).to_owned();
        project.revision = c.0["revision"].as_u64().unwrap_or(1);
        project.configuration = Some(c);
        project.sync_configuration();
        project
    }
    pub fn ensure_configuration(&mut self) {
        if self.configuration.is_none() {
            self.configuration = Some(Configuration::from_legacy(self));
        }
    }
    pub fn sync_configuration(&mut self) {
        if let Some(c) = &mut self.configuration {
            c.derive_driver_interfaces();
        }
        let Some(c) = &self.configuration else {
            return;
        };
        let number = |value: &Value| value.as_f64().unwrap_or(0.0);
        let actuator = c.selected("actuator");
        self.motor.name = string(&actuator["name"]).into();
        self.motor.pole_pairs = number(&actuator["motor"]["polePairs"]) as u32;
        self.motor.resistance_ohm = number(&actuator["motor"]["resistanceOhm"]);
        self.motor.ld_mh = number(&actuator["motor"]["inductanceDH"]) * 1000.0;
        self.motor.lq_mh = number(&actuator["motor"]["inductanceQH"]) * 1000.0;
        self.motor.rated_current_a = number(&actuator["motor"]["ratedCurrentA"]);
        self.motor.peak_current_a = number(&actuator["motor"]["maxCurrentA"]);
        self.motor.max_speed_rpm = number(&actuator["motor"]["maxSpeedRpm"]);
        self.motor.gear_ratio = number(&actuator["reducer"]["ratio"]);
        let driver = c.selected("driver");
        self.target.mcu = string(&c.0["target"]["mcu"]).into();
        self.target.preset = if c.0["target"]["board"] == "NEO" {
            BoardPreset::NeoH745
        } else {
            BoardPreset::Custom
        };
        let platform = c.parameters("bsp-platform");
        self.target.hse_mhz = number(&platform["oscillatorHz"]) / 1e6;
        let core = string(&c.0["execution"]["bootCore"]);
        self.target.core_mhz = number(&platform["coreConfigs"][core]["clockHz"]) / 1e6;
        self.target.flash_kib = number(&platform["flashKiB"]) as u32;
        self.power.nominal_bus_v = number(&driver["busVoltageV"]);
        let (min_bus, max_bus) = bus_voltage_range(&driver["busVoltageRangeV"]);
        self.power.min_bus_v = min_bus;
        self.power.max_bus_v = max_bus;
        self.power.shunt_mohm = number(&driver["shuntResistanceOhm"]) * 1000.0;
        self.power.amplifier_gain = number(&driver["currentAmplifierGain"]);
        self.power.bus_divider = number(&driver["busVoltageScale"]);
        let board = c.parameters("bsp-peripherals");
        self.power.pwm_hz = number(&board["pwmHz"]) as u32;
        self.power.deadtime_ns = number(&board["deadtimeNs"]) as u32;
        self.control.current_divider = number(&board["currentLoopDivider"]) as u32;
        self.power.adc_reference_v = number(&board["adcReferenceV"]);
        self.protection.offset_duration_ms = number(&board["adcOffsetDurationMs"]) as u32;
        let current = c.parameters("alg-current");
        let bandwidth = number(&current["bandwidthHz"]);
        if bandwidth > 0.0 {
            self.control.current_kp = std::f64::consts::TAU * bandwidth * self.motor.ld_mh / 1000.0;
            self.control.current_ki = std::f64::consts::TAU * bandwidth * self.motor.resistance_ohm;
        } else {
            self.control.current_kp = number(&current["kpD"]);
            self.control.current_ki = number(&current["kiD"]);
        }
        let motion = c.parameters("app-control");
        self.control.mode = match string(&motion["activeMode"]) {
            "speed" => ControlMode::Speed,
            "impedance" => ControlMode::Pd,
            _ => ControlMode::Current,
        };
        if let Some(mode) = ControlMode::ALL.iter().copied().find(|mode| {
            c.0["operation"]["mode"] == mode.key() && motion["activeMode"] == mode.design_mode()
        }) {
            self.control.mode = mode;
        }
        self.control.speed_kp = number(&motion["speedKp"]);
        self.control.speed_ki = number(&motion["speedKi"]);
        let speed_hz = crate::schedule::background_frequency_hz(&c.0, "control").unwrap_or(0.0);
        self.control.speed_divider = if speed_hz > 0.0 {
            (self.current_hz() / speed_hz).round().max(1.0) as u32
        } else {
            0
        };
        let modulation = c.parameters("alg-modulation");
        self.control.modulation = if modulation["method"] == "spwm" {
            Modulation::Spwm
        } else {
            Modulation::Svpwm
        };
        self.control.duty_min = number(&modulation["dutyMin"]);
        self.control.duty_max = number(&modulation["dutyMax"]);
        self.protection.overcurrent_a = number(&driver["maxCurrentA"]);
        self.control.iq_limit_a = self.protection.overcurrent_a;
        self.protection.calibration_current_a =
            number(&c.parameters("app-calibration")["electricalZeroCurrentA"]);
        let sensors = c.parameters("bsp-drivers");
        self.feedback.bits = number(&sensors["encoderBits"]) as u32;
        self.feedback.baud = number(&sensors["motorEncoderBitrate"]) as u32;
        self.feedback.timeout_us = number(&sensors["motorEncoderTimeoutUs"]) as u32;
        self.feedback.domain = if sensors["motorEncoderAngleDomain"] == "electrical" {
            AngleDomain::Electrical
        } else {
            AngleDomain::MotorMechanical
        };
        self.feedback.direction = if sensors["motorEncoderDirection"] == "negative" {
            Direction::Negative
        } else {
            Direction::Positive
        };
        self.power.gate_pin = string(&sensors["gateDriverEnablePin"]).into();
        self.feedback.output_enabled = sensors["outputEncoderCapability"] == "present";
        self.feedback.output_bits = number(&sensors["outputEncoderBits"]) as u32;
        self.feedback.protocol = match string(&sensors["motorEncoderInterface"]) {
            "spi" | "ssi" | "biss" => EncoderProtocol::Spi,
            "abz" => EncoderProtocol::Abi,
            _ => EncoderProtocol::Rs485,
        };
        self.feedback.tx_pin.clear();
        self.feedback.rx_pin.clear();
        self.feedback.de_pin.clear();
        self.power.current_pins = Default::default();
        self.power.pwm_pins = Default::default();
        self.power.bus_pin.clear();
        for resource in items(&board["resources"]) {
            if resource["preset"] == "bus-voltage" {
                self.power.bus_pin = resource["pins"]
                    .as_object()
                    .and_then(|pins| pins.values().next())
                    .map(string)
                    .unwrap_or_default()
                    .to_owned();
            }
            if resource["kind"] == "pwm" {
                self.peripherals.pwm_instance = string(&resource["instance"]).into();
                let signals = if string(&resource["instance"]).starts_with("HRTIM") {
                    ["A1", "A2", "B1", "B2", "C1", "C2"]
                } else {
                    ["CH1", "CH1N", "CH2", "CH2N", "CH3", "CH3N"]
                };
                self.power.pwm_pins =
                    signals.map(|signal| string(&resource["pins"][signal]).to_owned());
            }
            if resource["id"] == sensors["motorEncoderResource"] {
                self.peripherals.uart_instance = string(&resource["instance"]).into();
                self.feedback.tx_pin = string(&resource["pins"]["TX"]).into();
                self.feedback.rx_pin = string(&resource["pins"]["RX"]).into();
                self.feedback.de_pin = string(&resource["pins"]["DE"]).into();
            }
        }

        self.peripherals.current_count = items(&board["resources"])
            .iter()
            .filter(|r| r["preset"] == "phase-current")
            .count() as u32;
        for (i, resource) in items(&board["resources"])
            .iter()
            .filter(|r| r["preset"] == "phase-current")
            .take(3)
            .enumerate()
        {
            self.peripherals.current_adc[i].instance = string(&resource["instance"]).into();
            if let Some((channel, pin)) = resource["pins"]
                .as_object()
                .and_then(|pins| pins.iter().find(|(key, _)| key.starts_with("IN")))
            {
                self.peripherals.current_adc[i].channel = channel.clone();
                self.power.current_pins[i] = string(pin).into();
            }
            self.peripherals.current_adc[i].sample_cycles =
                number(&resource["settings"]["sampleCycles"]);
            self.power.adc_bits = number(&resource["settings"]["adcBits"]) as u32;
        }
    }
}


