use crate::{
    config_validation::{self, Severity},
    configuration, deployment, firmware_policy, model_validation, module_layout, paths, platforms,
    rtlink_profile, toolchains,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct ServeState {
    pub root: PathBuf,
    pub project_path: Option<PathBuf>,
    pub wrapped: bool,
    pub raw_outer: Option<Value>,
    pub configuration: Value,
    pub saved_fingerprint: String,
    pub toolchains_cache: Vec<Value>,
    pub last_build_status: Option<String>,
    pub last_profile_path: Option<PathBuf>,
    pub revision: u64,
}

impl ServeState {
    pub fn new(root: PathBuf, initial_project: Option<&Path>) -> Result<Self, String> {
        let mut state = Self {
            root: root.clone(),
            project_path: None,
            wrapped: false,
            raw_outer: None,
            configuration: crate::Project::reference_new().configuration_document(),
            saved_fingerprint: String::new(),
            toolchains_cache: toolchains::cached(&root)
                .or_else(|| toolchains::discover(&root).ok())
                .unwrap_or_default(),
            last_build_status: None,
            last_profile_path: None,
            revision: 1,
        };
        if let Some(path) = initial_project {
            state.open_project(path)?;
        } else {
            let default_proj = paths::resolve_project_file(&root.join("projects/YITA_100P"));
            if default_proj.is_file() {
                let _ = state.open_project(&default_proj);
            } else {
                state.normalize_current();
                state.saved_fingerprint = state.current_fingerprint();
            }
        }
        Ok(state)
    }

    fn normalize_current(&mut self) {
        configuration::migrate_module_ids(&mut self.configuration);
        firmware_policy::initialize(&mut self.configuration);
        crate::speed_feedback::migrate(&mut self.configuration);
    }

    pub fn current_fingerprint(&self) -> String {
        let bytes = serde_json::to_vec(&self.configuration).unwrap_or_default();
        crate::compiler::sha256(&bytes)
    }

    pub fn is_dirty(&self) -> bool {
        self.current_fingerprint() != self.saved_fingerprint
    }

    pub fn open_project(&mut self, path: &Path) -> Result<(), String> {
        let resolved = paths::resolve_project_file(path);
        let bytes = std::fs::read(&resolved).map_err(|e| format!("读取工程失败: {e}"))?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析工程 JSON 失败: {e}"))?;
        let wrapped = parsed.get("configuration").is_some_and(Value::is_object);
        let cfg = if wrapped {
            parsed["configuration"].clone()
        } else {
            parsed.clone()
        };
        self.project_path = Some(resolved);
        self.wrapped = wrapped;
        self.raw_outer = wrapped.then_some(parsed);
        self.configuration = cfg;
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;
        self.sync_local_daemons();
        Ok(())
    }

    pub fn new_project(&mut self) {
        self.project_path = None;
        self.wrapped = false;
        self.raw_outer = None;
        self.configuration = crate::Project::reference_new().configuration_document();
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;
        self.sync_local_daemons();
    }

    fn sync_local_daemons(&self) {
        let view = crate::build_view(&self.configuration);
        let safe_name =
            crate::rtscope_profile::safe_stem_name(view["name"].as_str().unwrap_or("project"));
        if let Some(proj_path) = &self.project_path
            && let Some(dir) = proj_path.parent()
        {
            let link_file = dir.join(format!("{safe_name}.rtlink.json"));
            let scope_file = dir.join(format!("{safe_name}.rtscope.json"));
            let inline_link = (!link_file.is_file())
                .then(|| rtlink_profile::build_rtlink_profile(&view, None));
            let inline_scope = (!scope_file.is_file())
                .then(|| crate::rtscope_profile::build_rtscope_profile(&view));
            rtlink_profile::notify_local_daemons(
                link_file.is_file().then_some(link_file.as_path()),
                inline_link.as_ref(),
                scope_file.is_file().then_some(scope_file.as_path()),
                inline_scope.as_ref(),
            );
        } else {
            let inline_link = rtlink_profile::build_rtlink_profile(&view, None);
            let inline_scope = crate::rtscope_profile::build_rtscope_profile(&view);
            rtlink_profile::notify_local_daemons(
                None,
                Some(&inline_link),
                None,
                Some(&inline_scope),
            );
        }
    }

    pub fn save_project(&mut self, path_override: Option<&Path>) -> Result<PathBuf, String> {
        let target =
            match path_override.map(Path::to_path_buf).or_else(|| self.project_path.clone()) {
                Some(p) => p,
                None => {
                    let name = self.configuration["name"].as_str().unwrap_or("NewProject");
                    let dir = self.root.join("projects").join(name);
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    dir.join(format!("{name}.rtcode.json"))
                }
            };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let compact_v3 = crate::project_v3::compact_to_v3(&self.configuration);
        let payload = if self.wrapped {
            let mut outer = self.raw_outer.clone().unwrap_or_else(|| json!({}));
            outer["configuration"] = compact_v3;
            outer
        } else {
            compact_v3
        };
        let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
        std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        self.project_path = Some(target.clone());
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;

        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, Some(&target));
        let view = crate::build_view(&self.configuration);
        if let Ok((link_path, _)) =
            rtlink_profile::write_companion_profiles_and_notify(&out_dir, &view, None)
        {
            self.last_profile_path = Some(link_path);
        }
        Ok(target)
    }

    fn collect_validation_data(&self) -> Value {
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
                let msg = err["message"].as_str().unwrap_or("参数校验未通过").to_owned();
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
                let fallback_lbl = if !compiler_bin.is_empty() && !ver.is_empty() {
                    format!("{compiler_bin} ({ver})")
                } else if !compiler_bin.is_empty() {
                    compiler_bin.to_owned()
                } else {
                    id.to_owned()
                };
                let label = tc["displayName"]
                    .as_str()
                    .or_else(|| tc["name"].as_str())
                    .filter(|s| !s.is_empty() && !s.starts_with("toolchain-"))
                    .map(str::to_owned)
                    .unwrap_or(fallback_lbl);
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
        let sector_range_mode =
            mcu_def["memory"]["flashRules"]["firmwareSelection"].as_str() == Some("sector_range");
        let flash_sectors = build_flash_sector_options(&mcu_def);

        let m_bits = compact_v3["actuator"]["sensors"]["motorEncoder"]["encoderBits"]
            .as_u64()
            .unwrap_or(17);
        let o_present = compact_v3["actuator"]["sensors"]["outputEncoder"]["outputEncoderCapability"]
            .as_str()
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

        let peripheral_rows = build_peripheral_rows(&compact_v3["board"]);
        let clock_fields = build_clock_field_list(&self.configuration, &core_fields);
        let flash_plan = build_flash_plan_view(
            &compact_v3,
            &self.configuration,
            sector_range_mode,
            &flash_sectors,
        );
        let schedule_rows = build_schedule_rows(&compact_v3);
        let fault_rows = build_fault_rows(&compact_v3);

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
        let sdk_ready = !sdk_path.is_empty()
            || Path::new(&codebase_path).is_dir()
            || !platform_id.is_empty();
        let tc_ready = !matched_toolchains.is_empty();
        let tc_detail = matched_toolchains
            .first()
            .and_then(|t| t["label"].as_str())
            .unwrap_or("未检测到匹配编译器");
        let out_dir = paths::project_output(name, self.project_path.as_deref())
            .display()
            .to_string();
        let env_checks = vec![
            json!({"name": "源码库", "status": if codebase_ready { "就绪" } else { "缺少" }, "ready": codebase_ready, "detail": codebase_path}),
            json!({"name": "平台 SDK", "status": if sdk_ready { "就绪" } else { "缺少" }, "ready": sdk_ready, "detail": sdk_display}),
            json!({"name": "编译器", "status": if tc_ready { "就绪" } else { "缺少" }, "ready": tc_ready, "detail": tc_detail}),
            json!({"name": "构建系统", "status": "就绪", "ready": true, "detail": "内置固件构建器"}),
            json!({"name": "输出目录", "status": "就绪", "ready": true, "detail": out_dir}),
        ];

        let pwm_hz = self.configuration["instances"]["hw-peripherals"]["parameters"]["pwmHz"]
            .as_f64()
            .unwrap_or(20_000.0);
        let cur_div = self.configuration["instances"]["hw-peripherals"]["parameters"]
            ["currentLoopDivider"]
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
        let pos_div = self.configuration["instances"]["app-control"]["parameters"]
            ["positionDivider"]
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
                let types: Vec<Value> = self.configuration["instances"][mid]["parameters"]
                    ["children"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| c["compiled"].as_bool() != Some(false))
                    .filter_map(|c| c["type"].as_str().map(|s| json!(s)))
                    .collect();
                map.insert(mid.to_owned(), Value::Array(types));
            }
            Value::Object(map)
        };
        let calibration_features = {
            let procs: Vec<&str> = self.configuration["instances"]["app-calibration"]
                ["parameters"]["procedures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut feats = Vec::new();
            if procs.contains(&"electrical_zero") {
                feats.push(json!("electrical_zero"));
            }
            if procs.contains(&"motor_encoder_nonlinear")
                || procs.contains(&"output_encoder_nonlinear")
                || procs.contains(&"nonlinear")
            {
                feats.push(json!("nonlinear"));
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

        json!({
            "tool": "rtcode",
            "revision": self.revision,
            "projectName": name,
            "projectPath": self.project_path.as_ref().map(|p| p.display().to_string()),
            "outputDir": out_dir,
            "dirty": self.is_dirty(),
            "lastBuildStatus": self.last_build_status,
            "activeDriverIndex": self.active_equipment_index("drivers"),
            "activeActuatorIndex": self.active_equipment_index("actuators"),
            "encoderSummaryBits": enc_summary,
            "sensorSummary": sensor_summary,
            "compiledChildren": compiled_children,
            "calibrationFeatures": calibration_features,
            "actuatorSensors": actuator_sensors,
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

    fn build_localized_module_catalog(&self) -> Vec<Value> {
        let catalog = configuration::catalog();
        let mut modules: Vec<&Value> = catalog["modules"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        modules.sort_by_key(|m| m["order"].as_i64().unwrap_or(99));

        let mut out = Vec::new();
        for module in modules {
            let mod_id = module["id"].as_str().unwrap_or("");
            if mod_id.is_empty() {
                continue;
            }
            let title = module_layout::page_for_module(mod_id)
                .map(|p| p.title().to_owned())
                .unwrap_or_else(|| configuration::label(&module["title"]).to_owned());
            let purpose = module_layout::page_for_module(mod_id)
                .map(|p| p.purpose)
                .unwrap_or_else(|| module["summary"].as_str().unwrap_or(""));
            let required = module["required"].as_bool().unwrap_or(false);
            let enabled = self.configuration["instances"][mod_id]["enabled"]
                .as_bool()
                .unwrap_or(required);
            let inst_params = &self.configuration["instances"][mod_id]["parameters"];
            let mut preview_params = inst_params.clone();
            if mod_id == "hw-drivers"
                && let Some(obj) = preview_params.as_object_mut()
            {
                for cap in ["encoderCapability", "torqueCapability", "gateDriverCapability"] {
                    obj.insert(cap.to_owned(), json!("present"));
                }
            } else if mod_id == "app-calibration"
                && let Some(obj) = preview_params.as_object_mut()
            {
                obj.insert(
                    "procedures".to_owned(),
                    json!([
                        "electrical_zero",
                        "motor_encoder_nonlinear",
                        "output_encoder_nonlinear",
                        "friction",
                        "torque_ripple"
                    ]),
                );
            }
            let vis_ctx = if matches!(mod_id, "hw-drivers" | "app-calibration") {
                &preview_params
            } else {
                inst_params
            };

            let mut visible_params = Vec::new();
            if let Some(params) = module["params"].as_array() {
                for param in params {
                    let key = param["key"].as_str().unwrap_or("");
                    if key.is_empty() {
                        continue;
                    }
                    let force_show =
                        mod_id == "app-communication" && matches!(key, "bus" | "protocol");
                    if !force_show && !configuration::field_visible(param, vis_ctx) {
                        continue;
                    }
                    let p_ty = param["type"].as_str().unwrap_or("number");
                    if matches!(p_ty, "command-list" | "custom-driver-list" | "core-config") {
                        continue;
                    }
                    // Unified dual-encoder UX: shared bus/protocol parameters are configured once
                    // and mirrored automatically to `outputEncoder*`, leaving only ring-specific fields.
                    if mod_id == "hw-drivers" && is_mirrored_dual_encoder_output_key(key) {
                        continue;
                    }
                    if mod_id == "hw-drivers"
                        && key == "motorEncoderHallMode"
                        && inst_params["motorEncoderType"].as_str() != Some("hall")
                    {
                        continue;
                    }
                    visible_params.push(localize_param_schema(mod_id, key, param, inst_params));
                }
            }

            // Collect localized child blocks (for algo-filter, algo-compensator, algo-observer, algo-current, etc.)
            let mut child_items = Vec::new();
            if let Some(children) = inst_params["children"].as_array() {
                for (c_idx, child) in children.iter().enumerate() {
                    if child["compiled"].as_bool() == Some(false) {
                        continue;
                    }
                    let kind = child["type"].as_str().unwrap_or("");
                    let c_def = configuration::child_definition(mod_id, kind);
                    let c_title = child["name"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| configuration::label(&c_def["title"]).to_owned());
                    let mut c_fields = Vec::new();
                    if let Some(f_arr) = c_def["fields"].as_array() {
                        for f in f_arr {
                            if f["hidden"] == true {
                                continue;
                            }
                            let f_key = f["key"].as_str().unwrap_or("");
                            if f_key.is_empty() {
                                continue;
                            }
                            c_fields.push(localize_child_field(
                                mod_id,
                                c_idx,
                                f_key,
                                f,
                                &child["parameters"],
                            ));
                        }
                    }
                    child_items.push(json!({
                        "index": c_idx,
                        "id": child["id"].as_str().unwrap_or(kind),
                        "type": kind,
                        "title": c_title,
                        "compiled": child["compiled"].as_bool().unwrap_or(true),
                        "enabled": child["enabled"].as_bool().unwrap_or(true),
                        "fields": c_fields
                    }));
                }
            }

            out.push(json!({
                "id": mod_id,
                "layer": module["layer"].as_str().unwrap_or(""),
                "title": title,
                "purpose": purpose,
                "required": required,
                "enabled": enabled,
                "params": visible_params,
                "children": child_items
            }));
        }
        out
    }

    pub fn apply_mutation(&mut self, params: &Value) -> Result<Value, String> {
        let op = params["op"].as_str().unwrap_or("");
        match op {
            "set_pointer" => {
                let ptr = params["pointer"]
                    .as_str()
                    .ok_or_else(|| "缺少 pointer".to_owned())?;
                let val = params.get("value").cloned().unwrap_or(Value::Null);
                set_json_pointer(&mut self.configuration, ptr, val.clone());
                if let Some(mirror_key) = dual_encoder_mirror_target(ptr) {
                    let mirror_ptr = format!("/instances/hw-drivers/parameters/{mirror_key}");
                    set_json_pointer(&mut self.configuration, &mirror_ptr, val);
                }
                self.normalize_current();
            }
            "set_mcu" => {
                if let Some(mcu) = params["mcu"].as_str() {
                    let def = configuration::mcu_definition(mcu);
                    self.configuration["target"]["mcu"] = json!(mcu);
                    if let Some(vendor) = def["vendor"].as_str() {
                        self.configuration["target"]["vendor"] = json!(vendor);
                    }
                    if def["memory"]["layout"].is_object() {
                        self.configuration["memory"]["layout"] = def["memory"]["layout"].clone();
                    }
                    let drv_idx = self.active_equipment_index("drivers");
                    if let Some(drv) = self.configuration["catalog"]["drivers"]
                        .as_array_mut()
                        .and_then(|a| a.get_mut(drv_idx))
                    {
                        drv["mcu"] = json!(mcu);
                        if let Some(vendor) = def["vendor"].as_str() {
                            drv["vendor"] = json!(vendor);
                        }
                    }
                    self.normalize_current();
                }
            }
            "apply_board_preset" => {
                if let Some(target_id) = params["presetId"].as_str() {
                    let presets = configuration::load_presets("boards");
                    if let Some(found) = presets
                        .into_iter()
                        .find(|b| b["id"].as_str() == Some(target_id))
                    {
                        let mut drv = found["driver"].clone();
                        drv["id"] = json!(target_id);
                        drv["name"] = found["name"].clone();
                        if let Some(mcu) = drv["mcu"].as_str().map(str::to_owned) {
                            self.configuration["target"]["mcu"] = json!(mcu);
                        }
                        let idx = self.active_equipment_index("drivers");
                        if let Some(arr) = self.configuration["catalog"]["drivers"].as_array_mut() {
                            if idx < arr.len() {
                                arr[idx] = drv;
                            } else {
                                arr.push(drv);
                            }
                        }
                        self.configuration["assembly"]["driverId"] = json!(target_id);
                        self.normalize_current();
                    }
                }
            }
            "apply_actuator_preset" => {
                if let Some(target_id) = params["presetId"].as_str() {
                    let presets = configuration::load_presets("actuators");
                    if let Some(found) = presets.into_iter().find(|p| {
                        let a = if p["asset"].is_object() { &p["asset"] } else { p };
                        a["id"].as_str() == Some(target_id)
                    }) {
                        let asset = if found["asset"].is_object() {
                            found["asset"].clone()
                        } else {
                            found
                        };
                        let idx = self.active_equipment_index("actuators");
                        if let Some(arr) =
                            self.configuration["catalog"]["actuators"].as_array_mut()
                        {
                            if idx < arr.len() {
                                arr[idx] = asset;
                            } else {
                                arr.push(asset);
                            }
                        }
                        self.configuration["assembly"]["actuatorId"] = json!(target_id);
                        self.normalize_current();
                    }
                }
            }
            "open_workspace_project" => {
                if let Some(stem) = params["stem"].as_str() {
                    let candidate =
                        paths::resolve_project_file(&self.root.join("projects").join(stem));
                    if candidate.is_file() {
                        self.open_project(&candidate)?;
                    }
                }
            }
            "toggle_module" => {
                if let Some(mod_id) = params["moduleId"].as_str() {
                    let next = params["enabled"].as_bool().unwrap_or_else(|| {
                        !self.configuration["instances"][mod_id]["enabled"]
                            .as_bool()
                            .unwrap_or(false)
                    });
                    self.configuration["instances"][mod_id]["enabled"] = json!(next);
                    if next && mod_id == "app-communication" {
                        let cur_bus = self.configuration["instances"]["app-communication"]
                            ["parameters"]["bus"]
                            .as_str()
                            .unwrap_or("");
                        if cur_bus.is_empty() || cur_bus == "unselected" {
                            self.configuration["instances"]["app-communication"]["parameters"]
                                ["bus"] = json!("canfd");
                        }
                        self.normalize_current();
                    }
                }
            }
            "toggle_child" => {
                if let (Some(mod_id), Some(idx)) =
                    (params["moduleId"].as_str(), params["index"].as_u64())
                    && let Some(child) = self.configuration["instances"][mod_id]["parameters"]
                        ["children"]
                        .as_array_mut()
                        .and_then(|a| a.get_mut(idx as usize))
                {
                    let next = params["enabled"]
                        .as_bool()
                        .unwrap_or_else(|| !child["enabled"].as_bool().unwrap_or(true));
                    child["enabled"] = json!(next);
                }
            }
            "set_compiled_children" => {
                if let (Some(mod_id), Some(req_arr)) =
                    (params["moduleId"].as_str(), params["types"].as_array())
                {
                    let wanted: Vec<String> = req_arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let existing = self.configuration["instances"][mod_id]["parameters"]["children"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    let mut next_children = Vec::new();
                    // Keep already-existing children in stable order, updating `compiled`
                    for mut ch in existing {
                        let kind = ch["type"].as_str().unwrap_or("").to_owned();
                        if wanted.contains(&kind) {
                            let was_compiled = ch["compiled"].as_bool() != Some(false);
                            ch["compiled"] = json!(true);
                            if !was_compiled {
                                ch["enabled"] = json!(true);
                            }
                            next_children.push(ch);
                        }
                    }
                    // Instantiate newly requested child types from schema template
                    for kind in &wanted {
                        if !next_children
                            .iter()
                            .any(|c| c["type"].as_str() == Some(kind.as_str()))
                        {
                            let def = configuration::child_definition(mod_id, kind);
                            let mut tpl = if def["template"].is_object() {
                                def["template"].clone()
                            } else {
                                json!({
                                    "id": kind,
                                    "type": kind,
                                    "name": configuration::label(&def["title"]),
                                    "routing": {},
                                    "parameters": {}
                                })
                            };
                            tpl["compiled"] = json!(true);
                            tpl["enabled"] = json!(true);
                            next_children.push(tpl);
                        }
                    }
                    self.configuration["instances"][mod_id]["parameters"]["children"] =
                        Value::Array(next_children);
                    self.configuration["instances"][mod_id]["enabled"] =
                        json!(!wanted.is_empty());
                    self.normalize_current();
                }
            }
            "set_calibration_features" => {
                if let Some(arr) = params["features"].as_array() {
                    let mut procs = Vec::new();
                    for item in arr.iter().filter_map(Value::as_str) {
                        match item {
                            "nonlinear" => {
                                procs.push(json!("motor_encoder_nonlinear"));
                                if self.configuration["instances"]["hw-drivers"]["parameters"]
                                    ["outputEncoderCapability"]
                                    .as_str()
                                    == Some("present")
                                {
                                    procs.push(json!("output_encoder_nonlinear"));
                                }
                            }
                            other => procs.push(json!(other)),
                        }
                    }
                    let has_any = !procs.is_empty();
                    self.configuration["instances"]["app-calibration"]["parameters"]["procedures"] =
                        Value::Array(procs.clone());
                    self.configuration["instances"]["app-calibration"]["parameters"]
                        ["enabledProcedures"] = Value::Array(procs);
                    self.configuration["instances"]["app-calibration"]["enabled"] = json!(has_any);
                    self.normalize_current();
                }
            }
            "set_actuator_sensors" => {
                if let Some(arr) = params["sensors"].as_array() {
                    let has_enc = arr.iter().any(|v| v.as_str() == Some("encoder"));
                    let has_tq = arr.iter().any(|v| v.as_str() == Some("torque"));
                    let enc_val = if has_enc { "present" } else { "absent" };
                    let tq_val = if has_tq { "present" } else { "absent" };
                    self.configuration["instances"]["hw-drivers"]["parameters"]
                        ["encoderCapability"] = json!(enc_val);
                    self.configuration["instances"]["hw-drivers"]["parameters"]
                        ["outputEncoderCapability"] = json!(enc_val);
                    self.configuration["instances"]["hw-drivers"]["parameters"]
                        ["torqueCapability"] = json!(tq_val);
                    if has_tq
                        && self.configuration["instances"]["hw-drivers"]["parameters"]
                            ["torqueSensorModel"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .is_empty()
                    {
                        apply_adapted_device_preset(&mut self.configuration, "torque", "kw");
                    }
                    if has_enc {
                        ensure_compatible_sensor_interface(&mut self.configuration, "encoder");
                    }
                    if has_tq {
                        ensure_compatible_sensor_interface(&mut self.configuration, "torque");
                    }
                    self.normalize_current();
                }
            }
            "apply_driver_device" => {
                if let (Some(role), Some(dev_id)) =
                    (params["role"].as_str(), params["deviceId"].as_str())
                {
                    apply_adapted_device_preset(&mut self.configuration, role, dev_id);
                    ensure_compatible_sensor_interface(&mut self.configuration, role);
                    self.normalize_current();
                }
            }
            "bind_sensor_interface" => {
                if let (Some(role), Some(target)) =
                    (params["role"].as_str(), params["target"].as_str())
                {
                    bind_board_sensor_interface(&mut self.configuration, role, target);
                    self.normalize_current();
                }
            }
            "set_flash_mode" => {
                if let Some(mode) = params["mode"].as_str() {
                    self.configuration["memory"]["placementMode"] = json!(mode);
                    let _ = deployment::inspect(&self.configuration);
                }
            }
            "set_flash_single" => {
                if let (Some(region), Some(val)) =
                    (params["region"].as_str(), params["sector"].as_str())
                    && let Some((bank, sec)) = val.split_once(':')
                {
                    self.configuration["memory"]["placements"][region]["bankId"] = json!(bank);
                    self.configuration["memory"]["placements"][region]["sectorIds"] = json!([sec]);
                }
            }
            "set_flash_start" => {
                if let (Some(region), Some(val)) =
                    (params["region"].as_str(), params["sector"].as_str())
                    && let Some((bank, sec)) = val.split_once(':')
                {
                    self.update_sector_range(region, bank, Some(sec), None);
                }
            }
            "set_flash_end" => {
                if let (Some(region), Some(val)) =
                    (params["region"].as_str(), params["sector"].as_str())
                    && let Some((bank, sec)) = val.split_once(':')
                {
                    self.update_sector_range(region, bank, None, Some(sec));
                }
            }
            "rescan_toolchains" => {
                self.toolchains_cache = toolchains::refresh(&self.root)?;
                self.last_build_status =
                    Some(format!("已扫描到 {} 套工具链", self.toolchains_cache.len()));
            }
            "set_codebase" => {
                if let Some(dir) = params["path"].as_str().filter(|s| !s.is_empty()) {
                    paths::set_configured_codebase(Some(PathBuf::from(dir)))?;
                    crate::reload_schemas();
                    self.last_build_status = Some("已更新外部固件代码库路径".into());
                }
            }
            "set_sdk" => {
                if let (Some(pid), Some(dir)) = (
                    params["platformId"].as_str(),
                    params["path"].as_str().filter(|s| !s.is_empty()),
                ) {
                    paths::set_configured_sdk(pid, Some(PathBuf::from(dir)))?;
                    self.last_build_status = Some(format!("已导入 {pid} 平台 SDK"));
                }
            }
            "reload_schemas" => {
                crate::reload_schemas();
                self.last_build_status = Some("已热重载硬件与模块字典".into());
            }
            "recheck" => {
                self.normalize_current();
                let v = self.collect_validation_data();
                let errs = v["totalErrors"].as_u64().unwrap_or(0);
                self.last_build_status = Some(if errs == 0 {
                    "配置检查完成：0 项错误".into()
                } else {
                    format!("配置检查完成：{errs} 项待修正")
                });
            }
            "set_boot_mode" => {
                if let Some(raw) = params["mode"].as_str()
                    && let Some(bm) = deployment::BootMode::parse(raw)
                {
                    deployment::set_boot_mode(&mut self.configuration, bm)?;
                    self.normalize_current();
                }
            }
            "export_bundle" => {
                let parsed = configuration::Configuration::parse(self.configuration.clone())?;
                let proj = crate::Project::from_configuration(parsed);
                let files = crate::configuration_bundle(&proj)?;
                let name = self.configuration["name"].as_str().unwrap_or("project");
                let out_dir = paths::project_output(name, self.project_path.as_deref())
                    .join("bundle");
                std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
                for file in &files {
                    std::fs::write(out_dir.join(file.name), file.contents.as_bytes())
                        .map_err(|e| e.to_string())?;
                }
                self.last_build_status = Some(format!("已导出配置备份至 {}", out_dir.display()));
            }
            _ => return Err(format!("未知 project.mutate 操作: {op}")),
        }

        self.revision += 1;
        Ok(self.build_project_state())
    }

    pub fn execute_codegen_or_build(&mut self, compile: bool) -> Result<Value, String> {
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, self.project_path.as_deref());
        let view = crate::build_view(&self.configuration);
        let (prof_path, _) =
            rtlink_profile::write_companion_profiles_and_notify(&out_dir, &view, None)?;
        self.last_profile_path = Some(prof_path);

        let parsed = configuration::Configuration::parse(self.configuration.clone())?;
        let proj = crate::Project::from_configuration(parsed);
        let res = if compile {
            crate::build(&proj, &out_dir)
        } else {
            crate::generate(&proj, &out_dir)
        };
        match res {
            Ok(_) => {
                let label = if compile {
                    "固件编译成功"
                } else {
                    "固件源码已生成"
                };
                let _ = rtlink_profile::write_companion_profiles_and_notify(&out_dir, &view, None);
                self.last_build_status = Some(format!("{label}: {}", out_dir.display()));
                self.revision += 1;
                Ok(json!({
                    "ok": true,
                    "title": label,
                    "outputDir": out_dir.display().to_string(),
                    "state": self.build_project_state()
                }))
            }
            Err(err) => {
                self.last_build_status = Some(format!("构建未通过: {err}"));
                self.revision += 1;
                Err(err)
            }
        }
    }

    fn active_equipment_index(&self, kind: &str) -> usize {
        let catalog_key = if kind == "actuators" {
            "activeActuatorId"
        } else {
            "activeDriverId"
        };
        let active_key = if kind == "actuators" {
            "actuatorId"
        } else {
            "driverId"
        };
        let active_id = self.configuration["catalog"][catalog_key]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| self.configuration["assembly"][active_key].as_str())
            .unwrap_or("");
        self.configuration["catalog"][kind]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .position(|item| item["id"].as_str() == Some(active_id))
            })
            .unwrap_or(0)
    }

    fn discover_workspace_projects(&self) -> Vec<Value> {
        let mut opts = Vec::new();
        let proj_dir = self.root.join("projects");
        if let Ok(entries) = std::fs::read_dir(&proj_dir) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort();
            for d in dirs {
                if d.is_dir()
                    && let Some(stem) = d.file_name().and_then(|s| s.to_str())
                {
                    let candidate = paths::resolve_project_file(&d);
                    if candidate.is_file() {
                        let mcu = std::fs::read(&candidate)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                            .and_then(|v| {
                                v.pointer("/board/mcu")
                                    .or_else(|| v.pointer("/target/mcu"))
                                    .or_else(|| v.pointer("/configuration/board/mcu"))
                                    .or_else(|| v.pointer("/configuration/target/mcu"))
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                            })
                            .unwrap_or_default();
                        opts.push(json!({
                            "value": stem,
                            "label": stem,
                            "note": mcu
                        }));
                    }
                }
            }
        }
        opts
    }

    fn update_sector_range(
        &mut self,
        region: &str,
        bank_id: &str,
        new_start: Option<&str>,
        new_end: Option<&str>,
    ) {
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array() else {
            return;
        };
        let Some(bank) = banks.iter().find(|b| b["id"].as_str() == Some(bank_id)) else {
            return;
        };
        let Some(sectors) = bank["sectors"].as_array() else {
            return;
        };
        let all_ids: Vec<&str> = sectors.iter().filter_map(|s| s["id"].as_str()).collect();
        if all_ids.is_empty() {
            return;
        }

        let cur_sids: Vec<String> = self.configuration["memory"]["placements"][region]["sectorIds"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let cur_start = new_start
            .or_else(|| cur_sids.first().map(String::as_str))
            .unwrap_or(all_ids[0]);
        let cur_end = new_end
            .or_else(|| cur_sids.last().map(String::as_str))
            .unwrap_or(cur_start);

        let i0 = all_ids.iter().position(|s| *s == cur_start).unwrap_or(0);
        let i1 = all_ids.iter().position(|s| *s == cur_end).unwrap_or(i0);
        let (lo, hi) = if i0 <= i1 { (i0, i1) } else { (i1, i0) };
        let range: Vec<Value> = all_ids[lo..=hi].iter().map(|s| json!(s)).collect();
        self.configuration["memory"]["placements"][region]["bankId"] = json!(bank_id);
        self.configuration["memory"]["placements"][region]["sectorIds"] = Value::Array(range);
    }
}

fn sensor_bus_kind_for_iface(iface: &str) -> &'static str {
    match iface {
        "spi" => "spi",
        "can" | "canfd" => "can",
        _ => "uart",
    }
}

fn collect_compatible_board_interfaces(
    config: &Value,
    mcu_def: &Value,
    wanted_kind: &str,
    cur_res_id: &str,
) -> (String, Vec<Value>) {
    let mut opts = Vec::new();
    let mut seen_instances = std::collections::BTreeSet::new();
    let mut cur_selected = String::new();

    // 1. Existing board peripheral resources matching `wanted_kind`
    if let Some(res_arr) = config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array()
    {
        for r in res_arr {
            let r_kind = r["kind"].as_str().unwrap_or("");
            if r_kind != wanted_kind {
                continue;
            }
            let rid = r["id"].as_str().unwrap_or("");
            let inst = r["instance"].as_str().unwrap_or("");
            let key = if !inst.is_empty() { inst } else { rid };
            if key.is_empty() {
                continue;
            }
            if rid == cur_res_id || (!cur_res_id.is_empty() && inst == cur_res_id) {
                cur_selected = key.to_owned();
            }
            if !seen_instances.insert(key.to_owned()) {
                continue;
            }
            let pins_summary = r["pins"]
                .as_object()
                .map(|m| {
                    m.values()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" / ")
                })
                .unwrap_or_default();
            let lbl = if pins_summary.is_empty() {
                key.to_owned()
            } else {
                format!("{key} ({pins_summary})")
            };
            opts.push(json!({ "value": key, "label": lbl }));
        }
    }

    // 2. All compatible hardware peripheral routes available on the board's MCU!
    if let Some(routes) = mcu_def["routes"].as_array() {
        for route in routes {
            if route["kind"].as_str() != Some(wanted_kind) {
                continue;
            }
            let inst = route["instance"].as_str().unwrap_or("");
            if inst.is_empty() || !seen_instances.insert(inst.to_owned()) {
                continue;
            }
            if cur_res_id == inst && cur_selected.is_empty() {
                cur_selected = inst.to_owned();
            }
            let mut pin_vals = Vec::new();
            if let Some(primary) = route["layout"]["primary"].as_array() {
                for pk in primary.iter().filter_map(Value::as_str) {
                    if let Some(p0) = route["pins"][pk]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(Value::as_str)
                    {
                        pin_vals.push(p0);
                    }
                }
            }
            let lbl = if pin_vals.is_empty() {
                inst.to_owned()
            } else {
                format!("{inst} ({})", pin_vals.join(" / "))
            };
            opts.push(json!({ "value": inst, "label": lbl }));
        }
    }

    if cur_selected.is_empty() && !cur_res_id.is_empty() {
        cur_selected = cur_res_id.to_owned();
        if seen_instances.insert(cur_res_id.to_owned()) {
            opts.push(json!({ "value": cur_res_id, "label": cur_res_id }));
        }
    }

    (cur_selected, opts)
}

fn build_driver_device_state(config: &Value) -> Value {
    let catalog = configuration::catalog();
    let mcu = config["target"]["mcu"].as_str().unwrap_or("HPM5E3Y");
    let mcu_def = configuration::mcu_definition(mcu);
    let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
    let devices = catalog["devices"].as_array().cloned().unwrap_or_default();

    let has_enc = hw_drv["encoderCapability"].as_str() == Some("present");
    let has_tq = hw_drv["torqueCapability"].as_str() == Some("present");
    let has_gate_bus = hw_drv["gateDriverCapability"].as_str() == Some("present")
        && hw_drv["gateDriverModel"].as_str().unwrap_or("discrete") != "discrete";

    let mut enc_opts = Vec::new();
    let mut tq_opts = Vec::new();
    let mut gate_opts = vec![json!({ "value": "discrete", "label": "分立驱动电路" })];

    let cur_enc_model = hw_drv["motorEncoderModel"].as_str().unwrap_or("");
    let cur_enc_vendor = hw_drv["motorEncoderVendor"].as_str().unwrap_or("");
    let cur_tq_model = hw_drv["torqueSensorModel"].as_str().unwrap_or("");
    let cur_gate_model = hw_drv["gateDriverModel"].as_str().unwrap_or("discrete");

    let mut enc_id = String::new();
    let mut enc_title = String::from("编码器");
    let mut tq_id = String::new();
    let mut tq_title = String::from("力矩传感器");
    let mut gate_id = if cur_gate_model == "discrete" || cur_gate_model.is_empty() {
        "discrete".to_owned()
    } else {
        String::new()
    };

    for dev in &devices {
        let id = dev["id"].as_str().unwrap_or("");
        let cat = dev["category"].as_str().unwrap_or("");
        let title = configuration::label(&dev["title"]).to_owned();
        let aliases: Vec<String> = dev["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| configuration::label(a).to_owned())
            .collect();
        let matches_str = |s: &str| {
            !s.is_empty() && (s.eq_ignore_ascii_case(id) || aliases.iter().any(|a| a == s))
        };

        match cat {
            "encoder" => {
                if enc_id.is_empty() && (matches_str(cur_enc_model) || matches_str(cur_enc_vendor)) {
                    enc_id = id.to_owned();
                    enc_title = title.clone();
                }
                enc_opts.push(json!({ "value": id, "label": title }));
            }
            "torque" => {
                if tq_id.is_empty() && matches_str(cur_tq_model) {
                    tq_id = id.to_owned();
                    tq_title = title.clone();
                }
                tq_opts.push(json!({ "value": id, "label": title }));
            }
            "gate" => {
                if gate_id.is_empty() && matches_str(cur_gate_model) {
                    gate_id = id.to_owned();
                }
                gate_opts.push(json!({ "value": id, "label": title }));
            }
            _ => {}
        }
    }

    let enc_kind = sensor_bus_kind_for_iface(
        hw_drv["motorEncoderInterface"].as_str().unwrap_or("uart"),
    );
    let tq_kind = sensor_bus_kind_for_iface(
        hw_drv["torqueSensorInterface"].as_str().unwrap_or("uart"),
    );
    let gate_kind = sensor_bus_kind_for_iface(
        hw_drv["gateDriverInterface"].as_str().unwrap_or("spi"),
    );

    let (enc_iface_val, enc_iface_opts) = collect_compatible_board_interfaces(
        config,
        &mcu_def,
        enc_kind,
        hw_drv["motorEncoderResource"].as_str().unwrap_or(""),
    );
    let (tq_iface_val, tq_iface_opts) = collect_compatible_board_interfaces(
        config,
        &mcu_def,
        tq_kind,
        hw_drv["torqueSensorResource"].as_str().unwrap_or(""),
    );
    let (gate_iface_val, gate_iface_opts) = collect_compatible_board_interfaces(
        config,
        &mcu_def,
        gate_kind,
        hw_drv["gateDriverResource"].as_str().unwrap_or(""),
    );

    json!({
        "hasEncoder": has_enc,
        "hasTorque": has_tq,
        "hasAnyActuatorSensor": has_enc || has_tq,
        "hasGateBus": has_gate_bus,
        "encoderDeviceId": enc_id,
        "encoderDeviceTitle": enc_title,
        "encoderOptions": enc_opts,
        "encoderInterfaceValue": enc_iface_val,
        "encoderInterfaceOptions": enc_iface_opts,
        "torqueDeviceId": tq_id,
        "torqueDeviceTitle": tq_title,
        "torqueOptions": tq_opts,
        "torqueInterfaceValue": tq_iface_val,
        "torqueInterfaceOptions": tq_iface_opts,
        "gateDeviceId": gate_id,
        "gateOptions": gate_opts,
        "gateInterfaceValue": gate_iface_val,
        "gateInterfaceOptions": gate_iface_opts
    })
}

fn bind_board_sensor_interface(config: &mut Value, role: &str, target_inst_or_id: &str) {
    if target_inst_or_id.trim().is_empty() {
        return;
    }
    let mcu = config["target"]["mcu"]
        .as_str()
        .unwrap_or("HPM5E3Y")
        .to_owned();
    let mcu_def = configuration::mcu_definition(&mcu);

    let (iface_key, res_keys, default_res_id, display_name) = match role {
        "encoder" => (
            "motorEncoderInterface",
            &["motorEncoderResource", "outputEncoderResource"][..],
            "encoder-bus",
            "编码器通信",
        ),
        "torque" => (
            "torqueSensorInterface",
            &["torqueSensorResource"][..],
            "torque-bus",
            "力矩传感器通信",
        ),
        "gate" => (
            "gateDriverInterface",
            &["gateDriverResource"][..],
            "gate-spi",
            "栅极驱动 SPI",
        ),
        _ => return,
    };

    let wanted_kind = sensor_bus_kind_for_iface(
        config["instances"]["hw-drivers"]["parameters"][iface_key]
            .as_str()
            .unwrap_or(if role == "gate" { "spi" } else { "uart" }),
    );

    // Check if an existing peripheral resource already uses this `id` or `instance`
    let existing_id = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| {
                    r["kind"].as_str() == Some(wanted_kind)
                        && (r["id"].as_str() == Some(target_inst_or_id)
                            || r["instance"].as_str() == Some(target_inst_or_id))
                })
                .and_then(|r| r["id"].as_str())
                .map(str::to_owned)
        });

    let bound_res_id = if let Some(rid) = existing_id {
        rid
    } else {
        // Auto-instantiate this MCU route onto the board's peripheral map!
        let mut pins_map = serde_json::Map::new();
        if let Some(route) = mcu_def["routes"].as_array().and_then(|arr| {
            arr.iter().find(|rt| {
                rt["kind"].as_str() == Some(wanted_kind)
                    && rt["instance"].as_str() == Some(target_inst_or_id)
            })
        }) && let Some(p_obj) = route["pins"].as_object()
        {
            for (pk, pv) in p_obj {
                if let Some(p0) = pv.as_array().and_then(|a| a.first()).and_then(Value::as_str) {
                    pins_map.insert(pk.clone(), json!(p0));
                }
            }
        }
        let new_rid = format!("{default_res_id}-{}", target_inst_or_id.to_ascii_lowercase());
        let new_entry = json!({
            "id": new_rid,
            "name": display_name,
            "kind": wanted_kind,
            "instance": target_inst_or_id,
            "pins": Value::Object(pins_map),
            "settings": {}
        });
        if let Some(arr) =
            config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
        {
            arr.push(new_entry);
        }
        new_rid
    };

    for rk in res_keys {
        config["instances"]["hw-drivers"]["parameters"][*rk] = json!(bound_res_id);
    }
}

