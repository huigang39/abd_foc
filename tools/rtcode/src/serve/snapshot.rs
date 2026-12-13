use super::*;

impl ServeState {
    pub(super) fn collect_validation_data(&self) -> Value {
        let mut issues = Vec::new();
        let mut page_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut total_errors = 0usize;
        let mut total_warnings = 0usize;
        let mut first_error_msg = String::new();
        let mut first_error_page = String::new();
        let mut first_warn_msg = String::new();
        let mut first_warn_page = String::new();

        let view = crate::build_view(&self.configuration);
        for err in model_validation::validate_project(&view) {
            if err["level"].as_str() == Some("error") {
                total_errors += 1;
                let mod_id = err["moduleId"].as_str().unwrap_or("");
                let param = err["paramKey"].as_str().unwrap_or("");
                let msg = err["message"]
                    .as_str()
                    .unwrap_or("参数校验未通过")
                    .to_owned();
                let page = module_param_to_abd_page(mod_id, param);
                *page_counts.entry(page.to_owned()).or_insert(0) += 1;
                if first_error_msg.is_empty() {
                    first_error_msg = msg.clone();
                    first_error_page = page.to_owned();
                }
                issues.push(json!({
                    "page": page,
                    "moduleId": mod_id,
                    "field": if !mod_id.is_empty() && !param.is_empty() {
                        format!("{mod_id}.{param}")
                    } else {
                        String::new()
                    },
                    "severity": "error",
                    "message": msg
                }));
            }
        }
        if let Ok(parsed) = configuration::Configuration::parse(self.configuration.clone()) {
            let proj = crate::Project::from_configuration(parsed);
            for issue in config_validation::validate(&proj) {
                let sev = match issue.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                };
                let page = match format!("{:?}", issue.section).as_str() {
                    "Overview" => "overview",
                    "Target" | "Power" => "board",
                    "Motor" | "Feedback" => "actuator",
                    "Control" => "app-control",
                    "Fault" => "app-fault",
                    "Communication" => "app-communication",
                    "Build" | "Debug" => "build",
                    _ => "overview",
                };
                if sev == "error" {
                    total_errors += 1;
                    *page_counts.entry(page.to_owned()).or_insert(0) += 1;
                    if first_error_msg.is_empty() {
                        first_error_msg = issue.message.clone();
                        first_error_page = page.to_owned();
                    }
                } else {
                    total_warnings += 1;
                    if first_warn_msg.is_empty() {
                        first_warn_msg = issue.message.clone();
                        first_warn_page = page.to_owned();
                    }
                }
                issues.push(json!({
                    "page": page,
                    "moduleId": "",
                    "field": issue.field,
                    "severity": sev,
                    "message": issue.message
                }));
            }
        }

