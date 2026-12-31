use super::*;

impl ProjectService {
    pub(super) fn sync_board_setting(&mut self, pointer: &str) {
        let idx = self.active_equipment_index("drivers");
        let Some(key) = pointer.strip_prefix(&format!("/catalog/drivers/{idx}/")) else {
            return;
        };
        let is_neo = crate::neo_pins::supported(&self.configuration);
        let is_yita = crate::neo_pins::is_yita(&self.configuration);
        if !is_neo && !is_yita {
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
            "adcReferenceV" | "adcClockHz" => {
                self.configuration["instances"]["hw-peripherals"]["parameters"][key] =
                    drv[key].clone();
                return;
            }
            _ => return,
        };
        let periph = &mut self.configuration["instances"]["hw-peripherals"]["parameters"];
        if is_neo || setting != "currentGain" {
            periph[setting] = value.clone();
        }
        if let Some(rows) = periph["resources"].as_array_mut() {
            for row in rows.iter_mut().filter(|r| {
                r["kind"] == "adc" && (setting == "adcBits" || r["preset"] == "phase-current")
            }) {
                row["settings"][setting] = value.clone();
            }
        }
    }

    pub(super) fn apply_board_preset(&mut self, target_id: &str) -> Result<(), String> {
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
        let canonical_target = canonical_neo_board_id(target_id);
        let neo_variants = neo_board_variants();
        let yita_variants = yita_board_variants();
        let (variant, base_id, variant_name) = if let Some((_, vname, asset)) = neo_variants
            .iter()
            .find(|(vid, _, _)| vid == canonical_target)
        {
            (Some(asset), "fftai", Some(vname.as_str()))
        } else if let Some((_, vname, asset)) =
            yita_variants.iter().find(|(vid, _, _)| vid == target_id)
        {
            (Some(asset), "ytd-hpm5e3y", Some(vname.as_str()))
        } else {
            (None, target_id, None)
        };
        let effective_id = if base_id == "fftai" && variant.is_some() {
            canonical_target
        } else {
            target_id
        };
        let cat = configuration::catalog();
        let found = cat["boardPresets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|preset| preset["id"].as_str() == Some(base_id))
            .ok_or_else(|| format!("找不到驱动板预设 {target_id}"))?;
        let prev_defaults = crate::project_schema::build_default_faults(&self.configuration);
        let keep_platform = (crate::neo_pins::supported(&self.configuration)
            && found["driver"]["board"] == "FFTAI"
            && configuration::canonical_mcu(found["driver"]["mcu"].as_str().unwrap_or(""))
                == "STM32H745"
            && (variant.is_some() || effective_id != "fftai"))
            || (crate::neo_pins::is_yita(&self.configuration)
                && found["driver"]["board"] == "YTD-DRV-HPMMAIN62H-V101"
                && configuration::canonical_mcu(found["driver"]["mcu"].as_str().unwrap_or(""))
                    == "HPM5E3Y"
                && (variant.is_some() || effective_id != "ytd-hpm5e3y"));
        let prev_drv_params = self.configuration["instances"]["hw-drivers"]["parameters"].clone();
        let prev_periph_resources =
            self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"].clone();
        let had_enc = prev_drv_params["encoderCapability"] == "present";
        let had_torque = prev_drv_params["torqueCapability"] == "present";
        let mut drv = configuration::localized(found["driver"].clone());
        let preset_placements = drv.as_object_mut().and_then(|v| v.remove("placements"));
        drv["id"] = json!(effective_id);
        drv["name"] = variant_name
            .map(|n| json!(n))
            .unwrap_or_else(|| found["name"].clone());
        let mcu = drv["mcu"]
            .as_str()
            .filter(|mcu| !mcu.is_empty())
            .ok_or("驱动板预设未声明 MCU")?
            .to_owned();
        let mcu_def = configuration::mcu_definition(&mcu);
        let boot_core = mcu_def["cores"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|c| c["id"].as_str())
            .ok_or("驱动板 MCU 未声明启动核心")?;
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
            let auto_duty_min =
                crate::generator::stm32_board::minimum_duty(&self.configuration, 0.0);
            self.configuration["instances"]["algo-modulation"]["parameters"]["dutyMin"] =
                json!(auto_duty_min);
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
        self.configuration["catalog"]["activeDriverId"] = json!(effective_id);
        if let Some(asms) = self.configuration["catalog"]["assemblies"].as_array_mut() {
            for a in asms {
                a["driverId"] = json!(effective_id);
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
        if keep_platform
            && had_torque
            && let (Some(prev_obj), Some(cur_obj)) = (
                prev_drv_params.as_object(),
                self.configuration["instances"]["hw-drivers"]["parameters"].as_object_mut(),
            )
        {
            let old_tq_res = prev_obj
                .get("torqueSensorResource")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let new_tq_res = cur_obj
                .get("torqueSensorResource")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            for (k, v) in prev_obj {
                if k.starts_with("torque") {
                    cur_obj.insert(k.clone(), v.clone());
                }
            }
            if let (Some(old_id), Some(prev_res), Some(cur_res)) = (
                old_tq_res.as_deref(),
                prev_periph_resources.as_array(),
                self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                    .as_array_mut(),
            ) {
                if let Some(new_id) = new_tq_res.as_deref() {
                    cur_res.retain(|r| r["id"].as_str() != Some(new_id));
                }
                cur_res.retain(|r| r["id"].as_str() != Some(old_id));
                cur_res.extend(
                    prev_res
                        .iter()
                        .filter(|r| r["id"].as_str() == Some(old_id))
                        .cloned(),
                );
            }
        }
        crate::project_schema::sync_default_faults(&mut self.configuration, &prev_defaults);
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
        if transport == "canfd" {
            let proto = &mut project["design"]["protocol"];
            if proto["nodeId"].is_null() {
                proto["nodeId"] = json!(1);
            }
            if proto["bitrate"].is_null() {
                proto["bitrate"] = json!(1_000_000);
            }
            if proto["dataBitrate"].is_null() {
                proto["dataBitrate"] = json!(4_000_000);
            }
            if proto["timeoutMs"].is_null() {
                proto["timeoutMs"] = json!(50);
            }
        }
    }
}

pub(super) fn apply_default_device(project: &mut Value, role: &str, field: &str) {
    let cat = configuration::catalog();
    let candidates = cat["devices"].as_array().into_iter().flatten();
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
        let defaults = json!({"communication":{"replace":["","legacy"],"parameters":{"bus":"sync","protocol":"vendor"}}});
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
    }
}