fn ensure_compatible_sensor_interface(config: &mut Value, role: &str) {
    let state = build_driver_device_state(config);
    let (cur_val_key, opts_key, other_used_val) = match role {
        "encoder" => (
            "encoderInterfaceValue",
            "encoderInterfaceOptions",
            state["torqueInterfaceValue"].as_str().unwrap_or(""),
        ),
        "torque" => (
            "torqueInterfaceValue",
            "torqueInterfaceOptions",
            state["encoderInterfaceValue"].as_str().unwrap_or(""),
        ),
        "gate" => ("gateInterfaceValue", "gateInterfaceOptions", ""),
        _ => return,
    };
    let cur_val = state[cur_val_key].as_str().unwrap_or("");
    let opts = state[opts_key].as_array().cloned().unwrap_or_default();
    let is_valid = !cur_val.is_empty()
        && opts.iter().any(|o| o["value"].as_str() == Some(cur_val))
        && (other_used_val.is_empty() || cur_val != other_used_val || opts.len() <= 1);
    if !is_valid {
        let pick = opts
            .iter()
            .filter_map(|o| o["value"].as_str())
            .find(|v| *v != other_used_val)
            .or_else(|| opts.first().and_then(|o| o["value"].as_str()));
        if let Some(target) = pick {
            bind_board_sensor_interface(config, role, target);
        }
    }
}

