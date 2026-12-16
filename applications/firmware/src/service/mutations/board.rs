use super::*;

impl ProjectService {
    // The sampler consumes volts per ampere. The board editor uses its reciprocal.
    pub(super) fn sync_board_setting(&mut self, pointer: &str) {
        let idx = self.active_equipment_index("drivers");
        let Some(key) = pointer.strip_prefix(&format!("/catalog/drivers/{idx}/")) else {
            return;
        };
        if !crate::neo_pins::supported(&self.configuration) {
            return;
        }
        let drv = &mut self.configuration["catalog"]["drivers"][idx];
        let (setting, value) = match key {
            "shuntResistanceOhm" | "currentAmplifierGain" | "phaseCurrentScale" => {
                if key != "phaseCurrentScale" {
                    let (Some(r), Some(g)) = (
                        drv["shuntResistanceOhm"].as_f64(),
                        drv["currentAmplifierGain"].as_f64(),
                    ) else {
                        return;
                    };
                    if r <= 0. || g <= 0. {
                        return;
                    }
                    drv["phaseCurrentScale"] = json!(1.0 / (r * g));
                }
                let Some(scale) = drv["phaseCurrentScale"].as_f64().filter(|v| *v > 0.) else {
                    return;
                };
                ("currentGain", json!(1.0 / scale))
            }
            "adcBits" => ("adcBits", drv[key].clone()),
            _ => return,
        };
        let periph = &mut self.configuration["instances"]["hw-peripherals"]["parameters"];
        periph[setting] = value.clone();
        if let Some(rows) = periph["resources"].as_array_mut() {
            for row in rows.iter_mut().filter(|r| {
                r["kind"] == "adc" && (setting == "adcBits" || r["preset"] == "phase-current")
            }) {
                row["settings"][setting] = value.clone();
            }
        }
    }

