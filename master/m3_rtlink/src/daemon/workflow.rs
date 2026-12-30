use super::*;
use rt_shared::diagnostics::FRICTION_TEMP_REFUSAL;

pub(super) fn state_channel(wf: &Value) -> &str {
    wf["poll"]["stateChannel"]
        .as_str()
        .unwrap_or("txpdo.pending_calibration_confirm")
        .trim_start_matches("txpdo.")
}

pub(super) fn requires_confirmation(wf: &Value) -> bool {
    wf["onConfirm"].is_object() && wf["requiresConfirm"] != false
}

pub(super) fn friction_report(wf: &Value) -> bool {
    wf["archive"]["report"] == "friction"
}

impl RtlinkDaemonState {
    pub(super) fn apply_declarative_writes(&mut self, writes_obj: &serde_json::Map<String, Value>) {
        let mut wrote_target = false;
        let mut wrote_controlword = false;
        let mut wrote_mode = false;
        for key in writes_obj.keys() {
            match key.strip_prefix("rxpdo.").unwrap_or(key) {
                "target" => wrote_target = true,
                "controlword" => wrote_controlword = true,
                "mode" => wrote_mode = true,
                _ => {}
            }
        }
        let use_seqlock =
            self.has_seqlock_mailbox() || self.has_canfd_pdo() || self.has_ethercat_pdo();
        let has_cyclic = self.has_cyclic_pdo_session();
        let mut hold_pulse: Option<u8> = None;
        let mut cmd_pulses: Vec<u8> = Vec::new();

        for (bk, bv) in writes_obj {
            if let Some(rx_k) = bk.strip_prefix("rxpdo.") {
                if rx_k == "cal_hold" {
                    if let Some(v) = as_f64(bv).map(|f| f.round() as i64)
                        && (1..=255).contains(&v)
                    {
                        hold_pulse = Some(v as u8);
                    }
                    continue;
                }
                if use_seqlock
                    && let Some(spec) = motion::tuning::find_slot(rx_k)
                    && let Some(val_f64) = as_f64(bv)
                {
                    let _ = self.stage_pdo_tuning_entry(spec, val_f64);
                    continue;
                }
                self.rxpdo_values.insert(rx_k.to_owned(), bv.clone());
                if use_seqlock {
                    if rx_k == "cal_command"
                        && let Some(v) = as_f64(bv).map(|f| f.round() as i64)
                        && (1..=255).contains(&v)
                    {
                        cmd_pulses.push(v as u8);
                    }
                    continue;
                }
                if has_cyclic {
                    continue;
                }
                if self.connected
                    && let Some(entry) = self
                        .profile
                        .pdo
                        .rxpdo
                        .iter()
                        .find(|e| e.matches_query(rx_k))
                        .cloned()
                    && let Some(val_f64) = as_f64(bv)
                    && let Ok(mut io) = self.try_open_hardware_io(&[&entry])
                {
                    let _ = io.write_entry(&entry, val_f64, "rtlink-daemon");
                }
            } else if let Some(sdo_k) = bk.strip_prefix("sdo.") {
                self.sdo_values.insert(sdo_k.to_owned(), bv.clone());
                if self.connected
                    && !has_cyclic
                    && let Some(entry) = self.profile.find_sdo(sdo_k).cloned()
                    && let Some(val_f64) = as_f64(bv)
                    && let Ok(mut io) = self.try_open_hardware_io(&[&entry])
                {
                    let _ = io.write_entry(&entry, val_f64, "rtlink-daemon");
                }
            } else {
                self.rxpdo_values.insert(bk.clone(), bv.clone());
            }
        }

        if wrote_controlword && self.desired_controlword() != 15 {
            self.pp_setpoint.clear_pending();
            self.manual_ramp.stop();
        } else if wrote_mode {
            self.pp_setpoint.clear_pending();
            if self.motion_mode() == 1 && wrote_target && self.desired_controlword() == 15 {
                self.pp_setpoint.request_trigger();
            }
        } else if wrote_target && self.motion_mode() == 1 && self.desired_controlword() == 15 {
            self.pp_setpoint.request_trigger();
        }

        if use_seqlock && (hold_pulse.is_some() || !cmd_pulses.is_empty()) {
            if self.pending_flag_pulses.is_empty() {
                self.pending_flag_pulses.push_back(0);
            }
            if let Some(h) = hold_pulse {
                self.pending_flag_pulses.push_back(h);
                self.pending_flag_pulses.push_back(0);
            }
            for c in cmd_pulses {
                self.pending_flag_pulses.push_back(c);
                self.pending_flag_pulses.push_back(0);
            }
        }
    }

    pub(super) fn running_calibration(&self) -> Option<&str> {
        self.workflow_states.iter().find_map(|(id, phase)| {
            matches!(phase, WorkflowPhase::Running { .. }).then_some(id.as_str())
        })
    }

    pub(super) fn disable_available(&self) -> bool {
        self.connected
            && (self.is_drive_enabled()
                || self.gravity_running()
                || self.feedback_calibrating()
                || self.running_calibration().is_some())
    }

