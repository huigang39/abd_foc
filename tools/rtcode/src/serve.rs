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
        if let Some(obj) = self.configuration.as_object_mut() {
            obj.remove("assembly");
        }
        if self.configuration["updatedAt"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            self.configuration["updatedAt"] = json!("2026-12-12T00:00:00.000Z");
        }
        if self.configuration["id"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            self.configuration["id"] = json!("new-project");
        }
        if self.configuration["catalog"]["actuators"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            self.configuration["catalog"]["actuators"] = json!([{
                "id": "actuator-0",
                "name": "",
                "motor": {
                    "polePairs": 7,
                    "resistanceOhm": Value::Null,
                    "inductanceDH": Value::Null,
                    "inductanceQH": Value::Null,
                    "fluxWb": Value::Null,
                    "torqueConstantNmA": Value::Null,
                    "ratedCurrentA": Value::Null,
                    "maxCurrentA": Value::Null,
                    "maxSpeedRpm": Value::Null
                },
                "reducer": {
                    "ratio": 1.0,
                    "efficiency": Value::Null,
                    "backlashArcmin": Value::Null,
                    "maxOutputTorqueNm": Value::Null
                },
                "torqueCalibration": [],
                "torqueCalibrationEnabled": false
            }]);
            self.configuration["catalog"]["activeActuatorId"] = json!("actuator-0");
        }
        if self.configuration["catalog"]["drivers"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            self.configuration["catalog"]["drivers"] = json!([{
                "id": "driver-0",
                "name": "",
                "vendor": "unselected",
                "mcu": "",
                "board": "",
                "busVoltageV": Value::Null,
                "busVoltageMinV": Value::Null,
                "busVoltageMaxV": Value::Null,
                "ratedCurrentA": Value::Null,
                "maxCurrentA": Value::Null,
                "pwmHz": Value::Null,
                "adcBits": Value::Null,
                "adcClockHz": Value::Null,
                "deadtimeNs": Value::Null,
                "flashKiB": Value::Null,
                "eraseKiB": Value::Null,
                "firmwareReserveKiB": Value::Null,
                "phaseCurrentScale": Value::Null,
                "terminalVoltageScale": Value::Null,
                "busVoltageScale": Value::Null,
                "shuntResistanceOhm": Value::Null,
                "currentAmplifierGain": Value::Null,
                "bindings": [],
                "memoryLayout": self.configuration["memory"]["layout"].clone(),
                "hardware": {
                    "hw-platform": self.configuration["instances"]["hw-platform"]["parameters"].clone(),
                    "hw-peripherals": self.configuration["instances"]["hw-peripherals"]["parameters"].clone(),
                    "hw-drivers": self.configuration["instances"]["hw-drivers"]["parameters"].clone()
                }
            }]);
            self.configuration["catalog"]["activeDriverId"] = json!("driver-0");
        }
        configuration::migrate_module_ids(&mut self.configuration);
        firmware_policy::initialize(&mut self.configuration);
        crate::speed_feedback::migrate(&mut self.configuration);
        crate::temperature_filters::migrate_unified(&mut self.configuration);

        // Mandatory `angle_delay` inside `电流环`
        {
            let mut children = self.configuration["instances"]["algo-compensator"]["parameters"]
                ["children"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(ad) = children
                .iter_mut()
                .find(|c| c["type"].as_str() == Some("angle_delay"))
            {
                ad["compiled"] = json!(true);
                ad["enabled"] = json!(true);
                ad["routing"]["source"] = json!("feedback.angle");
                if ad["parameters"]["delayCycles"].is_null() {
                    ad["parameters"]["delayCycles"] = json!(1.5);
                }
            } else {
                children.insert(
                    0,
                    json!({
                        "id": "angle_delay",
                        "type": "angle_delay",
                        "name": "角度延迟补偿",
                        "compiled": true,
                        "enabled": true,
                        "routing": { "source": "feedback.angle" },
                        "parameters": { "delayCycles": 1.5, "delayUs": Value::Null }
                    }),
                );
            }
            self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                Value::Array(children);
        }

        // Gate driver is mandatory on every driver board
        if self.configuration["instances"]["hw-drivers"]["parameters"].is_object() {
            self.configuration["instances"]["hw-drivers"]["parameters"]["gateDriverCapability"] =
                json!("present");
            let cur_gate_model = self.configuration["instances"]["hw-drivers"]["parameters"]
                ["gateDriverModel"]
                .as_str()
                .unwrap_or("")
                .trim();
            if cur_gate_model.is_empty() || cur_gate_model == "unselected" {
                self.configuration["instances"]["hw-drivers"]["parameters"]["gateDriverModel"] =
                    json!("discrete");
            }
        }
        sync_encoder_uart_bitrate(&mut self.configuration, None);

        // Sync active actuator motor NTC model onto board `motor-temperature` ADC resource when unset,
        // and migrate legacy `逆变器温度` / `逆变器过温` naming to `驱动板温度` / `驱动板过温`.
        let act_idx = self.active_equipment_index("actuators");
        let motor_ntc = self.configuration["catalog"]["actuators"]
            .as_array()
            .and_then(|a| a.get(act_idx))
            .and_then(|act| act["motor"]["ntcModel"].as_str())
            .filter(|s| !s.is_empty() && *s != "unselected")
            .map(str::to_owned);
        if let Some(res_arr) =
            self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                .as_array_mut()
        {
            for r in res_arr {
                if r["name"].as_str() == Some("逆变器温度") {
                    r["name"] = json!("驱动板温度");
                }
                if let Some(ref ntc) = motor_ntc
                    && (r["id"].as_str() == Some("motor-temperature")
                        || (r["preset"].as_str() == Some("temperature")
                            && r["name"].as_str().is_some_and(|n| n.contains("电机"))))
                {
                    let cur_ntc = r["settings"]["ntcModel"].as_str().unwrap_or("");
                    if cur_ntc.is_empty() || cur_ntc == "unselected" || cur_ntc != ntc {
                        r["settings"]["ntcModel"] = json!(ntc);
                    }
                }
            }
        }
        if let Some(drivers) = self.configuration["catalog"]["drivers"].as_array_mut() {
            for drv in drivers {
                if let Some(res_arr) = drv["hardware"]["hw-peripherals"]["resources"].as_array_mut()
                {
                    for r in res_arr {
                        if r["name"].as_str() == Some("逆变器温度") {
                            r["name"] = json!("驱动板温度");
                        }
                    }
                }
            }
        }
        if let Some(faults) = self.configuration["design"]["faults"].as_array_mut() {
            for f in faults {
                if f["detection"]["kind"].as_str() == Some("inverter_overtemperature") {
                    if f["name"].as_str() == Some("逆变器过温") {
                        f["name"] = json!("驱动板过温");
                    }
                    if let Some(desc) = f["description"].as_str()
                        && desc.contains("逆变器")
                    {
                        f["description"] = json!(desc.replace("逆变器", "驱动板"));
                    }
                }
            }
        }

        // Prune orphaned auto-instantiated sensor bus resources not bound to any enabled sensor/gate driver
        {
            let hw_drv = &self.configuration["instances"]["hw-drivers"]["parameters"];
            let mut active_res_ids = std::collections::BTreeSet::new();
            if hw_drv["encoderCapability"].as_str() == Some("present") {
                for k in ["motorEncoderResource", "outputEncoderResource"] {
                    if let Some(s) = hw_drv[k].as_str().filter(|s| !s.is_empty()) {
                        active_res_ids.insert(s.to_owned());
                    }
                }
            }
            if hw_drv["torqueCapability"].as_str() == Some("present")
                && let Some(s) = hw_drv["torqueSensorResource"]
                    .as_str()
                    .filter(|s| !s.is_empty())
            {
                active_res_ids.insert(s.to_owned());
            }
            if hw_drv["gateDriverCapability"].as_str() == Some("present")
                && hw_drv["gateDriverModel"].as_str().unwrap_or("discrete") != "discrete"
                && let Some(s) = hw_drv["gateDriverResource"]
                    .as_str()
                    .filter(|s| !s.is_empty())
            {
                active_res_ids.insert(s.to_owned());
            }
            if let Some(res_arr) =
                self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                    .as_array_mut()
            {
                res_arr.retain(|r| {
                    let rid = r["id"].as_str().unwrap_or("");
                    let is_auto_bus = rid.starts_with("encoder-bus-")
                        || rid.starts_with("torque-bus-")
                        || rid.starts_with("gate-spi-")
                        || matches!(
                            rid,
                            "gw-uart" | "jg-uart" | "kw-uart" | "xh-uart" | "ld-uart" | "smh-uart" | "drv8353-spi"
                        );
                    !is_auto_bus || active_res_ids.contains(rid)
                });
            }
        }

        // Sync active board equipment power/PWM settings into `hw-peripherals` and mirror `hardware` back onto `catalog.drivers[drv_idx]`
        let drv_idx = self.active_equipment_index("drivers");
        if let Some(drv_mut) = self.configuration["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.get_mut(drv_idx))
        {
            if let Some(bus_v) = drv_mut["busVoltageV"].as_f64().filter(|v| *v > 0.0) {
                let needs_range = drv_mut["busVoltageRangeV"]
                    .as_str()
                    .and_then(|s| s.split_once('-'))
                    .and_then(|(lo, hi)| Some((lo.trim().parse::<f64>().ok()?, hi.trim().parse::<f64>().ok()?)))
                    .is_none_or(|(lo, hi)| hi <= lo);
                if needs_range {
                    let hi = ((bus_v * 1.25).round()).max(60.0);
                    drv_mut["busVoltageRangeV"] = json!(format!("0-{hi}"));
                }
            }
        }
        if let Some(drv) = self.configuration["catalog"]["drivers"]
            .as_array()
            .and_then(|a| a.get(drv_idx))
            .cloned()
        {
            for (drv_k, periph_k) in [
                ("pwmHz", "pwmHz"),
                ("deadtimeNs", "deadtimeNs"),
                ("busVoltageV", "busVoltageV"),
                ("adcBits", "adcBits"),
                ("adcReferenceV", "adcReferenceV"),
                ("currentAmplifierGain", "currentGain"),
            ] {
                if let Some(v) = drv.get(drv_k).filter(|v| !v.is_null()) {
                    self.configuration["instances"]["hw-peripherals"]["parameters"][periph_k] =
                        v.clone();
                }
            }
        }

        self.reconcile_feature_prerequisites();

        // Keep `catalog.drivers[drv_idx].hardware` synchronized with live `hw-*` instance parameters
        let hw_snap = json!({
            "hw-platform": self.configuration["instances"]["hw-platform"]["parameters"],
            "hw-peripherals": self.configuration["instances"]["hw-peripherals"]["parameters"],
            "hw-drivers": self.configuration["instances"]["hw-drivers"]["parameters"],
        });
        if let Some(drv_mut) = self.configuration["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.get_mut(drv_idx))
            && drv_mut["hardware"].is_object()
        {
            drv_mut["hardware"] = hw_snap;
            if let Some(obj) = drv_mut["hardware"]["hw-drivers"].as_object_mut() {
                obj.remove("motorEncoderCapability");
            }
        }
    }

    fn reconcile_feature_prerequisites(&mut self) {
        let hw_drv = &self.configuration["instances"]["hw-drivers"]["parameters"];
        let has_encoder = hw_drv["encoderCapability"].as_str() == Some("present");
        let has_torque = hw_drv["torqueCapability"].as_str() == Some("present");

        // 1. Observer prerequisites (`torque_dob` requires torque sensor)
        if let Some(arr) = self.configuration["instances"]["algo-observer"]["parameters"]["children"]
            .as_array_mut()
        {
            if !has_torque {
                arr.retain(|c| c["type"].as_str() != Some("torque_dob"));
            }
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-observer"]["enabled"] = json!(any_compiled);
        }

        // 2. Filter prerequisites (`load_torque_*` requires torque sensor; dynamic notch also requires encoder)
        if let Some(arr) = self.configuration["instances"]["algo-filter"]["parameters"]["children"]
            .as_array_mut()
        {
            if !has_torque {
                arr.retain(|c| {
                    !matches!(
                        c["type"].as_str(),
                        Some("load_torque_low_pass" | "load_torque_motor_speed_notch")
                    )
                });
            } else if !has_encoder {
                arr.retain(|c| c["type"].as_str() != Some("load_torque_motor_speed_notch"));
            }
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-filter"]["enabled"] = json!(any_compiled);
        }

        // 3. Compensator prerequisites (`friction` requires encoder; `torque_harmonic` & `torque_inertia` require torque sensor)
        let mut has_friction_comp = false;
        let mut has_harmonic_comp = false;
        if let Some(arr) =
            self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                .as_array_mut()
        {
            if !has_encoder {
                arr.retain(|c| c["type"].as_str() != Some("friction"));
            }
            if !has_torque {
                arr.retain(|c| {
                    !matches!(
                        c["type"].as_str(),
                        Some("torque_harmonic" | "torque_inertia")
                    )
                });
            }
            for c in arr.iter() {
                if c["compiled"].as_bool() != Some(false) && c["enabled"].as_bool() != Some(false) {
                    match c["type"].as_str() {
                        Some("friction") => has_friction_comp = true,
                        Some("torque_harmonic") => has_harmonic_comp = true,
                        _ => {}
                    }
                }
            }
            let any_compiled = arr.iter().any(|c| c["compiled"].as_bool() != Some(false));
            self.configuration["instances"]["algo-compensator"]["enabled"] = json!(any_compiled);
            if any_compiled
                && self.configuration["instances"]["algo-compensator"]["runtimeEnabled"].is_null()
            {
                self.configuration["instances"]["algo-compensator"]["runtimeEnabled"] =
                    json!(true);
            }
        }

        // 4. Control loop prerequisites (`torque` requires torque sensor; `position` requires `speed`)
        if let Some(loops) = self.configuration["instances"]["app-control"]["parameters"]
            ["controlLoops"]
            .as_array_mut()
        {
            if !has_torque {
                loops.retain(|v| v.as_str() != Some("torque"));
            }
            let has_speed = loops.iter().any(|v| v.as_str() == Some("speed"));
            if !has_speed {
                loops.retain(|v| v.as_str() != Some("position"));
            }
        }
        crate::control_loops::reconcile_modes(&mut self.configuration);

        // 5. Calibration prerequisites
        for proc_key in ["procedures", "enabledProcedures"] {
            if let Some(procs) = self.configuration["instances"]["app-calibration"]["parameters"]
                [proc_key]
                .as_array_mut()
            {
                procs.retain(|v| match v.as_str() {
                    Some(
                        "electrical_zero"
                        | "nonlinear"
                        | "motor_encoder_nonlinear"
                        | "output_encoder_nonlinear",
                    ) => has_encoder,
                    Some("friction") => has_encoder && has_friction_comp,
                    Some("torque_ripple") => has_torque && has_encoder && has_harmonic_comp,
                    _ => true,
                });
            }
        }
        let has_any_cal = self.configuration["instances"]["app-calibration"]["parameters"]
            ["procedures"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        self.configuration["instances"]["app-calibration"]["enabled"] = json!(has_any_cal);

        // 6. Fault prerequisites & default detection thresholds
        let bad_fault_kinds: std::collections::HashSet<String> = self.configuration["design"]
            ["faults"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["detection"]["kind"].as_str())
            .filter(|k| fault_prerequisite_reason(&self.configuration, k).is_some())
            .map(str::to_owned)
            .collect();
        if !bad_fault_kinds.is_empty()
            && let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
        {
            faults.retain(|f| {
                f["detection"]["kind"]
                    .as_str()
                    .is_none_or(|k| !bad_fault_kinds.contains(k))
            });
        }
        firmware_policy::migrate_configuration(&mut self.configuration);
        populate_default_fault_thresholds(&mut self.configuration);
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
        if let Some(tasks) = self
            .configuration
            .pointer_mut("/design/schedule/tasks")
            .and_then(Value::as_array_mut)
        {
            tasks.retain(|t| t["id"].as_str() != Some("sound"));
        }
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
        self.revision += 1;
        self.sync_local_daemons();
    }

    fn sync_local_daemons(&self) {
        let name = self.configuration["name"].as_str().unwrap_or("project");
        let out_dir = paths::project_output(name, self.project_path.as_deref());
        let view = crate::build_view(&self.configuration);
        let mut inline_link = rtlink_profile::build_rtlink_profile(&view, None);
        inline_link["baseDir"] = json!(out_dir.display().to_string());
        let inline_scope = crate::rtscope_profile::build_rtscope_profile(&view);
        rtlink_profile::notify_local_daemons(None, Some(&inline_link), None, Some(&inline_scope));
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
        let sector_range_mode =
            mcu_def["memory"]["flashRules"]["firmwareSelection"].as_str() == Some("sector_range")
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
        let sdk_ready = !sdk_path.is_empty()
            || Path::new(&codebase_path).is_dir()
            || !platform_id.is_empty();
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
            let child = self.configuration["instances"]["algo-compensator"]["parameters"]
                ["children"]
                .as_array()
                .and_then(|arr| arr.iter().find(|c| c["type"].as_str() == Some("angle_delay")));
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
            let child = self.configuration["instances"]["algo-compensator"]["parameters"]
                ["children"]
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
            let procs: Vec<&str> = self.configuration["instances"]["app-calibration"]
                ["parameters"]["procedures"]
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
        let board_ntc_model = self.configuration["instances"]["hw-peripherals"]["parameters"]
            ["resources"]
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
        let communication_selection = {
            let comm = &self.configuration["instances"]["app-communication"];
            if comm["enabled"].as_bool() == Some(true) {
                let b = comm["parameters"]["bus"]
                    .as_str()
                    .filter(|s| !s.is_empty() && *s != "unselected")
                    .unwrap_or("canfd");
                json!([b])
            } else {
                json!([])
            }
        };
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
            if mod_id != "algo-observer"
                && let Some(params) = module["params"].as_array()
            {
                for param in params {
                    let key = param["key"].as_str().unwrap_or("");
                    if key.is_empty() {
                        continue;
                    }
                    let force_show =
                        mod_id == "app-communication" && matches!(key, "bus" | "protocol");
                    let vis_ok = if matches!(mod_id, "app-state" | "algo-current" | "algo-observer")
                    {
                        crate::project::runtime_configuration::parameter_visible(
                            &self.configuration,
                            mod_id,
                            param,
                        )
                    } else {
                        configuration::field_visible(param, vis_ctx)
                    };
                    if !force_show && !vis_ok {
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
                    let mut localized = localize_param_schema(mod_id, key, param, inst_params);
                    if mod_id == "algo-current" && key == "angleSource" {
                        let hw_drv_p = &self.configuration["instances"]["hw-drivers"]["parameters"];
                        let has_motor_enc =
                            hw_drv_p["encoderCapability"].as_str() == Some("present");
                        let obs_inst = &self.configuration["instances"]["algo-observer"];
                        let has_sensorless = obs_inst["enabled"].as_bool() == Some(true)
                            && obs_inst["parameters"]["children"]
                                .as_array()
                                .is_some_and(|arr| {
                                    arr.iter().any(|c| {
                                        matches!(c["type"].as_str(), Some("flux" | "smo"))
                                    })
                                });
                        let active_sensorless = obs_inst["parameters"]["sensorlessObserver"]
                            .as_str()
                            .filter(|s| matches!(*s, "flux" | "smo"))
                            .unwrap_or("flux");
                        if matches!(
                            localized["value"].as_str(),
                            Some("flux" | "smo" | "observer")
                        ) {
                            localized["value"] = json!(active_sensorless);
                        }
                        localized["options"] = json!([
                            { "value": "forced", "label": "强拖", "note": "" },
                            {
                                "value": "encoder",
                                "label": "编码器",
                                "note": "",
                                "disabled": !has_motor_enc,
                                "disabledReason": if has_motor_enc { "" } else { "需先在执行器中配置电机编码器" }
                            },
                            {
                                "value": active_sensorless,
                                "label": "无感",
                                "note": "",
                                "disabled": !has_sensorless,
                                "disabledReason": if has_sensorless { "" } else { "需先在观测器中添加无感控制" }
                            }
                        ]);
                    }
                    visible_params.push(localized);
                }
            }
            if mod_id == "app-calibration" {
                let pol = &self.configuration["firmwarePolicy"];
                for (ui_key, pol_key, lbl, def_val) in [
                    ("electricalZeroStartS", "calibrationStartS", "启动时间", 1.2),
                    ("electricalZeroRampS", "calibrationRampS", "电流斜坡", 1.0),
                    ("electricalZeroSweepS", "calibrationSweepS", "扫角时间", 1.0),
                    ("electricalZeroHoldS", "calibrationHoldS", "保持时间", 1.0),
                ] {
                    let v = pol[pol_key].as_f64().unwrap_or(def_val);
                    visible_params.push(json!({
                        "key": ui_key,
                        "pointer": format!("/firmwarePolicy/{pol_key}"),
                        "label": lbl,
                        "description": "电角度零位强拖扫角阶段时间",
                        "type": "number",
                        "unit": "s",
                        "min": 0.01,
                        "exclusiveMin": false,
                        "max": 30.0,
                        "value": v,
                        "options": []
                    }));
                }
            }
            if mod_id == "app-control" {
                let pos_fb = inst_params["positionFeedback"].as_str().unwrap_or("");
                if matches!(pos_fb, "motor_reduction" | "output_encoder") {
                    let sf = crate::speed_feedback::settings(&self.configuration, pos_fb);
                    let sf_method = sf["method"]
                        .as_str()
                        .filter(|m| matches!(*m, "pll" | "difference"))
                        .map(|m| json!(m))
                        .unwrap_or(Value::Null);
                    visible_params.push(json!({
                        "key": "speedFeedbackMethod",
                        "pointer": format!("/instances/app-control/parameters/speedFeedback/{pos_fb}/method"),
                        "label": "速度计算方式",
                        "description": "从编码器位置解算速度反馈的滤波器或观测器方式",
                        "type": "select",
                        "unit": "",
                        "min": Value::Null,
                        "exclusiveMin": false,
                        "max": Value::Null,
                        "value": sf_method,
                        "options": [
                            { "value": "pll", "label": "锁相环", "note": "" },
                            { "value": "difference", "label": "角度差分+滤波", "note": "" }
                        ]
                    }));
                    if sf["method"].as_str() == Some("pll") {
                        visible_params.push(json!({
                            "key": "speedFeedbackBandwidthHz",
                            "pointer": format!("/instances/app-control/parameters/speedFeedback/{pos_fb}/bandwidthHz"),
                            "label": "锁相环带宽",
                            "description": "速度解算锁相环带宽频率",
                            "type": "number",
                            "unit": "Hz",
                            "min": 0.0,
                            "exclusiveMin": true,
                            "max": Value::Null,
                            "value": sf["bandwidthHz"],
                            "options": []
                        }));
                    } else if sf["method"].as_str() == Some("difference") {
                        visible_params.push(json!({
                            "key": "speedFeedbackFilterHz",
                            "pointer": format!("/instances/app-control/parameters/speedFeedback/{pos_fb}/filterHz"),
                            "label": "速度滤波截止频率",
                            "description": "角度差分速度低通滤波截止频率",
                            "type": "number",
                            "unit": "Hz",
                            "min": 0.0,
                            "exclusiveMin": true,
                            "max": Value::Null,
                            "value": sf["filterHz"],
                            "options": []
                        }));
                    }
                }
            }
            if mod_id == "algo-current" {
                let ad_cycles = self.configuration["instances"]["algo-compensator"]["parameters"]
                    ["children"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|c| c["type"].as_str() == Some("angle_delay")))
                    .and_then(|c| c["parameters"]["delayCycles"].as_f64())
                    .unwrap_or(1.5);
                visible_params.push(json!({
                    "key": "angleDelayCycles",
                    "op": "set_angle_delay",
                    "pointer": "",
                    "label": "角度延迟补偿",
                    "description": "按控制周期补偿采样与调制之间的电角度延迟",
                    "type": "number",
                    "unit": "周期",
                    "min": 0.0,
                    "exclusiveMin": false,
                    "max": Value::Null,
                    "value": ad_cycles,
                    "options": []
                }));
            }

            // Collect localized child blocks (for algo-filter, algo-compensator, algo-observer, algo-current, etc.)
            let mut child_items = Vec::new();
            if let Some(children) = inst_params["children"].as_array() {
                for (c_idx, child) in children.iter().enumerate() {
                    if child["compiled"].as_bool() == Some(false) {
                        continue;
                    }
                    let kind = child["type"].as_str().unwrap_or("");
                    if mod_id == "algo-compensator"
                        && matches!(kind, "angle_delay" | "current_calibration")
                    {
                        continue;
                    }
                    if mod_id == "algo-observer" && matches!(kind, "flux" | "smo") {
                        continue;
                    }
                    let c_def = configuration::child_definition(mod_id, kind);
                    let c_title = {
                        let schema_t = configuration::label(&c_def["title"]).to_owned();
                        if !schema_t.is_empty() {
                            schema_t
                        } else {
                            child["name"].as_str().unwrap_or(kind).to_owned()
                        }
                    };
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
                        "compiled": true,
                        "enabled": true,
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
                if ptr == "/instances/algo-observer/parameters/sensorlessObserver"
                    && let Some(kind) = val.as_str()
                {
                    crate::sensorless::select(&mut self.configuration, kind)?;
                } else {
                    set_json_pointer(&mut self.configuration, ptr, val.clone());
                    if let Some(mirror_key) = dual_encoder_mirror_target(ptr) {
                        let mirror_ptr = format!("/instances/hw-drivers/parameters/{mirror_key}");
                        set_json_pointer(&mut self.configuration, &mirror_ptr, val);
                    }
                }
                self.normalize_current();
            }
            "set_observer_selections" => {
                if let Some(arr) = params["selections"].as_array() {
                    let want_sl = arr.iter().any(|v| v.as_str() == Some("sensorless"));
                    let want_dob = arr.iter().any(|v| v.as_str() == Some("torque_dob"));
                    let cur_sl = crate::sensorless::selection(&mut self.configuration).to_owned();
                    if want_sl && cur_sl == "none" {
                        let pref = self.configuration["instances"]["algo-observer"]["parameters"]
                            ["sensorlessObserver"]
                            .as_str()
                            .filter(|s| matches!(*s, "flux" | "smo"))
                            .unwrap_or("flux")
                            .to_owned();
                        crate::sensorless::select(&mut self.configuration, &pref)?;
                    } else if !want_sl && cur_sl != "none" {
                        crate::sensorless::select(&mut self.configuration, "none")?;
                    }

                    let mut children = self.configuration["instances"]["algo-observer"]
                        ["parameters"]["children"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    let has_dob = children.iter().any(|c| {
                        c["type"].as_str() == Some("torque_dob")
                            && c["compiled"].as_bool() != Some(false)
                    });
                    if want_dob && !has_dob {
                        if let Some(existing) = children
                            .iter_mut()
                            .find(|c| c["type"].as_str() == Some("torque_dob"))
                        {
                            existing["compiled"] = json!(true);
                            existing["enabled"] = json!(true);
                        } else {
                            let def = configuration::child_definition("algo-observer", "torque_dob");
                            let mut tpl = def["template"].clone();
                            tpl["compiled"] = json!(true);
                            tpl["enabled"] = json!(true);
                            children.push(tpl);
                        }
                    } else if !want_dob {
                        children.retain(|c| c["type"].as_str() != Some("torque_dob"));
                    }
                    let any_compiled =
                        children.iter().any(|c| c["compiled"].as_bool() != Some(false));
                    self.configuration["instances"]["algo-observer"]["parameters"]["children"] =
                        Value::Array(children);
                    self.configuration["instances"]["algo-observer"]["enabled"] =
                        json!(any_compiled);
                    self.configuration["instances"]["algo-observer"]["runtimeEnabled"] =
                        json!(any_compiled);
                    self.normalize_current();
                }
            }
            "set_sensorless_param" => {
                if let Some(kind) = params["value"].as_str() {
                    crate::sensorless::select(&mut self.configuration, kind)?;
                    self.normalize_current();
                }
            }
            "set_sensorless_child_param" => {
                if let (Some(key), Some(val)) = (params["key"].as_str(), params["value"].as_f64()) {
                    let sl_kind =
                        crate::sensorless::selection(&self.configuration).to_owned();
                    let target_kind = if matches!(sl_kind.as_str(), "flux" | "smo") {
                        sl_kind
                    } else {
                        "flux".to_owned()
                    };
                    if let Some(children) = self.configuration["instances"]["algo-observer"]
                        ["parameters"]["children"]
                        .as_array_mut()
                        && let Some(ch) = children
                            .iter_mut()
                            .find(|c| c["type"].as_str() == Some(target_kind.as_str()))
                    {
                        ch["parameters"][key] = json!(val.max(1e-6));
                    }
                    self.normalize_current();
                }
            }
            "set_encoder_bitrate" => {
                if let Some(bps_f) = params["bitrate"].as_f64() {
                    let bps = (bps_f.round() as u64).clamp(300, 50_000_000);
                    sync_encoder_uart_bitrate(&mut self.configuration, Some(bps));
                    self.normalize_current();
                }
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
                    let prev_drv_params =
                        self.configuration["instances"]["hw-drivers"]["parameters"].clone();
                    let had_enc = prev_drv_params["encoderCapability"].as_str() == Some("present");
                    let presets = configuration::catalog()["boardPresets"]
                        .as_array()
                        .cloned()
                        .unwrap_or_else(|| configuration::load_presets("boards"));
                    if let Some(found) = presets
                        .into_iter()
                        .find(|b| b["id"].as_str() == Some(target_id))
                    {
                        let mut drv = configuration::localized(found["driver"].clone());
                        drv["id"] = json!(target_id);
                        drv["name"] = found["name"].clone();
                        let mcu = drv["mcu"].as_str().unwrap_or("HPM5E3Y").to_owned();
                        let mcu_def = configuration::mcu_definition(&mcu);
                        self.configuration["target"] = json!({
                            "vendor": drv["vendor"],
                            "mcu": mcu,
                            "board": drv["board"]
                        });
                        if drv["hardware"].is_object() {
                            for m in ["hw-platform", "hw-peripherals", "hw-drivers"] {
                                if drv["hardware"][m].is_object() {
                                    self.configuration["instances"][m]["parameters"] =
                                        drv["hardware"][m].clone();
                                }
                            }
                        }
                        if mcu_def["memory"].is_object() {
                            self.configuration["memory"] =
                                configuration::localized(mcu_def["memory"].clone());
                            self.configuration["memory"]["layout"]["board"] = drv["board"].clone();
                            self.configuration["memory"]["layout"]["mcu"] = json!(mcu);
                            self.configuration["memory"]["placementMode"] = json!("layers");
                            if target_id == "neo" {
                                self.configuration["memory"]["placements"] = json!({
                                    "parameters": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector1"],
                                        "budgetKiB": Value::Null
                                    },
                                    "motion-calibration": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector2"],
                                        "budgetKiB": Value::Null
                                    },
                                    "fault-records": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector3"],
                                        "budgetKiB": Value::Null
                                    },
                                    "hw": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector4"],
                                        "budgetKiB": Value::Null
                                    },
                                    "algo": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector5"],
                                        "budgetKiB": Value::Null
                                    },
                                    "app": {
                                        "bankId": "internal-flash-1",
                                        "sectorIds": ["bank1-sector6"],
                                        "budgetKiB": Value::Null
                                    }
                                });
                            } else {
                                ensure_layered_flash_placements(&mut self.configuration);
                            }
                        }
                        let boot_core = mcu_def["cores"]
                            .as_array()
                            .and_then(|a| a.first())
                            .and_then(|c| c["id"].as_str())
                            .unwrap_or("rv32");
                        let mut exec = configuration::Configuration::empty().0["execution"].clone();
                        exec["mcu"] = json!(mcu);
                        exec["bootCore"] = json!(boot_core);
                        if let Some(assigns) = exec["assignments"].as_object_mut() {
                            for v in assigns.values_mut() {
                                *v = json!(boot_core);
                            }
                        }
                        self.configuration["execution"] = exec;
                        self.configuration["build"]["compiler"] = json!(if mcu.starts_with("STM32H7") {
                            "armclang"
                        } else {
                            "gcc"
                        });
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
                        if mcu.starts_with("STM32H7") {
                            let cur_bus = self.configuration["instances"]["app-communication"]
                                ["parameters"]["bus"]
                                .as_str()
                                .unwrap_or("");
                            if cur_bus.is_empty() || cur_bus == "unselected" || cur_bus == "canfd" {
                                self.configuration["instances"]["app-communication"]["enabled"] =
                                    json!(true);
                                self.configuration["instances"]["app-communication"]
                                    ["runtimeEnabled"] = json!(true);
                                let comm = &mut self.configuration["instances"]
                                    ["app-communication"]["parameters"];
                                comm["bus"] = json!("shared_memory");
                                comm["protocol"] = json!("neo_shared_memory");
                                comm["protocolBusId"] = json!("ethercat");
                                comm["buses"] = json!([{
                                    "id": "ethercat",
                                    "name": "共享内存",
                                    "transport": "shared_memory",
                                    "protocol": "neo_shared_memory"
                                }]);
                                self.configuration["design"]["protocol"]["transport"] =
                                    json!("shared_memory");
                            }
                            self.configuration["instances"]["algo-modulation"]["parameters"]
                                ["dutyMin"] = json!(0.04);
                        }
                        crate::cache_policy::initialize(&mut self.configuration);

                        let idx = self.active_equipment_index("drivers");
                        if let Some(arr) = self.configuration["catalog"]["drivers"].as_array_mut() {
                            if idx < arr.len() {
                                arr[idx] = drv;
                            } else {
                                arr.push(drv);
                            }
                        }
                        self.configuration["catalog"]["activeDriverId"] = json!(target_id);
                        if let Some(asms) =
                            self.configuration["catalog"]["assemblies"].as_array_mut()
                        {
                            for a in asms {
                                a["driverId"] = json!(target_id);
                            }
                        }

                        if had_enc
                            && let (Some(prev_obj), Some(cur_obj)) = (
                                prev_drv_params.as_object(),
                                self.configuration["instances"]["hw-drivers"]["parameters"]
                                    .as_object_mut(),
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
                        let mut asset = if found["asset"].is_object() {
                            found["asset"].clone()
                        } else {
                            found
                        };
                        asset["id"] = json!(target_id);
                        let neo_board_cfg = asset.get("neoBoard").cloned().unwrap_or(Value::Null);
                        if let Some(obj) = asset.as_object_mut() {
                            obj.remove("neoBoard");
                        }
                        let preset_tq_sensor = asset["sensors"]["torque"]
                            .as_str()
                            .unwrap_or("")
                            .to_ascii_uppercase();
                        let act_rated_i = asset["motor"]["ratedCurrentA"].as_f64();
                        let act_max_i = asset["motor"]["maxCurrentA"].as_f64();
                        let act_max_out_t = asset["reducer"]["maxOutputTorqueNm"].as_f64();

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
                        self.configuration["catalog"]["activeActuatorId"] = json!(target_id);
                        if let Some(asms) =
                            self.configuration["catalog"]["assemblies"].as_array_mut()
                        {
                            for a in asms {
                                a["actuatorId"] = json!(target_id);
                            }
                        }

                        // Auto-pair NEO hardware peripherals, current sensing, gate driver, and sensors on STM32H745
                        if target_id.starts_with("neo_") {
                            let has_tq = matches!(preset_tq_sensor.as_str(), "LD" | "KW" | "SMH");
                            if has_tq
                                && let Some(max_t) =
                                    act_max_out_t.filter(|v| v.is_finite() && *v > 0.0)
                            {
                                self.configuration["instances"]["app-control"]["parameters"]
                                    ["torqueLimitNm"] = json!(max_t);
                            }
                            let is_stm32h7 = self.configuration["target"]["mcu"]
                                .as_str()
                                .is_some_and(|m| m.starts_with("STM32H7"));
                            if is_stm32h7 && neo_board_cfg.is_object() {
                                let shunt = neo_board_cfg["shuntResistanceOhm"]
                                    .as_f64()
                                    .unwrap_or(0.0025);
                                let amp_gain = neo_board_cfg["currentAmplifierGain"]
                                    .as_f64()
                                    .unwrap_or(10.0);
                                let scale_a = neo_board_cfg["phaseCurrentScale"]
                                    .as_f64()
                                    .unwrap_or_else(|| 1.0 / (shunt * amp_gain));
                                let cur_gain = 1.0 / scale_a;
                                let gate_kind = neo_board_cfg["gateDriver"]
                                    .as_str()
                                    .unwrap_or("discrete");

                                let drv_idx = self.active_equipment_index("drivers");
                                if let Some(drv) = self.configuration["catalog"]["drivers"]
                                    .as_array_mut()
                                    .and_then(|a| a.get_mut(drv_idx))
                                {
                                    drv["shuntResistanceOhm"] = json!(shunt);
                                    drv["currentAmplifierGain"] = json!(amp_gain);
                                    drv["phaseCurrentScale"] = json!(scale_a);
                                    if drv["busVoltageMinV"].is_null() {
                                        drv["busVoltageMinV"] = json!(18.0);
                                    }
                                    if drv["busVoltageMaxV"].is_null() {
                                        drv["busVoltageMaxV"] = json!(60.0);
                                    }
                                    if let Some(ri) = act_rated_i {
                                        drv["ratedCurrentA"] = json!(ri);
                                    }
                                    if let Some(mi) = act_max_i {
                                        drv["maxCurrentA"] = json!(mi);
                                    }
                                }
                                self.configuration["instances"]["hw-peripherals"]["parameters"]
                                    ["currentGain"] = json!(cur_gain);
                                if let Some(res_arr) = self.configuration["instances"]
                                    ["hw-peripherals"]["parameters"]["resources"]
                                    .as_array_mut()
                                {
                                    for r in res_arr.iter_mut() {
                                        if r["preset"].as_str() == Some("phase-current") {
                                            r["settings"]["currentGain"] = json!(cur_gain);
                                        }
                                    }
                                    res_arr.retain(|r| {
                                        !matches!(
                                            r["id"].as_str(),
                                            Some(
                                                "GATE_ENABLE"
                                                    | "GATE_DISABLE"
                                                    | "drv8353-spi"
                                                    | "ld-uart"
                                                    | "kw-uart"
                                                    | "smh-uart"
                                            )
                                        )
                                    });
                                    if gate_kind == "DRV8353S" {
                                        res_arr.push(json!({
                                            "id": "GATE_ENABLE",
                                            "name": "门极使能",
                                            "kind": "gpio",
                                            "instance": "GPIO",
                                            "pins": { "IO": "PE1" },
                                            "settings": { "direction": "output", "pull": "none", "initialLevel": "low" }
                                        }));
                                        res_arr.push(json!({
                                            "id": "drv8353-spi",
                                            "name": "DRV8353",
                                            "kind": "spi",
                                            "instance": "SPI2",
                                            "pins": { "SCK": "PB13", "MISO": "PB14", "MOSI": "PB15", "NSS": "PB12" },
                                            "settings": { "clockHz": 1562500, "mode": "1", "wordBits": 16 }
                                        }));
                                    } else {
                                        res_arr.push(json!({
                                            "id": "GATE_DISABLE",
                                            "name": "门极禁止",
                                            "kind": "gpio",
                                            "instance": "GPIO",
                                            "pins": { "IO": "PE1" },
                                            "settings": { "direction": "output", "pull": "none", "initialLevel": "high" }
                                        }));
                                    }
                                    match preset_tq_sensor.as_str() {
                                        "LD" => res_arr.push(json!({
                                            "id": "ld-uart",
                                            "name": "蓝点力矩传感器",
                                            "kind": "uart",
                                            "instance": "USART3",
                                            "pins": { "TX": "PD8", "RX": "PD9", "DE": "PD12" },
                                            "settings": { "bitrate": 256000, "physical": "rs485", "parity": "none", "stopBits": "1" }
                                        })),
                                        "KW" => res_arr.push(json!({
                                            "id": "kw-uart",
                                            "name": "坤维力矩传感器",
                                            "kind": "uart",
                                            "instance": "USART3",
                                            "pins": { "TX": "PD8", "RX": "PD9", "DE": "PD12" },
                                            "settings": { "bitrate": 256000, "physical": "rs485", "parity": "none", "stopBits": "1" }
                                        })),
                                        "SMH" => res_arr.push(json!({
                                            "id": "smh-uart",
                                            "name": "三木禾力矩传感器",
                                            "kind": "uart",
                                            "instance": "USART3",
                                            "pins": { "TX": "PD8", "RX": "PD9", "DE": "PD12" },
                                            "settings": { "bitrate": 2500000, "physical": "rs485", "parity": "none", "stopBits": "1" }
                                        })),
                                        _ => {}
                                    }
                                }

                                let hw_drv = &mut self.configuration["instances"]["hw-drivers"]
                                    ["parameters"];
                                hw_drv["encoderCapability"] = json!("present");
                                hw_drv["outputEncoderCapability"] = json!("present");
                                if gate_kind == "DRV8353S" {
                                    hw_drv["gateDriverCapability"] = json!("present");
                                    hw_drv["gateDriverModel"] = json!("DRV8353S");
                                    hw_drv["gateDriverEnablePin"] = json!("PE1");
                                    hw_drv["gateDriverEnableLevel"] = json!("high");
                                    hw_drv["gateDriverInterface"] = json!("spi");
                                    hw_drv["gateDriverResource"] = json!("drv8353-spi");
                                    hw_drv["gateDriverBitrate"] = json!(1562500);
                                    hw_drv["gateDriverSourceHighMa"] = json!("1000");
                                    hw_drv["gateDriverSinkHighMa"] = json!("2000");
                                    hw_drv["gateDriverSourceLowMa"] = json!("1000");
                                    hw_drv["gateDriverSinkLowMa"] = json!("2000");
                                    hw_drv["gateDriverDeadtimeNs"] = json!("100");
                                    hw_drv["gateDriverVdsMv"] = json!("600");
                                    hw_drv["gateDriverDeglitchUs"] = json!("2");
                                } else {
                                    hw_drv["gateDriverCapability"] = json!("present");
                                    hw_drv["gateDriverModel"] = json!("discrete");
                                    hw_drv["gateDriverEnablePin"] = json!("PE1");
                                    hw_drv["gateDriverEnableLevel"] = json!("low");
                                    hw_drv["gateDriverInterface"] = json!("unselected");
                                    hw_drv["gateDriverResource"] = json!("");
                                    hw_drv["gateDriverSourceHighMa"] = json!("unselected");
                                    hw_drv["gateDriverSinkHighMa"] = json!("unselected");
                                    hw_drv["gateDriverSourceLowMa"] = json!("unselected");
                                    hw_drv["gateDriverSinkLowMa"] = json!("unselected");
                                }
                                match preset_tq_sensor.as_str() {
                                    "LD" => {
                                        let default_ld_gain = match target_id {
                                            "neo_55h_ld" => 0.9559,
                                            "neo_65h_ld" => 1.22,
                                            "neo_75h_ld" => -1.1939,
                                            _ => 1.0,
                                        };
                                        let tq_gain = neo_board_cfg["torqueSensorGain"]
                                            .as_f64()
                                            .unwrap_or(default_ld_gain);
                                        hw_drv["torqueCapability"] = json!("present");
                                        hw_drv["torqueSensorModel"] = json!("MC_TOR_SENSOR_LD");
                                        hw_drv["torqueSensorInterface"] = json!("rs485");
                                        hw_drv["torqueSensorResource"] = json!("ld-uart");
                                        hw_drv["torqueSensorBitrate"] = json!(256000);
                                        hw_drv["torqueSensorTiming"] = json!("periodic");
                                        hw_drv["torqueSensorUnit"] = json!("nm");
                                        hw_drv["torqueSensorGain"] = json!(tq_gain);
                                    }
                                    "KW" => {
                                        let tq_gain = neo_board_cfg["torqueSensorGain"]
                                            .as_f64()
                                            .unwrap_or(-1.0);
                                        hw_drv["torqueCapability"] = json!("present");
                                        hw_drv["torqueSensorModel"] = json!("MC_TOR_SENSOR_KW");
                                        hw_drv["torqueSensorInterface"] = json!("rs485");
                                        hw_drv["torqueSensorResource"] = json!("kw-uart");
                                        hw_drv["torqueSensorBitrate"] = json!(256000);
                                        hw_drv["torqueSensorTiming"] = json!("periodic");
                                        hw_drv["torqueSensorUnit"] = json!("nm");
                                        hw_drv["torqueSensorGain"] = json!(tq_gain);
                                    }
                                    "SMH" => {
                                        let tq_gain = neo_board_cfg["torqueSensorGain"]
                                            .as_f64()
                                            .unwrap_or(-1.0);
                                        hw_drv["torqueCapability"] = json!("present");
                                        hw_drv["torqueSensorModel"] = json!("MC_TOR_SENSOR_SMH");
                                        hw_drv["torqueSensorInterface"] = json!("rs485");
                                        hw_drv["torqueSensorResource"] = json!("smh-uart");
                                        hw_drv["torqueSensorBitrate"] = json!(2500000);
                                        hw_drv["torqueSensorTiming"] = json!("periodic");
                                        hw_drv["torqueSensorUnit"] = json!("nm");
                                        hw_drv["torqueSensorGain"] = json!(tq_gain);
                                    }
                                    _ => {
                                        hw_drv["torqueCapability"] = json!("absent");
                                        hw_drv["torqueSensorModel"] = json!("none");
                                        hw_drv["torqueSensorInterface"] = json!("unselected");
                                        hw_drv["torqueSensorResource"] = json!("");
                                        hw_drv["torqueSensorBitrate"] = Value::Null;
                                    }
                                }
                            }

                            let has_tq = matches!(preset_tq_sensor.as_str(), "LD" | "KW" | "SMH");

                            // Populate blank-project defaults if still unset ("unselected" / null)
                            let cur_mod = &mut self.configuration["instances"]["algo-modulation"]
                                ["parameters"];
                            if matches!(cur_mod["method"].as_str(), None | Some("" | "unselected"))
                            {
                                cur_mod["method"] = json!("svpwm");
                            }
                            if cur_mod["dutyMin"].is_null() {
                                cur_mod["dutyMin"] = json!(0.04);
                            }
                            if cur_mod["dutyMax"].is_null() {
                                cur_mod["dutyMax"] = json!(0.99);
                            }

                            let cur_loop =
                                &mut self.configuration["instances"]["algo-current"]["parameters"];
                            if cur_loop["bandwidthHz"].is_null() {
                                cur_loop["bandwidthHz"] = json!(1000.0);
                            }
                            if matches!(
                                cur_loop["angleSource"].as_str(),
                                None | Some("" | "unselected" | "forced")
                            ) {
                                cur_loop["angleSource"] = json!("encoder");
                            }

                            let st_p =
                                &mut self.configuration["instances"]["app-state"]["parameters"];
                            if matches!(
                                st_p["stateMachine"].as_str(),
                                None | Some("" | "unselected")
                            ) {
                                st_p["stateMachine"] = json!("cia402");
                                st_p["cia402Modes"] = json!([
                                    "pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc", "hm"
                                ]);
                                st_p["profileVelocityRadS"] = json!(0.3);
                                st_p["profileAccelerationRadS2"] = json!(0.5);
                                st_p["profileDecelerationRadS2"] = json!(1.0);
                                st_p["profileTorqueSlopeNmS"] = json!(0.5);
                                st_p["profilePositionWindowRad"] = json!(0.02);
                                st_p["profileVelocityWindowRadS"] = json!(0.03);
                                st_p["profileTorqueWindowNm"] = json!(0.03);
                                st_p["profileTargetTimeMs"] = json!(100);
                                st_p["homeOffsetRad"] = json!(0.0);
                                st_p["homingMethod"] = json!("37");
                            } else if matches!(
                                st_p["homingMethod"].as_str(),
                                None | Some("" | "unselected")
                            ) {
                                st_p["homeOffsetRad"] = json!(0.0);
                                st_p["homingMethod"] = json!("37");
                            }

                            if let Some(tasks) = self
                                .configuration
                                .pointer_mut("/design/schedule/tasks")
                                .and_then(Value::as_array_mut)
                            {
                                for task in tasks.iter_mut() {
                                    let tid = task["id"].as_str().unwrap_or("");
                                    if tid == "current" {
                                        continue;
                                    }
                                    if task["frequencyHz"]
                                        .as_f64()
                                        .filter(|v| *v >= 1.0)
                                        .is_none()
                                    {
                                        task["frequencyHz"] = json!(1000);
                                    }
                                }
                            }

                            // Sync controlLoops with torque sensor presence
                            let ctrl = &mut self.configuration["instances"]["app-control"]
                                ["parameters"];
                            if !has_tq {
                                if let Some(obj) = ctrl.as_object_mut() {
                                    obj.remove("torqueLimitNm");
                                }
                            }
                            if ctrl["outerHz"].as_f64().filter(|v| *v >= 1.0).is_none() {
                                ctrl["outerHz"] = json!(1000);
                            }
                            if ctrl["speedKp"].is_null() {
                                ctrl["speedKp"] = json!(5.0);
                            }
                            if ctrl["speedKi"].is_null() {
                                ctrl["speedKi"] = json!(10.0);
                            }
                            if ctrl["speedKd"].is_null() {
                                ctrl["speedKd"] = json!(0.0);
                            }
                            if ctrl["positionKp"].is_null() {
                                ctrl["positionKp"] = json!(5.0);
                            }
                            if ctrl["pdKp"].is_null() {
                                ctrl["pdKp"] = json!(2.0);
                            }
                            if ctrl["pdKd"].is_null() {
                                ctrl["pdKd"] = json!(0.2);
                            }
                            if matches!(
                                ctrl["speedFeedback"]["motor_reduction"]["method"].as_str(),
                                None | Some("" | "unselected")
                            ) || ctrl["speedFeedback"]["motor_reduction"]["bandwidthHz"]
                                .as_f64()
                                .filter(|v| *v > 0.0)
                                .is_none()
                            {
                                ctrl["speedFeedback"]["motor_reduction"] = json!({
                                    "method": "pll",
                                    "bandwidthHz": 50,
                                    "filterHz": Value::Null
                                });
                            }
                            if has_tq {
                                ctrl["controlLoops"] =
                                    json!(["torque", "speed", "position", "pd"]);
                                if ctrl["torqueKt"].is_null() {
                                    ctrl["torqueKt"] = json!(1.0);
                                }
                                if ctrl["torqueKs"].is_null() {
                                    ctrl["torqueKs"] = json!(0.0);
                                }
                                if ctrl["torqueKv"].is_null() {
                                    ctrl["torqueKv"] = json!(30.0);
                                }
                            } else {
                                ctrl["controlLoops"] = json!(["speed", "position", "pd"]);
                            }
                            if ctrl["positionFeedback"].as_str().unwrap_or("").is_empty()
                                || ctrl["positionFeedback"].as_str() == Some("unselected")
                            {
                                ctrl["positionFeedback"] = json!("motor_reduction");
                            }

                            // Ensure algo-observer has motor_pll & flux (required for encoder nonlinearity calibration) + torque_dob iff has_tq
                            self.configuration["instances"]["algo-observer"]["enabled"] =
                                json!(true);
                            self.configuration["instances"]["algo-observer"]["runtimeEnabled"] =
                                json!(true);
                            let mut obs_children = self.configuration["instances"]["algo-observer"]
                                ["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if !has_tq {
                                obs_children
                                    .retain(|c| c["type"].as_str() != Some("torque_dob"));
                            }
                            if !obs_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("motor_pll"))
                            {
                                obs_children.push(json!({
                                    "id": "motor_pll",
                                    "type": "motor_pll",
                                    "name": "电机速度锁相环",
                                    "compiled": true,
                                    "enabled": true,
                                    "parameters": { "bandwidthHz": 50 }
                                }));
                            }
                            if has_tq
                                && !obs_children
                                    .iter()
                                    .any(|c| c["type"].as_str() == Some("torque_dob"))
                            {
                                obs_children.push(json!({
                                    "id": "torque_dob",
                                    "type": "torque_dob",
                                    "name": "负载力矩扰动观测器",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": {},
                                    "parameters": { "cutoffHz": 10, "gain": 1, "limitNm": 30, "slewNmS": 128 }
                                }));
                            }
                            if !obs_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("flux"))
                            {
                                obs_children.push(json!({
                                    "id": "flux",
                                    "type": "flux",
                                    "name": "磁链观测器",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": {},
                                    "parameters": { "pllBandwidthHz": 50 }
                                }));
                            }
                            self.configuration["instances"]["algo-observer"]["parameters"]
                                ["children"] = Value::Array(obs_children);
                            self.configuration["instances"]["algo-observer"]["parameters"]
                                ["speedOutput"] = json!("motor_pll.speed");

                            // Ensure algo-compensator has friction + angle_delay (+ torque_harmonic iff has_tq)
                            self.configuration["instances"]["algo-compensator"]["enabled"] =
                                json!(true);
                            self.configuration["instances"]["algo-compensator"]["runtimeEnabled"] =
                                json!(true);
                            let mut comp_children = self.configuration["instances"]
                                ["algo-compensator"]["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if !has_tq {
                                comp_children.retain(|c| {
                                    !matches!(
                                        c["type"].as_str(),
                                        Some("torque_harmonic" | "torque_inertia")
                                    )
                                });
                            } else if !comp_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("torque_harmonic"))
                            {
                                comp_children.insert(
                                    0,
                                    json!({
                                        "id": "torque_harmonic",
                                        "type": "torque_harmonic",
                                        "name": "负载力矩倍频",
                                        "compiled": true,
                                        "enabled": true,
                                        "routing": {},
                                        "parameters": { "gain": 1, "limitNm": 2.0, "delayUs": 0 }
                                    }),
                                );
                            }
                            let safe_lim_a =
                                (act_rated_i.unwrap_or(2.4) * 0.8).clamp(0.5, 5.0);
                            let safe_lim_a = (safe_lim_a * 100.0).round() / 100.0;
                            if !comp_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("friction"))
                            {
                                comp_children.push(json!({
                                    "id": "friction",
                                    "type": "friction",
                                    "name": "摩擦补偿",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": { "source": "feedback.speed" },
                                    "parameters": {
                                        "gain": 0.85,
                                        "limitA": safe_lim_a,
                                        "transitionRadS": 0.1,
                                        "slewAS": 10
                                    }
                                }));
                            }
                            if !comp_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("angle_delay"))
                            {
                                comp_children.push(json!({
                                    "id": "angle-delay",
                                    "type": "angle_delay",
                                    "name": "电角度延迟补偿",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": { "source": "feedback.angle" },
                                    "parameters": { "delayCycles": 1.5, "delayUs": Value::Null }
                                }));
                            }
                            self.configuration["instances"]["algo-compensator"]["parameters"]
                                ["children"] = Value::Array(comp_children);

                            // Sync algo-filter load_torque filters with torque sensor presence
                            let mut filt_children = self.configuration["instances"]["algo-filter"]
                                ["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            if !has_tq {
                                filt_children.retain(|c| {
                                    !c["type"]
                                        .as_str()
                                        .unwrap_or("")
                                        .starts_with("load_torque_")
                                });
                            } else if !filt_children
                                .iter()
                                .any(|c| c["type"].as_str() == Some("load_torque_low_pass"))
                            {
                                filt_children.push(json!({
                                    "id": "load_torque_low_pass",
                                    "type": "load_torque_low_pass",
                                    "name": "负载力矩低通",
                                    "compiled": true,
                                    "enabled": true,
                                    "routing": {},
                                    "parameters": { "cutoffHz": 20 }
                                }));
                            }
                            let has_filt = !filt_children.is_empty();
                            self.configuration["instances"]["algo-filter"]["parameters"]
                                ["children"] = Value::Array(filt_children);
                            self.configuration["instances"]["algo-filter"]["enabled"] =
                                json!(has_filt);
                            self.configuration["instances"]["algo-filter"]["runtimeEnabled"] =
                                json!(has_filt);

                            // Calibration procedures: encoder nonlinearity FIRST, then electrical_zero, friction, (+ torque_ripple)
                            let mut procs = vec![
                                json!("motor_encoder_nonlinear"),
                                json!("electrical_zero"),
                                json!("friction"),
                            ];
                            if has_tq {
                                procs.push(json!("torque_ripple"));
                            }
                            let rated_i = act_rated_i.unwrap_or(2.4).max(0.8);
                            let cal_i = ((rated_i * 0.45).clamp(0.6, 2.0) * 100.0).round() / 100.0;
                            let fric_i = ((rated_i * 0.65).clamp(0.8, 2.5) * 100.0).round() / 100.0;
                            self.configuration["instances"]["app-calibration"]["enabled"] =
                                json!(true);
                            self.configuration["instances"]["app-calibration"]["runtimeEnabled"] =
                                json!(true);
                            let cal_p = &mut self.configuration["instances"]["app-calibration"]
                                ["parameters"];
                            cal_p["procedures"] = Value::Array(procs.clone());
                            cal_p["enabledProcedures"] = Value::Array(procs);
                            cal_p["electricalZeroSource"] = json!("forced");
                            cal_p["nonlinearSource"] = json!("observer:flux:flux.angle");
                            if cal_p["electricalZeroCurrentA"]
                                .as_f64()
                                .filter(|v| *v > 0.0 && *v <= rated_i)
                                .is_none()
                            {
                                cal_p["electricalZeroCurrentA"] = json!(cal_i);
                            }
                            if cal_p["nonlinearCurrentA"]
                                .as_f64()
                                .filter(|v| *v > 0.0 && *v <= rated_i)
                                .is_none()
                            {
                                cal_p["nonlinearCurrentA"] = json!(cal_i);
                            }
                            if cal_p["nonlinearSpeedRadS"]
                                .as_f64()
                                .filter(|v| *v > 0.0)
                                .is_none()
                            {
                                cal_p["nonlinearSpeedRadS"] = json!(0.3);
                            }
                            if cal_p["frictionCurrentA"]
                                .as_f64()
                                .filter(|v| *v > 0.0 && *v <= rated_i)
                                .is_none()
                            {
                                cal_p["frictionCurrentA"] = json!(fric_i);
                            }
                            if cal_p["frictionSpeedRadS"]
                                .as_f64()
                                .filter(|v| *v > 0.0)
                                .is_none()
                            {
                                cal_p["frictionSpeedRadS"] = json!(0.5);
                            }
                            if has_tq {
                                if cal_p["rippleCurrentA"]
                                    .as_f64()
                                    .filter(|v| *v > 0.0 && *v <= rated_i)
                                    .is_none()
                                {
                                    cal_p["rippleCurrentA"] = json!(fric_i);
                                }
                                if cal_p["rippleSpeedRadS"]
                                    .as_f64()
                                    .filter(|v| *v > 0.0)
                                    .is_none()
                                {
                                    cal_p["rippleSpeedRadS"] = json!(0.08726646259971647);
                                }
                            }
                        }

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
                        if mod_id == "algo-compensator"
                            && matches!(kind.as_str(), "angle_delay" | "current_calibration")
                        {
                            next_children.push(ch);
                            continue;
                        }
                        if wanted.contains(&kind) {
                            ch["compiled"] = json!(true);
                            ch["enabled"] = json!(true);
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
                    let has_any_compiled = next_children
                        .iter()
                        .any(|c| c["compiled"].as_bool() != Some(false));
                    self.configuration["instances"][mod_id]["parameters"]["children"] =
                        Value::Array(next_children);
                    self.configuration["instances"][mod_id]["enabled"] = json!(has_any_compiled);
                    self.configuration["instances"][mod_id]["runtimeEnabled"] =
                        json!(has_any_compiled);
                    self.normalize_current();
                }
            }
            "set_communication_selection" => {
                if let Some(arr) = params["buses"].as_array() {
                    let cur_bus = self.configuration["instances"]["app-communication"]
                        ["parameters"]["bus"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                    let chosen = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|s| *s != cur_bus)
                        .or_else(|| arr.last().and_then(Value::as_str));
                    if let Some(bus) = chosen {
                        self.configuration["instances"]["app-communication"]["enabled"] =
                            json!(true);
                        self.configuration["instances"]["app-communication"]["runtimeEnabled"] =
                            json!(true);
                        let (proto, title) = match bus {
                            "ethercat" => ("ethercat", "EtherCAT"),
                            "shared_memory" => ("neo_shared_memory", "共享内存"),
                            _ => ("raw", "CAN-FD"),
                        };
                        let t_ms = self.configuration["design"]["protocol"]["timeoutMs"]
                            .as_i64()
                            .or_else(|| {
                                self.configuration["instances"]["app-communication"]["parameters"]
                                    ["timeoutMs"]
                                    .as_i64()
                            })
                            .unwrap_or(50);
                        let comm_params =
                            &mut self.configuration["instances"]["app-communication"]["parameters"];
                        comm_params["bus"] = json!(bus);
                        comm_params["protocol"] = json!(proto);
                        comm_params["timeoutMs"] = json!(t_ms);
                        comm_params["protocolBusId"] = json!("comms-1");
                        comm_params["buses"] = json!([{
                            "id": "comms-1",
                            "name": title,
                            "transport": bus,
                            "protocol": proto,
                            "timeoutMs": t_ms
                        }]);
                        let dp = &mut self.configuration["design"]["protocol"];
                        dp["transport"] = json!(bus);
                        if dp["nodeId"].is_null() {
                            dp["nodeId"] = json!(1);
                        }
                        if dp["bitrate"].is_null() {
                            dp["bitrate"] = json!(1_000_000);
                        }
                        if dp["dataBitrate"].is_null() {
                            dp["dataBitrate"] = json!(4_000_000);
                        }
                        dp["timeoutMs"] = json!(t_ms);
                    } else {
                        self.configuration["instances"]["app-communication"]["enabled"] =
                            json!(false);
                        self.configuration["instances"]["app-communication"]["runtimeEnabled"] =
                            json!(false);
                        self.configuration["instances"]["app-communication"]["parameters"]["buses"] =
                            json!([]);
                        self.configuration["instances"]["app-communication"]["parameters"]
                            ["protocolBusId"] = json!("");
                        self.configuration["design"]["protocol"]["transport"] =
                            json!("unselected");
                    }
                    self.normalize_current();
                }
            }
            "set_canfd_config" => {
                let dp = &mut self.configuration["design"]["protocol"];
                if let Some(node_id) = params["nodeId"]
                    .as_u64()
                    .or_else(|| params["nodeId"].as_str().and_then(|s| s.parse().ok()))
                {
                    dp["nodeId"] = json!(node_id.clamp(1, 31));
                }
                if let Some(nom) = params["nominalBitrate"]
                    .as_u64()
                    .or_else(|| params["nominalBitrate"].as_str().and_then(|s| s.parse().ok()))
                {
                    dp["bitrate"] = json!(nom);
                }
                if let Some(dat) = params["dataBitrate"]
                    .as_u64()
                    .or_else(|| params["dataBitrate"].as_str().and_then(|s| s.parse().ok()))
                {
                    dp["dataBitrate"] = json!(dat);
                }
                self.normalize_current();
            }
            "set_angle_delay" => {
                let mut children = self.configuration["instances"]["algo-compensator"]
                    ["parameters"]["children"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let pos = children
                    .iter()
                    .position(|c| c["type"].as_str() == Some("angle_delay"));
                let mut entry = pos
                    .map(|i| children[i].clone())
                    .unwrap_or_else(|| {
                        json!({
                            "id": "angle_delay",
                            "type": "angle_delay",
                            "name": "角度延迟补偿",
                            "compiled": true,
                            "enabled": true,
                            "routing": { "source": "feedback.angle" },
                            "parameters": { "delayCycles": 1.5, "delayUs": Value::Null }
                        })
                    });
                if let Some(en) = params["enabled"].as_bool() {
                    entry["compiled"] = json!(en);
                    entry["enabled"] = json!(en);
                }
                if let Some(cyc) = params["delayCycles"].as_f64() {
                    entry["parameters"]["delayCycles"] = json!(cyc.max(0.0));
                    entry["compiled"] = json!(true);
                }
                entry["routing"]["source"] = json!("feedback.angle");
                if let Some(i) = pos {
                    children[i] = entry;
                } else {
                    children.insert(0, entry);
                }
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                    Value::Array(children);
                self.normalize_current();
            }
            "set_board_ntc" => {
                if let Some(ntc) = params["ntcModel"].as_str() {
                    if let Some(res_arr) = self.configuration["instances"]["hw-peripherals"]
                        ["parameters"]["resources"]
                        .as_array_mut()
                    {
                        for r in res_arr {
                            if r["id"].as_str() == Some("inverter-temperature")
                                || (r["preset"].as_str() == Some("temperature")
                                    && matches!(
                                        r["name"].as_str(),
                                        Some("驱动板温度" | "逆变器温度")
                                    ))
                            {
                                r["settings"]["ntcModel"] = json!(ntc);
                            }
                        }
                    }
                    let drv_idx = self.active_equipment_index("drivers");
                    if let Some(res_arr) = self.configuration["catalog"]["drivers"]
                        .as_array_mut()
                        .and_then(|a| a.get_mut(drv_idx))
                        .and_then(|d| d["hardware"]["hw-peripherals"]["resources"].as_array_mut())
                    {
                        for r in res_arr {
                            if r["id"].as_str() == Some("inverter-temperature")
                                || (r["preset"].as_str() == Some("temperature")
                                    && matches!(
                                        r["name"].as_str(),
                                        Some("驱动板温度" | "逆变器温度")
                                    ))
                            {
                                r["settings"]["ntcModel"] = json!(ntc);
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_current_offset_cal" => {
                if let Some(dur) = params["offsetDurationMs"].as_f64() {
                    self.configuration["instances"]["hw-peripherals"]["parameters"]
                        ["adcOffsetDurationMs"] = json!(dur.max(0.1));
                }
                let mut children = self.configuration["instances"]["algo-compensator"]
                    ["parameters"]["children"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let pos = children
                    .iter()
                    .position(|c| c["type"].as_str() == Some("current_calibration"));
                let mut entry = pos
                    .map(|i| children[i].clone())
                    .unwrap_or_else(|| {
                        json!({
                            "id": "current_calibration",
                            "type": "current_calibration",
                            "name": "电流零偏",
                            "compiled": true,
                            "enabled": false,
                            "routing": { "source": "sampling.current" },
                            "parameters": {
                                "captureOnEnable": false,
                                "pwmEnabled": false,
                                "pwmDutyPercent": 50.0
                            }
                        })
                    });
                if let Some(cap) = params["captureOnEnable"].as_bool() {
                    entry["compiled"] = json!(cap);
                    entry["enabled"] = json!(cap);
                    entry["parameters"]["captureOnEnable"] = json!(cap);
                }
                if let Some(pwm_en) = params["pwmEnabled"].as_bool() {
                    entry["parameters"]["pwmEnabled"] = json!(pwm_en);
                    if pwm_en && entry["parameters"]["pwmDutyPercent"].is_null() {
                        entry["parameters"]["pwmDutyPercent"] = json!(50.0);
                    }
                }
                if let Some(duty) = params["pwmDutyPercent"].as_f64() {
                    entry["parameters"]["pwmDutyPercent"] = json!(duty.clamp(0.0, 100.0));
                }
                entry["routing"]["source"] = json!("sampling.current");
                if let Some(i) = pos {
                    children[i] = entry;
                } else {
                    children.push(entry);
                }
                self.configuration["instances"]["algo-compensator"]["parameters"]["children"] =
                    Value::Array(children);
                self.normalize_current();
            }
            "set_optional_schedule_tasks" => {
                if let Some(arr) = params["tasks"].as_array() {
                    let want_sound = arr.iter().any(|v| v.as_str() == Some("sound"));
                    if let Some(tasks) = self
                        .configuration
                        .pointer_mut("/design/schedule/tasks")
                        .and_then(Value::as_array_mut)
                    {
                        let has_sound = tasks
                            .iter()
                            .any(|t| t["id"].as_str() == Some(crate::schedule::SOUND_TASK));
                        if want_sound && !has_sound {
                            tasks.push(crate::schedule::sound_task());
                        } else if !want_sound && has_sound {
                            tasks.retain(|t| {
                                t["id"].as_str() != Some(crate::schedule::SOUND_TASK)
                            });
                        }
                        crate::schedule::sort_tasks(tasks);
                    }
                    self.normalize_current();
                }
            }
            "set_schedule_task_freq" => {
                if let (Some(tid), Some(hz)) =
                    (params["taskId"].as_str(), params["frequencyHz"].as_f64())
                    && let Some(tasks) = self
                        .configuration
                        .pointer_mut("/design/schedule/tasks")
                        .and_then(Value::as_array_mut)
                    && let Some(task) = tasks.iter_mut().find(|t| t["id"].as_str() == Some(tid))
                {
                    task["frequencyHz"] = json!(hz.max(1.0));
                    self.normalize_current();
                }
            }
            "set_schedule_task_priority" => {
                let prio_opt = params["priority"]
                    .as_i64()
                    .or_else(|| params["priority"].as_str().and_then(|s| s.parse::<i64>().ok()));
                if let (Some(tid), Some(raw_prio)) = (params["taskId"].as_str(), prio_opt)
                    && tid != "current"
                {
                    let new_prio = raw_prio.clamp(1, 15);
                    if let Some(tasks) = self
                        .configuration
                        .pointer_mut("/design/schedule/tasks")
                        .and_then(Value::as_array_mut)
                    {
                        let old_prio = tasks
                            .iter()
                            .find(|t| t["id"].as_str() == Some(tid))
                            .and_then(|t| t["priority"].as_i64())
                            .unwrap_or(new_prio);
                        if old_prio != new_prio {
                            for other in tasks.iter_mut() {
                                if other["id"].as_str() != Some(tid)
                                    && other["id"].as_str() != Some("current")
                                    && other["priority"].as_i64() == Some(new_prio)
                                {
                                    other["priority"] = json!(old_prio);
                                    break;
                                }
                            }
                            if let Some(target) =
                                tasks.iter_mut().find(|t| t["id"].as_str() == Some(tid))
                            {
                                target["priority"] = json!(new_prio);
                            }
                            crate::schedule::sort_tasks(tasks);
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_selected_faults" => {
                if let Some(arr) = params["kinds"].as_array() {
                    let wanted: Vec<String> = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let mut existing = self.configuration["design"]["faults"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    existing.retain(|f| {
                        f["detection"]["kind"]
                            .as_str()
                            .is_some_and(|k| wanted.iter().any(|w| w == k))
                    });
                    for kind in &wanted {
                        if existing
                            .iter()
                            .any(|f| f["detection"]["kind"].as_str() == Some(kind.as_str()))
                        {
                            continue;
                        }
                        if fault_prerequisite_reason(&self.configuration, kind).is_some() {
                            continue;
                        }
                        if let Some(tpl) = crate::project_v3::instantiate_catalog_fault(
                            &self.configuration,
                            &existing,
                            &[],
                            kind,
                        ) {
                            existing.push(tpl);
                        }
                    }
                    self.configuration["design"]["faults"] = Value::Array(existing);
                    self.normalize_current();
                }
            }
            "set_fault_rule" => {
                if let Some(fid) = params["faultId"].as_str() {
                    let used_codes: std::collections::HashSet<u64> = self.configuration["design"]
                        ["faults"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|f| f["id"].as_str() != Some(fid))
                        .filter_map(|f| f["code"].as_u64())
                        .collect();
                    if let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
                        && let Some(fault) =
                            faults.iter_mut().find(|f| f["id"].as_str() == Some(fid))
                    {
                        let kind = fault["detection"]["kind"]
                            .as_str()
                            .unwrap_or("")
                            .to_owned();
                        if let Some(code_v) = params.get("code") {
                            let parsed_code = if let Some(u) = code_v.as_u64() {
                                Some(u)
                            } else if let Some(f) = code_v.as_f64() {
                                (f.is_finite() && f >= 0.0).then_some(f.round() as u64)
                            } else if let Some(s) = code_v.as_str() {
                                let t = s.trim();
                                if let Some(hex) =
                                    t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"))
                                {
                                    u64::from_str_radix(hex.trim(), 16).ok()
                                } else {
                                    t.parse::<u64>().ok()
                                }
                            } else {
                                None
                            };
                            if let Some(c) = parsed_code
                                && c <= 0xFFFF
                                && !used_codes.contains(&c)
                            {
                                fault["code"] = json!(c);
                            }
                        }
                        if let Some(sev) = params["severity"].as_str()
                            && matches!(sev, "error" | "warning")
                        {
                            fault["severity"] = json!(sev);
                        }
                        if let Some(act) = params["action"].as_str()
                            && matches!(act, "none" | "stop" | "brake")
                        {
                            fault["action"] = json!(act);
                            if act == "none" && fault["severity"].as_str() == Some("critical") {
                                fault["severity"] = json!("error");
                            }
                        }
                        if let Some(rec) = params["recovery"].as_str()
                            && matches!(rec, "command" | "automatic" | "power_cycle")
                        {
                            let manual_only = firmware_policy::manual_recovery_required(&kind);
                            if !(manual_only && rec == "automatic") {
                                fault["recovery"] = json!(rec);
                                fault["latched"] = json!(rec != "automatic");
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_fault_detection" => {
                if let (Some(fid), Some(dkey)) =
                    (params["faultId"].as_str(), params["key"].as_str())
                    && let Some(val) = params.get("value").cloned()
                    && let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
                    && let Some(fault) = faults.iter_mut().find(|f| f["id"].as_str() == Some(fid))
                {
                    fault["detection"][dkey] = val;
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
                            }
                            other => procs.push(json!(other)),
                        }
                    }
                    let has_any = !procs.is_empty();
                    let has_elec_zero = procs.iter().any(|p| p.as_str() == Some("electrical_zero"));
                    let has_nonlinear = procs.iter().any(|p| {
                        matches!(
                            p.as_str(),
                            Some("motor_encoder_nonlinear" | "output_encoder_nonlinear" | "nonlinear")
                        )
                    });
                    if has_elec_zero
                        && self.configuration["instances"]["app-calibration"]["parameters"]
                            ["electricalZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                    {
                        self.configuration["instances"]["app-calibration"]["parameters"]
                            ["electricalZeroCurrentA"] = json!(2.0);
                    }
                    if has_nonlinear
                        && self.configuration["instances"]["app-calibration"]["parameters"]
                            ["nonlinearCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                    {
                        let fallback_cur = self.configuration["instances"]["app-calibration"]
                            ["parameters"]["electricalZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .unwrap_or(2.0);
                        self.configuration["instances"]["app-calibration"]["parameters"]
                            ["nonlinearCurrentA"] = json!(fallback_cur);
                    }
                    self.configuration["instances"]["app-calibration"]["parameters"]["procedures"] =
                        Value::Array(procs.clone());
                    self.configuration["instances"]["app-calibration"]["parameters"]
                        ["enabledProcedures"] = Value::Array(procs);
                    self.configuration["instances"]["app-calibration"]["enabled"] = json!(has_any);
                    self.configuration["instances"]["app-calibration"]["runtimeEnabled"] =
                        json!(has_any);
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
                    if mode == "layers" {
                        ensure_layered_flash_placements(&mut self.configuration);
                    }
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
                    let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
                    let mcu_def = configuration::mcu_definition(mcu);
                    let mcu_sr = mcu_def["memory"]["flashRules"]["firmwareSelection"].as_str()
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
                    let sr_mode = mcu_sr;
                    let is_storage =
                        matches!(region, "parameters" | "motion-calibration" | "fault-records");
                    if is_storage || !sr_mode {
                        self.configuration["memory"]["placements"][region]["bankId"] = json!(bank);
                        self.configuration["memory"]["placements"][region]["sectorIds"] =
                            json!([sec]);
                    } else {
                        self.update_sector_range(region, bank, Some(sec), None);
                    }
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
        self.sync_local_daemons();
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
                let clean_out = out_dir
                    .display()
                    .to_string()
                    .trim_start_matches(r"\\?\")
                    .to_owned();
                self.last_build_status = Some(format!("{label}: {clean_out}"));
                self.revision += 1;
                Ok(json!({
                    "ok": true,
                    "title": label,
                    "outputDir": clean_out,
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
        let active_asm_id = self.configuration["catalog"]["activeAssemblyId"]
            .as_str()
            .unwrap_or("");
        let active_id = self.configuration["catalog"][catalog_key]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.configuration["catalog"]["assemblies"]
                    .as_array()
                    .and_then(|asms| {
                        asms.iter()
                            .find(|a| a["id"].as_str() == Some(active_asm_id))
                            .or_else(|| asms.first())
                    })
                    .and_then(|a| a[active_key].as_str())
            })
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

    let enc_iface = hw_drv["motorEncoderInterface"].as_str().unwrap_or("uart");
    let has_enc_bitrate = has_enc && matches!(enc_iface, "uart" | "rs485");
    let enc_res_id = hw_drv["motorEncoderResource"].as_str().unwrap_or("");
    let res_bitrate = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["id"].as_str() == Some(enc_res_id))
                .and_then(|r| r["settings"]["bitrate"].as_u64())
        });
    let enc_bitrate = hw_drv["motorEncoderBitrate"]
        .as_u64()
        .or(res_bitrate)
        .unwrap_or(6_250_000);

    let cur_gate_pin = hw_drv["gateDriverEnablePin"].as_str().unwrap_or("");
    let mut used_pins = std::collections::BTreeSet::new();
    if let Some(res_arr) = config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array()
    {
        for r in res_arr {
            if let Some(pins_obj) = r["pins"].as_object() {
                for pv in pins_obj.values() {
                    if let Some(ps) = pv.as_str().filter(|s| !s.is_empty() && *s != cur_gate_pin) {
                        used_pins.insert(ps.to_owned());
                    }
                }
            }
        }
    }
    let mut all_gpio_pins = std::collections::BTreeSet::new();
    if let Some(routes) = mcu_def["routes"].as_array() {
        for rt in routes {
            if rt["kind"].as_str() == Some("gpio")
                && let Some(pins_obj) = rt["pins"].as_object()
            {
                for arr_v in pins_obj.values() {
                    if let Some(arr) = arr_v.as_array() {
                        for p in arr.iter().filter_map(Value::as_str) {
                            if !p.is_empty() && !used_pins.contains(p) {
                                all_gpio_pins.insert(p.to_owned());
                            }
                        }
                    }
                }
            }
        }
    }
    if !cur_gate_pin.is_empty() {
        all_gpio_pins.insert(cur_gate_pin.to_owned());
    }
    let gpio_pin_options: Vec<Value> = all_gpio_pins
        .into_iter()
        .map(|p| json!({ "value": p, "label": p }))
        .collect();

    json!({
        "hasEncoder": has_enc,
        "hasEncoderBitrate": has_enc_bitrate,
        "encoderBitrate": enc_bitrate,
        "hasTorque": has_tq,
        "hasAnyActuatorSensor": has_enc || has_tq,
        "hasGateBus": has_gate_bus,
        "gpioPinOptions": gpio_pin_options,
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

fn sync_encoder_uart_bitrate(config: &mut Value, explicit_bps: Option<u64>) {
    let has_enc = config["instances"]["hw-drivers"]["parameters"]["encoderCapability"]
        .as_str()
        == Some("present");
    let enc_iface = config["instances"]["hw-drivers"]["parameters"]["motorEncoderInterface"]
        .as_str()
        .unwrap_or("");
    if !has_enc || !matches!(enc_iface, "uart" | "rs485") {
        return;
    }
    let res_id = config["instances"]["hw-drivers"]["parameters"]["motorEncoderResource"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let res_bps = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|r| r["id"].as_str() == Some(res_id.as_str()))
                .and_then(|r| r["settings"]["bitrate"].as_u64())
        });
    let drv_bps = config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"].as_u64();
    let bps = explicit_bps
        .or(res_bps)
        .or(drv_bps)
        .unwrap_or(6_250_000);

    config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"] = json!(bps);
    if config["instances"]["hw-drivers"]["parameters"]["outputEncoderCapability"].as_str()
        == Some("present")
    {
        config["instances"]["hw-drivers"]["parameters"]["outputEncoderBitrate"] = json!(bps);
    }

    // Adapt Gongwang dual-ring RS485 frame protocol & poll rate to 2.5 Mbps (`0x1A` 11-byte) vs 6.25 Mbps (`0x3B` 9-byte)
    if config["instances"]["hw-drivers"]["parameters"]["motorEncoderVendor"].as_str()
        == Some("gongwang")
    {
        let m_bits = config["instances"]["hw-drivers"]["parameters"]["encoderBits"]
            .as_u64()
            .unwrap_or(17)
            .clamp(1, 24);
        let o_bits = config["instances"]["hw-drivers"]["parameters"]["outputEncoderBits"]
            .as_u64()
            .unwrap_or(19)
            .clamp(1, 24);
        let m_scale = std::f64::consts::TAU / ((1u64 << m_bits) as f64);
        let o_scale = std::f64::consts::TAU / ((1u64 << o_bits) as f64);
        let p = &mut config["instances"]["hw-drivers"]["parameters"];
        if bps <= 3_000_000 {
            p["motorEncoderModel"] = json!("MC_ENCODER_GW_INNER");
            p["outputEncoderModel"] = json!("MC_ENCODER_GW_OUTER");
            p["motorEncoderRateHz"] = json!(15625);
            p["outputEncoderRateHz"] = json!(15625);
            p["motorEncoderTimeoutUs"] = json!(500);
            p["outputEncoderTimeoutUs"] = json!(500);
            p["motorEncoderCommands"] = json!([{
                "id": "motor-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "1A", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "1A", "footerHex": "", "frameBytes": 11, "dataOffset": 2,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": m_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 9, "statusMask": 0, "statusExpected": 0
            }]);
            p["outputEncoderCommands"] = json!([{
                "id": "output-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "1A", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "1A", "footerHex": "", "frameBytes": 11, "dataOffset": 6,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": o_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 9, "statusMask": 0, "statusExpected": 0
            }]);
        } else {
            p["motorEncoderModel"] = json!("MC_ENCODER_GW_OUTER");
            p["outputEncoderModel"] = json!("MC_ENCODER_GW_INNER");
            p["motorEncoderRateHz"] = json!(20000);
            p["outputEncoderRateHz"] = json!(20000);
            p["motorEncoderTimeoutUs"] = json!(250);
            p["outputEncoderTimeoutUs"] = json!(250);
            p["motorEncoderCommands"] = json!([{
                "id": "motor-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "3B", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "3B", "footerHex": "", "frameBytes": 9, "dataOffset": 1,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": m_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 7, "statusMask": 0, "statusExpected": 0
            }]);
            p["outputEncoderCommands"] = json!([{
                "id": "output-data", "name": "主数据", "purpose": "data", "mode": "request_response",
                "requestHex": "3B", "periodUs": Value::Null, "startupDelayUs": 200000,
                "headerHex": "3B", "footerHex": "", "frameBytes": 9, "dataOffset": 4,
                "dataType": "unsigned", "dataBits": 24, "byteOrder": "little",
                "valueScale": o_scale, "valueOffset": 0.0,
                "checksum": "xor8", "checksumStart": 0, "statusOffset": 7, "statusMask": 0, "statusExpected": 0
            }]);
        }
    }

    if !res_id.is_empty()
        && let Some(arr) =
            config["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
    {
        for r in arr {
            if r["id"].as_str() == Some(res_id.as_str()) && r["kind"].as_str() == Some("uart") {
                if !r["settings"].is_object() {
                    r["settings"] = json!({});
                }
                if r["settings"]["physical"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["physical"] = json!("rs485");
                }
                if r["settings"]["parity"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["parity"] = json!("none");
                }
                if r["settings"]["stopBits"].as_str().unwrap_or("").is_empty() {
                    r["settings"]["stopBits"] = json!("1");
                }
                r["settings"]["bitrate"] = json!(bps);
            }
        }
    }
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
    if role == "encoder" {
        let cur_bps = config["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"]
            .as_u64();
        sync_encoder_uart_bitrate(config, cur_bps);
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
    if role == "encoder" {
        let preset_bps = found["parameters"]["motorEncoderBitrate"]
            .as_u64()
            .or_else(|| {
                found["resources"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|r| r["settings"]["bitrate"].as_u64())
            });
        sync_encoder_uart_bitrate(config, preset_bps);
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
            let mut opt_json = json!({
                "value": raw_val,
                "label": short_lbl,
                "note": note
            });
            if let Some(grp) = opt["group"].as_str().filter(|g| !g.is_empty()) {
                opt_json["group"] = json!(grp);
            }
            options.push(opt_json);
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
    let mut out = vec![json!({"value": "driver-0", "label": "自定义", "note": ""})];
    out.extend(configuration::load_presets("boards").iter().filter_map(|b| {
        let id = b["id"].as_str()?;
        let name = b["name"].as_str().unwrap_or(id);
        let mcu = b["driver"]["mcu"].as_str().unwrap_or("");
        Some(json!({"value": id, "label": name, "note": mcu}))
    }));
    out
}

fn build_actuator_preset_list() -> Vec<Value> {
    let mut out = vec![json!({"value": "actuator-0", "label": "自定义"})];
    out.extend(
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
            }),
    );
    out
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
        let multi_bank = banks.len() > 1;
        for bank in banks {
            let bank_id = bank["id"].as_str().unwrap_or("flash");
            let bank_name = configuration::label(&bank["name"]);
            let base_addr = bank["baseAddress"].as_u64().unwrap_or(0);
            if let Some(sectors) = bank["sectors"].as_array() {
                for (idx, sec) in sectors.iter().enumerate() {
                    let sid = sec["id"].as_str().unwrap_or("");
                    let sz_kib = sec["sizeKiB"]
                        .as_f64()
                        .or_else(|| sec["sizeBytes"].as_f64().map(|b| b / 1024.0))
                        .unwrap_or(4.0);
                    let addr_str = sec["address"]
                        .as_u64()
                        .or_else(|| {
                            sec["offsetKiB"]
                                .as_u64()
                                .map(|off| base_addr.saturating_add(off * 1024))
                        })
                        .filter(|a| *a > 0)
                        .map(|a| format!("0x{a:08X}"))
                        .unwrap_or_default();
                    let label = if multi_bank {
                        format!("{bank_name} · 扇区 {idx}")
                    } else {
                        format!("扇区 {idx}")
                    };
                    let note = if addr_str.is_empty() {
                        format!("{sz_kib:.0} KB")
                    } else {
                        format!("{addr_str} · {sz_kib:.0} KB")
                    };
                    opts.push(json!({
                        "value": format!("{bank_id}:{sid}"),
                        "label": label,
                        "note": note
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

fn ensure_layered_flash_placements(config: &mut Value) {
    let Some(banks) = config["memory"]["layout"]["banks"].as_array().cloned() else {
        return;
    };
    let Some(first_bank) = banks.first() else {
        return;
    };
    let bid = first_bank["id"].as_str().unwrap_or("xpi0");
    let sids: Vec<String> = first_bank["sectors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    if sids.len() < 6 {
        return;
    }
    if !config["memory"]["placements"].is_object() {
        config["memory"]["placements"] = json!({});
    }
    let n = sids.len();
    if !config["memory"]["placements"]["hw"].is_object() {
        if n >= 32 {
            let s_hw_end = (n * 3 / 8).clamp(4, n - 6);
            let s_algo_end = (n * 5 / 8).clamp(s_hw_end + 1, n - 5);
            let s_app_end = (n * 7 / 8).clamp(s_algo_end + 1, n - 4);
            config["memory"]["placements"]["hw"] = json!({
                "bankId": bid,
                "sectorIds": sids[0..s_hw_end].iter().map(|s| json!(s)).collect::<Vec<_>>()
            });
            config["memory"]["placements"]["algo"] = json!({
                "bankId": bid,
                "sectorIds": sids[s_hw_end..s_algo_end].iter().map(|s| json!(s)).collect::<Vec<_>>()
            });
            config["memory"]["placements"]["app"] = json!({
                "bankId": bid,
                "sectorIds": sids[s_algo_end..s_app_end].iter().map(|s| json!(s)).collect::<Vec<_>>()
            });
        } else {
            config["memory"]["placements"]["hw"] = json!({ "bankId": bid, "sectorIds": [sids[0]] });
            config["memory"]["placements"]["algo"] = json!({ "bankId": bid, "sectorIds": [sids[1]] });
            config["memory"]["placements"]["app"] = json!({ "bankId": bid, "sectorIds": [sids[2]] });
        }
    }
    let last_bank = banks.last().unwrap_or(first_bank);
    let l_bid = last_bank["id"].as_str().unwrap_or(bid);
    let l_sids: Vec<String> = last_bank["sectors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    if l_sids.len() >= 3 {
        let ln = l_sids.len();
        for (rk, off) in [
            ("parameters", ln - 3),
            ("motion-calibration", ln - 2),
            ("fault-records", ln - 1),
        ] {
            if !config["memory"]["placements"][rk].is_object() {
                config["memory"]["placements"][rk] =
                    json!({ "bankId": l_bid, "sectorIds": [l_sids[off]] });
            }
        }
    }
}

fn measure_compiled_layer_bytes(out_dir: &Path) -> Option<(u64, u64, u64)> {
    use object::{Object, ObjectSection};
    let build_dir = out_dir.join("build");
    let elf_path = ["rv32.elf", "cm7.elf", "firmware.elf"]
        .into_iter()
        .map(|f| build_dir.join(f))
        .find(|p| p.is_file())?;
    let bytes = std::fs::read(&elf_path).ok()?;
    let obj = object::File::parse(bytes.as_slice()).ok()?;

    let mut hw_bytes = 0u64;
    let mut algo_bytes = 0u64;
    let mut app_bytes = 0u64;

    for sec in obj.sections() {
        let is_alloc =
            matches!(sec.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & 2 != 0);
        let has_file_data = sec.file_range().is_some_and(|(_, sz)| sz > 0);
        if !is_alloc || !has_file_data {
            continue;
        }
        let name = sec.name().unwrap_or("");
        let sz = sec.size();
        if name == ".text_algo" || name.starts_with(".layer_algo") {
            algo_bytes += sz;
        } else if name == ".text_app" || name.starts_with(".layer_app") {
            app_bytes += sz;
        } else {
            hw_bytes += sz;
        }
    }

    if algo_bytes == 0 && app_bytes == 0 {
        for (layer, dst) in [
            ("hardware", &mut hw_bytes),
            ("algorithm", &mut algo_bytes),
            ("application", &mut app_bytes),
        ] {
            let l_dir = build_dir.join("layers").join(layer);
            if let Ok(rd) = std::fs::read_dir(&l_dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.extension().is_some_and(|e| e == "bin" || e == "a")
                        && let Ok(md) = ent.metadata()
                    {
                        *dst = md.len();
                    }
                }
            }
        }
    }

    (hw_bytes + algo_bytes + app_bytes > 0).then_some((hw_bytes, algo_bytes, app_bytes))
}

fn build_flash_plan_view(
    out_dir: &Path,
    config: &Value,
    sector_range_mode: bool,
    sector_opts: &[Value],
) -> Value {
    let mem = &config["memory"];
    let banks = mem["layout"]["banks"].as_array();
    let placements = &mem["placements"];

    let mut total_kib = 0.0_f64;
    let mut sector_info_map: std::collections::HashMap<String, (f64, u64, String)> =
        std::collections::HashMap::new();
    if let Some(b_arr) = banks {
        let multi_bank = b_arr.len() > 1;
        for b in b_arr {
            let bid = b["id"].as_str().unwrap_or("flash");
            let bname = configuration::label(&b["name"]);
            let base_addr = b["baseAddress"].as_u64().unwrap_or(0);
            if let Some(secs) = b["sectors"].as_array() {
                for (idx, s) in secs.iter().enumerate() {
                    let sid = s["id"].as_str().unwrap_or("");
                    let sz_kb = s["sizeKiB"]
                        .as_f64()
                        .or_else(|| s["sizeBytes"].as_f64().map(|by| by / 1024.0))
                        .unwrap_or(4.0);
                    let addr = s["address"]
                        .as_u64()
                        .or_else(|| {
                            s["offsetKiB"]
                                .as_u64()
                                .map(|off| base_addr.saturating_add(off * 1024))
                        })
                        .unwrap_or(0);
                    let disp = if multi_bank {
                        format!("{bname} · 扇区 {idx}")
                    } else {
                        format!("扇区 {idx}")
                    };
                    total_kib += sz_kb;
                    sector_info_map.insert(format!("{bid}:{sid}"), (sz_kb, addr, disp));
                }
            }
        }
    }
    if total_kib <= 0.0 {
        total_kib = config["instances"]["hw-platform"]["parameters"]["flashKiB"]
            .as_f64()
            .unwrap_or(1024.0);
    }

    let compiled_sizes = measure_compiled_layer_bytes(out_dir);

    let region_defs = [
        ("hw", "硬件层", "固件", "#3B82F6", true),
        ("algo", "算法层", "固件", "#10B981", true),
        ("app", "应用层", "固件", "#8B5CF6", true),
        ("parameters", "参数区", "存储", "#F59E0B", false),
        ("motion-calibration", "校准区", "存储", "#EC4899", false),
        ("fault-records", "日志区", "存储", "#EF4444", false),
    ];

    let mut segments = Vec::new();
    let mut rows = Vec::new();
    let mut allocated_kib_sum = 0.0_f64;

    for (rk, title, kind_lbl, color, is_firmware) in region_defs {
        let p = if placements[rk].is_object() {
            &placements[rk]
        } else if rk == "hw" && placements["rv32"].is_object() {
            &placements["rv32"]
        } else if rk == "hw" && placements["cm7"].is_object() {
            &placements["cm7"]
        } else {
            &placements[rk]
        };

        let bank_id = p["bankId"]
            .as_str()
            .or_else(|| {
                banks
                    .and_then(|a| a.first())
                    .and_then(|b| b["id"].as_str())
            })
            .unwrap_or("xpi0");
        let sids: Vec<&str> = p["sectorIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();

        let mut alloc_kib = 0.0_f64;
        for sid in &sids {
            alloc_kib += sector_info_map
                .get(&format!("{bank_id}:{sid}"))
                .map(|x| x.0)
                .unwrap_or(4.0);
        }
        allocated_kib_sum += alloc_kib;

        let first_val = sids
            .first()
            .map(|s| format!("{bank_id}:{s}"))
            .unwrap_or_default();
        let last_val = sids
            .last()
            .map(|s| format!("{bank_id}:{s}"))
            .unwrap_or_else(|| first_val.clone());
        let first_disp = sector_info_map
            .get(&first_val)
            .map(|x| x.2.clone())
            .unwrap_or_else(|| "-".into());
        let last_disp = sector_info_map
            .get(&last_val)
            .map(|x| x.2.clone())
            .unwrap_or_else(|| first_disp.clone());

        let used_kib_opt: Option<f64> = if is_firmware {
            compiled_sizes.map(|(hw_b, algo_b, app_b)| {
                let b = match rk {
                    "hw" => hw_b,
                    "algo" => algo_b,
                    "app" => app_b,
                    _ => 0,
                };
                b as f64 / 1024.0
            })
        } else if alloc_kib > 0.0 {
            Some(alloc_kib)
        } else {
            None
        };

        let usage_text = match (is_firmware, used_kib_opt) {
            (true, Some(u_kb)) if alloc_kib > 0.0 => {
                let pct = (u_kb / alloc_kib * 100.0).min(999.9);
                format!("{u_kb:.1} KB / {alloc_kib:.0} KB ({pct:.1}%)")
            }
            (true, Some(u_kb)) => format!("{u_kb:.1} KB"),
            (true, None) => "待编译".to_owned(),
            (false, _) if alloc_kib > 0.0 => format!("{alloc_kib:.0} KB 独占扇区"),
            (false, _) => "未分配".to_owned(),
        };

        if alloc_kib > 0.0 {
            let seg_detail = match (is_firmware, used_kib_opt) {
                (true, Some(u_kb)) => {
                    format!("{first_disp}..{last_disp} · 已用 {u_kb:.1} / {alloc_kib:.0} KB")
                }
                _ if first_disp == last_disp => format!("{first_disp} ({alloc_kib:.0} KB)"),
                _ => format!("{first_disp}..{last_disp} ({alloc_kib:.0} KB)"),
            };
            segments.push(json!({
                "title": title,
                "kib": alloc_kib,
                "color": color,
                "detail": seg_detail
            }));
        }

        let end_readonly = !is_firmware || !sector_range_mode;
        rows.push(json!({
            "region": rk,
            "title": title,
            "kindLabel": kind_lbl,
            "startSector": first_val,
            "endSector": last_val,
            "endReadonly": end_readonly,
            "endReadonlyText": if end_readonly { "单扇区".to_owned() } else { last_disp },
            "allocatedText": format!("{alloc_kib:.0} KB"),
            "usageText": usage_text
        }));
    }

    json!({
        "totalKib": total_kib,
        "freeKib": (total_kib - allocated_kib_sum).max(0.0),
        "segments": segments,
        "sectorOptions": sector_opts,
        "rows": rows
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

fn make_prereq_opt(value: &str, label: &str, missing_reason: Option<&str>) -> Value {
    match missing_reason {
        Some(reason) => json!({
            "value": value,
            "label": label,
            "disabled": true,
            "disabledReason": reason
        }),
        None => json!({
            "value": value,
            "label": label
        }),
    }
}

fn build_available_feature_options(config: &Value) -> Value {
    let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
    let has_encoder = hw_drv["encoderCapability"].as_str() == Some("present");
    let has_torque = hw_drv["torqueCapability"].as_str() == Some("present");

    let comp_children = config["instances"]["algo-compensator"]["parameters"]["children"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let has_friction_comp = config["instances"]["algo-compensator"]["enabled"].as_bool()
        == Some(true)
        && comp_children.iter().any(|c| {
            c["type"].as_str() == Some("friction")
                && c["compiled"].as_bool() != Some(false)
                && c["enabled"].as_bool() != Some(false)
        });
    let has_harmonic_comp = config["instances"]["algo-compensator"]["enabled"].as_bool()
        == Some(true)
        && comp_children.iter().any(|c| {
            c["type"].as_str() == Some("torque_harmonic")
                && c["compiled"].as_bool() != Some(false)
                && c["enabled"].as_bool() != Some(false)
        });

    let has_speed_loop = config["instances"]["app-control"]["parameters"]["controlLoops"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("speed")));

    let need_tq = (!has_torque).then_some("需先在「执行器」中添加力矩传感器");
    let need_enc = (!has_encoder).then_some("需先在「执行器」中添加编码器");

    fn fault_category_group(kind: &str) -> (usize, &'static str) {
        match kind {
            "phase_current"
            | "phase_current_offset"
            | "adc"
            | "bus_undervoltage"
            | "bus_overvoltage"
            | "phase_loss"
            | "gate_driver" => (0, "电流与功率"),
            "motor_overtemperature" | "inverter_overtemperature" => (1, "温度保护"),
            "encoder_electrical_offset"
            | "encoder_timeout"
            | "encoder_checksum"
            | "gw_overspeed"
            | "gw_airgap"
            | "gw_overtemperature"
            | "torque_zero"
            | "torque_timeout"
            | "torque_checksum" => (2, "传感器反馈"),
            "overspeed" | "control_oscillation" | "sensorless" => (3, "运动与观测"),
            "foc_interrupt_timeout" | "timing" | "numeric" | "command" => (4, "实时与通信"),
            _ => (5, "校准诊断"),
        }
    }

    let mut fault_ranked: Vec<(usize, usize, Value)> = configuration::catalog()["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, p)| p["template"].is_object())
        .filter_map(|(idx, p)| {
            let kind = p["id"].as_str()?;
            if firmware_policy::fault_unavailable_reason(kind).is_some() {
                return None;
            }
            let title = configuration::label(&p["title"]).to_owned();
            let reason = fault_prerequisite_reason(config, kind);
            let (grp_rank, grp_name) = fault_category_group(kind);
            let mut opt = make_prereq_opt(kind, &title, reason);
            opt["group"] = json!(grp_name);
            Some((grp_rank, idx, opt))
        })
        .collect();
    fault_ranked.sort_by_key(|(gr, idx, _)| (*gr, *idx));
    let fault_options: Vec<Value> = fault_ranked.into_iter().map(|(_, _, o)| o).collect();

    json!({
        "observer": [
            make_prereq_opt("sensorless", "无感控制", None),
            make_prereq_opt("torque_dob", "负载力矩扰动观测器", need_tq)
        ],
        "filter": [
            make_prereq_opt("temperature_low_pass", "温度低通滤波器", None),
            make_prereq_opt("load_torque_low_pass", "负载力矩低通滤波器", need_tq),
            make_prereq_opt(
                "load_torque_motor_speed_notch",
                "负载力矩动态陷波器",
                need_tq.or(need_enc)
            )
        ],
        "compensator": [
            make_prereq_opt("friction", "摩擦补偿", need_enc),
            make_prereq_opt("torque_harmonic", "负载力矩倍频", need_tq),
            make_prereq_opt("torque_inertia", "负载力矩动态惯量", need_tq)
        ],
        "controlLoops": [
            make_prereq_opt("speed", "速度环", None),
            make_prereq_opt(
                "position",
                "位置环",
                (!has_speed_loop).then_some("需先启用「速度环」")
            ),
            make_prereq_opt("pd", "PD环", None),
            make_prereq_opt("torque", "力矩环", need_tq)
        ],
        "calibration": [
            make_prereq_opt("nonlinear", "编码器标定", need_enc),
            make_prereq_opt("electrical_zero", "电角度零位校准", need_enc),
            make_prereq_opt(
                "friction",
                "摩擦辨识",
                need_enc.or((!has_friction_comp).then_some("需先在「补偿器」中启用摩擦补偿"))
            ),
            make_prereq_opt(
                "torque_ripple",
                "负载力矩倍频辨识",
                need_tq
                    .or(need_enc)
                    .or((!has_harmonic_comp).then_some("需先在「补偿器」中启用负载力矩倍频"))
            )
        ],
        "scheduleTasks": [
            make_prereq_opt("sound", "MIDI 发声任务", None)
        ],
        "communication": [
            make_prereq_opt("canfd", "CAN-FD", None),
            make_prereq_opt("ethercat", "EtherCAT", None),
            make_prereq_opt(
                "shared_memory",
                "共享内存",
                (!crate::communication::supports_shared_memory(config))
                    .then_some("共享内存通信仅适用于多核 MCU")
            )
        ],
        "faults": fault_options
    })
}

fn build_sensorless_fields(config: &Value) -> Vec<Value> {
    let obs_params = &config["instances"]["algo-observer"]["parameters"];
    let cur_sel = crate::sensorless::selection(config);
    let obs_kind = if matches!(cur_sel, "flux" | "smo") {
        cur_sel
    } else {
        obs_params["sensorlessObserver"]
            .as_str()
            .filter(|s| matches!(*s, "flux" | "smo"))
            .unwrap_or("flux")
    };
    let startup = obs_params["sensorlessStartup"]
        .as_str()
        .filter(|s| matches!(*s, "forced" | "hfi"))
        .unwrap_or("forced");
    let is_forced = startup == "forced";
    let is_hfi = startup == "hfi";

    let active_child = obs_params["children"]
        .as_array()
        .and_then(|arr| arr.iter().find(|c| c["type"].as_str() == Some(obs_kind)));
    let pll_bw = active_child
        .and_then(|c| c["parameters"]["pllBandwidthHz"].as_f64())
        .unwrap_or(50.0);
    let smo_gain = active_child
        .and_then(|c| c["parameters"]["gain"].as_f64())
        .unwrap_or(5.0);

    let mut fields = vec![
        json!({
            "key": "sensorlessObserver",
            "label": "观测器",
            "type": "select",
            "value": obs_kind,
            "options": [
                { "value": "flux", "label": "磁链" },
                { "value": "smo", "label": "滑模" }
            ],
            "op": "set_sensorless_param"
        }),
        json!({
            "key": "sensorlessStartup",
            "label": "低速启动",
            "type": "select",
            "value": startup,
            "options": [
                { "value": "forced", "label": "强拖" },
                { "value": "hfi", "label": "高频注入" }
            ],
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/sensorlessStartup"
        }),
    ];
    if obs_kind == "smo" {
        fields.push(json!({
            "key": "gain",
            "label": "滑模注入幅值",
            "type": "number",
            "unit": "V",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": smo_gain,
            "op": "set_sensorless_child_param"
        }));
    }
    fields.extend([
        json!({
            "key": "pllBandwidthHz",
            "label": "锁相环带宽",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": pll_bw,
            "op": "set_sensorless_child_param"
        }),
        json!({
            "key": "startupCurrentA",
            "label": "强拖电流",
            "type": "number",
            "unit": "A",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_forced,
            "value": obs_params["startupCurrentA"].as_f64().unwrap_or(1.2),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/startupCurrentA"
        }),
        json!({
            "key": "handoffElectricalHz",
            "label": "切换电频率",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": obs_params["handoffElectricalHz"].as_f64().unwrap_or(20.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/handoffElectricalHz"
        }),
        json!({
            "key": "startupAccelerationHzS",
            "label": "启动加速度",
            "type": "number",
            "unit": "Hz/s",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": obs_params["startupAccelerationHzS"].as_f64().unwrap_or(10.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/startupAccelerationHzS"
        }),
        json!({
            "key": "handoffTimeMs",
            "label": "切换时长",
            "type": "number",
            "unit": "ms",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "value": obs_params["handoffTimeMs"].as_f64().unwrap_or(500.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/handoffTimeMs"
        }),
        json!({
            "key": "hfiFrequencyHz",
            "label": "注入频率",
            "type": "number",
            "unit": "Hz",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_hfi,
            "value": obs_params["hfiFrequencyHz"].as_f64().unwrap_or(2000.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/hfiFrequencyHz"
        }),
        json!({
            "key": "hfiVoltageV",
            "label": "注入电压",
            "type": "number",
            "unit": "V",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_hfi,
            "value": obs_params["hfiVoltageV"].as_f64().unwrap_or(1.0),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/hfiVoltageV"
        }),
        json!({
            "key": "hfiPolarityCurrentA",
            "label": "极性检测电流",
            "type": "number",
            "unit": "A",
            "min": 0.0,
            "exclusiveMin": true,
            "max": Value::Null,
            "disabled": !is_hfi,
            "value": obs_params["hfiPolarityCurrentA"].as_f64().unwrap_or(0.5),
            "op": "set_pointer",
            "pointer": "/instances/algo-observer/parameters/hfiPolarityCurrentA"
        }),
    ]);
    fields
}

fn fault_prerequisite_reason(config: &Value, kind: &str) -> Option<&'static str> {
    if let Some(r) = firmware_policy::fault_unavailable_reason(kind) {
        return Some(r);
    }
    let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
    let has_encoder = hw_drv["encoderCapability"].as_str() == Some("present");
    let has_torque = hw_drv["torqueCapability"].as_str() == Some("present");

    match kind {
        "sensorless" => {
            if crate::sensorless::selection(config) == "none" {
                return Some("需先在「观测器」中启用无感控制");
            }
        }
        "torque_zero" | "torque_timeout" | "torque_checksum" => {
            if !has_torque {
                return Some("需先在「执行器」中添加力矩传感器");
            }
        }
        "encoder_timeout"
        | "encoder_checksum"
        | "encoder_electrical_offset"
        | "calibration_travel"
        | "calibration_direction"
        | "calibration_angle"
        | "calibration_output"
        | "calibration_coherence" => {
            if !has_encoder {
                return Some("需先在「执行器」中添加编码器");
            }
        }
        "gw_overspeed" | "gw_airgap" | "gw_overtemperature" => {
            if !has_encoder || hw_drv["motorEncoderVendor"].as_str() != Some("gongwang") {
                return Some("需在「执行器」中选择弓望编码器");
            }
        }
        "gate_driver" => {
            if !hw_drv["gateDriverModel"]
                .as_str()
                .is_some_and(|m| m.starts_with("DRV8353"))
            {
                return Some("需在「驱动板 -> 栅极驱动器」中选择智能栅极驱动芯片 (DRV8353)");
            }
        }
        _ => {}
    }
    firmware_policy::fault_availability(config, kind)
}

fn populate_default_fault_thresholds(config: &mut Value) {
    let act = crate::model::active_equipment(config, "actuators").clone();
    let drv = crate::model::active_equipment(config, "drivers").clone();
    let motor_warn_c = act["motor"]["warningTemperatureC"].as_f64().unwrap_or(85.0);
    let motor_max_c = act["motor"]["maxTemperatureC"]
        .as_f64()
        .unwrap_or(105.0)
        .max(motor_warn_c + 5.0);
    let motor_rec_c = (motor_warn_c - 10.0).max(0.0);
    let bus_v = drv["busVoltageV"].as_f64().unwrap_or(48.0);
    let bus_min_v = drv["busVoltageMinV"]
        .as_f64()
        .filter(|v| *v > 0.0)
        .unwrap_or((bus_v * 0.5).max(12.0));
    let bus_max_v = drv["busVoltageMaxV"]
        .as_f64()
        .filter(|v| *v > bus_min_v)
        .unwrap_or((bus_v * 1.25).max(60.0));

    let Some(faults) = config["design"]["faults"].as_array_mut() else {
        return;
    };
    for f in faults {
        let kind = f["detection"]["kind"].as_str().unwrap_or("");
        match kind {
            "bus_undervoltage" => {
                if f["detection"]["thresholdV"].is_null() {
                    f["detection"]["thresholdV"] = json!(bus_min_v);
                }
            }
            "bus_overvoltage" => {
                if f["detection"]["thresholdV"].is_null() {
                    f["detection"]["thresholdV"] = json!(bus_max_v);
                }
            }
            "phase_loss" => {
                if f["detection"]["durationMs"].is_null() {
                    f["detection"]["durationMs"] = json!(50.0);
                }
            }
            "motor_overtemperature" => {
                if f["detection"]["warningC"].is_null() {
                    f["detection"]["warningC"] = json!(motor_warn_c);
                }
                if f["detection"]["tripC"].is_null() {
                    f["detection"]["tripC"] = json!(motor_max_c);
                }
                if f["detection"]["recoveryC"].is_null() {
                    f["detection"]["recoveryC"] = json!(motor_rec_c);
                }
            }
            "inverter_overtemperature" => {
                if f["detection"]["warningC"].is_null() {
                    f["detection"]["warningC"] = json!(85.0);
                }
                if f["detection"]["tripC"].is_null() {
                    f["detection"]["tripC"] = json!(100.0);
                }
                if f["detection"]["recoveryC"].is_null() {
                    f["detection"]["recoveryC"] = json!(75.0);
                }
            }
            _ => {}
        }
    }
}

fn build_schedule_view(config: &Value) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let hw_periph = &config["instances"]["hw-peripherals"]["parameters"];
    let pwm_hz = hw_periph["pwmHz"].as_f64().unwrap_or(20_000.0);
    let div = hw_periph["currentLoopDivider"].as_f64().unwrap_or(1.0).max(1.0);
    let current_hz = pwm_hz / div;

    let prio_options: Vec<Value> = (1..=15)
        .map(|p| json!({ "value": p, "label": format!("P{p}") }))
        .collect();

    let mut rows = vec![json!({
        "id": "current",
        "name": "FOC 中断",
        "priority": 0,
        "priorityText": "P0",
        "priorityOptions": prio_options,
        "entries": "ADC 采样 → 电流环 → SVPWM",
        "frequencyHz": current_hz,
        "rateText": format_freq_rate_label(current_hz),
        "minHz": 1000.0,
        "maxHz": 100_000.0,
        "readonly": true
    })];
    let mut fields = Vec::new();
    let mut optional_ids = Vec::new();

    if let Some(tasks) = config["design"]["schedule"]["tasks"].as_array() {
        let mut sorted = tasks.clone();
        crate::schedule::sort_tasks(&mut sorted);
        for t in &sorted {
            let tid = t["id"].as_str().unwrap_or("");
            if tid == "current" || t["trigger"].as_str() == Some("current") {
                continue;
            }
            if tid == crate::schedule::SOUND_TASK {
                optional_ids.push(json!("sound"));
            }
            let raw_tname = t["name"].as_str().unwrap_or(tid);
            let tname = if tid == "diagnostics" {
                "故障检测"
            } else {
                raw_tname
            };
            let prio = t["priority"].as_i64().unwrap_or(1).clamp(1, 15);
            let hz = t["frequencyHz"]
                .as_f64()
                .or_else(|| {
                    if tid == "control" {
                        config["instances"]["app-control"]["parameters"]["outerHz"].as_f64()
                    } else {
                        None
                    }
                })
                .unwrap_or(1000.0);
            let chain = match tid {
                "diagnostics" => "过流 / 过欠压 / 过温 / 超速保护检测".to_owned(),
                "control" => "CiA 402 状态机 → 运动控制外环".to_owned(),
                "communication" => "J-Link / 总线报文收发与指令处理".to_owned(),
                "calibration" => "零位与辨识校准状态推进".to_owned(),
                "temperature" => "电机与驱动板 NTC 温度采样及低通滤波".to_owned(),
                "sound" => "电机高频谐波 MIDI 提示音合成".to_owned(),
                _ => t["entries"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" → ")
                    })
                    .unwrap_or_default(),
            };
            let (min_hz, max_hz) = match tid {
                "temperature" => (1.0, 1000.0),
                "sound" => (100.0, 2000.0),
                _ => (1.0, 50_000.0),
            };
            rows.push(json!({
                "id": tid,
                "name": tname,
                "priority": prio,
                "priorityText": format!("P{prio}"),
                "priorityOptions": prio_options,
                "entries": chain,
                "frequencyHz": hz,
                "rateText": format_freq_rate_label(hz),
                "minHz": min_hz,
                "maxHz": max_hz,
                "readonly": false
            }));

            fields.push(json!({
                "key": format!("task_freq_{tid}"),
                "taskId": tid,
                "label": format!("{tname}频率"),
                "type": "number",
                "unit": "Hz",
                "min": min_hz,
                "max": max_hz,
                "value": hz,
                "op": "set_schedule_task_freq"
            }));
        }
    }

    (rows, fields, optional_ids)
}

fn build_fault_views(config: &Value) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let catalog_faults = configuration::catalog()["faults"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut selected_kinds = Vec::new();
    let mut rows = Vec::new();
    let mut threshold_cards = Vec::new();

    if let Some(faults) = config["design"]["faults"].as_array() {
        for r in faults {
            let fid = r["id"].as_str().unwrap_or("");
            let kind = r["detection"]["kind"].as_str().unwrap_or("");
            if !kind.is_empty() {
                selected_kinds.push(json!(kind));
            }
            let preset_opt = catalog_faults
                .iter()
                .find(|p| p["id"].as_str() == Some(kind));
            let display_name = preset_opt
                .map(|p| configuration::label(&p["title"]).to_owned())
                .or_else(|| {
                    firmware_policy::FAULTS
                        .iter()
                        .find(|(_, k, _)| *k == kind)
                        .map(|(_, _, t)| (*t).to_owned())
                })
                .unwrap_or_else(|| r["name"].as_str().unwrap_or("保护规则").to_owned());

            let code = r["code"].as_u64().unwrap_or(0x4001);
            let sev_ui = match r["severity"].as_str().unwrap_or("error") {
                "warning" | "info" => "warning",
                _ => "error",
            };
            let act_ui = match r["action"].as_str().unwrap_or("stop") {
                "none" | "report" => "none",
                "brake" => "brake",
                _ => "stop",
            };
            let rec_ui = match r["recovery"].as_str().unwrap_or("command") {
                "automatic" => "automatic",
                "power_cycle" => "power_cycle",
                _ => "command",
            };
            let manual_only = firmware_policy::manual_recovery_required(kind);
            let rec_opts = vec![
                json!({ "value": "command", "label": "手动恢复" }),
                make_prereq_opt(
                    "automatic",
                    "自动恢复",
                    manual_only.then_some("此故障仅支持手动恢复或复位恢复"),
                ),
                json!({ "value": "power_cycle", "label": "复位恢复" }),
            ];

            rows.push(json!({
                "id": fid,
                "kind": kind,
                "code": code,
                "codeHex": format!("0x{code:04X}"),
                "displayName": display_name,
                "severityUi": sev_ui,
                "actionUi": act_ui,
                "recovery": rec_ui,
                "recoveryOptions": rec_opts
            }));

            if let Some(preset) = preset_opt
                && let Some(p_fields) = preset["fields"].as_array()
                && !p_fields.is_empty()
            {
                let mut f_list = Vec::new();
                for pf in p_fields {
                    let fkey = pf["key"].as_str().unwrap_or("");
                    if fkey.is_empty() {
                        continue;
                    }
                    let (clean_min, excl) = sanitize_bound(pf["min"].as_f64());
                    let (clean_max, _) = sanitize_bound(pf["max"].as_f64());
                    let cur_v = r["detection"]
                        .get(fkey)
                        .filter(|v| !v.is_null())
                        .cloned()
                        .or_else(|| pf.get("defaultValue").cloned())
                        .unwrap_or(Value::Null);
                    f_list.push(json!({
                        "key": fkey,
                        "faultId": fid,
                        "label": configuration::label(&pf["label"]),
                        "type": pf["type"].as_str().unwrap_or("number"),
                        "unit": pf["unit"].as_str().unwrap_or(""),
                        "min": clean_min,
                        "exclusiveMin": excl || pf["exclusiveMin"].as_bool() == Some(true),
                        "max": clean_max,
                        "value": cur_v,
                        "op": "set_fault_detection"
                    }));
                }
                if !f_list.is_empty() {
                    threshold_cards.push(json!({
                        "id": fid,
                        "title": display_name,
                        "fields": f_list
                    }));
                }
            }
        }
    }

    (selected_kinds, rows, threshold_cards)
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
                    None => coerce_like(&Value::Null, new_val),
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
            if f.is_finite() && f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_991.0 {
                return json!(f as i64);
            }
            return json!(f);
        }
    }
    if incoming.is_f64()
        && let Some(f) = incoming.as_f64()
        && f.is_finite()
        && f.fract() == 0.0
        && f.abs() <= 9_007_199_254_740_991.0
    {
        return json!(f as i64);
    }
    incoming
}

pub fn handle_rpc_request(state: &mut ServeState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "server.info" | "daemon.info" => Ok(json!({
            "tool": "rtcode",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": 5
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
            let name = state.configuration["name"].as_str().unwrap_or("project");
            let out_dir = paths::project_output(name, state.project_path.as_deref());
            let view = crate::build_view(&state.configuration);
            let mut prof = rtlink_profile::build_rtlink_profile(&view, None);
            prof["baseDir"] = json!(out_dir.display().to_string());
            Ok(prof)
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
                if req["method"].as_str() == Some("server.shutdown") {
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    if let Ok(s) = serde_json::to_string(&ack) {
                        let _ = writeln!(writer, "{s}");
                        let _ = writer.flush();
                    }
                    std::process::exit(0);
                }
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

    #[test]
    fn sdo_entries_strictly_mirror_configuration_cards_and_prerequisites() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let proj = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
        let mut state = ServeState::new(root.clone(), Some(&proj)).expect("init serve state");
        let st = state.build_project_state();

        // 1. Unified `温度低通` filter migrated from legacy motor/inverter temperature filters
        let filter_children = st["compiledChildren"]["algo-filter"].as_array().unwrap();
        assert!(filter_children.contains(&json!("temperature_low_pass")));
        assert!(!filter_children.contains(&json!("motor_temperature_low_pass")));
        assert!(!filter_children.contains(&json!("inverter_temperature_low_pass")));

        // 2. Without torque sensor on YITA_100P, torque-dependent features are disabled with tooltips
        let obs_opts = st["availableOptions"]["observer"].as_array().unwrap();
        assert_eq!(obs_opts.len(), 2);
        assert_eq!(obs_opts[0]["value"], "sensorless");
        assert_eq!(obs_opts[0]["label"], "无感控制");
        let dob = obs_opts.iter().find(|o| o["value"] == "torque_dob").unwrap();
        assert_eq!(dob["disabled"], true);
        assert!(dob["disabledReason"].as_str().unwrap().contains("力矩传感器"));

        let loop_opts = st["availableOptions"]["controlLoops"].as_array().unwrap();
        let tq_loop = loop_opts.iter().find(|o| o["value"] == "torque").unwrap();
        assert_eq!(tq_loop["disabled"], true);
        let pd_loop = loop_opts.iter().find(|o| o["value"] == "pd").unwrap();
        assert_eq!(pd_loop["label"], "PD环");

        let cal_opts = st["availableOptions"]["calibration"].as_array().unwrap();
        let enc_cal = cal_opts.iter().find(|o| o["value"] == "nonlinear").unwrap();
        assert_eq!(enc_cal["label"], "编码器标定");
        let rip_cal = cal_opts.iter().find(|o| o["value"] == "torque_ripple").unwrap();
        assert_eq!(rip_cal["label"], "负载力矩倍频辨识");
        assert_eq!(rip_cal["disabled"], true);

        // 3. SDO dictionary strictly matches active Configuration Page Cards (zero phantom `cal.*`, `hw-platform.*`, `adc_reference_v`, or `null` params)
        let prof = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 10, "method": "project.profile"}),
        )["result"]
            .clone();
        let sdos = prof["sdo"].as_array().unwrap();
        assert!(!sdos.is_empty());
        for e in sdos {
            let id = e["id"].as_str().unwrap_or("");
            assert!(
                !id.starts_with("cal.")
                    && !id.starts_with("hw-platform.")
                    && !id.starts_with("hw-peripherals.")
                    && id != "board.adc_reference_v",
                "unexpected non-card SDO entry: {id}"
            );
            assert!(
                !e["defaultValue"].is_null(),
                "SDO entry `{id}` must not have null defaultValue"
            );
            assert!(
                !id.contains("torqueDivider"),
                "unselected torque loop parameter leaked into SDO: {id}"
            );
        }
        let sections: Vec<&str> = sdos
            .iter()
            .filter_map(|e| e["section"].as_str())
            .collect();
        assert!(sections.contains(&"电流采样"));
        assert!(sections.contains(&"电压采样"));
        assert!(sections.contains(&"PWM"));
        assert!(sections.contains(&"温度低通滤波器"));
        assert!(sections.contains(&"PD环"));

        // 4. Test new mutations (`set_angle_delay`, `set_current_offset_cal`, `set_optional_schedule_tasks`,
        // `set_schedule_task_freq`, `set_schedule_task_priority`, `set_observer_selections`, `set_encoder_bitrate`, `set_fault_rule`)
        let first_fault_id = st["faultRows"][0]["id"].as_str().unwrap().to_owned();
        assert!(st["faultRows"].as_array().unwrap().len() >= 10);
        for (idx, m_params) in [
            json!({"op": "set_angle_delay", "delayCycles": 1.8}),
            json!({"op": "set_current_offset_cal", "captureOnEnable": true, "offsetDurationMs": 64.0}),
            json!({"op": "set_optional_schedule_tasks", "tasks": ["sound"]}),
            json!({"op": "set_schedule_task_freq", "taskId": "sound", "frequencyHz": 1200.0}),
            json!({"op": "set_schedule_task_priority", "taskId": "diagnostics", "priority": 2}),
            json!({"op": "set_observer_selections", "selections": ["sensorless"]}),
            json!({"op": "set_sensorless_param", "value": "smo"}),
            json!({"op": "set_sensorless_child_param", "key": "gain", "value": 6.5}),
            json!({"op": "set_encoder_bitrate", "bitrate": 2_500_000.0}),
            json!({"op": "set_fault_rule", "faultId": first_fault_id, "code": "0x4123", "severity": "warning", "action": "brake", "recovery": "power_cycle"}),
        ]
        .into_iter()
        .enumerate()
        {
            let resp = handle_rpc_request(
                &mut state,
                &json!({"jsonrpc": "2.0", "id": 20 + idx, "method": "project.mutate", "params": m_params}),
            );
            assert!(
                resp.get("error").is_none(),
                "project.mutate failed for {m_params}: {resp}"
            );
        }
        let updated = state.build_project_state();
        assert_eq!(updated["currentLoopExtras"]["angleDelayEnabled"], true);
        assert_eq!(updated["currentLoopExtras"]["angleDelayCycles"], 1.8);
        assert_eq!(updated["currentSamplingExtras"]["captureOnEnable"], true);
        assert_eq!(updated["driverDevices"]["encoderBitrate"], 2_500_000);
        assert!(
            updated["observerSelections"]
                .as_array()
                .unwrap()
                .contains(&json!("sensorless"))
        );
        // With `sensorlessStartup == "forced"`, HFI fields are disabled (`disabled == true`) while `startupCurrentA` is enabled (`disabled == false`)
        let sl_fields = updated["sensorlessFields"].as_array().unwrap();
        let forced_f = sl_fields
            .iter()
            .find(|f| f["key"] == "startupCurrentA")
            .unwrap();
        let hfi_f = sl_fields
            .iter()
            .find(|f| f["key"] == "hfiFrequencyHz")
            .unwrap();
        assert_eq!(forced_f["disabled"], false);
        assert_eq!(hfi_f["disabled"], true);
        assert!(
            updated["optionalScheduleTasks"]
                .as_array()
                .unwrap()
                .contains(&json!("sound"))
        );

        // 5. Audit all `"service": "rtcode"` RPC methods in `joint-module.rtstudio.json`
        let tpl_bytes = std::fs::read(root.join("configuration/templates/joint-module.rtstudio.json"))
            .expect("read template");
        let tpl: Value = serde_json::from_slice(&tpl_bytes).expect("parse template");
        fn collect_rtcode_rpcs(v: &Value, out: &mut Vec<(String, Option<String>)>) {
            match v {
                Value::Object(m) => {
                    if m.get("action").and_then(Value::as_str) == Some("rpc")
                        && m.get("service").and_then(Value::as_str) == Some("rtcode")
                        && let Some(method) = m.get("method").and_then(Value::as_str)
                    {
                        let op = m
                            .get("params")
                            .and_then(|p| p.get("op"))
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        out.push((method.to_owned(), op));
                    }
                    for val in m.values() {
                        collect_rtcode_rpcs(val, out);
                    }
                }
                Value::Array(arr) => {
                    for item in arr {
                        collect_rtcode_rpcs(item, out);
                    }
                }
                _ => {}
            }
        }
        let mut rpcs = Vec::new();
        collect_rtcode_rpcs(&tpl, &mut rpcs);
        assert!(!rpcs.is_empty());
        let known_methods = [
            "daemon.info",
            "project.state",
            "project.mutate",
            "project.open",
            "project.new",
            "project.save",
            "project.generate",
            "project.build",
            "project.profile",
            "project.scope_profile",
        ];
        let known_ops = [
            "set_pointer",
            "set_mcu",
            "apply_board_preset",
            "apply_actuator_preset",
            "open_workspace_project",
            "toggle_module",
            "toggle_child",
            "set_compiled_children",
            "set_communication_selection",
            "set_canfd_config",
            "set_board_ntc",
            "set_observer_selections",
            "set_sensorless_param",
            "set_sensorless_child_param",
            "set_encoder_bitrate",
            "set_angle_delay",
            "set_current_offset_cal",
            "set_optional_schedule_tasks",
            "set_schedule_task_freq",
            "set_schedule_task_priority",
            "set_selected_faults",
            "set_fault_rule",
            "set_fault_detection",
            "set_calibration_features",
            "set_actuator_sensors",
            "apply_driver_device",
            "bind_sensor_interface",
            "set_flash_mode",
            "set_flash_single",
            "set_flash_start",
            "set_flash_end",
            "rescan_toolchains",
            "set_codebase",
            "set_sdk",
            "reload_schemas",
            "recheck",
            "set_boot_mode",
            "export_bundle",
        ];
        for (m, op_opt) in rpcs {
            assert!(
                known_methods.contains(&m.as_str()),
                "template references unknown rtcode RPC method: {m}"
            );
            if let Some(op) = op_opt {
                assert!(
                    known_ops.contains(&op.as_str()),
                    "template references unknown project.mutate op: {op}"
                );
            }
        }
    }

    #[test]
    fn blank_project_configures_yita_100p_field_by_field_with_zero_errors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let mut state = ServeState::new(root, None).expect("init serve state");
        let _ = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "project.new"}),
        );

        let steps = vec![
            // 1. 概览: 工程名称
            json!({"op": "set_pointer", "pointer": "/name", "value": "YITA_100P_LIVE"}),
            // 2. 驱动板: 预设板型 + 电源/电流限流/采样/PWM/栅极驱动
            json!({"op": "apply_board_preset", "presetId": "ytd-hpm5e3y"}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/name", "value": "YITA_100P"}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/ratedCurrentA", "value": 8.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/maxCurrentA", "value": 10.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/shuntResistanceOhm", "value": 0.002}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/currentAmplifierGain", "value": 10.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/phaseCurrentScale", "value": 50.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/adcBits", "value": 16}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/busVoltageV", "value": 48.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/busVoltageScale", "value": 25.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/pwmHz", "value": 20000}),
            json!({"op": "set_pointer", "pointer": "/instances/hw-peripherals/parameters/currentLoopDivider", "value": 1}),
            json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/deadtimeNs", "value": 500}),
            json!({"op": "apply_driver_device", "role": "gate", "deviceId": "discrete"}),
            json!({"op": "set_pointer", "pointer": "/instances/hw-drivers/parameters/gateDriverEnablePin", "value": "PF06"}),
            json!({"op": "set_pointer", "pointer": "/instances/hw-drivers/parameters/gateDriverEnableLevel", "value": "low"}),
            // 3. 执行器: 电机参数(带限流!) + 减速器 + 弓望双编码器 2.5Mbps
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/name", "value": "YITA_100P"}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/polePairs", "value": 14}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/resistanceOhm", "value": 0.095833333}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inductanceDH", "value": 0.000089633333333}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inductanceQH", "value": 0.0000932}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/fluxWb", "value": 0.006063}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inertiaKgM2", "value": 0.00001}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedCurrentA", "value": 6.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxCurrentA", "value": 8.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedSpeedRpm", "value": 1000.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxSpeedRpm", "value": 3000.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ntcModel", "value": "B3900_100K"}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/warningTemperatureC", "value": 85.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxTemperatureC", "value": 105.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/reducer/ratio", "value": 22.1538}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedTorqueNm", "value": 45.0}),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/reducer/maxOutputTorqueNm", "value": 90.0}),
            json!({"op": "set_actuator_sensors", "sensors": ["encoder"]}),
            json!({"op": "apply_driver_device", "role": "encoder", "deviceId": "gw"}),
            json!({"op": "bind_sensor_interface", "role": "encoder", "target": "UART0"}),
            json!({"op": "set_encoder_bitrate", "bitrate": 2_500_000.0}),
            // 4. 电流环 + 调制器 + 滤波器
            json!({"op": "set_pointer", "pointer": "/instances/algo-current/parameters/bandwidthHz", "value": 1000.0}),
            json!({"op": "set_pointer", "pointer": "/instances/algo-current/parameters/angleSource", "value": "encoder"}),
            json!({"op": "set_angle_delay", "delayCycles": 1.5}),
            json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/method", "value": "svpwm"}),
            json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/dutyMin", "value": 0.05}),
            json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/dutyMax", "value": 0.99}),
            json!({"op": "set_compiled_children", "moduleId": "algo-filter", "types": ["temperature_low_pass"]}),
            json!({"op": "set_pointer", "pointer": "/instances/algo-filter/parameters/children/0/parameters/cutoffHz", "value": 0.8}),
            // 5. 调度器 + 控制环 + 状态机 + 校准
            json!({"op": "set_schedule_task_freq", "taskId": "diagnostics", "frequencyHz": 1000.0}),
            json!({"op": "set_schedule_task_freq", "taskId": "control", "frequencyHz": 4000.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/controlLoops", "value": ["speed", "position", "pd"]}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionFeedback", "value": "motor_reduction"}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedFeedback/motor_reduction/method", "value": "pll"}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedFeedback/motor_reduction/bandwidthHz", "value": 159.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedKp", "value": 7.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedKi", "value": 10.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedKd", "value": 0.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionKp", "value": 15.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionKi", "value": 0.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionKd", "value": 0.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/pdKp", "value": 0.5}),
            json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/pdKd", "value": 0.05}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/stateMachine", "value": "cia402"}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/cia402Modes", "value": ["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc"]}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileVelocityRadS", "value": 0.3}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileAccelerationRadS2", "value": 0.5}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileDecelerationRadS2", "value": 1.0}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileTorqueSlopeNmS", "value": 0.5}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profilePositionWindowRad", "value": 0.02}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileVelocityWindowRadS", "value": 0.03}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileTorqueWindowNm", "value": 0.03}),
            json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileTargetTimeMs", "value": 100}),
            json!({"op": "set_calibration_features", "features": ["electrical_zero"]}),
            json!({"op": "set_pointer", "pointer": "/instances/app-calibration/parameters/electricalZeroCurrentA", "value": 5.0}),
            // 6. 故障 + 构建
            json!({"op": "set_selected_faults", "kinds": [
                "phase_current", "bus_undervoltage", "bus_overvoltage",
                "encoder_electrical_offset", "phase_current_offset", "adc",
                "motor_overtemperature", "inverter_overtemperature", "foc_interrupt_timeout",
                "encoder_timeout", "encoder_checksum", "overspeed", "control_oscillation"
            ]}),
            json!({"op": "set_pointer", "pointer": "/build/optimization", "value": "O3"}),
            json!({"op": "set_pointer", "pointer": "/build/lto", "value": true}),
            json!({"op": "set_boot_mode", "mode": "none"}),
        ];

        for (i, step) in steps.into_iter().enumerate() {
            let resp = handle_rpc_request(
                &mut state,
                &json!({"jsonrpc": "2.0", "id": 100 + i, "method": "project.mutate", "params": step}),
            );
            assert!(
                resp.get("error").is_none(),
                "step #{i} ({step}) failed: {resp}"
            );
        }

        let st = state.build_project_state();
        assert_eq!(
            st["validation"]["totalErrors"],
            0,
            "expected 0 validation errors, got: {}",
            serde_json::to_string_pretty(&st["validation"]).unwrap()
        );
        let view = crate::build_view(&state.configuration);
        let hpm_check = crate::generator::boards::hpm::inspect(&view);
        assert_eq!(
            hpm_check["ready"],
            true,
            "expected HPM5E3Y board adapter ready, got issues: {}",
            serde_json::to_string_pretty(&hpm_check["issues"]).unwrap()
        );
    }

    #[test]
    fn all_sixteen_neo_actuators_pair_cleanly_from_blank_project() {
        let root = crate::workspace_root();
        let generator = crate::generator::Generator::with_assets(&root, &root);
        let neo_ids = [
            "neo_45e",
            "neo_45h",
            "neo_50e",
            "neo_55h_kw",
            "neo_55h_ld",
            "neo_55h_smh",
            "neo_65h_kw",
            "neo_65h_ld",
            "neo_65h_smh",
            "neo_75h_kw",
            "neo_75h_ld",
            "neo_75h_smh",
            "neo_80e",
            "neo_95e",
            "neo_95e_mini",
            "neo_125e",
        ];

        let mut state = ServeState::new(root, None).expect("init serve state");
        state.new_project();
        state
            .apply_mutation(&json!({"op": "apply_board_preset", "presetId": "neo"}))
            .expect("apply neo board preset");

        for act_id in neo_ids {
            state
                .apply_mutation(&json!({"op": "apply_actuator_preset", "presetId": act_id}))
                .unwrap_or_else(|e| panic!("apply {act_id} failed: {e}"));
            let st = state.build_project_state();
            assert_eq!(
                st["validation"]["totalErrors"],
                0,
                "expected 0 validation errors for {act_id}, got: {}",
                serde_json::to_string_pretty(&st["validation"]).unwrap()
            );
            let view = crate::build_view(&state.configuration);
            let inspection = generator.inspect(&view);
            assert_eq!(
                inspection["firmwareReady"],
                true,
                "expected firmwareReady=true for {act_id}, got: {}",
                serde_json::to_string_pretty(&inspection).unwrap()
            );
            let v3 = crate::project_v3::compact_to_v3(&state.configuration);
            let mut roundtripped = crate::project_v3::expand_v3_to_internal(&v3);
            crate::firmware_policy::initialize(&mut roundtripped);
            let rt_view = crate::build_view(&roundtripped);
            let rt_inspection = generator.inspect(&rt_view);
            assert_eq!(
                rt_inspection["firmwareReady"],
                true,
                "expected v3 roundtrip firmwareReady=true for {act_id}, got: {}",
                serde_json::to_string_pretty(&rt_inspection).unwrap()
            );
        }
    }
}
