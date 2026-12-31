mod actuator;
mod board;
mod faults;
use super::*;

impl ProjectService {
    pub(crate) fn for_export(
        root: PathBuf,
        template: Option<&Path>,
        board: Option<&str>,
        actuator: Option<&str>,
        name: &str,
    ) -> Result<Self, String> {
        let mut session = Self::initialize(root, template, true)?;
        if template.is_none() {
            session.reset_project();
        }
        if let Some(id) = board {
            session.apply_board_preset(id)?;
        }
        if let Some(id) = actuator {
            session.apply_actuator_preset(id)?;
        }
        session.configuration["name"] = json!(name);
        session.configuration["id"] = json!(name.to_ascii_lowercase());
        session.normalize_current();
        Ok(session)
    }

    pub fn apply_mutation(&mut self, params: &Value) -> Result<Value, String> {
        let op = params["op"].as_str().unwrap_or("");
        if matches!(op, "rescan_toolchains" | "reload_schemas" | "recheck") {
            self.library_check.clear();
        }
        if matches!(op, "rescan_toolchains" | "recheck") {
            self.updates.refresh();
        }
        let indexed_before = (params["indexedField"] == true)
            .then(|| crate::project_schema::compact_project(&self.configuration));
        match op {
            "set_peripheral_pin" => {
                crate::neo_pins::set_pin(
                    &mut self.configuration,
                    params["key"].as_str().unwrap_or(""),
                    &params["value"],
                )?;
                self.normalize_current();
            }
            "set_pwm_timer" => {
                crate::neo_pins::set_pwm_timer(
                    &mut self.configuration,
                    params["timer"].as_str().unwrap_or(""),
                )?;
                self.normalize_current();
            }
            "set_pointer" => {
                let ptr = params["pointer"]
                    .as_str()
                    .ok_or_else(|| "缺少配置字段路径".to_owned())?;
                let val = params.get("value").cloned().unwrap_or(Value::Null);
                if let Some(tail) = ptr.strip_prefix("/extensions/") {
                    let (id, key) = tail.split_once('/').ok_or("扩展字段路径无效")?;
                    let exts = crate::config::catalog::extensions();
                    let field = exts
                        .iter()
                        .find(|d| d["id"] == id)
                        .and_then(|d| d["fields"].as_array())
                        .and_then(|fields| fields.iter().find(|f| f["key"] == key))
                        .ok_or("未找到扩展字段")?;
                    if !rt_shared::model::extensions::valid_value(field, &val) {
                        return Err("扩展字段类型或范围无效".into());
                    }
                }
                if ptr == "/instances/algo-modulation/parameters/dutyMin" {
                    return Err("最小占空比由固件自动计算, 不能手动设置".into());
                }
                if ptr.starts_with("/instances/hw-platform/parameters/coreConfigs/")
                    && ptr.ends_with("/systemTickHz")
                    && crate::core_policy::fixed_tick(
                        self.configuration["target"]["mcu"].as_str().unwrap_or(""),
                    )
                    .is_some()
                {
                    return Err("系统时基固定为 1 kHz".into());
                }
                if ptr == crate::generator::stm32_board::TIMER_POINTER {
                    if !crate::neo_pins::supported(&self.configuration) || !val.is_string() {
                        return Err("当前驱动板或微秒计时器选项无效".into());
                    }
                    crate::generator::stm32_board::microsecond_timer(&self.configuration, &val)?;
                }
                if ptr == "/instances/hw-drivers/parameters/gateDriverEnablePin"
                    && crate::neo_pins::supported(&self.configuration)
                {
                    crate::neo_pins::set_gate(&mut self.configuration, &val)?;
                } else if ptr == "/instances/algo-observer/parameters/sensorlessObserver"
                    && let Some(kind) = val.as_str()
                {
                    crate::sensorless::select(&mut self.configuration, kind)?;
                } else if ptr == "/build/toolchainId" {
                    let id = val.as_str().unwrap_or("");
                    if let Some(tc) = self
                        .toolchains_cache
                        .iter()
                        .find(|tc| !id.is_empty() && toolchains::matches_id(tc, id))
                        .cloned()
                    {
                        set_json_pointer(
                            &mut self.configuration,
                            "/build/compiler",
                            tc["compiler"].clone(),
                        );
                        set_json_pointer(
                            &mut self.configuration,
                            "/build/version",
                            tc["version"].clone(),
                        );
                        set_json_pointer(
                            &mut self.configuration,
                            "/build/toolchainId",
                            tc["id"].clone(),
                        );
                        let supported = toolchains::optimization_levels(&tc);
                        if let Some(current_opt) =
                            self.configuration["build"]["optimization"].as_str()
                            && !current_opt.is_empty()
                            && current_opt != "unselected"
                            && !supported.contains(&current_opt)
                        {
                            let fallback =
                                toolchains::fallback_optimization_level(current_opt, &supported);
                            set_json_pointer(
                                &mut self.configuration,
                                "/build/optimization",
                                json!(fallback),
                            );
                        }
                    } else {
                        set_json_pointer(&mut self.configuration, ptr, val);
                    }
                } else {
                    set_json_pointer(&mut self.configuration, ptr, val.clone());
                    self.sync_board_setting(ptr);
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
                    let cur_sl = crate::sensorless::selection(&self.configuration).to_owned();
                    if want_sl && cur_sl == "none" {
                        let saved_obs_params =
                            &self.saved_configuration["instances"]["algo-observer"]["parameters"];
                        if let Some(saved_ch) = saved_obs_params["children"].as_array() {
                            let mut seeded = self.configuration["instances"]["algo-observer"]
                                ["parameters"]["children"]
                                .as_array()
                                .cloned()
                                .unwrap_or_default();
                            for kind in ["flux", "smo"] {
                                if !seeded.iter().any(|c| c["type"].as_str() == Some(kind))
                                    && let Some(sc) =
                                        saved_ch.iter().find(|c| c["type"].as_str() == Some(kind))
                                {
                                    seeded.push(sc.clone());
                                }
                            }
                            self.configuration["instances"]["algo-observer"]["parameters"]["children"] =
                                Value::Array(seeded);
                        }
                        let pref = self.configuration["instances"]["algo-observer"]["parameters"]
                            ["sensorlessObserver"]
                            .as_str()
                            .filter(|s| matches!(*s, "flux" | "smo"))
                            .or_else(|| {
                                saved_obs_params["sensorlessObserver"]
                                    .as_str()
                                    .filter(|s| matches!(*s, "flux" | "smo"))
                            })
                            .unwrap_or("flux")
                            .to_owned();
                        crate::sensorless::select(&mut self.configuration, &pref)?;
                        if crate::sensorless::selection(&self.saved_configuration) != "none"
                            && self.configuration["instances"]["algo-calibration"]["parameters"]
                                ["nonlinearSource"]
                                .as_str()
                                == Some("forced")
                            && let Some(saved_nl) = self.saved_configuration["instances"]
                                ["algo-calibration"]["parameters"]["nonlinearSource"]
                                .as_str()
                                .filter(|s| s.starts_with("observer:"))
                        {
                            self.configuration["instances"]["algo-calibration"]["parameters"]
                                ["nonlinearSource"] = json!(saved_nl);
                        }
                    } else if !want_sl && cur_sl != "none" {
                        crate::sensorless::select(&mut self.configuration, "none")?;
                    }

                    let mut children =
                        self.configuration["instances"]["algo-observer"]["parameters"]["children"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                    children.retain(|c| c["type"].as_str() != Some("torque_dob"));
                    let any_compiled = children
                        .iter()
                        .any(|c| c["compiled"].as_bool() != Some(false));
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
                    let (target_kind, param_key) = match key.split_once('.') {
                        Some((kind @ ("flux" | "smo"), field)) => (kind.to_owned(), field),
                        _ => {
                            let sl_kind =
                                crate::sensorless::selection(&self.configuration).to_owned();
                            let kind = if matches!(sl_kind.as_str(), "flux" | "smo") {
                                sl_kind
                            } else {
                                "flux".to_owned()
                            };
                            (kind, key)
                        }
                    };
                    if let Some(children) =
                        self.configuration["instances"]["algo-observer"]["parameters"]["children"]
                            .as_array_mut()
                        && let Some(ch) = children
                            .iter_mut()
                            .find(|c| c["type"].as_str() == Some(target_kind.as_str()))
                    {
                        ch["parameters"][param_key] = json!(val.max(1e-6));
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
            "set_encoder_bits" => {
                if let (Some(axis), Some(raw_bits)) =
                    (params["axis"].as_str(), params["bits"].as_f64())
                {
                    let bits = (raw_bits.round() as u64).clamp(1, 24);
                    let counts = 1u64 << bits;
                    let scale = std::f64::consts::TAU / counts as f64;
                    let (bits_key, counts_key, cmds_key) = if axis == "output" {
                        (
                            "outputEncoderBits",
                            "outputEncoderCountsPerRev",
                            "outputEncoderCommands",
                        )
                    } else {
                        (
                            "encoderBits",
                            "motorEncoderCountsPerRev",
                            "motorEncoderCommands",
                        )
                    };
                    let hw = &mut self.configuration["instances"]["hw-drivers"]["parameters"];
                    hw[bits_key] = json!(bits);
                    if !hw[counts_key].is_null() {
                        hw[counts_key] = json!(counts);
                    }
                    if let Some(cmds) = hw[cmds_key].as_array_mut() {
                        for cmd in cmds {
                            if let Some(prev) = cmd["valueScale"].as_f64() {
                                let sign = if prev < 0.0 { -1.0 } else { 1.0 };
                                cmd["valueScale"] = json!(sign * scale);
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_torque_bitrate" => {
                if let Some(bps_f) = params["bitrate"].as_f64() {
                    let bps = (bps_f.round() as u64).clamp(300, 50_000_000);
                    sync_torque_uart_bitrate(&mut self.configuration, Some(bps));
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
                self.apply_board_preset(params["presetId"].as_str().ok_or("缺少驱动板预设")?)?
            }
            "apply_actuator_preset" => {
                self.apply_actuator_preset(params["presetId"].as_str().ok_or("缺少执行器预设")?)?
            }
            "open_workspace_project" => {
                let stem = params["stem"].as_str().ok_or("缺少工程名称")?;
                let candidate = self
                    .resolve_workspace_project(stem)
                    .ok_or_else(|| format!("找不到工作区工程 {stem}"))?;
                self.open_project(&candidate)?;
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
                    let existing =
                        self.configuration["instances"][mod_id]["parameters"]["children"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                    let mut next_children = Vec::new();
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
                    for kind in &wanted {
                        if !next_children
                            .iter()
                            .any(|c| c["type"].as_str() == Some(kind.as_str()))
                        {
                            let mut tpl = self.saved_configuration["instances"][mod_id]
                                ["parameters"]["children"]
                                .as_array()
                                .and_then(|arr| {
                                    arr.iter()
                                        .find(|c| c["type"].as_str() == Some(kind.as_str()))
                                })
                                .cloned()
                                .unwrap_or_else(|| {
                                    let def = configuration::child_definition(mod_id, kind);
                                    if def["template"].is_object() {
                                        def["template"].clone()
                                    } else {
                                        json!({
                                            "id": kind,
                                            "type": kind,
                                            "name": configuration::label(&def["title"]),
                                            "routing": {},
                                            "parameters": {}
                                        })
                                    }
                                });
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
                    if mod_id == "algo-compensator" {
                        let restore_fric = wanted.iter().any(|k| k == "friction");
                        let restore_harm = wanted
                            .iter()
                            .any(|k| k == "harmonic_reducer_torque_harmonic");
                        let proc_key = "procedures";
                        {
                            if let Some(saved_procs) = self.saved_configuration["instances"]
                                ["algo-calibration"]["parameters"][proc_key]
                                .as_array()
                            {
                                let mut cur_procs = self.configuration["instances"]
                                    ["algo-calibration"]["parameters"][proc_key]
                                    .as_array()
                                    .cloned()
                                    .unwrap_or_default();
                                for (allow, target_proc) in [
                                    (restore_fric, "friction"),
                                    (restore_harm, "harmonic_reducer_torque_ripple"),
                                ] {
                                    if allow
                                        && saved_procs
                                            .iter()
                                            .any(|p| p.as_str() == Some(target_proc))
                                        && !cur_procs
                                            .iter()
                                            .any(|p| p.as_str() == Some(target_proc))
                                    {
                                        cur_procs.push(json!(target_proc));
                                    }
                                }
                                self.configuration["instances"]["algo-calibration"]["parameters"]
                                    [proc_key] = Value::Array(cur_procs);
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_communication_selection" => {
                let buses = params["buses"].as_array().ok_or("缺少通信通道列表")?;
                communication::select(&mut self.configuration, buses)?;
                self.normalize_current();
            }
            "set_canfd_config" => {
                let dp = &mut self.configuration["design"]["protocol"];
                if let Some(node_id) = params["nodeId"]
                    .as_u64()
                    .or_else(|| params["nodeId"].as_str().and_then(|s| s.parse().ok()))
                {
                    dp["nodeId"] = json!(node_id.clamp(1, 31));
                }
                if let Some(nom) = params["nominalBitrate"].as_u64().or_else(|| {
                    params["nominalBitrate"]
                        .as_str()
                        .and_then(|s| s.parse().ok())
                }) {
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
                let mut children =
                    self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                let pos = children
                    .iter()
                    .position(|c| c["type"].as_str() == Some("angle_delay"));
                let mut entry = pos.map(|i| children[i].clone()).unwrap_or_else(|| {
                    json!({
                        "id": "angle_delay",
                        "type": "angle_delay",
                        "name": "角度延迟补偿",
                        "compiled": true,
                        "enabled": true,
                        "routing": { "source": "feedback.angle" },
                        "parameters": { "delayCycles": 1.5 }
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
            "set_motor_ntc_divider" => {
                if let Some(ohm) = params["dividerOhm"]
                    .as_f64()
                    .filter(|v| v.is_finite() && (1.0..=1_000_000.0).contains(v))
                {
                    let is_motor_temp = |r: &Value| {
                        r["preset"].as_str() == Some("temperature")
                            && r["name"].as_str() != Some("驱动板温度")
                            && r["id"].as_str() != Some("inverter-temperature")
                    };
                    if let Some(res_arr) =
                        self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                            .as_array_mut()
                    {
                        for r in res_arr {
                            if is_motor_temp(r) {
                                r["settings"]["dividerOhm"] = json!(ohm);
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
                            if is_motor_temp(r) {
                                r["settings"]["dividerOhm"] = json!(ohm);
                            }
                        }
                    }
                    self.normalize_current();
                }
            }
            "set_board_ntc" => {
                if let Some(ntc) = params["ntcModel"].as_str() {
                    if let Some(res_arr) =
                        self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                            .as_array_mut()
                    {
                        for r in res_arr {
                            if r["id"].as_str() == Some("inverter-temperature")
                                || (r["preset"].as_str() == Some("temperature")
                                    && r["name"].as_str() == Some("驱动板温度"))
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
                                    && r["name"].as_str() == Some("驱动板温度"))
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
                    self.configuration["instances"]["hw-peripherals"]["parameters"]["adcOffsetDurationMs"] =
                        json!(dur.max(0.1));
                }
                let mut children =
                    self.configuration["instances"]["algo-compensator"]["parameters"]["children"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                let pos = children
                    .iter()
                    .position(|c| c["type"].as_str() == Some("current_calibration"));
                let mut entry = pos.map(|i| children[i].clone()).unwrap_or_else(|| {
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
                            tasks.retain(|t| t["id"].as_str() != Some(crate::schedule::SOUND_TASK));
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
                let prio_opt = params["priority"].as_i64().or_else(|| {
                    params["priority"]
                        .as_str()
                        .and_then(|s| s.parse::<i64>().ok())
                });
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
                        f["detection"]["kind"].as_str().is_some_and(|k| {
                            wanted.iter().any(|w| w == k)
                                || !crate::deployment::calibration_faults::applicable(
                                    &self.configuration,
                                    k,
                                )
                        })
                    });
                    for kind in &wanted {
                        if existing
                            .iter()
                            .any(|f| f["detection"]["kind"].as_str() == Some(kind.as_str()))
                        {
                            continue;
                        }
                        if !crate::deployment::calibration_faults::applicable(
                            &self.configuration,
                            kind,
                        ) || fault_prerequisite_reason(&self.configuration, kind).is_some()
                        {
                            continue;
                        }
                        if let Some(saved_fault) = self.saved_configuration["design"]["faults"]
                            .as_array()
                            .and_then(|arr| {
                                arr.iter().find(|f| {
                                    f["detection"]["kind"].as_str() == Some(kind.as_str())
                                })
                            })
                            .cloned()
                            .filter(|sf| !existing.iter().any(|ef| ef["id"] == sf["id"]))
                        {
                            existing.push(saved_fault);
                            continue;
                        }
                        if let Some(tpl) = crate::project_schema::instantiate_catalog_fault(
                            &self.configuration,
                            &existing,
                            kind,
                        ) {
                            existing.push(tpl);
                        }
                    }
                    self.configuration["design"]["faults"] = Value::Array(existing);
                    self.normalize_current();
                }
            }
            "move_fault_bit" => self.move_fault_bit(params)?,
            "set_fault_bit" => self.set_fault_bit(params)?,
            "reset_fault_word" => self.reset_fault_word()?,
            "set_fault_rule" => {
                if let Some(fid) = params["faultId"].as_str() {
                    if let Some(faults) = self.configuration["design"]["faults"].as_array_mut()
                        && let Some(fault) =
                            faults.iter_mut().find(|f| f["id"].as_str() == Some(fid))
                    {
                        let kind = fault["detection"]["kind"].as_str().unwrap_or("").to_owned();
                        if let Some(act) = params["action"].as_str()
                            && matches!(act, "none" | "warning" | "stop" | "brake")
                        {
                            fault["action"] = json!(act);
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
                {
                    crate::deployment::fault_limits::edit(
                        &mut self.configuration,
                        fid,
                        dkey,
                        &val,
                    )?;
                    self.normalize_current();
                }
            }
            "set_calibration_features" => {
                if let Some(arr) = params["features"].as_array() {
                    let prev_defaults =
                        crate::project_schema::build_default_faults(&self.configuration);
                    let mut procs = Vec::new();
                    let mut has_torque_zero = false;
                    for item in arr.iter().filter_map(Value::as_str) {
                        match item {
                            "nonlinear" => {
                                procs.push(json!("motor_encoder_nonlinear"));
                            }
                            "torque_zero" => {
                                has_torque_zero = true;
                            }
                            other => procs.push(json!(other)),
                        }
                    }
                    let has_any = !procs.is_empty();
                    let has_elec_zero = procs.iter().any(|p| p.as_str() == Some("electrical_zero"));
                    let has_nonlinear = procs.iter().any(|p| {
                        matches!(
                            p.as_str(),
                            Some("motor_encoder_nonlinear" | "output_encoder_nonlinear")
                        )
                    });
                    if has_elec_zero
                        && self.configuration["instances"]["algo-calibration"]["parameters"]
                            ["electricalZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                    {
                        self.configuration["instances"]["algo-calibration"]["parameters"]
                            ["electricalZeroCurrentA"] = json!(2.0);
                    }
                    if has_nonlinear
                        && self.configuration["instances"]["algo-calibration"]["parameters"]
                            ["nonlinearCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                    {
                        let fallback_cur = self.configuration["instances"]["algo-calibration"]
                            ["parameters"]["electricalZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .unwrap_or(2.0);
                        self.configuration["instances"]["algo-calibration"]["parameters"]
                            ["nonlinearCurrentA"] = json!(fallback_cur);
                    }
                    if procs.iter().any(|p| p.as_str() == Some("friction")) {
                        if !matches!(
                            self.configuration["instances"]["algo-calibration"]["parameters"]
                                ["frictionModel"]
                                .as_str(),
                            Some("coulomb_viscous" | "stribeck" | "lugre")
                        ) {
                            self.configuration["instances"]["algo-calibration"]["parameters"]["frictionModel"] =
                                json!("lugre");
                        }
                        if self.configuration["instances"]["algo-calibration"]["parameters"]
                            ["coggingCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                        {
                            self.configuration["instances"]["algo-calibration"]["parameters"]
                                ["coggingCurrentA"] = json!(2.0);
                        }
                    }
                    if has_torque_zero {
                        let max_vel = crate::model::max_output_velocity_rad_s(&self.configuration)
                            .unwrap_or(0.1)
                            .min(0.1)
                            .max(0.001);
                        let cal_p =
                            &mut self.configuration["instances"]["algo-calibration"]["parameters"];
                        if cal_p["torqueZeroVelocityRadS"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                        {
                            cal_p["torqueZeroVelocityRadS"] = json!(max_vel);
                        }
                        if cal_p["torqueZeroTravelRad"]
                            .as_f64()
                            .filter(|v| *v >= 0.025)
                            .is_none()
                        {
                            cal_p["torqueZeroTravelRad"] = json!(0.1);
                        }
                        if cal_p["torqueZeroCurrentA"]
                            .as_f64()
                            .filter(|v| *v > 0.0)
                            .is_none()
                        {
                            cal_p["torqueZeroCurrentA"] = json!(2.0);
                        }
                    }
                    let mut zeroing: Vec<Value> =
                        self.configuration["instances"]["app-sdo"]["parameters"]["zeroing"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|v| v.as_str() != Some("torque_zero"))
                            .cloned()
                            .collect();
                    if has_torque_zero {
                        zeroing.push(json!("torque_zero"));
                        self.configuration["instances"]["app-sdo"]["enabled"] = json!(true);
                        self.configuration["instances"]["app-sdo"]["runtimeEnabled"] = json!(true);
                    }
                    self.configuration["instances"]["app-sdo"]["parameters"]["zeroing"] =
                        Value::Array(zeroing);
                    self.configuration["instances"]["algo-calibration"]["parameters"]["procedures"] =
                        Value::Array(procs);
                    self.configuration["instances"]["algo-calibration"]["enabled"] = json!(has_any);
                    self.configuration["instances"]["algo-calibration"]["runtimeEnabled"] =
                        json!(has_any);
                    crate::project_schema::sync_default_faults(
                        &mut self.configuration,
                        &prev_defaults,
                    );
                    self.normalize_current();
                }
            }
            "set_actuator_sensors" => {
                if let Some(arr) = params["sensors"].as_array() {
                    let prev_defaults =
                        crate::project_schema::build_default_faults(&self.configuration);
                    let has_enc = arr.iter().any(|v| v.as_str() == Some("encoder"));
                    let has_tq = arr.iter().any(|v| v.as_str() == Some("torque"));
                    let was_enc = self.configuration["instances"]["hw-drivers"]["parameters"]
                        ["encoderCapability"]
                        .as_str()
                        == Some("present");
                    let was_tq = self.configuration["instances"]["hw-drivers"]["parameters"]
                        ["torqueCapability"]
                        .as_str()
                        == Some("present");
                    let enc_val = if has_enc { "present" } else { "absent" };
                    let tq_val = if has_tq { "present" } else { "absent" };
                    self.configuration["instances"]["hw-drivers"]["parameters"]["encoderCapability"] =
                        json!(enc_val);
                    self.configuration["instances"]["hw-drivers"]["parameters"]["outputEncoderCapability"] =
                        json!(enc_val);
                    self.configuration["instances"]["hw-drivers"]["parameters"]["torqueCapability"] =
                        json!(tq_val);
                    let saved_had_enc = self.saved_configuration["instances"]["hw-drivers"]
                        ["parameters"]["encoderCapability"]
                        .as_str()
                        == Some("present");
                    let saved_had_tq = self.saved_configuration["instances"]["hw-drivers"]
                        ["parameters"]["torqueCapability"]
                        .as_str()
                        == Some("present");
                    if has_enc && !was_enc && saved_had_enc {
                        self.restore_saved_sensor_bundle("encoder");
                    }
                    if has_tq && !was_tq && saved_had_tq {
                        self.restore_saved_sensor_bundle("torque");
                    }
                    if has_enc
                        && matches!(
                            self.configuration["instances"]["hw-drivers"]["parameters"]
                                ["motorEncoderModel"]
                                .as_str()
                                .unwrap_or("")
                                .trim(),
                            "" | "none" | "unselected"
                        )
                    {
                        board::apply_default_device(
                            &mut self.configuration,
                            "encoder",
                            "motorEncoderModel",
                        );
                    }
                    if has_tq
                        && matches!(
                            self.configuration["instances"]["hw-drivers"]["parameters"]
                                ["torqueSensorModel"]
                                .as_str()
                                .unwrap_or("")
                                .trim(),
                            "" | "none" | "unselected"
                        )
                    {
                        board::apply_default_device(
                            &mut self.configuration,
                            "torque",
                            "torqueSensorModel",
                        );
                    }
                    if has_enc {
                        ensure_compatible_sensor_interface(&mut self.configuration, "encoder");
                    }
                    if has_tq {
                        ensure_compatible_sensor_interface(&mut self.configuration, "torque");
                    }
                    crate::project_schema::sync_default_faults(
                        &mut self.configuration,
                        &prev_defaults,
                    );
                    self.normalize_current();
                }
            }
            "apply_driver_device" => {
                if let (Some(role), Some(dev_id)) =
                    (params["role"].as_str(), params["deviceId"].as_str())
                {
                    let prev_defaults =
                        crate::project_schema::build_default_faults(&self.configuration);
                    apply_adapted_device_preset(&mut self.configuration, role, dev_id);
                    ensure_compatible_sensor_interface(&mut self.configuration, role);
                    crate::project_schema::sync_default_faults(
                        &mut self.configuration,
                        &prev_defaults,
                    );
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
            "set_flash_start" | "set_flash_end" => {
                let region = params["region"].as_str().ok_or("请选择分区")?;
                let (bank, sec) = params["sector"]
                    .as_str()
                    .and_then(|s| s.split_once(':'))
                    .ok_or("请选择有效扇区")?;
                self.update_sector_range(
                    region,
                    bank,
                    (op != "set_flash_end").then_some(sec),
                    (op != "set_flash_start").then_some(sec),
                )?;
            }
            "rescan_toolchains" => {
                self.toolchains_cache = toolchains::refresh(&self.root)?;
                self.toolchains_pending = false;
                self.last_build_status =
                    Some(format!("已扫描到 {} 套工具链", self.toolchains_cache.len()));
            }
            "import_component" | "check_components" | "update_component" | "switch_component" => {
                self.last_build_status = Some(match op {
                    "switch_component" => {
                        let status = import::switch_component(
                            params["component"].as_str().ok_or("请选择组件")?,
                            &params["versionId"],
                        )?;
                        self.library_check.clear();
                        self.updates.refresh();
                        status
                    }
                    "check_components" => self.updates.check()?,
                    "import_component" if params["component"].is_string() => {
                        let id = params["component"].as_str().ok_or("请选择组件")?;
                        let path = params["path"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .ok_or("请选择目录或 ZIP 文件")?;
                        let status = self.updates.import_local(id, Path::new(path))?;
                        self.library_check.clear();
                        self.updates.refresh();
                        status
                    }
                    "update_component" => {
                        let id = params["component"].as_str().ok_or("请选择需要更新的组件")?;
                        let status = self.updates.download(id)?;
                        self.library_check.clear();
                        status
                    }
                    _ => {
                        let status = import::build_dependency(params)?;
                        self.library_check.clear();
                        self.updates.refresh();
                        status
                    }
                });
                self.revision += 1;
                return Ok(self.build_project_state());
            }
            "reload_schemas" => {
                crate::reload_schemas();
                self.updates.refresh();
                if let Some(error) = crate::configuration::catalog()["extensionError"].as_str() {
                    return Err(error.to_owned());
                }
                if !crate::platforms::registry().errors.is_empty() {
                    return Err(crate::platforms::registry().errors.join("\n"));
                }
                self.last_build_status = Some("已热重载预设模板".into());
            }
            "recheck" => self.normalize_current(),
            "set_boot_jump_address" => {
                deployment::external::set_jump_address(&mut self.configuration, &params["value"])?;
                self.normalize_current();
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
                let out_dir =
                    paths::project_output(name, self.project_path.as_deref()).join("bundle");
                std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
                for file in &files {
                    std::fs::write(out_dir.join(file.name), file.contents.as_bytes())
                        .map_err(|e| e.to_string())?;
                }
                self.last_build_status = Some(format!("已导出配置备份至 {}", out_dir.display()));
            }
            _ => return Err(format!("不支持的工程修改操作: {op}")),
        }

        self.reconcile_with_saved();
        let precomputed_compact = if let Some(before) = indexed_before {
            let after = crate::project_schema::compact_project(&self.configuration);
            changes::accept_indexed_edit(&mut self.build_baseline, &before, &after);
            self.build_baseline_fingerprint = changes::fingerprint(&self.build_baseline);
            Some(after)
        } else {
            None
        };
        self.revision += 1;
        if op != "reload_schemas" || params["syncProfiles"] != false {
            self.sync_local_daemons();
        }
        let mut snapshot = self.build_project_state_with_compact(precomputed_compact);
        if op == "recheck" {
            let errors = snapshot["validation"]["totalErrors"].as_u64().unwrap_or(0);
            let status = if errors == 0 {
                "配置检查完成: 0 项错误".into()
            } else {
                format!("配置检查完成: {errors} 项待修正")
            };
            snapshot["lastBuildStatus"] = json!(status);
            self.last_build_status = Some(status);
        }
        Ok(snapshot)
    }

    fn update_sector_range(
        &mut self,
        region: &str,
        bank_id: &str,
        new_start: Option<&str>,
        new_end: Option<&str>,
    ) -> Result<(), String> {
        let is_placement = matches!(
            region,
            "hw" | "algo" | "app" | "parameters" | "calibration" | "logs"
        );
        let is_core_firmware = !is_placement
            && self.configuration["memory"]["placementMode"] != "layers"
            && self.configuration["memory"]["firmware"][region].is_object();
        if !is_placement && !is_core_firmware {
            return Err("未知的 Flash 分区".into());
        }
        let memory = &mut self.configuration["memory"];
        let bank = configuration::items(&memory["layout"]["banks"])
            .iter()
            .find(|b| b["id"] == bank_id)
            .ok_or("所选 Bank 不存在")?;
        let sectors = configuration::items(&bank["sectors"]);
        let pos = |id: &str| {
            sectors
                .iter()
                .position(|s| s["id"] == id)
                .ok_or("所选扇区不存在")
        };
        let placement = if is_core_firmware {
            &memory["firmware"][region]
        } else {
            &memory["placements"][region]
        };
        let old = configuration::items(&placement["sectorIds"]);
        let same = placement["bankId"] == bank_id;
        let start = match new_start {
            Some(id) => pos(id)?,
            None if same => pos(old
                .first()
                .and_then(Value::as_str)
                .ok_or("请先选择起始扇区")?)?,
            None => return Err("结束扇区须与起始扇区位于同一 Bank".into()),
        };
        let end = match new_end {
            Some(id) => pos(id)?,
            None if same && old.len() > 1 => old
                .last()
                .and_then(Value::as_str)
                .and_then(|id| pos(id).ok())
                .unwrap_or(start)
                .max(start),
            None => start,
        };
        if end < start {
            return Err("结束扇区不能早于起始扇区".into());
        }
        let range = &sectors[start..=end];
        if range.iter().any(|s| s["reserved"] == true) {
            return Err("所选范围包含保留扇区".into());
        }
        let ids = range.iter().map(|s| s["id"].clone()).collect();
        let target = if is_core_firmware {
            &mut memory["firmware"][region]
        } else {
            &mut memory["placements"][region]
        };
        target["bankId"] = json!(bank_id);
        target["sectorIds"] = Value::Array(ids);
        Ok(())
    }

    fn restore_saved_sensor_bundle(&mut self, role: &str) {
        let saved = &self.saved_configuration;
        if saved.is_null() {
            return;
        }
        let is_tq = role == "torque";
        if let (Some(cur_drv), Some(saved_drv)) = (
            self.configuration["instances"]["hw-drivers"]["parameters"].as_object_mut(),
            saved["instances"]["hw-drivers"]["parameters"].as_object(),
        ) {
            for (k, v) in saved_drv {
                let match_role = if is_tq {
                    k == "torqueCapability" || k.starts_with("torqueSensor")
                } else {
                    matches!(k.as_str(), "encoderCapability" | "encoderBits")
                        || k.starts_with("motorEncoder")
                        || k.starts_with("outputEncoder")
                };
                if match_role {
                    cur_drv.insert(k.clone(), v.clone());
                }
            }
        }
        let res_keys: &[&str] = if is_tq {
            &["torqueSensorResource"]
        } else {
            &["motorEncoderResource", "outputEncoderResource"]
        };
        for rk in res_keys {
            if let Some(rid) = saved["instances"]["hw-drivers"]["parameters"][rk]
                .as_str()
                .filter(|s| !s.is_empty())
                && let Some(saved_res) =
                    saved["instances"]["hw-peripherals"]["parameters"]["resources"]
                        .as_array()
                        .and_then(|arr| arr.iter().find(|r| r["id"].as_str() == Some(rid)))
                        .cloned()
                && let Some(cur_res) =
                    self.configuration["instances"]["hw-peripherals"]["parameters"]["resources"]
                        .as_array_mut()
                && !cur_res.iter().any(|r| r["id"].as_str() == Some(rid))
            {
                cur_res.push(saved_res);
            }
        }
        for mod_id in ["algo-observer", "algo-filter", "algo-compensator"] {
            let Some(saved_ch) = saved["instances"][mod_id]["parameters"]["children"].as_array()
            else {
                continue;
            };
            let mut cur_ch = self.configuration["instances"][mod_id]["parameters"]["children"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for sc in saved_ch {
                let Some(kind) = sc["type"].as_str() else {
                    continue;
                };
                let dep = if is_tq {
                    matches!(
                        kind,
                        "load_torque_low_pass"
                            | "harmonic_reducer_load_torque_motor_velocity_notch"
                            | "harmonic_reducer_torque_harmonic"
                            | "torque_thermal_gradient"
                    )
                } else {
                    kind == "harmonic_reducer_load_torque_motor_velocity_notch"
                };
                if dep && !cur_ch.iter().any(|c| c["type"].as_str() == Some(kind)) {
                    cur_ch.push(sc.clone());
                }
            }
            self.configuration["instances"][mod_id]["parameters"]["children"] =
                Value::Array(cur_ch);
        }
        if is_tq
            && saved["instances"]["algo-control"]["parameters"]["controlLoops"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v.as_str() == Some("torque")))
            && let Some(loops) =
                self.configuration["instances"]["algo-control"]["parameters"]["controlLoops"]
                    .as_array_mut()
            && !loops.iter().any(|v| v.as_str() == Some("torque"))
        {
            loops.push(json!("torque"));
            if let Some(saved_modes) =
                saved["instances"]["app-state"]["parameters"]["cia402Modes"].as_array()
                && let Some(cur_modes) = self.configuration["instances"]["app-state"]["parameters"]
                    ["cia402Modes"]
                    .as_array_mut()
            {
                for m in saved_modes {
                    if matches!(m.as_str(), Some("pt" | "cst")) && !cur_modes.contains(m) {
                        cur_modes.push(m.clone());
                    }
                }
            }
        }
        let proc_key = "procedures";
        {
            if let Some(saved_procs) =
                saved["instances"]["algo-calibration"]["parameters"][proc_key].as_array()
            {
                let mut cur_procs =
                    self.configuration["instances"]["algo-calibration"]["parameters"][proc_key]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                for sp in saved_procs {
                    let Some(name) = sp.as_str() else {
                        continue;
                    };
                    let dep = if is_tq {
                        name == "harmonic_reducer_torque_ripple"
                    } else {
                        matches!(
                            name,
                            "electrical_zero"
                                | "motor_encoder_nonlinear"
                                | "output_encoder_nonlinear"
                                | "friction"
                                | "harmonic_reducer_torque_ripple"
                        )
                    };
                    if dep && !cur_procs.iter().any(|p| p.as_str() == Some(name)) {
                        cur_procs.push(sp.clone());
                    }
                }
                self.configuration["instances"]["algo-calibration"]["parameters"][proc_key] =
                    Value::Array(cur_procs);
            }
        }
        if let Some(saved_faults) = saved["design"]["faults"].as_array()
            && let Some(cur_faults) = self.configuration["design"]["faults"].as_array_mut()
        {
            for sf in saved_faults {
                let Some(kind) = sf["detection"]["kind"].as_str() else {
                    continue;
                };
                if !cur_faults
                    .iter()
                    .any(|cf| cf["detection"]["kind"].as_str() == Some(kind))
                {
                    cur_faults.push(sf.clone());
                }
            }
        }
    }
}