    pub(super) fn feedback_calibrating(&self) -> bool {
        self.txpdo_values
            .get("valid_flags")
            .is_some_and(|flags| *flags as u32 & 16 != 0)
    }

    fn friction_temperature_refusal(&self, command: u8) -> Option<String> {
        let target = match command {
            0x90 | 0x91 => 30,
            0x92 => 50,
            0x93 => 70,
            _ => return None,
        };
        let flags = *self.txpdo_values.get("valid_flags")? as u8;
        let motor = *self.txpdo_values.get("motor_temp_c")?;
        let (low, high) = (target - 10, target + 10);
        if flags & 64 == 0 || !motor.is_finite() || motor <= f64::from(high) {
            return None;
        }
        Some(format!(
            "绕组温度 {motor:.2} °C, 高于 {target} °C 档的辨识范围 {low}~{high} °C, 请冷却后重试"
        ))
    }

    pub fn poll_workflows(&mut self) {
        if self.tchl_active.is_some()
            || self.huayan_active.is_some()
            || self.yita_active.is_some()
            || self.fsa_active.is_some()
            || self.canopen_active.is_some()
        {
            return;
        }
        let mut newly_pending: Vec<Value> = Vec::new();
        let mut finished = Vec::new();
        let active = self.feedback_calibrating();
        let confirmed =
            !active && self.txpdo_values.get("pending_calibration_confirm") == Some(&0.);
        if let Some(result) = self.sdo.poll_calibration_refresh_state(!active, confirmed) {
            match result {
                Ok(()) => self.record_parameters("calibration.refresh", &self.build_full_state()),
                Err(err) => self.push_log("error", LogSource::Calibration, err),
            }
            self.revision += 1;
        }
        let (faults, _) = self.effective_fault_and_warning_masks();
        let error = self
            .txpdo_values
            .get("error_code")
            .copied()
            .unwrap_or_default() as u16;
        let identity = rt_shared::drive_error::identity(&self.profile.diagnostics, error);
        let mut aborted = Vec::new();

        for wf in &self.profile.workflows {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let Some(WorkflowPhase::Running {
                started,
                progress_tenths,
                feedback_seen,
                prior_error,
            }) = self.workflow_states.get(wf_id).copied()
            else {
                continue;
            };

            let poll = &wf["poll"];
            let active_var_timeout = self.workflow_active_variant.get(wf_id).and_then(|vid| {
                wf["variants"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|v| v["id"].as_str() == Some(vid.as_str())))
                    .and_then(|v| v["timeoutSeconds"].as_f64())
            });
            let timeout_s = active_var_timeout
                .or_else(|| poll["timeoutSeconds"].as_f64())
                .unwrap_or(120.0);
            let timeout_s = if feedback_seen || active {
                timeout_s
            } else {
                timeout_s.min(15.0)
            };
            if started.elapsed().as_secs_f64() > timeout_s {
                let reason = if feedback_seen || active {
                    "校准超时"
                } else if wf_id == "electrical_zero" {
                    "等待设备响应超时, 未检测到强拖对齐"
                } else {
                    "等待硬件响应超时"
                };
                aborted.push((wf.clone(), reason.to_owned()));
                continue;
            }

            let needs_feedback = poll["requireFeedback"] == true;
            let seen = feedback_seen || active || !needs_feedback;
            if seen
                && !friction_report(wf)
                && let Some(cap) = poll["captureScatter"].as_object()
                && let (Some(x_ch), Some(y_ch)) = (
                    cap.get("xChannel").and_then(Value::as_str),
                    cap.get("yChannel").and_then(Value::as_str),
                )
                && let (Some(&xv), Some(&yv)) = (
                    self.txpdo_values.get(x_ch.trim_start_matches("txpdo.")),
                    self.txpdo_values.get(y_ch.trim_start_matches("txpdo.")),
                )
                && xv.is_finite()
                && yv.is_finite()
            {
                let pts = self.workflow_scatter.entry(wf_id.to_owned()).or_default();
                let duplicate = pts
                    .last()
                    .is_some_and(|p| (p[0] - xv).abs() < 1e-4 && (p[1] - yv).abs() < 1e-4);
                if !duplicate && pts.len() < 256 {
                    pts.push([xv, yv]);
                }
            }

            let prog_ch = poll["progressChannel"]
                .as_str()
                .unwrap_or("txpdo.calibration_progress")
                .trim_start_matches("txpdo.");
            let state_ch = state_channel(wf);
            let ready_val = poll.get("readyValue").and_then(as_f64).unwrap_or(1.0);

            let raw_progress = self
                .txpdo_values
                .get(prog_ch)
                .copied()
                .filter(|v| v.is_finite());
            let stage = self.txpdo_values.get(state_ch).copied();
            if !seen
                && friction_report(wf)
                && stage == Some(0x5f as f64)
                && rt_shared::drive_error::is_calibration_error(identity)
                && error != prior_error
            {
                let detail = rt_shared::drive_error::calibration_detail(identity)
                    .map_or("设备拒绝启动", |(_, reason)| reason);
                let temperature = self
                    .txpdo_values
                    .get("motor_temp_c")
                    .filter(|v| identity == 0x060e && v.is_finite())
                    .map(|v| format!(", 绕组温度 {v:.2} °C"))
                    .unwrap_or_default();
                aborted.push((
                    wf.clone(),
                    format!("未启动, {detail}{temperature} (故障码 0x{error:04X})"),
                ));
                continue;
            }
            let mut non_offset = faults;
            rt_shared::drive_error::words_clear_slot(
                &mut non_offset,
                self.electrical_offset_slot(),
            );
            if needs_feedback
                && (rt_shared::drive_error::words_any(&non_offset)
                    || (rt_shared::drive_error::is_calibration_error(identity)
                        && (feedback_seen || error != prior_error)))
            {
                self.workflow_states
                    .insert(wf_id.to_owned(), WorkflowPhase::Idle);
                self.revision += 1;
                let detail = if let Some((_, reason)) =
                    rt_shared::drive_error::calibration_detail(identity)
                {
                    let axis = match (wf_id, stage) {
                        ("encoder_joint", Some(value)) if value == 0x36 as f64 => "输出轴: ",
                        ("encoder_joint", Some(value)) if value == 0x3f as f64 => "电机轴: ",
                        _ => "",
                    };
                    format!("{axis}故障码 0x{error:04X}, {reason}")
                } else {
                    rt_shared::drive_error::describe_with_diagnostics(
                        &self.profile.diagnostics,
                        error,
                        &faults,
                        &[0; rt_shared::drive_error::FAULT_WORD_COUNT],
                    )
                };
                finished.push((
                    "error",
                    format!(
                        "\"{}\"失败, {detail}",
                        wf["title"].as_str().unwrap_or(wf_id)
                    ),
                ));
                if wf_id == "encoder_joint" {
                    self.gw_cal_armed = true;
                    self.diagnostics.request_refresh();
                }
                continue;
            }
            if !seen {
                if prior_error != error {
                    self.workflow_states.insert(
                        wf_id.to_owned(),
                        WorkflowPhase::Running {
                            started,
                            progress_tenths,
                            feedback_seen,
                            prior_error: error,
                        },
                    );
                }
                continue;
            }
            let is_ready = stage.is_some_and(|v| {
                let ready = (v - ready_val).abs() < 1e-6
                    || poll["alternateReadyValue"]
                        .as_f64()
                        .is_some_and(|alt| v == alt);
                let complete = raw_progress.is_some_and(|p| (p - 100.).abs() < 1e-4);
                ready && (!needs_feedback || (!active && complete))
            });
            let tenths = raw_progress
                .map(|v| (v * 10.).round().clamp(0., 999.) as u16)
                .unwrap_or(progress_tenths);
            if is_ready {
                let phase = if requires_confirmation(wf) {
                    newly_pending.push(wf.clone());
                    WorkflowPhase::PendingConfirm
                } else {
                    let title = wf["title"].as_str().unwrap_or(wf_id);
                    let variant = self.workflow_active_variant.get(wf_id).map(String::as_str);
                    let label = variant
                        .and_then(|id| {
                            wf["variants"]
                                .as_array()?
                                .iter()
                                .find(|v| v["id"].as_str() == Some(id))?["label"]
                                .as_str()
                        })
                        .unwrap_or(title);
                    let invalidates_zero =
                        wf_id == "encoder_joint" && !matches!(variant, Some("output"));
                    if invalidates_zero {
                        self.sdo.electrical_zero_rad = None;
                        finished.push((
                            "info",
                            format!(
                                "\"{label}\"完成, 电角度零位已失效, 请重新执行\"电角度零位校准\""
                            ),
                        ));
                    } else {
                        finished.push(("info", format!("\"{label}\"完成")));
                    }
                    if wf_id == "encoder_joint" {
                        self.gw_cal_armed = true;
                        self.diagnostics.request_refresh();
                    }
                    WorkflowPhase::Committed
                };
                self.workflow_states.insert(wf_id.to_owned(), phase);
                self.revision += 1;
            } else if tenths != progress_tenths || seen != feedback_seen {
                self.workflow_states.insert(
                    wf_id.to_owned(),
                    WorkflowPhase::Running {
                        started,
                        progress_tenths: tenths,
                        feedback_seen: seen,
                        prior_error: error,
                    },
                );
            }
        }
        for (level, message) in finished {
            self.push_log(level, LogSource::Calibration, message);
        }

