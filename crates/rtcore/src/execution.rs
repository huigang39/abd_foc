use crate::configuration::{catalog, items, string};
use serde_json::{Value, json};

pub const LAYERS: [(&str, &str); 3] =
    [("hardware", "硬件层"), ("foc", "算法层"), ("app", "应用层")];

pub fn layer_core(project: &Value, layer: &str) -> String {
    let mut cores = items(&catalog()["modules"])
        .iter()
        .filter(|module| module["layer"] == layer)
        .map(|module| string(&project["execution"]["assignments"][string(&module["id"])]));
    let first = cores.next().unwrap_or_default();
    if cores.all(|core| core == first) {
        first.to_owned()
    } else {
        "mixed".into()
    }
}

pub fn assign_layer(project: &mut Value, layer: &str, core: &str) -> bool {
    if !LAYERS.iter().any(|(id, _)| *id == layer)
        || !items(&crate::configuration::mcu_definition(string(&project["target"]["mcu"]))["cores"])
            .iter()
            .any(|entry| entry["id"] == core)
    {
        return false;
    }
    for module in items(&catalog()["modules"])
        .iter()
        .filter(|module| module["layer"] == layer)
    {
        project["execution"]["assignments"][string(&module["id"])] = json!(core);
    }
    true
}