        json!({
            "totalErrors": total_errors,
            "totalWarnings": total_warnings,
            "firstErrorMessage": first_error_msg,
            "firstErrorPage": first_error_page,
            "firstWarningMessage": first_warn_msg,
            "firstWarningPage": first_warn_page,
            "pageCounts": page_counts,
            "issues": issues
        })
    }

    pub fn build_project_state(&self) -> Value {
        let name = self.configuration["name"].as_str().unwrap_or("未命名工程");
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let view = crate::build_view(&self.configuration);
        let mut compact_v3 = crate::project_v3::compact_to_v3(&self.configuration);
        let board_title = compact_v3["board"]["boardModel"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| compact_v3["board"]["name"].as_str())
            .unwrap_or(mcu);
        compact_v3["board"]["displayLabel"] = json!(format!("{board_title} ({mcu})"));

        let matched_toolchains: Vec<Value> = self
            .toolchains_cache
            .iter()
            .filter(|tc| toolchains::matches_target(tc, &view))
            .map(|tc| {
                let id = tc["id"].as_str().unwrap_or("");
                let ver = tc["version"].as_str().unwrap_or("");
                let compiler_bin = tc["compiler"]
                    .as_str()
                    .and_then(|p| Path::new(p).file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                let fallback_lbl = if !compiler_bin.is_empty() {
                    compiler_bin.trim_end_matches(".exe").to_owned()
                } else {
                    id.to_owned()
                };
                let raw_label = tc["displayName"]
                    .as_str()
                    .or_else(|| tc["name"].as_str())
                    .filter(|s| !s.is_empty() && !s.starts_with("toolchain-"))
                    .map(str::to_owned)
                    .unwrap_or(fallback_lbl);
                let label = if !ver.is_empty() {
                    raw_label
                        .trim_end_matches(&format!("({ver})"))
                        .trim_end_matches(&format!(" ({ver})"))
                        .trim()
                        .to_owned()
                } else {
                    raw_label
                };
                json!({
                    "id": id,
                    "value": id,
                    "label": label,
                    "version": ver,
                    "note": ver,
                    "path": tc["compiler"].as_str().unwrap_or("")
                })
            })
            .collect();

        let effective_tc = self.configuration["build"]["toolchainId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| matched_toolchains.first().and_then(|t| t["id"].as_str()))
            .unwrap_or("");
        let effective_opt = self.configuration["build"]["optimization"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("O2");

        let platform_id = platforms::for_project(&view)
            .map(|p| p.id.as_str())
            .unwrap_or("hpm5e");
        let sdk_path = paths::configured_sdk(platform_id)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let sdk_display = if sdk_path.is_empty() {
            "自动探测默认 SDK".to_owned()
        } else {
            sdk_path.clone()
        };
        let codebase_path = paths::resolve_codebase(&self.root).display().to_string();

        let core_fields = localize_core_fields(&mcu_def);
        let sector_range_mode = mcu_def["memory"]["flashRules"]["firmwareSelection"].as_str()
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
        let (selected_fault_kinds, fault_rows, fault_threshold_cards) =
            build_fault_views(&self.configuration);
        let observer_selections = {
            let mut sels = Vec::new();
            if crate::sensorless::selection(&self.configuration) != "none" {
                sels.push(json!("sensorless"));
            }
            if self.configuration["instances"]["algo-observer"]["parameters"]["children"]
                .as_array()
                .is_some_and(|arr| {
                    arr.iter().any(|c| {
                        c["type"].as_str() == Some("torque_dob")
                            && c["compiled"].as_bool() != Some(false)
                    })
                })
            {
                sels.push(json!("torque_dob"));
            }
            Value::Array(sels)
        };
        let sensorless_fields = build_sensorless_fields(&self.configuration);

        let dep = deployment::inspect(&self.configuration);
        let boot_mode = dep.boot.as_str();
        let boot_options = if dep.has_external_core() {
            vec![
                json!({"value": "external", "label": deployment::BootMode::External.label()}),
                json!({"value": "none", "label": deployment::BootMode::None.label()}),
            ]
        } else {
            vec![
                json!({"value": "none", "label": deployment::BootMode::None.label()}),
                json!({"value": "managed", "label": deployment::BootMode::Managed.label()}),
                json!({"value": "external", "label": deployment::BootMode::External.label()}),
            ]
        };
        let boot_summary = match dep.boot {
            deployment::BootMode::None => deployment::primary_entry_address(&self.configuration)
                .map(|addr| format!("复位直启: 主核直接链接至 0x{addr:08X}，无需烧录额外引导程序"))
                .unwrap_or_else(|| "复位直启: 无需烧录额外引导程序".into()),
            deployment::BootMode::Managed => {
                "ABD 生成: 自动分配引导扇区与双备份升级区，支持在线升级".into()
            }
            deployment::BootMode::External => {
                "外部保留: 已自动保护外部引导扇区，仅编译并增量烧录托管应用分区".into()
            }
        };

        let codebase_ready = Path::new(&codebase_path).join("library.json").is_file();
        let sdk_ready =
            !sdk_path.is_empty() || Path::new(&codebase_path).is_dir() || !platform_id.is_empty();
        let tc_ready = !matched_toolchains.is_empty();
        let tc_detail = matched_toolchains
            .first()
            .and_then(|t| t["label"].as_str())
            .unwrap_or("未检测到匹配编译器");
        let out_dir = out_dir_path
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_owned();
        let env_checks = vec![
            json!({"name": "源码库", "status": if codebase_ready { "就绪" } else { "缺少" }, "ready": codebase_ready, "detail": codebase_path}),
            json!({"name": "平台 SDK", "status": if sdk_ready { "就绪" } else { "缺少" }, "ready": sdk_ready, "detail": sdk_display}),
            json!({"name": "编译器", "status": if self.toolchains_pending { "扫描中" } else if tc_ready { "就绪" } else { "缺少" }, "ready": tc_ready, "detail": if self.toolchains_pending { "正在扫描本机编译器" } else { tc_detail }}),
            json!({"name": "构建系统", "status": "就绪", "ready": true, "detail": "内置固件构建器"}),
            json!({"name": "输出目录", "status": "就绪", "ready": true, "detail": out_dir}),
        ];

        let pwm_hz = self.configuration["instances"]["hw-peripherals"]["parameters"]["pwmHz"]
            .as_f64()
            .unwrap_or(20_000.0);
        let cur_div =
            self.configuration["instances"]["hw-peripherals"]["parameters"]["currentLoopDivider"]
                .as_f64()
                .unwrap_or(1.0)
                .max(1.0);
        let current_hz = pwm_hz / cur_div;
        let ctrl_base_hz = crate::schedule::background_frequency_hz(&self.configuration, "control")
            .unwrap_or(4000.0);
        let spd_div = self.configuration["instances"]["app-control"]["parameters"]["speedDivider"]
            .as_f64()
            .unwrap_or(1.0)
            .max(1.0);
        let pos_div =
            self.configuration["instances"]["app-control"]["parameters"]["positionDivider"]
                .as_f64()
                .unwrap_or(1.0)
                .max(1.0);
        let pd_div = self.configuration["instances"]["app-control"]["parameters"]["pdDivider"]
            .as_f64()
            .unwrap_or(1.0)
            .max(1.0);
        let tq_div = self.configuration["instances"]["app-control"]["parameters"]["torqueDivider"]
            .as_f64()
            .unwrap_or(1.0)
            .max(1.0);
        let speed_hz = ctrl_base_hz / spd_div;
        let loop_rates = json!({
            "currentHz": current_hz,
            "controlBaseHz": ctrl_base_hz,
            "speedHz": speed_hz,
            "positionHz": speed_hz / pos_div,
            "pdHz": ctrl_base_hz / pd_div,
            "torqueHz": ctrl_base_hz / tq_div
        });

        let compiled_children = {
            let mut map = serde_json::Map::new();
            for mid in ["algo-filter", "algo-compensator", "algo-observer"] {
                let types: Vec<Value> =
                    self.configuration["instances"][mid]["parameters"]["children"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|c| c["compiled"].as_bool() != Some(false))
                        .filter_map(|c| c["type"].as_str())
                        .filter(|ty| {
                            !(mid == "algo-compensator"
                                && matches!(*ty, "angle_delay" | "current_calibration"))
                        })
                        .map(|s| json!(s))
                        .collect();
                map.insert(mid.to_owned(), Value::Array(types));
            }
            Value::Object(map)
        };
        let current_loop_extras = {
            let child =
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                    .as_array()
                    .and_then(|arr| {
                        arr.iter()
                            .find(|c| c["type"].as_str() == Some("angle_delay"))
                    });
            let enabled = child.is_some_and(|c| {
                c["compiled"].as_bool() != Some(false) && c["enabled"].as_bool() == Some(true)
            });
            let cycles = child
                .and_then(|c| c["parameters"]["delayCycles"].as_f64())
                .unwrap_or(1.5);
            json!({
                "angleDelayEnabled": enabled,
                "angleDelayCycles": cycles
            })
        };
        let current_sampling_extras = {
            let child =
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                    .as_array()
                    .and_then(|arr| {
                        arr.iter()
                            .find(|c| c["type"].as_str() == Some("current_calibration"))
                    });
            let capture = child.is_some_and(|c| {
                c["compiled"].as_bool() != Some(false)
                    && c["enabled"].as_bool() == Some(true)
                    && c["parameters"]["captureOnEnable"].as_bool() == Some(true)
            });
            let dur_ms = self.configuration["instances"]["hw-peripherals"]["parameters"]
                ["adcOffsetDurationMs"]
                .as_f64()
                .unwrap_or(51.2);
            let pwm_en = child
                .and_then(|c| c["parameters"]["pwmEnabled"].as_bool())
                .unwrap_or(false);
            let pwm_duty = child
                .and_then(|c| c["parameters"]["pwmDutyPercent"].as_f64())
                .unwrap_or(50.0);
            json!({
                "captureOnEnable": capture,
                "offsetDurationMs": dur_ms,
                "pwmEnabled": pwm_en,
                "pwmDutyPercent": pwm_duty
            })
        };
        let available_options = build_available_feature_options(&self.configuration);
        let calibration_features = {
            let procs: Vec<&str> = self.configuration["instances"]["app-calibration"]["parameters"]
                ["procedures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut feats = Vec::new();
            if procs.contains(&"motor_encoder_nonlinear")
                || procs.contains(&"output_encoder_nonlinear")
                || procs.contains(&"nonlinear")
            {
                feats.push(json!("nonlinear"));
            }
            if procs.contains(&"electrical_zero") {
                feats.push(json!("electrical_zero"));
            }
            if procs.contains(&"friction") {
                feats.push(json!("friction"));
            }
            if procs.contains(&"torque_ripple") {
                feats.push(json!("torque_ripple"));
            }
            Value::Array(feats)
        };
        let actuator_sensors = {
            let hw_drv = &self.configuration["instances"]["hw-drivers"]["parameters"];
            let mut sens = Vec::new();
            if hw_drv["encoderCapability"].as_str() == Some("present") {
                sens.push(json!("encoder"));
            }
            if hw_drv["torqueCapability"].as_str() == Some("present") {
                sens.push(json!("torque"));
            }
            Value::Array(sens)
        };

        let driver_devices = build_driver_device_state(&self.configuration);
        let board_ntc_model =
            self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                .as_array()
                .and_then(|arr| {
                    arr.iter().find(|r| {
                        r["id"].as_str() == Some("inverter-temperature")
                            || (r["preset"].as_str() == Some("temperature")
                                && matches!(r["name"].as_str(), Some("驱动板温度" | "逆变器温度")))
                    })
                })
                .and_then(|r| r["settings"]["ntcModel"].as_str())
                .unwrap_or("NCP15XV103J03RC")
                .to_owned();
        let communication_selection = communication::selection(&self.configuration);
        let canfd_config = {
            let dp = &self.configuration["design"]["protocol"];
            json!({
                "nodeId": dp["nodeId"].as_u64().filter(|n| (1..=31).contains(n)).unwrap_or(1),
                "nominalBitrate": dp["bitrate"].as_u64().filter(|b| matches!(*b, 500_000 | 1_000_000)).unwrap_or(1_000_000),
                "dataBitrate": dp["dataBitrate"].as_u64().filter(|b| matches!(*b, 1_000_000 | 2_000_000 | 4_000_000 | 5_000_000)).unwrap_or(4_000_000)
            })
        };

        json!({
            "tool": "rtcode",
            "revision": self.revision,
            "projectName": name,
            "projectPath": self.project_path.as_ref().map(|p| p.display().to_string().trim_start_matches(r"\\?\").to_owned()),
            "outputDir": out_dir,
            "dirty": self.is_dirty(),
            "lastBuildStatus": self.last_build_status,
            "activeDriverIndex": self.active_equipment_index("drivers"),
            "activeActuatorIndex": self.active_equipment_index("actuators"),
            "encoderSummaryBits": enc_summary,
            "sensorSummary": sensor_summary,
            "compiledChildren": compiled_children,
            "observerSelections": observer_selections,
            "sensorlessFields": sensorless_fields,
            "communicationSelection": communication_selection,
            "canfdConfig": canfd_config,
            "currentLoopExtras": current_loop_extras,
            "currentSamplingExtras": current_sampling_extras,
            "availableOptions": available_options,
            "optionalScheduleTasks": optional_schedule_tasks,
            "scheduleTaskFields": schedule_task_fields,
            "selectedFaultKinds": selected_fault_kinds,
            "faultThresholdCards": fault_threshold_cards,
            "calibrationFeatures": calibration_features,
            "actuatorSensors": actuator_sensors,
            "boardNtcModel": board_ntc_model,
            "driverDevices": driver_devices,
            "peripheralRows": peripheral_rows,
            "clockFields": clock_fields,
            "flashPlan": flash_plan,
            "scheduleRows": schedule_rows,
            "faultRows": fault_rows,
            "loopRates": loop_rates,
            "effectiveToolchainId": effective_tc,
            "effectiveOptimization": effective_opt,
            "v3": compact_v3,
            "configuration": self.configuration,
            "sdoPreview": rtlink_profile::runtime_preview(&view),
            "mcuDefinition": {
                "mcu": mcu,
                "vendor": mcu_def["vendor"],
                "architecture": mcu_def["architecture"],
                "cores": mcu_def["cores"],
                "coreFields": core_fields,
                "sectorRangeMode": sector_range_mode,
                "flashSectors": flash_sectors
            },
            "validation": self.collect_validation_data(),
            "moduleCatalog": self.build_localized_module_catalog(),
            "presets": {
                "workspaceProjects": self.discover_workspace_projects(),
                "boards": build_board_preset_list(),
                "actuators": build_actuator_preset_list(),
                "mcus": available_mcu_options()
            },
            "buildEnv": {
                "toolchainsPending": self.toolchains_pending,
                "toolchains": matched_toolchains,
                "toolchainOptions": matched_toolchains,
                "codebasePath": codebase_path,
                "platformId": platform_id,
                "sdkPath": sdk_path,
                "sdkDisplayPath": sdk_display,
                "envChecks": env_checks,
                "bootMode": boot_mode,
                "bootModeOptions": boot_options,
                "bootSummary": boot_summary
            }
        })
    }
}
