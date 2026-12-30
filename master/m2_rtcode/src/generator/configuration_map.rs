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
        | "current.angle_delay_cycles"
        | "current.deadtime_compensation"
        | "current_divider"
        | "angle_source" => "algo-current",
        "current.resistance_ohm"
        | "current.inductance_d_h"
        | "current.inductance_q_h"
        | "current.flux_wb"
        | "pole_pairs"
        | "ratio"
        | "actuator_peak_current_a"
        | "actuator_rated_current_a"
        | "motor_inertia_kg_m2"
        | "motor_rated_velocity_rpm"
        | "motor_max_velocity_rpm"
        | "rated_output_torque_nm"
        | "max_output_torque_nm"
        | "motor_ntc_model"
        | "encoder_model"
        | "encoder_baud"
        | "torque_sensor_model"
        | "torque_sensor_baud"
        | "torque_calibration"
        | "stall_curve" => "actuator",
        "modulation" => "algo-modulation",
        "torque.controller" | "loop_dividers" => "algo-control",
        "torque.filter"
        | "torque.tracking_filter_configured"
        | "torque.velocity_cutoff_hz"
        | "torque.output_velocity_cutoff_hz"
        | "motor_temperature_filter_us"
        | "inverter_temperature_filter_us" => "algo-filter",
        "torque.dob" => "algo-observer",
        "sensorless" => "algo-observer",
        "flux_observer"
        | "flux_observer_enabled"
        | "sliding_mode_observer"
        | "sliding_mode_observer_enabled" => "algo-observer",
        "torque.friction"
        | "torque.cogging"
        | "torque.harmonic_reducer_torque_harmonic"
        | "torque.vibration_damping"
        | "torque.thermal_gradient"
        | "friction_configured"
        | "cogging_configured"
        | "harmonic_reducer_torque_harmonic_configured" => "algo-compensator",
        "torque.zero"
        | "torque.zero_enabled"
        | "torque.residual"
        | "output_zero_enabled"
        | "position_offset_rad" => "app-sdo",
        "torque.sensor_enabled"
        | "torque.zero_output_encoder"
        | "torque.sensor_gain"
        | "torque.zero_nm"
        | "torque.sensor_period_us" => "driver",
        "position"
        | "position_output_axis"
        | "open_loop"
        | "velocity_observer"
        | "velocity"
        | "velocity_output_axis"
        | "pd_kp"
        | "pd_kd"
        | "pd_enabled" => "algo-control",
        "calibration"
        | "friction_identification"
        | "friction_heat_limit_a"
        | "friction_heat_rate"
        | "friction_identification_enabled"
        | "harmonic_reducer_torque_ripple_identification"
        | "harmonic_reducer_torque_ripple_identification_enabled"
        | "cogging_identification"
        | "calibration_current_a"
        | "calibration_enabled"
        | "encoder_calibration_enabled"
        | "encoder_calibration_observer"
        | "encoder_calibration_current_a"
        | "encoder_calibration_velocity_rad_s" => "algo-calibration",
        "state_machine"
        | "default_mode"
        | "profile"
        | "default_velocity_mode"
        | "default_pd_mode"
        | "supported_modes" => "app-state",
        "task_period_us" | "task_priority" | "profiling_enabled" | "event_log_enabled" => {
            "app-scheduler"
        }
        "canfd_enabled" | "canfd_node_id" | "canfd_nominal_bps" | "canfd_data_bps" => {
            "app-communication"
        }
        "sample_period_us"
        | "board_ntc_model"
        | "board_bus_scale"
        | "board_bus_nominal_v"
        | "board_terminal_scale"
        | "board_hardware_profile"
        | "board_pwm_hz"
        | "board_deadtime_ns"
        | "board_pwm_timer"
        | "board_pwm_pins"
        | "board_adc_bits"
        | "board_adc_trigger_divider"
        | "board_shunt_ohm"
        | "board_amp_gain"
        | "board_gain_fixed"
        | "board_adc_pins"
        | "board_terminal_adc_pins"
        | "gate_driver_configurable"
        | "gate_driver_model"
        | "gate_driver_enable_pin"
        | "gate_driver_enable_level"
        | "gate_driver_spi_instance"
        | "gate_driver_spi_sck"
        | "gate_driver_spi_nss"
        | "gate_driver_spi_mosi"
        | "gate_driver_spi_miso"
        | "encoder_uart_instance"
        | "encoder_uart_tx"
        | "encoder_uart_rx"
        | "encoder_uart_de"
        | "torque_uart_instance"
        | "torque_uart_tx"
        | "torque_uart_rx"
        | "torque_uart_de"
        | "phase_scale_a"
        | "board_rated_current_a"
        | "board_peak_current_a"
        | "adc_current_scale_a"
        | "offset_samples"
        | "offset_on_enable"
        | "offset_pwm_enabled"
        | "offset_pwm_duty"
        | "bus_min_v"
        | "bus_max_v"
        | "deadtime_fraction"
        | "terminal_rc_s" => "driver",
        "motor_temperature"
        | "inverter_temperature"
        | "control_interval_limit_us"
        | "control_budget_us"
        | "foc_budget_us"
        | "foc_margin_percent"
        | "foc_max_overruns"
        | "detection_limits"
        | "adc_offset_tolerance"
        | "fault_word_bits"
        | "calibration_fault_policy"
        | "fault_enabled_mask"
        | "fault_warning_mask"
        | "fault_brake_mask"
        | "fault_restart_mask"
        | "fault_latched_mask"
        | "adc_rail"
        | "motor_fresh_timeout_us"
        | "output_fresh_timeout_us"
        | "checksum_failure_us"
        | "torque_fresh_us"
        | "torque_checksum_us"
        | "command_timeout_us"
        | "bus_protection_enabled"
        | "phase_current_protection_enabled"
        | "selected_fault_policies"
        | "current_fault_latched"
        | "offset_fault_enabled"
        | "offset_fault_latched"
        | "phase_loss_enabled"
        | "phase_loss_latched"
        | "electrical_fault_enabled"
        | "electrical_fault_latched"
        | "phase_loss_duration_us"
        | "overvelocity_enabled"
        | "overvelocity_latched"
        | "overvelocity_limit_rad_s"
        | "overvelocity_duration_us"
        | "oscillation_enabled"
        | "oscillation_latched"
        | "oscillation_amplitude_a"
        | "oscillation_cycles"
        | "oscillation_window_us"
        | "stall_enabled"
        | "stall_latched" => "app-fault",
        _ => return Err(format!("固件配置成员 {member} 未登记所属 UI 模块")),
    })
}

