use crate::configuration::{items, mcu_definition, string};
use serde_json::{Value, json};

pub fn apply(mcu: &str, cores: &mut Value) {
    let definition = mcu_definition(mcu);
    for core in items(&definition["cores"]) {
        let id = string(&core["id"]);
        let Some(config) = cores.get_mut(id).and_then(Value::as_object_mut) else {
            continue;
        };
        let policy = crate::platforms::for_mcu(mcu).map(|p| &p.memory_policy);
        for key in ["instructionCache", "dataCache"] {
            config.insert(
                key.into(),
                json!(
                    policy
                        .and_then(|p| p["cache"][id][key].as_str())
                        .unwrap_or("disabled")
                ),
            );
        }
    }
}

pub fn initialize(project: &mut Value) {
    let mcu = string(&project["target"]["mcu"]).to_owned();
    if let Some(cores) = project.pointer_mut("/instances/bsp-platform/parameters/coreConfigs") {
        apply(&mcu, cores);
    }
    for driver in project["catalog"]["drivers"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        let mcu = string(&driver["mcu"]).to_owned();
        if let Some(cores) = driver.pointer_mut("/hardware/bsp-platform/coreConfigs") {
            apply(&mcu, cores);
        }
    }
}


