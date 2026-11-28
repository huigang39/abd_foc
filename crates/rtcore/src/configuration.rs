use crate::{
    AngleDomain, BoardPreset, ControlMode, Direction, EncoderProtocol, Modulation, Project,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::OnceLock;

static CATALOG: OnceLock<Value> = OnceLock::new();

/// Canonical module IDs are shared by the UI, compiler and C library.
pub fn module_aliases() -> impl Iterator<Item = (&'static str, &'static str)> {
    items(&catalog()["modules"])
        .iter()
        .filter_map(|module| Some((module["legacyId"].as_str()?, module["id"].as_str()?)))
}

pub fn canonical_module_id(id: &str) -> &str {
    module_aliases()
        .find(|(old, _)| *old == id)
        .map_or(id, |(_, new)| new)
}

/// Migrate identifiers only at the document boundary, including deployment and
/// hardware snapshots. Current keys take precedence in mixed-version documents.
pub fn migrate_module_ids(value: &mut Value) {
    fn visit(value: &mut Value, role: &str) {
        match value {
            Value::Object(map) => {
                for key in map.keys().cloned().collect::<Vec<_>>() {
                    let renamed = module_aliases().find_map(|(old, new)| {
                        key.strip_prefix(old)
                            .filter(|suffix| {
                                suffix.is_empty() || suffix.starts_with(['-', '.', ':'])
                            })
                            .map(|suffix| format!("{new}{suffix}"))
                    });
                    if let Some(renamed) = renamed {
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
                ) =>
            {
                let canonical = canonical_module_id(id);
                if canonical != id {
                    *id = canonical.to_owned();
                }
            }
            _ => {}
        }
    }
    visit(value, "");
}

pub fn catalog() -> &'static Value {
    CATALOG.get_or_init(|| {
        let mut catalog: Value =
            serde_json::from_str(include_str!("../configuration/catalog.json")).unwrap();
        catalog["mcus"].as_array_mut().unwrap().push(
            serde_json::from_str(include_str!("../configuration/mcus/hpm5e3y.json")).unwrap(),
        );
        catalog["modelOptions"]["mcu"]
            .as_array_mut()
            .unwrap()
            .push(json!({"value":"HPM5E3YIGN1","label":"HPM5E3YIGN1"}));
        catalog["boardPresets"] = json!([serde_json::from_str::<Value>(include_str!(
            "../configuration/boards/ytd_hpm5e3y.json"
        ))
        .unwrap()]);
        catalog
    })
}

/// Availability for the current firmware target. Retained/imported selections
/// remain in the document and are rejected by build validation if unsupported.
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
    field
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
    if key.starts_with("cia402") || key.starts_with("profile") {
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
    /// Add a schematic-backed driver without inventing motor or sensor ratings.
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
        self.0["catalog"]["drivers"]
            .as_array_mut()
            .ok_or("驱动器列表无效。")?
            .push(driver);
        self.select_driver(&id)?;
        self.0["build"]["compiler"] = json!("gcc");
        self.0["operation"]["transport"] = json!("jlink");
        Ok(())
    }

    /// Preserve board-specific edits when switching between architectures.
    /// Deployment snapshots are editor state; only the active plan is compiled.
    pub fn select_driver(&mut self, id: &str) -> Result<(), String> {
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
            "bsp-safety",
        ] {
            hardware[module] = self.parameters(module).clone();
        }
        // Older documents duplicated encoderCapability under this legacy name.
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
            "bsp-safety",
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
        let mut value = localized(
            serde_json::from_str(include_str!("../../../project/NEO_75H_KW/NEO_75H_KW.json"))
                .unwrap(),
        );
        migrate_module_ids(&mut value);
        crate::firmware_policy::initialize(&mut value);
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
            ("maxCurrentA", project.safety.overcurrent_a),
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
                project.safety.offset_duration_ms as f64,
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
        c.set_parameter("app-control", "outerHz", json!(project.speed_hz()));
        c.set_parameter(
            "app-control",
            "activeMode",
            json!(if project.control.mode == ControlMode::Speed {
                "speed"
            } else {
                "current"
            }),
        );
        c.set_parameter("app-control", "controlLoops", json!(["speed"]));
        c.set_parameter(
            "app-calibration",
            "electricalZeroCurrentA",
            json!(project.safety.calibration_current_a),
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
        self.safety.offset_duration_ms = number(&board["adcOffsetDurationMs"]) as u32;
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
        self.control.mode = if motion["activeMode"] == "speed" {
            ControlMode::Speed
        } else {
            ControlMode::Current
        };
        self.control.speed_kp = number(&motion["speedKp"]);
        self.control.speed_ki = number(&motion["speedKi"]);
        let speed_hz = number(&motion["outerHz"]);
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
        self.safety.overcurrent_a = number(&driver["maxCurrentA"]);
        self.control.iq_limit_a = self.safety.overcurrent_a;
        self.safety.calibration_current_a =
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_selection_preserves_deployment_and_hardware_across_save() {
        let mut c = Configuration::example();
        let original_id = string(&c.0["catalog"]["activeDriverId"]).to_owned();
        let original_plan = (c.0["memory"].clone(), c.0["execution"].clone());
        c.set_parameter("bsp-peripherals", "deadtimeNs", json!(600));
        c.add_board_preset("ytd-hpm5e3y").unwrap();
        let hpm_id = string(&c.0["catalog"]["activeDriverId"]).to_owned();
        assert_eq!(c.0["target"]["mcu"], "HPM5E3YIGN1");
        assert_eq!(c.0["execution"]["bootCore"], "rv32");
        assert_eq!(c.0["build"]["toolchainId"], "");
        assert!(c.selected("driver")["maxCurrentA"].is_null());
        assert!(
            items(&c.parameters("bsp-peripherals")["resources"])
                .iter()
                .all(|r| r["kind"] != "uart")
        );
        c.set_parameter("bsp-peripherals", "pwmHz", json!(10000));
        c.0["memory"]["firmware"]["rv32"]["sectorIds"] = json!(["s0", "s1", "s2", "s3"]);
        c.select_driver(&original_id).unwrap();
        assert_eq!(
            (c.0["memory"].clone(), c.0["execution"].clone()),
            original_plan
        );
        assert_eq!(c.parameters("bsp-peripherals")["deadtimeNs"], 600);
        let mut c =
            Configuration::parse(serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap())
                .unwrap();
        c.select_driver(&hpm_id).unwrap();
        assert_eq!(c.parameters("bsp-peripherals")["pwmHz"], 10000);
        assert_eq!(
            items(&c.0["memory"]["firmware"]["rv32"]["sectorIds"]).len(),
            4
        );
        let before = c.clone();
        assert!(c.select_driver("missing").is_err());
        assert_eq!(c, before);
    }

    #[test]
    fn opening_old_projects_removes_only_the_obsolete_storage_task() {
        let mut value = Configuration::example().0;
        let tasks = value["design"]["schedule"]["tasks"].as_array_mut().unwrap();
        tasks
            .iter_mut()
            .find(|task| task["id"] == "communication")
            .unwrap()["frequencyHz"] = json!(375);
        let expected = tasks.clone();
        tasks.insert(
            2,
            json!({"id":"maintenance","name":"参数存储","trigger":"periodic",
                "frequencyHz":100,"priority":5,"budgetUs":null,"entries":["records.step"]}),
        );
        let migrated = Configuration::parse(value).unwrap();
        assert_eq!(migrated.0["design"]["schedule"]["tasks"], json!(expected));
        assert_eq!(Configuration::parse(migrated.0.clone()).unwrap(), migrated);
    }

    #[test]
    fn legacy_module_ids_are_migrated_on_parse() {
        let mut value = Configuration::example().0;
        let instances = value["instances"].as_object_mut().unwrap();
        for (old, new) in module_aliases() {
            let entry = instances.remove(new).expect("example instance");
            instances.insert(old.to_string(), entry);
        }
        for driver in value["catalog"]["drivers"].as_array_mut().unwrap() {
            if !driver["busVoltageRangeV"].is_null() {
                driver["busVoltageMinV"] = json!(24);
                driver["busVoltageMaxV"] = json!(60);
                driver["busVoltageRangeV"] = Value::Null;
            }
        }
        let migrated = Configuration::parse(value).expect("legacy project parses");
        assert!(migrated.parameters("bsp-peripherals").is_object());
        assert!(migrated.parameters("app-control").is_object());
        assert!(migrated.parameters("app-communication").is_object());
        assert!(migrated.parameters("app-fault").is_object());
        assert!(migrated.parameters("app-scheduler").is_object());
        assert!(migrated.parameters("alg-compensator").is_object());
        let driver = migrated.selected("driver");
        assert_eq!(driver["busVoltageRangeV"], json!("24-60"));
        assert!(driver["busVoltageMinV"].is_null());
        assert!(driver["busVoltageMaxV"].is_null());
    }

    #[test]
    fn module_migration_covers_bindings_and_preserves_current_values() {
        let mut value = json!({
            "instances":{"hw-board":{"legacy":true},"bsp-peripherals":{"current":true}},
            "execution":{"assignments":{"foc-current":"cm7"}},
            "design":{"structures":[{"owner":"hw-board","consumers":["foc-current"]}],
                "faults":[{"source":"app-safety"}]},
            "catalog":{"drivers":[{"hardware":{"hw-drivers":{"selected":true}}}]},
            "build":{"moduleOptimizations":{"app-runtime":"O2"}}
        });
        migrate_module_ids(&mut value);
        assert_eq!(
            value["instances"]["bsp-peripherals"],
            json!({"current":true})
        );
        assert_eq!(value["execution"]["assignments"]["alg-current"], "cm7");
        assert_eq!(value["design"]["structures"][0]["owner"], "bsp-peripherals");
        assert_eq!(
            value["design"]["structures"][0]["consumers"][0],
            "alg-current"
        );
        assert_eq!(value["design"]["faults"][0]["source"], "app-fault");
        assert_eq!(
            value["catalog"]["drivers"][0]["hardware"]["bsp-drivers"]["selected"],
            true
        );
        assert_eq!(value["build"]["moduleOptimizations"]["app-scheduler"], "O2");
        let before = value.clone();
        migrate_module_ids(&mut value);
        assert_eq!(value, before);
    }

    #[test]
    fn firmware_choices_and_pll_fields_have_real_definitions() {
        let project = Configuration::example();
        for id in ["motor_pll", "output_pll"] {
            assert!(function_available(&project.0, "alg-observer", id));
            let definition = child_definition("alg-observer", id);
            assert_eq!(definition["fields"][0]["key"], "bandwidthHz");
            assert_eq!(definition["template"]["id"], id);
        }
        assert!(!function_available(&project.0, "alg-observer", "smo"));
        assert!(!function_available(&project.0, "app-control", "position"));
        assert!(!function_available(
            &project.0,
            "app-calibration",
            "friction"
        ));
        assert!(field("app-scheduler", crate::control_timing::BUDGET_PERCENT).is_null());
        assert_eq!(
            field("app-fault", crate::control_timing::BUDGET_PERCENT)["unit"],
            "%"
        );
        let modes = firmware_field(&project.0, "app-state", field("app-state", "cia402Modes"));
        for option in items(&modes["options"]) {
            assert_eq!(
                option["disabled"] == true,
                !matches!(string(&option["value"]), "csc" | "csv")
            );
        }
    }

    #[test]
    fn driver_binding_derives_interface_and_rate_from_the_peripheral() {
        let mut parameters =
            json!({"motorEncoderModel":"Custom encoder","motorEncoderBitrate":6250000});
        for (resource, interface, rate) in [
            (
                json!({"id":"uart","kind":"uart","settings":{"physical":"rs485","bitrate":3000000}}),
                "rs485",
                json!(3000000),
            ),
            (
                json!({"id":"spi","kind":"spi","settings":{"clockHz":12000000}}),
                "spi",
                json!(12000000),
            ),
            (
                json!({"id":"i2c","kind":"i2c","settings":{"clockHz":400000}}),
                "i2c",
                json!(400000),
            ),
            (
                json!({"id":"abz","kind":"timer","settings":{"mode":"encoder","clockHz":200000000}}),
                "abz",
                Value::Null,
            ),
        ] {
            bind_driver(&mut parameters, "motorEncoder", Some(&resource));
            assert_eq!(parameters["motorEncoderResource"], resource["id"]);
            assert_eq!(parameters["motorEncoderInterface"], interface);
            assert_eq!(parameters["motorEncoderBitrate"], rate);
        }
        bind_driver(&mut parameters, "motorEncoder", None);
        assert_eq!(parameters["motorEncoderResource"], "");
        assert_eq!(parameters["motorEncoderInterface"], "unselected");
        assert!(parameters["motorEncoderBitrate"].is_null());
        assert_eq!(parameters["motorEncoderModel"], "Custom encoder");
        assert!(
            peripheral_interface(&json!({"kind":"timer","settings":{"mode":"base"}})).is_none()
        );
    }

    #[test]
    fn electrical_interface_follows_the_driver_definition() {
        let mut c = Configuration::empty();
        let device = items(&catalog()["devices"])
            .iter()
            .find(|d| d["id"] == "jg")
            .unwrap();
        let parameters = localized(device["parameters"].clone());
        for (key, value) in parameters.as_object().unwrap() {
            c.set_parameter("bsp-drivers", key, value.clone());
        }
        let mut resources = localized(device["resources"].clone());
        resources[0]["settings"]["physical"] = json!("uart");
        c.set_parameter("bsp-peripherals", "resources", resources);
        c.derive_driver_interfaces();
        assert_eq!(
            c.parameters("bsp-drivers")["motorEncoderInterface"],
            "rs485"
        );
        assert_eq!(
            c.parameters("bsp-peripherals")["resources"][0]["settings"]["physical"],
            "rs485"
        );
    }

    #[test]
    fn original_fields_and_units_are_preserved() {
        assert_eq!(items(&catalog()["modules"]).len(), 18);
        assert_eq!(
            items(&catalog()["modules"])
                .iter()
                .map(|module| items(&module["params"]).len())
                .sum::<usize>(),
            182
        );
        let project = Project::reference_example();
        let config = project.configuration.as_ref().unwrap();
        assert_eq!(config.selected("actuator")["motor"]["polePairs"], 10);
        assert_eq!(
            config.selected("actuator")["motor"]["inductanceDH"],
            0.0001755
        );
        assert!((project.motor.ld_mh - 0.1755).abs() < 1e-12);
        assert_eq!(config.parameters("alg-current")["bandwidthHz"], 500);
        assert_eq!(
            Configuration::empty().parameters("bsp-peripherals")["adcOffsetDurationMs"],
            51.2
        );
        assert_eq!(
            config.parameters("bsp-peripherals")["adcOffsetDurationMs"],
            50
        );
        assert_eq!(project.power.adc_bits, 14);
    }

    #[test]
    fn hidden_fields_and_unknown_project_data_survive_import() {
        let mut config = Configuration::example();
        config.0["design"]["customContract"] =
            json!({"scale":1.25,"bindings":["sensor.motor_angle"]});
        config.set_parameter("alg-current", "kiQ", json!(12.5));
        let loaded = Configuration::parse(config.0.clone()).unwrap();
        let project = Project::from_configuration(loaded);
        assert_eq!(project.configuration.unwrap(), config);
    }

    #[test]
    fn conditional_fields_keep_values_when_hidden() {
        let mut parameters =
            json!({"stateMachine":"cia402","cia402Modes":["pp"],"profileAccelerationRadS2":8.0});
        let definition = field("app-state", "profileAccelerationRadS2");
        assert!(field_visible(definition, &parameters));
        parameters["stateMachine"] = json!("local");
        assert!(!field_visible(definition, &parameters));
        assert_eq!(parameters["profileAccelerationRadS2"], 8.0);
        let child = child_definition("alg-observer", "smo");
        let field = items(&child["fields"])
            .iter()
            .find(|f| f["key"] == "speedFilterHz")
            .unwrap();
        assert!(!field_visible(field, &json!({"extraction":"pll"})));
        assert!(field_visible(field, &json!({"extraction":"atan2"})));
    }

    #[test]
    fn legacy_migration_keeps_custom_pins_and_inductance_units() {
        let mut project = Project::example();
        project.motor.ld_mh = 0.123;
        project.power.current_pins[0] = "PC0".into();
        project.peripherals.current_adc[0].channel = "INP10".into();
        let config = Configuration::from_legacy(&project);
        assert!(
            (config.selected("actuator")["motor"]["inductanceDH"]
                .as_f64()
                .unwrap()
                - 0.000123)
                .abs()
                < 1e-12
        );
        assert_eq!(
            config.parameters("bsp-peripherals")["resources"][0]["pins"]["INP10"],
            "PC0"
        );
        assert_eq!(
            config.parameters("alg-current")["kpD"],
            project.control.current_kp
        );
    }

    #[test]
    fn numeric_constraints_and_pin_conflicts_are_checked() {
        let mut project = Project::reference_example();
        let baseline = crate::validate(&project);
        assert!(
            !baseline
                .iter()
                .any(|issue| issue.severity == crate::Severity::Error),
            "{baseline:?}"
        );
        let config = project.configuration.as_mut().unwrap();
        config.set_parameter("alg-current", "bandwidthHz", json!(-2));
        config.parameters_mut("bsp-peripherals")["resources"][2]["pins"]["INP1"] = json!("PA0_C");
        let issues = crate::validate(&project);
        assert!(
            issues
                .iter()
                .any(|issue| issue.field == "alg-current"
                    && issue.severity == crate::Severity::Error)
        );
        assert!(
            issues.iter().any(|issue| issue.field == "bsp-peripherals"
                && issue.severity == crate::Severity::Error)
        );
    }
}