type ConfigurationGroups<'a> = BTreeMap<&'static str, Vec<(String, &'a Value)>>;

fn configuration_groups(config: &Value) -> Result<ConfigurationGroups<'_>, String> {
    let mut groups = ConfigurationGroups::new();
    for (key, value) in config.as_object().ok_or("固件配置必须是对象")? {
        if key == "current" || key == "torque" {
            let err_msg = if key == "torque" {
                "力矩环配置必须是对象"
            } else {
                "电流环配置必须是对象"
            };
            for (field, value) in value.as_object().ok_or(err_msg)? {
                let member = format!("{key}.{field}");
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
    Ok(groups)
}

pub(crate) fn write_configuration(
    root: &Path,
    config: &Value,
) -> Result<(String, Vec<Value>), String> {
    let groups = configuration_groups(config)?;
    let mut source = String::from("#include \"drive.h\"\n\nconst DriveConfig project_config = {\n");
    let scheduler = crate::module_layout::page_for_module("app-scheduler")
        .ok_or("配置模块 app-scheduler 没有页面归属")?;
    let firmware_root = "../".repeat(scheduler.directory().split('/').count());
    let mut files = Vec::new();
    for (id, members) in &groups {
        let page = crate::module_layout::page_for_module(id)
            .ok_or_else(|| format!("配置模块 {id} 没有页面归属"))?;
        let source_root = page.directory();
        let relative = format!("firmware/{source_root}/config.inc");
        let body = members
            .iter()
            .map(|(key, value)| {
                super::foc::c_value_at(value, key, 1)
                    .map(|rendered| format!("    .{key} = {rendered},\n"))
            })
            .collect::<Result<Vec<_>, _>>()?
            .join("");
        let path = root.join(&relative);
        write(&path, body)?;
        source.push_str(&format!(
            "#include \"{firmware_root}{source_root}/config.inc\"\n"
        ));
        files.push(json!({"moduleId":id,"pageId":page.id,"title":page.title(),
            "kind":"inc","path":path,"primary":false}));
    }
    source.push_str("};\n");
    Ok((source, files))
}

pub(crate) fn current_configuration(config: &Value) -> Result<String, String> {
    let mut source = String::from(
        "#include \"current_loop.h\"\n\nconst CurrentLoopConfig project_current_config = {\n",
    );
    for member in [
        "current",
        "flux_observer",
        "flux_observer_enabled",
        "sliding_mode_observer",
        "sliding_mode_observer_enabled",
        "encoder_calibration_observer",
        "adc_current_scale_a",
        "adc_offset_tolerance",
        "adc_rail",
        "pole_pairs",
        "control_interval_limit_us",
        "foc_max_overruns",
        "sample_period_us",
        "current_divider",
        "offset_samples",
        "fault_enabled_mask",
        "fault_warning_mask",
        "fault_brake_mask",
        "phase_current_protection_enabled",
        "offset_fault_enabled",
        "deadtime_fraction",
        "terminal_rc_s",
    ] {
        if matches!(
            member,
            "flux_observer"
                | "flux_observer_enabled"
                | "sliding_mode_observer"
                | "sliding_mode_observer_enabled"
                | "adc_rail"
                | "deadtime_fraction"
                | "terminal_rc_s"
        ) && config.get(member).is_none()
        {
            continue;
        }
        let value = config
            .get(member)
            .ok_or_else(|| format!("电流环配置缺少 {member}"))?;
        source.push_str(&format!(
            "    .{member} = {},\n",
            super::foc::c_value_at(value, member, 1)?
        ));
    }
    let policy = &config["calibration_fault_policy"];
    let mut sensorless = [0u64; 5];
    for index in crate::deployment::calibration_faults::SENSORLESS_SLOTS {
        sensorless[index - 1] = policy[index].as_u64().unwrap_or_default();
    }
    if sensorless.iter().any(|&flags| flags != 0) {
        let flags = sensorless.map(|v| v.to_string()).join(", ");
        source.push_str(&format!("    .sensorless_policy = {{{flags}}},\n"));
    }
    source.push_str("};\n");
    Ok(source)
}

fn fields(project: &Value, module: &Value) -> Result<Vec<Value>, String> {
    let id = text(&module["id"]);
    let definitions = array(&module["params"]);
    project["instances"][id]["parameters"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| key.as_str() != "children")
        .map(|(key, value)| {
            let field = definitions
                .iter()
                .find(|field| field["key"] == *key)
                .unwrap_or(&Value::Null);
            let page = crate::module_layout::page_for_parameter(id, key)
                .ok_or_else(|| format!("配置参数 {id}.{key} 没有页面归属"))?;
            Ok(json!({"moduleId":id,"pageId":page.id,"key":key,"type":field["type"],
                "unit":crate::configuration::label(&field["unit"]),
                "label":crate::configuration::label(&field["label"]),"hidden":field["hidden"] == true,
                "path":format!("/instances/{id}/parameters/{key}"),"value":value}))
        })
        .collect()
}

fn sources(root: &Path, files: &[Value], owns: impl Fn(&Value) -> bool) -> Vec<String> {
    files
        .iter()
        .filter(|file| owns(file))
        .filter_map(|file| Path::new(text(&file["path"])).strip_prefix(root).ok())
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect()
}

pub(crate) fn write_report(
    root: &Path,
    project: &Value,
    config: &Value,
    files: &mut Vec<Value>,
) -> Result<(), String> {
    let groups = configuration_groups(config)?;
    let catalog = crate::configuration::catalog();
    let mut parameters = Vec::new();
    for module in array(&catalog["modules"]) {
        parameters.extend(fields(project, module)?);
    }
    let mut children = Vec::new();
    for module in array(&catalog["modules"]) {
        let id = text(&module["id"]);
        for (index, child) in array(&project["instances"][id]["parameters"]["children"])
            .iter()
            .enumerate()
        {
            let child_type = text(&child["type"]);
            let page = crate::module_layout::page_for_child(id, child_type)
                .ok_or_else(|| format!("配置子模块 {id}.{child_type} 没有页面归属"))?;
            children.push(json!({"moduleId":id,"pageId":page.id,"path":format!("/instances/{id}/parameters/children/{index}"),"value":child}));
        }
    }
    let mut pages = Vec::new();
    for page in crate::module_layout::PAGES {
        let path = root.join(format!("firmware/{}/configuration.json", page.directory()));
        files.push(json!({"moduleId":page.id,"pageId":page.id,"title":page.title(),"kind":"json","path":path,"primary":false}));
        let mut snapshot = json!({
            "schemaVersion":1,"pageId":page.id,"title":page.title(),"directory":page.directory(),
            "parameters":parameters.iter().filter(|field| field["pageId"] == page.id).collect::<Vec<_>>(),
            "children":children.iter().filter(|child| child["pageId"] == page.id).collect::<Vec<_>>(),
            "modules":page.modules.iter().map(|id| json!({"moduleId":id,
                "enabled":project["instances"][*id]["enabled"],"runtimeEnabled":project["instances"][*id]["runtimeEnabled"]})).collect::<Vec<_>>(),
            "sources":sources(root, files, |file| page.owns(text(&file["moduleId"]))),
            "generatedMembers":groups.get(page.id).map(|members| members.iter().map(|(key,_)|key).collect::<Vec<_>>()).unwrap_or_default()
        });
        match page.id {
            "actuator" => {
                snapshot["equipment"] = crate::model::active_equipment(project, "actuators").clone()
            }
            "board" => {
                snapshot["equipment"] = crate::model::active_equipment(project, "drivers").clone();
                snapshot["target"] = project["target"].clone();
                snapshot["memory"] = project["memory"].clone();
            }
            "app-fault" => snapshot["faults"] = project["design"]["faults"].clone(),
            "app-scheduler" => snapshot["tasks"] = project["design"]["schedule"]["tasks"].clone(),
            _ => {}
        }
        write_json(&path, &snapshot)?;
        pages.push(snapshot);
    }
    let modules = array(&catalog["modules"])
        .iter()
        .map(|module| {
            let id = text(&module["id"]);
            let page = crate::module_layout::page_for_module(id)
                .ok_or_else(|| format!("配置模块 {id} 没有页面归属"))?;
            Ok(json!({"moduleId":id,"title":crate::configuration::label(&module["title"]),
                "pageId":page.id,"pageTitle":page.title(),
                "parameters":parameters.iter().filter(|field| field["moduleId"] == id).collect::<Vec<_>>(),
                "children":crate::configuration::localized(catalog["children"][id].clone()),
                "firmware":module["firmware"],"sources":sources(root, files, |file| file["moduleId"] == id),
                "generatedMembers":groups.get(id).map(|members| members.iter().map(|(key,_)|key).collect::<Vec<_>>()).unwrap_or_default()}))
        })
        .collect::<Result<Vec<_>, String>>()?;
    write_json(
        &root.join("build/reports/configuration-map.json"),
        &json!({
            "schemaVersion":1,"target":"foc-v1","pages":pages,"modules":modules,
            "faults":{"moduleId":"app-fault","path":"/design/faults","value":project["design"]["faults"]},
            "tasks":{"moduleId":"app-scheduler","path":"/design/schedule/tasks","value":project["design"]["schedule"]["tasks"]}
        }),
    )?;
    Ok(())
}