fn apply_adapted_device_preset(config: &mut Value, role: &str, dev_id: &str) {
    if role == "gate" && dev_id == "discrete" {
        let params = &mut config["instances"]["hw-drivers"]["parameters"];
        params["gateDriverCapability"] = json!("present");
        params["gateDriverModel"] = json!("discrete");
        params["gateDriverInterface"] = json!("unselected");
        params["gateDriverResource"] = json!("");
        return;
    }
    let catalog = configuration::catalog();
    let Some(found) = catalog["devices"]
        .as_array()
        .and_then(|arr| arr.iter().find(|d| d["id"].as_str() == Some(dev_id)))
    else {
        return;
    };
    let prev_enc_res = config["instances"]["hw-drivers"]["parameters"]["motorEncoderResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let prev_tq_res = config["instances"]["hw-drivers"]["parameters"]["torqueSensorResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();

    if let Some(preset_obj) = found["parameters"].as_object()
        && let Some(target_obj) = config["instances"]["hw-drivers"]["parameters"].as_object_mut()
    {
        for (k, v) in preset_obj {
            target_obj.insert(k.clone(), v.clone());
        }
        // Preserve already-bound board peripheral resource when switching models on the same board
        if role == "encoder" && !prev_enc_res.is_empty() {
            target_obj.insert("motorEncoderResource".into(), json!(prev_enc_res.clone()));
            target_obj.insert("outputEncoderResource".into(), json!(prev_enc_res));
        } else if role == "torque" && !prev_tq_res.is_empty() {
            target_obj.insert("torqueSensorResource".into(), json!(prev_tq_res));
        }
    }
}

fn module_param_to_abd_page(module_id: &str, param_key: &str) -> &'static str {
    if module_id == "hw-drivers" {
        if param_key.starts_with("gateDriver") {
            return "board";
        }
        return "actuator";
    }
    if let Some(p) = module_layout::page_for_module(module_id) {
        p.id
    } else {
        match module_id {
            "hw-platform" | "hw-peripherals" => "board",
            _ => "overview",
        }
    }
}

