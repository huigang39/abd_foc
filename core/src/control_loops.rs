use crate::configuration::{items, string};
use serde_json::{Value, json};

pub const ORDER: [&str; 4] = ["torque", "speed", "position", "pd"];
pub fn selected(project: &Value, id: &str) -> bool {
    let module = &project["instances"]["app-control"];
    module["enabled"] == true
        && module["runtimeEnabled"] == true
        && items(&module["parameters"]["controlLoops"])
            .iter()
            .any(|v| v == id)
}

pub fn mode_available(project: &Value, mode: &str) -> bool {
    match mode {
        "cst" | "pt" => true,
        "csv" | "pv" => selected(project, "speed"),
        "csp" | "pp" => selected(project, "speed") && selected(project, "position"),
        "pd" => selected(project, "pd"),
        "hm" | "asc" | "none" | "unselected" => true,
        _ => false,
    }
}

pub fn validate(project: &Value) -> Vec<(&'static str, String)> {
    let mut errors = Vec::new();
    let module = &project["instances"]["app-control"];
    let loops = items(&module["parameters"]["controlLoops"]);
    if module.is_object() && !module["parameters"]["controlLoops"].is_array() {
        errors.push(("controlLoops", "控制环配置必须是列表。".into()));
    }
    for (index, id) in loops.iter().enumerate() {
        if !ORDER.contains(&string(id)) || loops[..index].contains(id) {
            errors.push((
                "controlLoops",
                format!("控制环无效或重复：{}。", string(id)),
            ));
        }
    }
    if loops.contains(&json!("position")) && !loops.contains(&json!("speed")) {
        errors.push(("controlLoops", "位置环需要速度环。".into()));
    }
    if selected(project, "torque") {
        let driver = &project["instances"]["bsp-drivers"];
        if driver["enabled"] != true
            || driver["runtimeEnabled"] != true
            || driver["parameters"]["torqueCapability"] != "present"
        {
            errors.push(("controlLoops", "力矩环需要已启用的力矩传感器驱动。".into()));
        }
        if !crate::actuator::torque_calibrated(project) {
            errors.push(("controlLoops", "力矩环需要已启用的有效力矩标定表。".into()));
        }
    }
    if !loops.is_empty()
        && let Err(error) = rates(project)
    {
        errors.push(("controlLoops", error));
    }
    let state = &project["instances"]["app-state"];
    if state["enabled"] == true && state["parameters"]["stateMachine"] == "cia402" {
        let modes = items(&state["parameters"]["cia402Modes"]);
        for mode in modes {
            if !mode_available(project, string(mode)) {
                errors.push((
                    "cia402Modes",
                    format!(
                        "{} 模式缺少已启用的对应控制环。",
                        string(mode).to_uppercase()
                    ),
                ));
            }
        }
        let default = &state["parameters"]["cia402DefaultMode"];
        if !matches!(string(default), "" | "none" | "unselected") && !modes.contains(default) {
            errors.push((
                "cia402DefaultMode",
                "默认模式不在已配置的控制模式中。".into(),
            ));
        }
    }
    errors
}

pub fn set_loop(project: &mut Value, id: &str, add: bool) {
    initialize(project);
    let mut loops =
        items(&project["instances"]["app-control"]["parameters"]["controlLoops"]).to_vec();
    if add {
        if !loops.contains(&json!(id)) {
            loops.push(json!(id));
        }
        if id == "position" && !loops.contains(&json!("speed")) {
            loops.push(json!("speed"));
        }
    } else {
        loops.retain(|v| v != id && !(id == "speed" && v == "position"));
    }
    loops.sort_by_key(|v| {
        ORDER
            .iter()
            .position(|id| *id == string(v))
            .unwrap_or(ORDER.len())
    });
    for definition in items(&crate::configuration::catalog()["motionLoops"]) {
        if !loops.contains(&definition["id"]) {
            continue;
        }
        for field in items(&definition["fields"]) {
            let value =
                &mut project["instances"]["app-control"]["parameters"][string(&field["key"])];
            if value.is_null() && !field["defaultValue"].is_null() {
                *value = field["defaultValue"].clone();
            }
        }
    }
    project["instances"]["app-control"]["parameters"]["controlLoops"] = json!(loops);
    project["instances"]["app-control"]["enabled"] = json!(true);
    project["instances"]["app-control"]["runtimeEnabled"] = json!(true);
    reconcile_modes(project);
}

pub fn reconcile_modes(project: &mut Value) {
    let modes: Vec<_> = items(&project["instances"]["app-state"]["parameters"]["cia402Modes"])
        .iter()
        .filter(|mode| mode_available(project, string(mode)))
        .cloned()
        .collect();
    let p = &mut project["instances"]["app-state"]["parameters"];
    if !modes.contains(&p["cia402DefaultMode"]) {
        p["cia402DefaultMode"] = json!("none");
    }
    p["cia402Modes"] = json!(modes);
}

