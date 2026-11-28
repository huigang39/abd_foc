//! Cache policy belongs to the platform, not to user configuration.
use crate::configuration::{items, mcu_definition, string};
use serde_json::{Value, json};

pub fn apply(mcu: &str, cores: &mut Value) {
    let definition = mcu_definition(mcu);
    for core in items(&definition["cores"]) {
        let id = string(&core["id"]);
        let Some(config) = cores.get_mut(id).and_then(Value::as_object_mut) else {
            continue;
        };
        // Cortex-M4 has no independent L1 caches. The supported M7 and RISC-V
        // platforms enable both caches and isolate shared/DMA memory separately.
        let enabled = matches!(id, "cm7" | "rv32");
        for key in ["instructionCache", "dataCache"] {
            config.insert(
                key.into(),
                json!(if enabled { "enabled" } else { "disabled" }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuration::Configuration;

    #[test]
    fn legacy_switches_and_inactive_boards_follow_the_platform_policy() {
        let mut config = Configuration::example();
        let stm_id = string(&config.0["catalog"]["activeDriverId"]).to_owned();
        config.add_board_preset("ytd-hpm5e3y").unwrap();
        let hpm_id = string(&config.0["catalog"]["activeDriverId"]).to_owned();
        config.parameters_mut("bsp-platform")["coreConfigs"]["rv32"]["dataCache"] =
            json!("disabled");
        for driver in config.0["catalog"]["drivers"].as_array_mut().unwrap() {
            for (_, core) in driver["hardware"]["bsp-platform"]["coreConfigs"]
                .as_object_mut()
                .unwrap()
            {
                core["instructionCache"] = json!("disabled");
                core["dataCache"] = json!("disabled");
            }
        }
        let mut restored = Configuration::parse(config.0).unwrap();
        assert_eq!(
            restored.parameters("bsp-platform")["coreConfigs"]["rv32"]["dataCache"],
            "enabled"
        );
        restored.select_driver(&stm_id).unwrap();
        for key in ["instructionCache", "dataCache"] {
            assert_eq!(
                restored.parameters("bsp-platform")["coreConfigs"]["cm7"][key],
                "enabled"
            );
            assert_eq!(
                restored.parameters("bsp-platform")["coreConfigs"]["cm4"][key],
                "disabled"
            );
        }
        restored.select_driver(&hpm_id).unwrap();
        assert_eq!(
            restored.parameters("bsp-platform")["coreConfigs"]["rv32"]["dataCache"],
            "enabled"
        );
        let before = restored.clone();
        initialize(&mut restored.0);
        assert_eq!(before, restored);
    }
}