fn is_mirrored_dual_encoder_output_key(key: &str) -> bool {
    matches!(
        key,
        "outputEncoderCapability"
            | "outputEncoderType"
            | "outputEncoderVendor"
            | "outputEncoderHallMode"
            | "outputEncoderInterface"
            | "outputEncoderResource"
            | "outputEncoderAngleDomain"
            | "outputEncoderTiming"
            | "outputEncoderRateHz"
            | "outputEncoderTimeoutUs"
            | "outputEncoderBitrate"
            | "hallCapability"
    )
}

fn dual_encoder_mirror_target(pointer: &str) -> Option<&'static str> {
    let key = pointer.strip_prefix("/instances/hw-drivers/parameters/")?;
    match key {
        "encoderCapability" => Some("outputEncoderCapability"),
        "motorEncoderType" => Some("outputEncoderType"),
        "motorEncoderVendor" => Some("outputEncoderVendor"),
        "motorEncoderHallMode" => Some("outputEncoderHallMode"),
        "motorEncoderInterface" => Some("outputEncoderInterface"),
        "motorEncoderResource" => Some("outputEncoderResource"),
        "motorEncoderAngleDomain" => Some("outputEncoderAngleDomain"),
        "motorEncoderTiming" => Some("outputEncoderTiming"),
        "motorEncoderRateHz" => Some("outputEncoderRateHz"),
        "motorEncoderTimeoutUs" => Some("outputEncoderTimeoutUs"),
        "motorEncoderBitrate" => Some("outputEncoderBitrate"),
        _ => None,
    }
}