#[derive(Clone, Copy, Debug)]
pub struct Rates {
    pub current: f64,
    pub scheduler: f64,
    pub torque: f64,
    pub speed: f64,
    pub position: f64,
    pub pd: f64,
}
impl Rates {
    pub fn get(self, id: &str) -> f64 {
        match id {
            "position" => self.position,
            "speed" => self.speed,
            "pd" => self.pd,
            _ => self.torque,
        }
    }
}
pub fn rates(project: &Value) -> Result<Rates, String> {
    let p = &project["instances"]["app-control"]["parameters"];
    let board = &project["instances"]["bsp-peripherals"]["parameters"];
    let current =
        board["pwmHz"].as_f64().unwrap_or(0.) / board["currentLoopDivider"].as_f64().unwrap_or(0.);
    let scheduler = crate::schedule::background_frequency_hz(project, "control")?;
    let divide = |rate: f64, id: &str| -> Result<f64, String> {
        if !selected(project, id) {
            return Ok(rate);
        }
        let value = p.get(format!("{id}Divider")).unwrap_or(&Value::Null);
        let divider = if value.is_null() {
            Some(1)
        } else {
            value.as_u64()
        }
        .filter(|n| (1..=65535).contains(n))
        .ok_or_else(|| format!("{id} 环分频系数必须是 1～65535 的整数。"))?;
        let hz = rate / divider as f64;
        if hz < 1. {
            return Err(format!("{id} 环分频后的频率不能低于 1 Hz。"));
        }
        Ok(hz)
    };
    let torque = divide(scheduler, "torque")?;
    let speed = divide(torque, "speed")?;
    Ok(Rates {
        current,
        scheduler,
        torque,
        speed,
        position: divide(speed, "position")?,
        pd: divide(torque, "pd")?,
    })
}

pub fn initialize(project: &mut Value) {
    let Some(p) = project
        .pointer_mut("/instances/app-control/parameters")
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    for (key, value) in [
        ("torqueReferenceCutoffHz", 0),
        ("torqueMeasurementCutoffHz", 200),
        ("torqueRateCutoffHz", 100),
        ("torqueDivider", 1),
        ("speedDivider", 1),
        ("positionDivider", 1),
        ("pdDivider", 1),
    ] {
        p.entry(key).or_insert(json!(value));
    }
    let legacy = p
        .get("controlLoopSchemaVersion")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        < 2;
    let feedback = p.remove("torqueFeedbackEnabled").is_some_and(|v| v == true);
    if legacy {
        if !p.contains_key("controlLoops") {
            let loops: Vec<_> =
                crate::configuration::items(&crate::configuration::catalog()["motionLoops"])
                    .iter()
                    .filter(|definition| {
                        p.get("activeMode") == Some(&definition["mode"])
                            || p.get("supportedModes")
                                .is_some_and(|modes| items(modes).contains(&definition["mode"]))
                    })
                    .map(|definition| definition["id"].clone())
                    .collect();
            p.insert("controlLoops".into(), json!(loops));
        }
        if let Some(loops) = p.get_mut("controlLoops").and_then(Value::as_array_mut) {
            if feedback
                && loops
                    .iter()
                    .any(|v| matches!(string(v), "position" | "speed" | "pd"))
                && !loops.contains(&json!("torque"))
            {
                loops.push(json!("torque"));
            }
            if !feedback {
                loops.retain(|v| v != "torque");
            }
            if loops.iter().any(|v| v == "position") && !loops.contains(&json!("speed")) {
                loops.push(json!("speed"));
            }
            loops.sort_by_key(|v| {
                ORDER
                    .iter()
                    .position(|id| *id == string(v))
                    .unwrap_or(ORDER.len())
            });
            loops.dedup();
        }
        p.insert("controlLoopSchemaVersion".into(), json!(2));
    }
    if let Some(provenance) = project.get_mut("provenance").and_then(Value::as_object_mut)
        && let Some(source) = provenance.remove("app-control.torqueFeedbackEnabled")
    {
        provenance
            .entry("app-control.controlLoops")
            .or_insert(source);
    }
    if let Some(loops) = project
        .pointer_mut("/instances/app-control/parameters/controlLoops")
        .and_then(Value::as_array_mut)
    {
        loops.sort_by_key(|v| {
            ORDER
                .iter()
                .position(|id| *id == string(v))
                .unwrap_or(ORDER.len())
        });
    }
    if let Some(state_params) = project
        .pointer_mut("/instances/app-state/parameters")
        .and_then(Value::as_object_mut)
    {
        if let Some(modes) = state_params.get_mut("cia402Modes").and_then(Value::as_array_mut) {
            modes.retain(|m| !matches!(string(m), "if" | "vf"));
        }
        if state_params
            .get("cia402DefaultMode")
            .is_some_and(|m| matches!(string(m), "if" | "vf"))
        {
            state_params.insert("cia402DefaultMode".into(), json!("none"));
        }
    }
}


