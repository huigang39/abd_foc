//! One owner for each generated DriveConfig member. Unknown members fail code
//! generation, rather than silently ending up in a catch-all runtime module.
use super::{array, text, write, write_json};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

fn owner(member: &str) -> Result<&'static str, String> {
    Ok(match member {
        "current.kp_d"
        | "current.kp_q"
        | "current.ki"
        | "current.current_limit_a"
        | "current.feedforward"
        | "current.resistance_ohm"
        | "current.inductance_d_h"
        | "current.inductance_q_h"
        | "current.flux_wb" => "alg-current",
        "current.angle_delay_cycles" => "alg-compensator",
        "modulation" => "alg-modulation",
        "angle_source" | "pole_pairs" | "ratio" => "alg-feedback",
        "speed_observer" => "alg-observer",
        "speed" | "speed_output_axis" => "app-control",
        "calibration" | "calibration_current_a" | "calibration_enabled" => "app-calibration",
        "default_speed_mode" => "app-state",
        "task_period_us" | "sample_period_us" | "current_divider" => "app-scheduler",
        "adc_current_scale_a" | "offset_samples" => "bsp-peripherals",
        "motor_temperature"
        | "inverter_temperature"
        | "control_interval_limit_us"
        | "control_budget_us"
        | "fault_enabled_mask"
        | "adc_rail"
        | "adc_offset_tolerance"
        | "command_timeout_us"
        | "bus_min_v"
        | "bus_max_v"
        | "bus_protection_enabled"
        | "phase_current_protection_enabled"
        | "selected_fault_policies"
        | "bus_fault_latched"
        | "current_fault_latched"
        | "offset_fault_enabled"
        | "offset_fault_latched"
        | "phase_loss_enabled"
        | "phase_loss_latched"
        | "electrical_fault_enabled"
        | "electrical_fault_latched"
        | "phase_loss_duration_us" => "app-fault",
        _ => return Err(format!("固件配置成员 {member} 未登记所属 UI 模块。")),
    })
}