fn dual_encoder_localized_label(mod_id: &str, key: &str, default_lbl: &str) -> String {
    if mod_id != "hw-drivers" {
        return default_lbl.to_owned();
    }
    match key {
        "encoderBits" => "内圈分辨率".into(),
        "outputEncoderBits" => "外圈分辨率".into(),
        "motorEncoderCountsPerRev" => "内圈每圈计数".into(),
        "outputEncoderCountsPerRev" => "外圈每圈计数".into(),
        "motorEncoderModel" => "内圈器件型号".into(),
        "outputEncoderModel" => "外圈器件型号".into(),
        "motorEncoderDirection" => "内圈方向处理".into(),
        "outputEncoderDirection" => "外圈方向处理".into(),
        _ => default_lbl.to_owned(),
    }
}

fn sanitize_bound(v: Option<f64>) -> (Value, bool) {
    match v {
        Some(m) if m > 0.0 && m < 1e-9 => (json!(0.0), true),
        Some(m) if m.abs() < 1e-9 => (json!(0.0), false),
        Some(m) => (json!(m), false),
        None => (Value::Null, false),
    }
}

fn localize_param_schema(mod_id: &str, key: &str, param: &Value, inst_params: &Value) -> Value {
    let cur_val = inst_params
        .get(key)
        .or_else(|| param.get("defaultValue"))
        .cloned()
        .unwrap_or(Value::Null);
    let (clean_min, exclusive_min) = sanitize_bound(param["min"].as_f64());
    let (clean_max, _) = sanitize_bound(param["max"].as_f64());
    let mut options = Vec::new();
    if let Some(arr) = param["options"].as_array() {
        for opt in arr {
            let raw_val = &opt["value"];
            let raw_lbl = configuration::label(&opt["label"]);
            if matches!(raw_val.as_str(), Some("unselected" | "unconfirmed"))
                || matches!(
                    raw_lbl.as_ref(),
                    "尚未确定" | "待确定" | "尚未确认" | "未确认" | "未选择"
                )
            {
                continue;
            }
            let (short_lbl, note) = split_label_and_note(&raw_lbl);
            options.push(json!({
                "value": raw_val,
                "label": short_lbl,
                "note": note
            }));
        }
    }
    let base_lbl = configuration::label(&param["label"]);
    let final_lbl = dual_encoder_localized_label(mod_id, key, &base_lbl);
    let clean_cur_val = if matches!(cur_val.as_str(), Some("unselected" | "unconfirmed")) {
        if key.ends_with("Capability") {
            json!("absent")
        } else if mod_id == "app-communication" && key == "bus" {
            json!("canfd")
        } else {
            Value::Null
        }
    } else {
        cur_val
    };
    json!({
        "key": key,
        "pointer": format!("/instances/{mod_id}/parameters/{key}"),
        "label": final_lbl,
        "description": param["description"].as_str().unwrap_or(""),
        "type": param["type"].as_str().unwrap_or("number"),
        "unit": param["unit"].as_str().unwrap_or(""),
        "min": clean_min,
        "exclusiveMin": exclusive_min,
        "max": clean_max,
        "value": clean_cur_val,
        "options": options
    })
}

