pub use rtlink::control_modes::{ControlModes, SetpointTrigger, known_capabilities};
use serde_json::Value;

pub fn migrate_configuration(project: &mut Value) {
    fn canonical(mode: &str) -> &str {
        match mode {
            "ppc" => "pp",
            "pvc" => "pv",
            "cspc" => "csp",
            "csvc" => "csv",
            "csc" => "cst",
            _ => mode,
        }
    }
    if let Some(parameters) = project.pointer_mut("/instances/app-state/parameters") {
        if let Some(modes) = parameters["cia402Modes"].as_array_mut() {
            let mut unique = Vec::new();
            for mode in modes.iter() {
                let mode = mode
                    .as_str()
                    .map(|s| Value::from(canonical(s)))
                    .unwrap_or(mode.clone());
                if !unique.contains(&mode) {
                    unique.push(mode);
                }
            }
            *modes = unique;
        }
        if let Some(mode) = parameters["cia402DefaultMode"].as_str() {
            parameters["cia402DefaultMode"] = canonical(mode).into();
        }
    }
    if let Some(mode) = project.pointer_mut("/instances/app-communication/parameters/defaultMode")
        && let Some(text) = mode.as_str()
    {
        *mode = canonical(text).into();
    }
}