pub(super) fn write_configuration(
    root: &Path,
    project: &Value,
    config: &Value,
    library: &Value,
) -> Result<(String, Vec<Value>), String> {
    let mut groups: BTreeMap<&str, Vec<(String, &Value)>> = BTreeMap::new();
    for (key, value) in config.as_object().ok_or("固件配置必须是对象。")? {
        if key == "current" {
            // CurrentConfig is shared with the realtime/online-parameter ABI,
            // but compensation is owned by its own UI module.
            for (field, value) in value.as_object().ok_or("电流环配置必须是对象。")? {
                let member = format!("current.{field}");
                groups
                    .entry(owner(&member)?)
                    .or_default()
                    .push((member, value));
            }
        } else {
            groups
                .entry(owner(key)?)
                .or_default()
                .push((key.clone(), value));
        }
    }
    let mut source = String::from("#include \"drive.h\"\n\nconst DriveConfig project_config = {\n");
    let mut files = Vec::new();
    for (id, members) in &groups {
        let relative = format!("firmware/configuration/{id}.inc");
        let body = members
            .iter()
            .map(|(key, value)| {
                super::foc::c_value(value, key).map(|value| format!("    .{key} = {value},\n"))
            })
            .collect::<Result<Vec<_>, _>>()?
            .join("");
        let path = root.join(&relative);
        write(&path, body)?;
        source.push_str(&format!("#include \"../../configuration/{id}.inc\"\n"));
        files.push(json!({"moduleId":id,"title":rtcore::configuration::label(&rtcore::configuration::module(id)["title"]),
            "kind":"inc","path":path,"primary":false}));
    }
    source.push_str("};\n");
    let modules: Vec<_> = array(&rtcore::configuration::catalog()["modules"]).iter().map(|module| {
        let id = text(&module["id"]);
        let fields: Vec<_> = array(&module["params"]).iter().map(|field| json!({
            "key":field["key"],"type":field["type"],"unit":rtcore::configuration::label(&field["unit"]),
            "label":rtcore::configuration::label(&field["label"]),"hidden":field["hidden"] == true,
            "path":format!("/instances/{id}/parameters/{}",text(&field["key"])),
            "value":project["instances"][id]["parameters"][text(&field["key"])]
        })).collect();
        let sources: Vec<_> = array(&library["files"]).iter().filter(|file| file["moduleId"] == id)
            .map(|file| file["path"].clone()).collect();
        json!({"moduleId":id,"title":rtcore::configuration::label(&module["title"]),
            "parameters":fields,"children":rtcore::configuration::localized(rtcore::configuration::catalog()["children"][id].clone()),
            "firmware":module["firmware"],"sources":sources,
            "generatedMembers":groups.get(id).map(|members| members.iter().map(|(key,_)|key).collect::<Vec<_>>()).unwrap_or_default()})
    }).collect();
    write_json(
        &root.join("build/reports/configuration-map.json"),
        &json!({
            "schemaVersion":1,"target":"foc-v1","modules":modules,
            "faults":{"moduleId":"app-fault","path":"/design/faults","value":project["design"]["faults"]},
            "tasks":{"moduleId":"app-scheduler","path":"/design/schedule/tasks","value":project["design"]["schedule"]["tasks"]}
        }),
    )?;
    Ok((source, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unowned_configuration_cannot_be_generated() {
        assert!(owner("accidentally_unused_parameter").is_err());
        assert!(owner("current.accidentally_unused_parameter").is_err());
        assert_eq!(owner("control_budget_us").unwrap(), "app-fault");
        assert_eq!(owner("motor_temperature").unwrap(), "app-fault");
        assert_eq!(
            owner("current.angle_delay_cycles").unwrap(),
            "alg-compensator"
        );
    }

    #[test]
    fn selected_modules_produce_owned_configuration_and_shipping_sources() {
        let mut project = crate::example_document();
        let mut delay = rtcore::configuration::localized(
            rtcore::configuration::child_definition("alg-compensator", "angle_delay")["template"]
                .clone(),
        );
        delay["enabled"] = json!(true);
        delay["parameters"]["delayCycles"] = json!(1.5);
        let compensation = &mut project["instances"]["alg-compensator"];
        compensation["enabled"] = json!(true);
        compensation["runtimeEnabled"] = json!(true);
        compensation["parameters"]["children"] = json!([delay]);
        let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase");
        let root =
            std::env::temp_dir().join(format!("abd-configuration-map-{}", uuid::Uuid::new_v4()));
        super::super::foc::write_project(&library, &root, &project).unwrap();
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        let main = read("firmware/application/runtime/project_config.c");
        let fault = read("firmware/configuration/app-fault.inc");
        let calibration = read("firmware/configuration/app-calibration.inc");
        let current = read("firmware/configuration/alg-current.inc");
        let compensation = read("firmware/configuration/alg-compensator.inc");
        assert!(main.contains("../../configuration/app-fault.inc"));
        assert!(fault.contains(".control_budget_us = 40"));
        assert!(!fault.contains(".calibration ="));
        assert!(calibration.contains(".calibration ="));
        assert!(compensation.contains(".current.angle_delay_cycles = 1.5"));
        assert!(!current.contains("angle_delay_cycles"));
        assert!(current.contains(".current.kp_d ="));
        let manifest: Value =
            serde_json::from_str(&read("build/reports/build-manifest.json")).unwrap();
        for (id, source) in [
            ("app-fault", "firmware/application/fault/fault.c"),
            (
                "app-calibration",
                "firmware/application/calibration/calibration.c",
            ),
            (
                "app-scheduler",
                "firmware/application/scheduler/scheduler.c",
            ),
            ("app-state", "firmware/application/state/cia402.c"),
            ("app-params", "firmware/application/parameters/parameters.c"),
            (
                "alg-compensator",
                "firmware/algorithms/compensator/angle_delay.c",
            ),
        ] {
            assert!(
                array(&manifest["modules"])
                    .iter()
                    .any(|unit| unit["moduleId"] == id && unit["source"] == source),
                "{id}"
            );
        }
        assert!(
            !array(&manifest["modules"])
                .iter()
                .any(|unit| text(&unit["source"]).contains("reference/"))
        );
        let mapping: Value =
            serde_json::from_str(&read("build/reports/configuration-map.json")).unwrap();
        assert_eq!(
            array(&mapping["modules"]).len(),
            array(&rtcore::configuration::catalog()["modules"]).len()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