fn localize_child_field(
    mod_id: &str,
    child_idx: usize,
    key: &str,
    field: &Value,
    child_params: &Value,
) -> Value {
    let cur_val = child_params
        .get(key)
        .or_else(|| field.get("defaultValue"))
        .cloned()
        .unwrap_or(Value::Null);
    let (clean_min, exclusive_min) = sanitize_bound(field["min"].as_f64());
    let (clean_max, _) = sanitize_bound(field["max"].as_f64());
    json!({
        "key": key,
        "pointer": format!("/instances/{mod_id}/parameters/children/{child_idx}/parameters/{key}"),
        "label": configuration::label(&field["label"]),
        "type": field["type"].as_str().unwrap_or("number"),
        "unit": field["unit"].as_str().unwrap_or(""),
        "min": clean_min,
        "exclusiveMin": exclusive_min,
        "max": clean_max,
        "value": cur_val
    })
}

fn localize_core_fields(mcu_def: &Value) -> Value {
    let mut map = serde_json::Map::new();
    if let Some(cores) = mcu_def["cores"].as_array() {
        let single = cores.len() <= 1;
        for core in cores {
            let cid = core["id"].as_str().unwrap_or("cpu0");
            let core_title = core["name"].as_str().unwrap_or(cid);
            let mut items = Vec::new();
            if let Some(fields) = mcu_def["coreFields"][cid].as_array() {
                for f in fields {
                    let key = f["key"].as_str().unwrap_or("");
                    let raw_lbl = configuration::label(&f["label"]);
                    let lbl = if single && raw_lbl.contains("主频") {
                        "内核主频".to_owned()
                    } else if single {
                        raw_lbl.replace("RISC-V ", "")
                    } else {
                        format!("{core_title} {raw_lbl}")
                    };
                    let (clean_min, _) = sanitize_bound(f["min"].as_f64());
                    let (clean_max, _) = sanitize_bound(f["max"].as_f64());
                    items.push(json!({
                        "key": key,
                        "pointer": format!("/instances/hw-platform/parameters/coreConfigs/{cid}/{key}"),
                        "label": lbl,
                        "type": f["type"].as_str().unwrap_or("number"),
                        "unit": f["unit"].as_str().unwrap_or(""),
                        "min": clean_min,
                        "max": clean_max
                    }));
                }
            }
            map.insert(cid.to_owned(), Value::Array(items));
        }
    }
    Value::Object(map)
}

