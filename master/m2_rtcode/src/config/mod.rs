pub(crate) mod catalog;
pub mod configuration;
pub mod equipment;
pub mod i18n;
pub mod model;
pub mod paths;
pub mod platforms;
pub mod validation;

pub use equipment::actuator;
pub use units::core_policy;
pub use validation::configuration_validation;

pub mod units {
    pub fn display_label(unit: &str) -> &str {
        match unit {
            "cycle" | "cycles" => "周期",
            "N·m/A" | "N.m/A" | "Nm/A" => "N·m/A",
            "N*m" | "N.m" | "Nm" => "N·m",
            "N*m/rad" => "N·m/rad",
            "N*m/(rad/s)" => "N·m/(rad/s)",
            "N*m*s/rad" => "N·m·s/rad",
            "N*m/s" => "N·m/s",
            _ => unit,
        }
    }

    pub mod core_policy {
        use crate::configuration::{items, mcu_definition, string};
        use serde_json::{Value, json};

        pub const STM32H745_TICK_HZ: u32 = 1_000;

        pub fn fixed_tick(mcu: &str) -> Option<u32> {
            (crate::configuration::canonical_mcu(mcu) == "STM32H745").then_some(STM32H745_TICK_HZ)
        }

        pub fn apply(mcu: &str, cores: &mut Value) {
            let definition = mcu_definition(mcu);
            for core in items(&definition["cores"]) {
                let id = string(&core["id"]);
                let Some(config) = cores.get_mut(id).and_then(Value::as_object_mut) else {
                    continue;
                };
                if let Some(hz) = fixed_tick(mcu) {
                    config.insert("systemTickHz".into(), json!(hz));
                }
                let platform = crate::platforms::for_mcu(mcu);
                let policy = platform.as_ref().map(|p| &p.memory_policy);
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
            if let Some(cores) =
                project.pointer_mut("/instances/hw-platform/parameters/coreConfigs")
            {
                apply(&mcu, cores);
            }
            for driver in project["catalog"]["drivers"]
                .as_array_mut()
                .into_iter()
                .flatten()
            {
                let mcu = string(&driver["mcu"]).to_owned();
                if let Some(cores) = driver.pointer_mut("/hardware/hw-platform/coreConfigs") {
                    apply(&mcu, cores);
                }
            }
        }
    }
}