    pub(super) fn apply_board_preset(&mut self, target_id: &str) -> Result<(), String> {
        let target_id = match target_id {
            "neo_driver" | "neo-driver" => "neo",
            _ => target_id,
        };
        if target_id == "driver-0" {
            let idx = self.active_equipment_index("drivers");
            self.configuration["catalog"]["drivers"][idx]["id"] = json!(target_id);
            self.configuration["catalog"]["activeDriverId"] = json!(target_id);
            if let Some(assemblies) = self.configuration["catalog"]["assemblies"].as_array_mut() {
                for assembly in assemblies {
                    assembly["driverId"] = json!(target_id);
                }
            }
            return Ok(());
        }
        let variant = neo_board_variants().find(|a| a["id"] == target_id);
        let base_id = if variant.is_some() { "neo" } else { target_id };
        let found = configuration::catalog()["boardPresets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|preset| preset["id"].as_str() == Some(base_id))
            .ok_or_else(|| format!("找不到板卡预设 {target_id}"))?;
        // A variant switch only changes the board. Keep the project's core assignments,
        // toolchain, communication configuration and flash layout on the same platform.
        let keep_platform = variant.is_some() && crate::neo_pins::supported(&self.configuration);
        let prev_drv_params = self.configuration["instances"]["hw-drivers"]["parameters"].clone();
        let had_enc = prev_drv_params["encoderCapability"] == "present";
        let mut drv = configuration::localized(found["driver"].clone());
        let preset_placements = drv.as_object_mut().and_then(|v| v.remove("placements"));
        drv["id"] = json!(target_id);
        drv["name"] = found["name"].clone();
        let mcu = drv["mcu"]
            .as_str()
            .filter(|mcu| !mcu.is_empty())
            .ok_or("板卡预设未声明 MCU")?
            .to_owned();
        let mcu_def = configuration::mcu_definition(&mcu);
        let boot_core = mcu_def["cores"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|c| c["id"].as_str())
            .ok_or("板卡 MCU 未声明启动核心")?;
        self.configuration["target"] = json!({
            "vendor": drv["vendor"],
            "mcu": mcu,
            "board": drv["board"]
        });
        if drv["hardware"].is_object() {
            for m in ["hw-platform", "hw-peripherals", "hw-drivers"] {
                if drv["hardware"][m].is_object() {
                    self.configuration["instances"][m]["parameters"] = drv["hardware"][m].clone();
                }
            }
        }
        if !keep_platform {
            if mcu_def["memory"].is_object() {
                self.configuration["memory"] = configuration::localized(mcu_def["memory"].clone());
                self.configuration["memory"]["layout"]["board"] = drv["board"].clone();
                self.configuration["memory"]["layout"]["mcu"] = json!(mcu);
                self.configuration["memory"]["placementMode"] = json!("layers");
                if let Some(placements) = preset_placements.filter(Value::is_object) {
                    self.configuration["memory"]["placements"] = placements;
                } else {
                    ensure_layered_flash_placements(&mut self.configuration);
                }
            }
            let mut exec = configuration::Configuration::empty().0["execution"].clone();
            exec["mcu"] = json!(mcu);
            exec["bootCore"] = json!(boot_core);
            if let Some(assigns) = exec["assignments"].as_object_mut() {
                for v in assigns.values_mut() {
                    *v = json!(boot_core);
                }
            }
            self.configuration["execution"] = exec;
            let defaults = &found["projectDefaults"];
            self.configuration["build"]["compiler"] =
                json!(defaults["compiler"].as_str().unwrap_or("gcc"));
            self.configuration["build"]["toolchainId"] = json!("");
            self.configuration["build"]["version"] = json!("");
            if matches!(
                self.configuration["build"]["optimization"].as_str(),
                None | Some("" | "unselected")
            ) {
                self.configuration["build"]["optimization"] = json!("O2");
            }
            if self.configuration["build"]["lto"].is_null() {
                self.configuration["build"]["lto"] = json!(false);
            }
            self.configuration["operation"]["transport"] = json!("jlink");
            apply_defaults(&mut self.configuration, defaults);
            crate::core_policy::initialize(&mut self.configuration);
        }

        let idx = self.active_equipment_index("drivers");
        if let Some(arr) = self.configuration["catalog"]["drivers"].as_array_mut() {
            if idx < arr.len() {
                arr[idx] = drv;
            } else {
                arr.push(drv);
            }
        }
        self.configuration["catalog"]["activeDriverId"] = json!(target_id);
        if let Some(asms) = self.configuration["catalog"]["assemblies"].as_array_mut() {
            for a in asms {
                a["driverId"] = json!(target_id);
            }
        }

        if had_enc
            && let (Some(prev_obj), Some(cur_obj)) = (
                prev_drv_params.as_object(),
                self.configuration["instances"]["hw-drivers"]["parameters"].as_object_mut(),
            )
        {
            for (k, v) in prev_obj {
                if !k.starts_with("gateDriver") && !k.starts_with("torque") {
                    cur_obj.insert(k.clone(), v.clone());
                }
            }
            cur_obj.insert("motorEncoderResource".into(), json!(""));
            cur_obj.insert("outputEncoderResource".into(), json!(""));
            ensure_compatible_sensor_interface(&mut self.configuration, "encoder");
        }

        if let Some(asset) = variant {
            super::actuator::hardware::configure(
                &mut self.configuration,
                idx,
                std::slice::from_ref(found),
                asset,
                &asset["boardConfig"],
            )?;
        }
        self.normalize_current();
        Ok(())
    }
}

fn apply_defaults(project: &mut Value, defaults: &Value) {
    let preset = &defaults["communication"];
    let current = project["instances"]["app-communication"]["parameters"]["bus"]
        .as_str()
        .unwrap_or("");
    if preset["replace"]
        .as_array()
        .is_some_and(|values| values.iter().any(|v| v == current))
        && let Some(params) = preset["parameters"].as_object()
        && let Some(transport) = params.get("bus").and_then(Value::as_str)
    {
        let comm = &mut project["instances"]["app-communication"];
        comm["enabled"] = true.into();
        comm["runtimeEnabled"] = true.into();
        for (key, value) in params {
            comm["parameters"][key] = value.clone();
        }
        project["design"]["protocol"]["transport"] = json!(transport);
    }
    if let Some(duty) = defaults["dutyMin"].as_f64() {
        project["instances"]["algo-modulation"]["parameters"]["dutyMin"] = json!(duty);
    }
}

pub(super) fn apply_default_device(project: &mut Value, role: &str, field: &str) {
    let candidates = configuration::catalog()["devices"]
        .as_array()
        .into_iter()
        .flatten();
    if let Some(id) = candidates
        .filter(|d| d["parameters"][field].is_string())
        .find_map(|d| d["id"].as_str())
    {
        apply_adapted_device_preset(project, role, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_defaults_preserve_custom_transport_and_unrelated_settings() {
        let mut project =
            json!({"instances":{"app-communication":{"parameters":{"bus":"local","baud":42}}}});
        let defaults = json!({"dutyMin":0.125,"communication":{"replace":["","legacy"],"parameters":{"bus":"sync","protocol":"vendor"}}});
        apply_defaults(&mut project, &defaults);
        assert_eq!(
            project["instances"]["app-communication"]["parameters"]["bus"],
            "local"
        );
        project["instances"]["app-communication"]["parameters"]["bus"] = "legacy".into();
        apply_defaults(&mut project, &defaults);
        assert_eq!(project["design"]["protocol"]["transport"], "sync");
        assert_eq!(
            project["instances"]["app-communication"]["parameters"]["baud"],
            42
        );
        assert_eq!(
            project["instances"]["algo-modulation"]["parameters"]["dutyMin"],
            0.125
        );
    }
}