fn build_board_preset_list() -> Vec<Value> {
    configuration::load_presets("boards")
        .iter()
        .filter_map(|b| {
            let id = b["id"].as_str()?;
            let name = b["name"].as_str().unwrap_or(id);
            let mcu = b["driver"]["mcu"].as_str().unwrap_or("");
            Some(json!({"value": id, "label": name, "note": mcu}))
        })
        .collect()
}

fn build_actuator_preset_list() -> Vec<Value> {
    configuration::load_presets("actuators")
        .iter()
        .filter_map(|item| {
            let asset = if item["asset"].is_object() {
                &item["asset"]
            } else {
                item
            };
            let id = asset["id"].as_str()?;
            let name = asset["name"].as_str().unwrap_or(id);
            Some(json!({"value": id, "label": name}))
        })
        .collect()
}

fn available_mcu_options() -> Vec<Value> {
    let mut opts = Vec::new();
    for raw in platforms::bundled::MCUS {
        if let Ok(v) = serde_json::from_str::<Value>(raw)
            && let Some(mcu) = v["mcu"].as_str()
            && platforms::for_mcu(mcu).is_some()
        {
            let vendor = v["vendor"].as_str().unwrap_or("");
            opts.push(json!({"value": mcu, "label": mcu, "note": vendor}));
        }
    }
    opts
}

fn build_flash_sector_options(mcu_def: &Value) -> Vec<Value> {
    let mut opts = Vec::new();
    if let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array() {
        for bank in banks {
            let bank_id = bank["id"].as_str().unwrap_or("flash");
            let bank_name = configuration::label(&bank["name"]);
            if let Some(sectors) = bank["sectors"].as_array() {
                for (idx, sec) in sectors.iter().enumerate() {
                    let sid = sec["id"].as_str().unwrap_or("");
                    let sec_title = sec["name"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("扇区 {idx}"));
                    let addr = sec["address"]
                        .as_u64()
                        .map(|a| format!("0x{a:08X}"))
                        .or_else(|| sec["address"].as_str().map(str::to_owned))
                        .unwrap_or_default();
                    opts.push(json!({
                        "value": format!("{bank_id}:{sid}"),
                        "label": format!("{bank_name} · {sec_title}"),
                        "note": addr
                    }));
                }
            }
        }
    }
    opts
}

fn build_peripheral_rows(v3_board: &Value) -> Vec<Value> {
    v3_board["peripherals"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let pins_txt = p["pins"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| format!("{k}: {}", v.as_str().unwrap_or("-")))
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
                .unwrap_or_else(|| "-".into());
            let settings_txt = p["settings"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| {
                            let val = v
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.to_string());
                            format!("{k}={val}")
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            json!({
                "name": p["name"].as_str().unwrap_or("-"),
                "instance": p["instance"].as_str().unwrap_or("-"),
                "pinsText": pins_txt,
                "settingsText": settings_txt
            })
        })
        .collect()
}

fn build_clock_field_list(config: &Value, core_fields: &Value) -> Vec<Value> {
    let hw_plat = &config["instances"]["hw-platform"]["parameters"];
    let mut out = vec![json!({
        "key": "oscillatorHz",
        "label": "外部晶振频率",
        "type": "number",
        "unit": "Hz",
        "min": 1_000_000.0,
        "max": Value::Null,
        "value": hw_plat["oscillatorHz"],
        "op": "set_pointer",
        "pointer": "/instances/hw-platform/parameters/oscillatorHz"
    })];
    if let Some(obj) = core_fields.as_object() {
        for (cid, arr_val) in obj {
            if let Some(arr) = arr_val.as_array() {
                for f in arr {
                    let key = f["key"].as_str().unwrap_or("");
                    if f["type"].as_str() != Some("number") {
                        continue;
                    }
                    let cur_val = &hw_plat["coreConfigs"][cid][key];
                    if !cur_val.is_null() {
                        out.push(json!({
                            "key": key,
                            "label": f["label"],
                            "type": "number",
                            "unit": f["unit"],
                            "min": f["min"],
                            "max": f["max"],
                            "value": cur_val,
                            "op": "set_pointer",
                            "pointer": f["pointer"]
                        }));
                    }
                }
            }
        }
    }
    out
}

fn build_flash_plan_view(
    v3: &Value,
    config: &Value,
    sector_range_mode: bool,
    sector_opts: &[Value],
) -> Value {
    let mem = &v3["firmware"]["memory"];
    let banks = mem["layout"]["banks"].as_array();
    let placements = &mem["placements"];

    let mut total_kib = 0.0_f64;
    let mut sector_kib_map = std::collections::HashMap::new();
    if let Some(b_arr) = banks {
        for b in b_arr {
            let bid = b["id"].as_str().unwrap_or("flash");
            if let Some(secs) = b["sectors"].as_array() {
                for s in secs {
                    let sid = s["id"].as_str().unwrap_or("");
                    let sz_kb = s["sizeBytes"].as_f64().unwrap_or(4096.0) / 1024.0;
                    total_kib += sz_kb;
                    sector_kib_map.insert(format!("{bid}:{sid}"), sz_kb);
                }
            }
        }
    }
    if total_kib <= 0.0 {
        total_kib = 1024.0;
    }

    let palette = [
        ("firmware", "固件镜像", "#3B82F6"),
        ("hardware", "硬件层", "#3B82F6"),
        ("algorithm", "算法层", "#10B981"),
        ("application", "应用层", "#8B5CF6"),
        ("parameters", "参数区", "#F59E0B"),
        ("motion-calibration", "校准表", "#EC4899"),
        ("fault-records", "故障区", "#EF4444"),
    ];

    let mut segments = Vec::new();
    let mut used_kib = 0.0_f64;
    for (rk, title, color) in palette {
        let p = &placements[rk];
        if p.is_null() {
            continue;
        }
        let bank_id = p["bankId"].as_str().unwrap_or("xpi0");
        if let Some(sids) = p["sectorIds"].as_array()
            && !sids.is_empty()
        {
            let mut kib = 0.0;
            for sid in sids {
                if let Some(s) = sid.as_str() {
                    kib += sector_kib_map
                        .get(&format!("{bank_id}:{s}"))
                        .copied()
                        .unwrap_or(4.0);
                }
            }
            used_kib += kib;
            let first = sids.first().and_then(Value::as_str).unwrap_or("");
            let last = sids.last().and_then(Value::as_str).unwrap_or("");
            let detail = if first == last {
                format!("{first} ({kib:.0} KB)")
            } else {
                format!("{first}..{last} ({kib:.0} KB)")
            };
            segments.push(json!({
                "title": title,
                "kib": kib,
                "color": color,
                "detail": detail
            }));
        }
    }

    let placement_mode = config["memory"]["placementMode"]
        .as_str()
        .unwrap_or("unified");
    let regions: Vec<(&str, &str)> = if sector_range_mode && placement_mode == "layers" {
        vec![
            ("hardware", "硬件层"),
            ("algorithm", "算法层"),
            ("application", "应用层"),
            ("parameters", "参数存储区"),
        ]
    } else {
        vec![("firmware", "固件主镜像"), ("parameters", "参数存储区")]
    };

    let mut fields = Vec::new();
    for (rk, rtitle) in regions {
        let p = &config["memory"]["placements"][rk];
        let bank = p["bankId"].as_str().unwrap_or("xpi0");
        let sids = p["sectorIds"].as_array().cloned().unwrap_or_default();
        let first_val = sids
            .first()
            .and_then(Value::as_str)
            .map(|s| format!("{bank}:{s}"))
            .unwrap_or_default();
        let last_val = sids
            .last()
            .and_then(Value::as_str)
            .map(|s| format!("{bank}:{s}"))
            .unwrap_or_else(|| first_val.clone());

        if sector_range_mode && rk != "parameters" {
            fields.push(json!({
                "key": format!("{rk}_start"),
                "label": format!("{rtitle} · 起始扇区"),
                "type": "select",
                "value": first_val,
                "options": sector_opts,
                "op": "set_flash_start",
                "region": rk
            }));
            fields.push(json!({
                "key": format!("{rk}_end"),
                "label": format!("{rtitle} · 结束扇区"),
                "type": "select",
                "value": last_val,
                "options": sector_opts,
                "op": "set_flash_end",
                "region": rk
            }));
        } else {
            fields.push(json!({
                "key": format!("{rk}_single"),
                "label": format!("{rtitle} · 扇区"),
                "type": "select",
                "value": first_val,
                "options": sector_opts,
                "op": "set_flash_single",
                "region": rk
            }));
        }
    }

    json!({
        "totalKib": total_kib,
        "freeKib": (total_kib - used_kib).max(0.0),
        "segments": segments,
        "fields": fields
    })
}