        for (wf, reason) in aborted {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let title = wf["title"].as_str().unwrap_or(wf_id);
            if let Some(disc_writes) = wf["onDiscard"]["writes"].as_object().cloned() {
                self.apply_declarative_writes(&disc_writes);
            }
            self.workflow_states
                .insert(wf_id.to_owned(), WorkflowPhase::Idle);
            self.revision += 1;
            self.push_log(
                "warn",
                LogSource::Calibration,
                format!("\"{title}\" {reason}, 已自动中止"),
            );
        }

        for wf in newly_pending {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let title = wf["title"].as_str().unwrap_or(wf_id);
            let confirm_lbl = wf["onConfirm"]["label"].as_str().unwrap_or("写入");
            let discard_lbl = wf["onDiscard"]["label"].as_str().unwrap_or("放弃");
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("校准");
            self.push_log(
                "info",
                LogSource::Calibration,
                format!(
                    "\"{title}\"采集完成, 请核对{action_lbl}结果后点击\"{confirm_lbl}\"或\"{discard_lbl}\""
                ),
            );
            if friction_report(&wf) {
                if self.has_seqlock_mailbox() && sdo::address(&self.profile).is_some() {
                    self.sdo.request_friction();
                } else {
                    self.sdo.friction = json!({"error":"当前连接没有提供摩擦辨识实测点"});
                }
                continue;
            }
            if self.has_seqlock_mailbox() && sdo::address(&self.profile).is_some() {
                self.sdo.refresh_pending_calibration();
            }
            if let Some(model_id) = wf["poll"]["previewScopeModel"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                self.notify_scope_model(wf_id, model_id, false);
            }
        }
        self.finish_calibration_capture();
    }

    pub fn start_workflow(&mut self, wf_id: &str, variant_id: Option<&str>) -> Result<(), String> {
        if self.tchl_active.is_some() {
            return self.start_tchl_workflow(wf_id, variant_id);
        }
        if self.huayan_active.is_some() {
            return self.start_huayan_workflow(wf_id, variant_id);
        }
        if self.yita_active.is_some() {
            return self.start_yita_workflow(wf_id, variant_id);
        }
        let Some(wf) = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned()
        else {
            return Err(format!("未找到校准流程: {wf_id}"));
        };
        if self.diagnostics.storage_readonly("motion-calibration") {
            let msg = "校准区存在不兼容数据, 已只读保护, 校准结果无法写入 Flash; 请先在\"备份\"面板擦除校准区后再校准";
            self.push_log("warn", LogSource::Calibration, msg);
            return Err(msg.into());
        }
        if matches!(wf_id, "load_torque_zero" | "position_zero")
            && self.diagnostics.storage_readonly("parameters")
        {
            let msg = "参数区存在不兼容数据, 已只读保护, 零位结果无法写入 Flash; 请先在\"备份\"面板擦除参数区后再校准";
            self.push_log("warn", LogSource::Calibration, msg);
            return Err(msg.into());
        }
        if self.workflow_states.values().any(|phase| {
            matches!(
                phase,
                WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm
            )
        }) || self.feedback_calibrating()
        {
            return Err("请先结束当前校准或处理待写入的结果".into());
        }
        let matched_variant = variant_id.and_then(|vid| {
            wf["variants"]
                .as_array()
                .and_then(|arr| arr.iter().find(|v| v["id"].as_str() == Some(vid)))
                .cloned()
        });
        if variant_id.is_some() && matched_variant.is_none() {
            return Err("未知的标定选项".into());
        }
        let writes_opt = matched_variant
            .as_ref()
            .and_then(|v| v["writes"].as_object().cloned())
            .or_else(|| wf["onStart"]["writes"].as_object().cloned());
        if let Some(writes) = writes_opt {
            let command = writes
                .get("rxpdo.cal_command")
                .and_then(as_f64)
                .map(|v| v.round() as u8);
            if matches!(command, Some(0x80 | 0x81 | 0x90..=0x94))
                && (self.has_seqlock_mailbox() || self.has_canfd_pdo() || self.has_ethercat_pdo())
            {
                let sensorless_friction = matches!(command, Some(0x80 | 0x90..=0x94))
                    && (self.sensorless_active()
                        || !self
                            .profile
                            .workflows
                            .iter()
                            .any(|w| w["id"] == "electrical_zero"));
                if !sensorless_friction
                    && self
                        .txpdo_values
                        .get("valid_flags")
                        .is_some_and(|v| *v as u8 & 8 == 0)
                {
                    return Err("请先完成\"电角度零位校准\", 确认驱动就绪后再辨识".into());
                }
                if self
                    .txpdo_values
                    .get("statusword")
                    .is_some_and(|v| *v as u16 & 4 != 0)
                {
                    return Err("请先失能, 再启动辨识".into());
                }
            }
            if friction_report(&wf)
                && let Some(reason) = command.and_then(|cmd| self.friction_temperature_refusal(cmd))
            {
                self.push_log(
                    "warn",
                    LogSource::Calibration,
                    format!("{FRICTION_TEMP_REFUSAL}, {reason}"),
                );
                return Err(format!("{FRICTION_TEMP_REFUSAL}, {reason}"));
            }
            self.apply_declarative_writes(&writes);
        }
        if let Some(ref mv) = matched_variant
            && let Some(vid) = mv["id"].as_str()
        {
            self.workflow_active_variant
                .insert(wf_id.to_owned(), vid.to_owned());
        } else {
            self.workflow_active_variant.remove(wf_id);
        }
        if friction_report(&wf) {
            self.sdo.clear_friction();
        }
        self.workflow_scatter.insert(wf_id.to_owned(), Vec::new());
        if let Some(session) = &self.device_session {
            self.archive.start(wf_id, variant_id, session.count);
        }
        self.workflow_states.insert(
            wf_id.to_owned(),
            WorkflowPhase::Running {
                started: Instant::now(),
                progress_tenths: 0,
                feedback_seen: false,
                prior_error: self
                    .txpdo_values
                    .get("error_code")
                    .copied()
                    .unwrap_or_default() as u16,
            },
        );
        let title = wf["title"].as_str().unwrap_or(wf_id);
        let log_title = matched_variant
            .as_ref()
            .and_then(|v| v["label"].as_str())
            .map_or_else(|| title.to_owned(), |vl| format!("{title} · {vl}"));
        self.push_log(
            "info",
            LogSource::Calibration,
            format!("已启动校准流程\"{log_title}\""),
        );
        self.revision += 1;
        Ok(())
    }

    pub fn confirm_workflow(&mut self, wf_id: &str) -> Result<String, String> {
        let Some(wf) = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned()
        else {
            return Err(format!("未找到校准流程: {wf_id}"));
        };
        if !requires_confirmation(&wf)
            || self.workflow_states.get(wf_id) != Some(&WorkflowPhase::PendingConfirm)
        {
            return Err("此流程没有待写入的校准结果".into());
        }
        if self.diagnostics.storage_readonly("motion-calibration") {
            let msg =
                "校准区处于只读保护状态, 无法写入 Flash; 请先在\"备份\"面板擦除校准区后重新校准";
            self.push_log("error", LogSource::Calibration, msg);
            return Err(msg.into());
        }
        if matches!(wf_id, "load_torque_zero" | "position_zero")
            && self.diagnostics.storage_readonly("parameters")
        {
            let msg =
                "参数区处于只读保护状态, 无法写入 Flash; 请先在\"备份\"面板擦除参数区后重新校准";
            self.push_log("error", LogSource::Calibration, msg);
            return Err(msg.into());
        }
        if let Some(writes) = wf["onConfirm"]["writes"].as_object().cloned() {
            self.apply_declarative_writes(&writes);
            if self.has_seqlock_mailbox() && sdo::address(&self.profile).is_some() {
                self.sdo.refresh_after_calibration();
            }
        }
        self.workflow_states
            .insert(wf_id.to_owned(), WorkflowPhase::Committed);
        let title = wf["title"].as_str().unwrap_or(wf_id).to_owned();
        self.push_log(
            "info",
            LogSource::Calibration,
            format!("\"{title}\"已确认写入"),
        );
        if !friction_report(&wf)
            && let Some(model_id) = wf["onConfirm"]["commitScopeModel"]
                .as_str()
                .filter(|s| !s.is_empty())
        {
            self.notify_scope_model(wf_id, model_id, true);
        }
        self.revision += 1;
        Ok(title)
    }

    pub fn discard_workflow(&mut self, wf_id: &str) {
        if self.tchl_active.is_some() {
            self.discard_tchl_workflow(wf_id);
            return;
        }
        if self.huayan_active.is_some() {
            self.discard_huayan_workflow(wf_id);
            return;
        }
        if self.yita_active.is_some() {
            self.discard_yita_workflow(wf_id);
            return;
        }
        let running = matches!(
            self.workflow_states.get(wf_id),
            Some(WorkflowPhase::Running { .. })
        );
        if !running && self.workflow_states.get(wf_id) != Some(&WorkflowPhase::PendingConfirm) {
            return;
        }
        let workflow = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned();
        let title = workflow
            .as_ref()
            .and_then(|wf| wf["title"].as_str())
            .unwrap_or(wf_id);
        if let Some(wf) = &workflow
            && let Some(writes) = wf["onDiscard"]["writes"].as_object().cloned()
        {
            self.apply_declarative_writes(&writes);
            if friction_report(wf) {
                self.sdo.clear_friction();
            }
            if !running && self.has_seqlock_mailbox() && sdo::address(&self.profile).is_some() {
                self.sdo.refresh_after_calibration();
            }
        }
        self.workflow_states
            .insert(wf_id.to_owned(), WorkflowPhase::Idle);
        self.archive.cancel();
        let message = if running {
            format!("已中止\"{title}\"")
        } else {
            format!("已放弃\"{title}\"的校准结果")
        };
        self.push_log("warn", LogSource::Calibration, message);
        self.revision += 1;
    }

    fn start_tchl_workflow(&mut self, wf_id: &str, variant_id: Option<&str>) -> Result<(), String> {
        if self.disable_available() {
            return Err("请先失能后再执行此校准流程".into());
        }
        let (faults, _) = self.effective_fault_and_warning_masks();
        if wf_id != "encoder_fault_reset" && rt_shared::drive_error::words_any(&faults) {
            return Err("驱动器存在活动故障, 请先复位故障后再执行".into());
        }
        let prev_mode = self.motion_mode().clamp(-128, 127) as i8;
        let log_msg: String;
        {
            let Some(tchl) = self.tchl_active.as_mut() else {
                return Err("TCHL 会话未就绪".into());
            };
            if tchl.homing.is_some() || tchl.sdo_workflow.is_some() {
                return Err("已有正在执行的校准流程, 请等待完成或中止".into());
            }
            match wf_id {
                "position_zero" => {
                    let var = variant_id.unwrap_or("homing");
                    if var == "encoder" {
                        tchl.sdo.enqueue_raw_u16_nowait(
                            ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX,
                            0,
                            ethercat_tchl::sdo::PR8_01_SECOND_ENCODER_ZERO,
                        );
                        tchl.sdo_workflow = Some(ethercat_tchl::TchlSdoWorkflow {
                            wf_id: wf_id.to_owned(),
                            command: ethercat_tchl::sdo::PR8_01_SECOND_ENCODER_ZERO,
                            written: false,
                            started: Instant::now(),
                            last_poll: Instant::now(),
                        });
                        log_msg = "已发送输出编码器清零命令 (Pr8.01=5)".into();
                    } else if var == "homing" {
                        if tchl.mit_mapped || prev_mode == -6 {
                            return Err(
                                "回零模式 35 需在标准模式 (如 CSP) 下执行, 请先切换模式".into()
                            );
                        }
                        tchl.sdo.enqueue_raw_i8_nowait(
                            ethercat_tchl::HOMING_METHOD_INDEX,
                            0,
                            ethercat_tchl::HOMING_METHOD_CURRENT_POS,
                        );
                        tchl.homing = Some(ethercat_tchl::TchlHomingState {
                            phase: ethercat_tchl::HomingPhase::WaitingMethodWrite,
                            prev_mode,
                            started: Instant::now(),
                        });
                        log_msg = "已启动当前位置置零 (回零模式 35)".into();
                    } else {
                        return Err("未知的置零方式".into());
                    }
                }
                "tchl_torque_zero" => {
                    if !tchl.info.torque_sensor_enabled {
                        return Err("当前 TCHL 未启用内置力矩传感器 (PrC.00=0)".into());
                    }
                    tchl.sdo.enqueue_raw_u16_nowait(
                        ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX,
                        0,
                        ethercat_tchl::sdo::PR8_01_TORQUE_SENSOR_ZERO,
                    );
                    tchl.sdo_workflow = Some(ethercat_tchl::TchlSdoWorkflow {
                        wf_id: wf_id.to_owned(),
                        command: ethercat_tchl::sdo::PR8_01_TORQUE_SENSOR_ZERO,
                        written: false,
                        started: Instant::now(),
                        last_poll: Instant::now(),
                    });
                    log_msg = "已启动内置力矩传感器置零 (Pr8.01=10)".into();
                }
                "encoder_fault_reset" => {
                    tchl.sdo.enqueue_raw_u16_nowait(
                        ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX,
                        0,
                        ethercat_tchl::sdo::PR8_01_ENCODER_FAULT_RESET,
                    );
                    tchl.sdo_workflow = Some(ethercat_tchl::TchlSdoWorkflow {
                        wf_id: wf_id.to_owned(),
                        command: ethercat_tchl::sdo::PR8_01_ENCODER_FAULT_RESET,
                        written: false,
                        started: Instant::now(),
                        last_poll: Instant::now(),
                    });
                    log_msg = "已发送编码器错误复位命令 (Pr8.01=2)".into();
                }
                _ => return Err(format!("TCHL 不支持此校准流程: {wf_id}")),
            }
        }
        if let Some(vid) = variant_id {
            self.workflow_active_variant
                .insert(wf_id.to_owned(), vid.to_owned());
        } else {
            self.workflow_active_variant.remove(wf_id);
        }
        self.workflow_states.insert(
            wf_id.to_owned(),
            WorkflowPhase::Running {
                started: Instant::now(),
                progress_tenths: 0,
                feedback_seen: true,
                prior_error: 0,
            },
        );
        self.push_log("info", LogSource::Calibration, log_msg);
        self.revision += 1;
        Ok(())
    }

    fn discard_tchl_workflow(&mut self, wf_id: &str) {
        let mut aborted = false;
        if let Some(tchl) = self.tchl_active.as_mut() {
            if wf_id == "position_zero" && tchl.homing.take().is_some() {
                aborted = true;
            }
            if tchl.sdo_workflow.as_ref().is_some_and(|w| w.wf_id == wf_id) {
                tchl.sdo_workflow = None;
                aborted = true;
            }
        }
        if aborted
            || matches!(
                self.workflow_states.get(wf_id),
                Some(WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm)
            )
        {
            self.rxpdo_values.insert("controlword".into(), json!(6));
            self.workflow_states
                .insert(wf_id.to_owned(), WorkflowPhase::Idle);
            self.push_log(
                "warn",
                LogSource::Calibration,
                format!("已中止 TCHL 流程 \"{wf_id}\""),
            );
            self.revision += 1;
        }
    }

    fn start_huayan_workflow(
        &mut self,
        wf_id: &str,
        variant_id: Option<&str>,
    ) -> Result<(), String> {
        if self.disable_available() {
            return Err("请先失能后再执行驱动器零点清零 (使能状态会拒绝位置清零保存)".into());
        }
        let (faults, _) = self.effective_fault_and_warning_masks();
        if rt_shared::drive_error::words_any(&faults) {
            return Err("存在未清除故障, 请先复位故障后再执行零点设置".into());
        }
        if wf_id != "position_zero" {
            return Err(format!("华沿关节模组不支持此校准流程: {wf_id}"));
        }
        {
            let Some(huayan) = self.huayan_active.as_mut() else {
                return Err("华沿关节模组会话未就绪".into());
            };
            if huayan.zeroing.is_some() {
                return Err("已有正在执行的零点清零操作, 请等待完成或中止".into());
            }
            huayan.sdo.enqueue_trigger_homing_zero();
            huayan.zeroing = Some(ethercat_huayan::HuayanZeroWorkflow {
                written: false,
                started: Instant::now(),
                last_poll: Instant::now(),
            });
        }
        if let Some(vid) = variant_id {
            self.workflow_active_variant
                .insert(wf_id.to_owned(), vid.to_owned());
        } else {
            self.workflow_active_variant.remove(wf_id);
        }
        self.workflow_states.insert(
            wf_id.to_owned(),
            WorkflowPhase::Running {
                started: Instant::now(),
                progress_tenths: 0,
                feedback_seen: true,
                prior_error: 0,
            },
        );
        self.push_log(
            "info",
            LogSource::Calibration,
            "已发送华沿驱动器零点清零指令 (0x6098=35)",
        );
        self.revision += 1;
        Ok(())
    }

    fn discard_huayan_workflow(&mut self, wf_id: &str) {
        let mut aborted = false;
        if let Some(huayan) = self.huayan_active.as_mut()
            && wf_id == "position_zero"
            && huayan.zeroing.take().is_some()
        {
            aborted = true;
        }
        if aborted
            || matches!(
                self.workflow_states.get(wf_id),
                Some(WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm)
            )
        {
            self.rxpdo_values.insert("controlword".into(), json!(6));
            self.workflow_states
                .insert(wf_id.to_owned(), WorkflowPhase::Idle);
            self.push_log(
                "warn",
                LogSource::Calibration,
                format!("已中止华沿流程 \"{wf_id}\""),
            );
            self.revision += 1;
        }
    }

    fn start_yita_workflow(&mut self, wf_id: &str, variant_id: Option<&str>) -> Result<(), String> {
        if self.disable_available() || self.desired_controlword() == 15 {
            return Err("请先失能后再执行此校准流程".into());
        }
        let canonical_wf_id = if wf_id == "yt_friction_id" {
            "yita_friction_id"
        } else {
            wf_id
        };
        let cur_temp = self
            .txpdo_values
            .get("motor_temp_c")
            .copied()
            .filter(|v| v.is_finite());
        let log_msg: String;
        let kind: ethercat_yita::YitaWorkflowKind;
        {
            let Some(yita) = self.yita_active.as_mut() else {
                return Err("YITA 关节模组会话未就绪".into());
            };
            if yita.active_workflow.is_some() {
                return Err("已有正在执行的校准或辨识流程, 请等待完成或先中止".into());
            }
            let non_cali_faults = yita.latched_fault_code & !0x3030u32;
            match canonical_wf_id {
                "encoder_calibration" => {
                    if !yita.info.encoder_cal_supported {
                        return Err("当前固件未暴露编码器校准对象 (0x2155)".into());
                    }
                    if non_cali_faults != 0 {
                        return Err("存在未清除硬件或电源故障, 请先复位故障后再校准".into());
                    }
                    yita.sdo
                        .enqueue_cal_start(ethercat_yita::HOST_ENCODER_CAL_INDEX);
                    kind = ethercat_yita::YitaWorkflowKind::EncoderCalibration;
                    log_msg = "已启动 YITA 编码器校准 (0x2155=1)".into();
                }
                "electrical_zero" => {
                    if !yita.info.electrical_cal_supported {
                        return Err("当前固件未暴露电角度校准对象 (0x2156)".into());
                    }
                    if (yita.completed_calibrations & ethercat_yita::CAL_MASK_ENCODER) == 0 {
                        return Err("请先完成\"编码器校准\", 再执行\"电角度零位校准\"".into());
                    }
                    if non_cali_faults != 0 {
                        return Err("存在未清除硬件或电源故障, 请先复位故障后再校准".into());
                    }
                    yita.sdo
                        .enqueue_cal_start(ethercat_yita::HOST_ELECTRICAL_CAL_INDEX);
                    kind = ethercat_yita::YitaWorkflowKind::ElectricalZero;
                    log_msg = "已启动 YITA 电角度零位校准 (0x2156=1)".into();
                }
                "position_zero" => {
                    if !yita.info.position_zero_supported {
                        return Err("当前固件未暴露输出轴置零对象 (0x2157)".into());
                    }
                    yita.sdo.enqueue_position_zero();
                    kind = ethercat_yita::YitaWorkflowKind::PositionZero;
                    log_msg = "已发送 YITA 输出轴位置置零指令 (0x2157=1)".into();
                }
                "yita_friction_id" => {
                    if !yita.info.app_cmd_supported {
                        return Err("当前固件未暴露应用命令对象 (0x2000)".into());
                    }
                    let req_cal =
                        ethercat_yita::CAL_MASK_ENCODER | ethercat_yita::CAL_MASK_ELECTRICAL_ZERO;
                    if (yita.completed_calibrations & req_cal) != req_cal {
                        return Err(
                            "请先完成\"编码器校准\"与\"电角度零位校准\"后再执行摩擦辨识".into()
                        );
                    }
                    if yita.latched_fault_code != 0 {
                        return Err("驱动器存在未清除故障, 请先复位故障后再启动摩擦辨识".into());
                    }
                    let var = variant_id.unwrap_or("cold");
                    match var {
                        "cold" => {
                            if let Some(temp) = cur_temp
                                && temp >= 45.0
                            {
                                return Err(format!(
                                    "常温摩擦辨识要求绕组温度低于 45.0 °C (当前 {temp:.1} °C), 请冷却后重试或选择高温升温辨识"
                                ));
                            }
                            yita.sdo
                                .enqueue_app_command(ethercat_yita::APP_CMD_IDENTIFY_FRICTION);
                            kind = ethercat_yita::YitaWorkflowKind::FrictionCold;
                            log_msg = "已启动 YITA 常温摩擦参数辨识 (0x2000=0x1025)".into();
                        }
                        "hot" => {
                            yita.sdo
                                .enqueue_app_command(ethercat_yita::APP_CMD_IDENTIFY_FRICTION_HOT);
                            kind = ethercat_yita::YitaWorkflowKind::FrictionHot;
                            log_msg = "已启动 YITA 高温自动升温摩擦参数辨识 (0x2000=0x1026)".into();
                        }
                        _ => return Err("未知的摩擦辨识选项".into()),
                    }
                }
                _ => return Err(format!("YITA 关节模组不支持此校准流程: {wf_id}")),
            }
            let now = Instant::now();
            yita.active_workflow = Some(ethercat_yita::YitaActiveWorkflow {
                wf_id: canonical_wf_id.to_owned(),
                kind,
                command_sent: false,
                baseline_attempt: None,
                observed_busy: false,
                start_temp_c: cur_temp.unwrap_or(25.0),
                started: now,
                last_poll: now,
            });
        }
        self.rxpdo_values.insert("controlword".into(), json!(0));
        if let Some(vid) = variant_id {
            self.workflow_active_variant
                .insert(canonical_wf_id.to_owned(), vid.to_owned());
        } else {
            self.workflow_active_variant.remove(canonical_wf_id);
        }
        self.workflow_states.insert(
            canonical_wf_id.to_owned(),
            WorkflowPhase::Running {
                started: Instant::now(),
                progress_tenths: 0,
                feedback_seen: true,
                prior_error: 0,
            },
        );
        self.push_log("info", LogSource::Calibration, log_msg);
        self.revision += 1;
        Ok(())
    }

    fn discard_yita_workflow(&mut self, wf_id: &str) {
        let canonical_wf_id = if wf_id == "yt_friction_id" {
            "yita_friction_id"
        } else {
            wf_id
        };
        let mut aborted = false;
        if let Some(yita) = self.yita_active.as_mut()
            && yita
                .active_workflow
                .as_ref()
                .is_some_and(|w| w.wf_id == canonical_wf_id)
            && let Some(wf) = yita.active_workflow.take()
        {
            match wf.kind {
                ethercat_yita::YitaWorkflowKind::EncoderCalibration => {
                    yita.sdo
                        .enqueue_cal_abort(ethercat_yita::HOST_ENCODER_CAL_INDEX);
                }
                ethercat_yita::YitaWorkflowKind::ElectricalZero => {
                    yita.sdo
                        .enqueue_cal_abort(ethercat_yita::HOST_ELECTRICAL_CAL_INDEX);
                }
                ethercat_yita::YitaWorkflowKind::FrictionCold
                | ethercat_yita::YitaWorkflowKind::FrictionHot => {
                    yita.sdo
                        .enqueue_app_command(ethercat_yita::APP_CMD_SERVO_OFF);
                }
                ethercat_yita::YitaWorkflowKind::PositionZero => {}
            }
            aborted = true;
        }
        if aborted
            || matches!(
                self.workflow_states.get(canonical_wf_id),
                Some(WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm)
            )
        {
            self.rxpdo_values.insert("controlword".into(), json!(0));
            self.workflow_states
                .insert(canonical_wf_id.to_owned(), WorkflowPhase::Idle);
            self.push_log(
                "warn",
                LogSource::Calibration,
                format!("已中止 YITA 流程 \"{canonical_wf_id}\""),
            );
            self.revision += 1;
        }
    }
}
