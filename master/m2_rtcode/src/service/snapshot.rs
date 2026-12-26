mod build;
mod control;
mod validation;

use super::*;

impl ProjectService {
    pub fn build_project_state(&self) -> Value {
        self.build_project_state_with_compact(None)
    }

    pub(super) fn build_project_state_with_compact(
        &self,
        precomputed_compact: Option<Value>,
    ) -> Value {
        let name = self.configuration["name"].as_str().unwrap_or("未命名工程");
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let view = crate::build_view(&self.configuration);
        let mut compact_v3 = precomputed_compact
            .unwrap_or_else(|| crate::project_schema::compact_project(&self.configuration));
        let fingerprint = changes::fingerprint(&compact_v3);
        let rebuild_pending =
            self.build_baseline != compact_v3 && self.build_baseline_fingerprint != fingerprint;
        compact_v3["board"]["displayLabel"] = compact_v3["board"]["name"].clone();

        let matched_toolchains = self.matching_toolchains(&view);
        let mut selected_view = json!({
            "target": view["target"],
            "build": view["build"]
        });
        crate::pipeline::select_toolchain(&mut selected_view, &self.toolchains_cache);
        let selected_toolchain = selected_view["build"]["toolchainId"]
            .as_str()
            .filter(|id| !id.is_empty())
            .and_then(|id| {
                self.toolchains_cache.iter().find(|tc| {
                    toolchains::matches_id(tc, id)
                        && toolchains::matches_target(tc, &view)
                        && tc["compiler"] == selected_view["build"]["compiler"]
                })
            });
        let effective_tc = selected_toolchain
            .and_then(|tc| tc["id"].as_str())
            .unwrap_or("");
        let effective_opt = self.configuration["build"]["optimization"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("O2");

        let platform_arc = platforms::for_project(&view);
        let platform_id = platform_arc
            .as_deref()
            .map(|p| p.id.as_str())
            .unwrap_or_default();
        let core_fields = localize_core_fields(&mcu_def);
        let sector_range_mode = mcu_def["flashRules"]["firmwareSelection"].as_str()
            == Some("sector_range")
            || mcu_def["memory"]["layout"]["banks"]
                .as_array()
                .is_some_and(|banks| {
                    banks.iter().any(|bk| {
                        bk["sectors"]
                            .as_array()
                            .is_some_and(|secs| secs.len() >= 16)
                    })
                });
        let flash_sectors = build_flash_sector_options(&mcu_def);

        let m_bits = compact_v3["actuator"]["sensors"]["motorEncoder"]["encoderBits"]
            .as_u64()
            .unwrap_or(17);
        let o_present =
            compact_v3["actuator"]["sensors"]["outputEncoder"]["outputEncoderCapability"].as_str()
                == Some("present");
        let o_bits = compact_v3["actuator"]["sensors"]["outputEncoder"]["outputEncoderBits"]
            .as_u64()
            .unwrap_or(0);
        let enc_summary = if o_present && o_bits > 0 {
            format!("{m_bits} + {o_bits}")
        } else {
            format!("{m_bits}")
        };
        let tq_cap = compact_v3["actuator"]["sensors"]["torqueSensor"]["torqueCapability"]
            .as_str()
            .unwrap_or("absent");
        let sensor_summary = json!({
            "motorEncoder": format!("{m_bits}-bit"),
            "outputEncoder": if o_present && o_bits > 0 { format!("{o_bits}-bit") } else { "未使用".into() },
            "torqueSensor": if tq_cap == "present" { "已启用" } else { "未使用" }
        });

        let mut peripheral_rows = build_peripheral_rows(&compact_v3["board"]);
        if platform_id == "hpm5e" && crate::communication::enabled(&self.configuration, "canfd") {
            peripheral_rows.push(json!({
                "id": "canfd-mcan0",
                "kind": "canfd",
                "name": "CAN-FD",
                "instance": "MCAN0",
                "pinsText": "TX: PB00 · RX: PB01 · STBY: PB02"
            }));
        }
        let clock_fields = build_clock_field_list(&self.configuration, &core_fields);
        let out_dir_path = paths::project_output(name, self.project_path.as_deref());
        let flash_plan = build_flash_plan_view(
            &out_dir_path,
            &self.configuration,
            sector_range_mode,
            &flash_sectors,
        );
        let (schedule_rows, schedule_task_fields, optional_schedule_tasks) =
            build_schedule_view(&self.configuration);
        let available_options = build_available_feature_options(&self.configuration);
        let (selected_fault_kinds, fault_rows, fault_threshold_cards) =
            build_fault_views(&self.configuration, &available_options["faults"]);
        let (fault_word_rows, fault_word_customized) = build_fault_word_rows(&self.configuration);
        let out_dir = out_dir_path
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let devices_dir = paths::devices_directory(&self.root)
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let data_dir = paths::storage_directory(&self.root)
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let board_ntc_model =
            self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                .as_array()
                .and_then(|arr| {
                    arr.iter().find(|r| {
                        r["id"].as_str() == Some("inverter-temperature")
                            || (r["preset"].as_str() == Some("temperature")
                                && r["name"].as_str() == Some("驱动板温度"))
                    })
                })
                .and_then(|r| r["settings"]["ntcModel"].as_str())
                .unwrap_or("NCP15XV103J03RC")
                .to_owned();
        let mut state = json!({
            "tool": "rtcode",
            "revision": self.revision,
            "projectName": name,
            "catalogPath": crate::config::catalog::directory(),
            "projectPath": self.project_path.as_ref().map(|p| p.display().to_string().trim_start_matches(r"\\?\").to_owned()),
            "outputDir": out_dir,
            "devicesDir": devices_dir,
            "dataDir": data_dir,
            "dirty": self.saved_fingerprint != fingerprint,
            "rebuildPending": rebuild_pending,
            "lastBuildStatus": match self.last_build_status.as_deref() {
                Some(status) if status.contains("编译成功") && flash_plan["layoutChanged"] == true => None,
                status => status,
            },
            "activeDriverIndex": self.active_equipment_index("drivers"),
            "activeActuatorIndex": self.active_equipment_index("actuators"),
            "encoderSummaryBits": enc_summary,
            "sensorSummary": sensor_summary,
        });
        let config = &self.configuration;
        state["compiledChildren"] = control::compiled_children(config);
        state["observerSelections"] = control::observer_selections(config);
        state["sensorlessFields"] = Value::Array(build_sensorless_fields(config));
        state["communicationSelection"] = json!(communication::selection(config));
        state["canfdConfig"] = control::canfd_config(config);
        state["sharedMemory"] = communication::shared_memory_view(config);
        state["currentLoopExtras"] = control::current_loop_extras(config);
        state["currentSamplingExtras"] = control::current_sampling_extras(config);
        state["availableOptions"] = available_options;
        state["optionalScheduleTasks"] = Value::Array(optional_schedule_tasks);
        state["scheduleTaskFields"] = Value::Array(schedule_task_fields);
        state["selectedFaultKinds"] = Value::Array(selected_fault_kinds);
        state["faultThresholdCards"] = Value::Array(fault_threshold_cards);
        state["calibrationFeatures"] = control::calibration_features(config);
        state["actuatorSensors"] = control::actuator_sensors(config);
        state["boardNtcModel"] = Value::String(board_ntc_model);
        state["pwmTimer"] = Value::String(crate::neo_pins::pwm_timer(config));
        state["pwmTimerOptions"] = Value::Array(crate::neo_pins::pwm_timer_options(config));
        let has_terminal_voltage = config["instances"]["hw-peripherals"]["parameters"]["resources"]
            .as_array()
            .is_some_and(|arr| {
                arr.iter()
                    .any(|r| r["preset"].as_str() == Some("terminal-voltage"))
            })
            || compact_v3["board"]["power"]["terminalVoltageScaleV"]
                .as_f64()
                .is_some_and(|v| v.is_finite() && v > 0.0);
        state["hasTerminalVoltage"] = json!(has_terminal_voltage);
        state["boardPresetId"] = selected_board_preset(&compact_v3["board"]);
        state["driverDevices"] = build_driver_device_state(config);
        state["extensionCards"] =
            rt_shared::model::extensions::cards(&crate::config::catalog::extensions(), config);
        state["extensionError"] = crate::configuration::catalog()["extensionError"].clone();
        let pins = crate::neo_pins::fields(config, &peripheral_rows);
        state["peripheralRows"] = Value::Array(peripheral_rows);
        state["pinFields"] = Value::Array(pins);
        state["clockFields"] = Value::Array(clock_fields);
        let build_env = self.build_environment(
            &view,
            &matched_toolchains,
            selected_toolchain,
            platform_id,
            &flash_plan,
            &out_dir,
        );
        state["flashPlan"] = flash_plan;
        state["scheduleRows"] = Value::Array(schedule_rows);
        state["faultRows"] = Value::Array(fault_rows);
        state["faultWordRows"] = Value::Array(fault_word_rows);
        state["faultWordCustomized"] = json!(fault_word_customized);
        state["loopRates"] = control::loop_rates(config);
        state["effectiveToolchainId"] = json!(effective_tc);
        state["effectiveOptimization"] = json!(effective_opt);
        state["project"] = compact_v3;
        state["configuration"] = config.clone();
        state["sdoPreview"] = Value::Array(rtlink_profile::runtime_preview(&view));
        state["mcuDefinition"] = json!({
                "mcu": mcu,
                "vendor": mcu_def["vendor"],
                "architecture": mcu_def["architecture"],
                "cores": mcu_def["cores"],
                "coreFields": core_fields,
                "sectorRangeMode": sector_range_mode,
                "flashSectors": flash_sectors
        });
        state["validation"] = self.collect_validation_data(&view);
        state["moduleCatalog"] = Value::Array(self.build_localized_module_catalog());
        let mut boards = build_board_preset_list();
        boards.retain(|b| b["mcu"].as_str().is_none_or(|m| self.updates.supports(m)));
        let mut mcus = available_mcu_options();
        mcus.retain(|v| {
            v["value"]
                .as_str()
                .is_some_and(|m| self.updates.supports(m))
        });
        let mut projects = self.discover_workspace_projects();
        let active = self
            .project_path
            .as_ref()
            .and_then(|p| p.canonicalize().ok());
        let mut choices: Vec<_> = projects
            .iter()
            .map(|row| {
                let mcu = row["note"].as_str().unwrap_or_default();
                let ready = self.updates.supports(mcu);
                let note = if ready {
                    mcu.to_owned()
                } else {
                    format!("{mcu} · 未安装 SDK")
                };
                let current = active.as_ref().is_some_and(|p| {
                    row["path"] == p.to_string_lossy().trim_start_matches(r"\\?\")
                });
                let path = if current {
                    &state["projectPath"]
                } else {
                    &row["path"]
                };
                json!({"label": row["label"], "note": note, "value": path, "sdkReady": ready})
            })
            .collect();
        if state["projectPath"].is_string()
            && !choices
                .iter()
                .any(|item| item["value"] == state["projectPath"])
        {
            choices.insert(0, json!({"label":state["projectName"], "note":"当前工程", "value":state["projectPath"]}));
        }
        projects.retain(|row| {
            row["note"]
                .as_str()
                .is_some_and(|mcu| self.updates.supports(mcu))
        });
        state["presets"] = json!({
            "workspaceProjects": projects,
            "projectChoices": choices,
            "boards": boards,
            "actuators": build_actuator_preset_list(),
            "mcus": mcus
        });
        state["components"] = json!(self.updates.rows);
        state["platformMissing"] = json!(!mcu.is_empty() && !self.updates.supports(mcu));
        state["buildEnv"] = build_env;
        crate::sdo::annotate_configuration(&mut state);
        state
    }
}