fn format_freq_rate_label(hz: f64) -> String {
    if hz >= 1e9 {
        let v = hz / 1e9;
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0} GHz", v)
        } else {
            format!("{v:.2} GHz")
        }
    } else if hz >= 1e6 {
        let v = hz / 1e6;
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0} MHz", v)
        } else {
            format!("{v:.2} MHz")
        }
    } else if hz >= 1e3 {
        let v = hz / 1e3;
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0} KHz", v)
        } else {
            format!("{v:.2} KHz")
        }
    } else {
        format!("{hz:.0} Hz")
    }
}

fn build_schedule_rows(v3: &Value) -> Vec<Value> {
    let pwm_hz = v3["board"]["power"]["pwmHz"].as_f64().unwrap_or(20_000.0);
    let mut rows = vec![json!({
        "name": "高频电流环中断",
        "entries": "ADC 采样 → 电流环 → SVPWM",
        "rateText": format_freq_rate_label(pwm_hz)
    })];
    if let Some(tasks) = v3["firmware"]["schedule"]["tasks"].as_array() {
        for t in tasks {
            let entries = t["entries"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" → ")
                })
                .unwrap_or_default();
            let hz = t["frequencyHz"].as_f64().unwrap_or(1000.0);
            rows.push(json!({
                "name": t["name"].as_str().unwrap_or("任务"),
                "entries": entries,
                "rateText": format_freq_rate_label(hz)
            }));
        }
    }
    rows
}

fn build_fault_rows(v3: &Value) -> Vec<Value> {
    v3["firmware"]["faultRules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let code = r["code"].as_u64().unwrap_or(0);
            let act = match r["action"].as_str().unwrap_or("") {
                "disable" => "安全关断",
                "asc" => "主动短路制动",
                "warn" => "仅告警",
                other => other,
            };
            json!({
                "codeHex": format!("0x{code:04X}"),
                "name": r["name"].as_str().unwrap_or("保护规则"),
                "actionLabel": act
            })
        })
        .collect()
}

fn split_label_and_note(raw: &str) -> (String, String) {
    for sep in [" · ", " - ", " — "] {
        if let Some((left, right)) = raw.split_once(sep) {
            return (left.trim().to_owned(), right.trim().to_owned());
        }
    }
    (raw.to_owned(), String::new())
}

fn set_json_pointer(root: &mut Value, pointer: &str, new_val: Value) {
    let trimmed = pointer.trim_start_matches('/');
    if trimmed.is_empty() {
        return;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    let mut cur = root;
    for (idx, seg) in parts.iter().enumerate() {
        let is_last = idx + 1 == parts.len();
        if cur.is_array() {
            let Ok(i) = seg.parse::<usize>() else {
                return;
            };
            let arr = cur.as_array_mut().unwrap();
            if i >= arr.len() {
                return;
            }
            if is_last {
                arr[i] = coerce_like(&arr[i], new_val);
                return;
            }
            cur = &mut arr[i];
        } else {
            if !cur.is_object() {
                *cur = json!({});
            }
            let obj = cur.as_object_mut().unwrap();
            if is_last {
                let next = match obj.get(*seg) {
                    Some(existing) => coerce_like(existing, new_val),
                    None => new_val,
                };
                obj.insert((*seg).to_owned(), next);
                return;
            }
            cur = obj.entry((*seg).to_owned()).or_insert_with(|| json!({}));
        }
    }
}

fn coerce_like(existing: &Value, incoming: Value) -> Value {
    if existing.is_number()
        && let Some(s) = incoming.as_str()
    {
        if (existing.is_i64() || existing.is_u64())
            && let Ok(i) = s.trim().parse::<i64>()
        {
            return json!(i);
        }
        if let Ok(f) = s.trim().parse::<f64>() {
            return json!(f);
        }
    }
    incoming
}

pub fn handle_rpc_request(state: &mut ServeState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "server.info" => Ok(json!({
            "tool": "rtcode",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": 4
        })),
        "project.state" => Ok(state.build_project_state()),
        "project.mutate" => state.apply_mutation(params),
        "project.open" => match params["path"].as_str() {
            Some(p) => state
                .open_project(Path::new(p))
                .map(|()| state.build_project_state()),
            None => Err("缺少 path 参数".into()),
        },
        "project.new" => {
            state.new_project();
            Ok(state.build_project_state())
        }
        "project.save" => {
            let p = params["path"].as_str().map(Path::new);
            state.save_project(p).map(|saved| {
                json!({
                    "savedPath": saved,
                    "state": state.build_project_state()
                })
            })
        }
        "project.generate" => state.execute_codegen_or_build(false),
        "project.build" => state.execute_codegen_or_build(true),
        "project.profile" => {
            let view = crate::build_view(&state.configuration);
            Ok(rtlink_profile::build_rtlink_profile(&view, None))
        }
        "project.scope_profile" => {
            let view = crate::build_view(&state.configuration);
            Ok(crate::rtscope_profile::build_rtscope_profile(&view))
        }
        _ => Err(format!("未知 RPC 方法: {method}")),
    };

    match result {
        Ok(val) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": val
        }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": err }
        }),
    }
}

pub fn run_stdio(root: PathBuf, project: Option<&Path>) -> Result<(), String> {
    let mut state = ServeState::new(root, project)?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if req["method"].as_str() == Some("server.shutdown") {
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    let _ = writeln!(stdout, "{ack}");
                    let _ = stdout.flush();
                    break;
                }
                handle_rpc_request(&mut state, &req)
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("JSON 解析失败: {e}") }
            }),
        };
        let encoded = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
        writeln!(stdout, "{encoded}").map_err(|e| e.to_string())?;
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn run_tcp(root: PathBuf, project: Option<&Path>, port: u16) -> Result<Value, String> {
    let state = Arc::new(Mutex::new(ServeState::new(root, project)?));
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();
    eprintln!("rtcode serve listening on 127.0.0.1:{actual_port}");
    println!(
        "{}",
        json!({"tool": "rtcode", "ready": true, "port": actual_port})
    );
    let _ = std::io::stdout().flush();

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        std::thread::spawn(move || handle_tcp_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_tcp_client(stream: TcpStream, state: Arc<Mutex<ServeState>>) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if let Ok(mut guard) = state.lock() {
                    handle_rpc_request(&mut guard, &req)
                } else {
                    json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32603, "message": "state poisoned"}})
                }
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": e.to_string() }
            }),
        };
        if let Ok(s) = serde_json::to_string(&resp)
            && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_emits_pure_project_data_without_subnormal_floats_or_ui_bloat() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let proj = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
        let mut state = ServeState::new(root, Some(&proj)).expect("init serve state");
        let st = state.build_project_state();
        assert_eq!(st["tool"], "rtcode");
        assert_eq!(st["projectName"], "YITA_100P");
        assert_eq!(st["dirty"], false);
        assert_eq!(st["validation"]["totalErrors"], 0);
        assert_eq!(st["v3"]["board"]["mcu"], "HPM5E3Y");

        // Ensure no 5e-324 subnormal sentinel leaks anywhere in moduleCatalog or rtlink-profile
        let raw_catalog = st["moduleCatalog"].to_string();
        assert!(
            !raw_catalog.contains("5e-324") && !raw_catalog.contains("0.000000000000"),
            "subnormal float sentinel must be sanitized"
        );

        let prof = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 2, "method": "project.profile"}),
        )["result"]
            .clone();
        assert_eq!(prof["schema"], "rtlink-profile/v3");
        let prof_str = prof.to_string();
        assert!(!prof_str.contains("5e-324"));
        assert!(!prof_str.contains("\"unselected\""));

        // Mutate via pure domain op
        let mutated = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "project.mutate",
                "params": { "op": "set_pointer", "pointer": "/name", "value": "YITA_100P_V2" }
            }),
        );
        assert_eq!(mutated["result"]["dirty"], true);
        assert_eq!(mutated["result"]["projectName"], "YITA_100P_V2");
    }
}
