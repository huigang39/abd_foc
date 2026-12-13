use super::*;

impl RtlinkDaemonState {
    pub(super) fn serialize_workflows(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for (idx, wf) in self.profile.workflows.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let phase = self
                .workflow_states
                .get(wf_id)
                .copied()
                .unwrap_or(WorkflowPhase::Idle);
            let ch_key = wf["completedChannel"]
                .as_str()
                .unwrap_or("txpdo.completed_calibrations")
                .trim_start_matches("txpdo.");
            let cal_bits = if self.connected {
                self.txpdo_values
                    .get(ch_key)
                    .copied()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map_or(0u32, |v| v.round() as u32)
            } else {
                0u32
            };
            let hw_calibrated = self.connected
                && wf["completedMask"]
                    .as_u64()
                    .and_then(|m| u32::try_from(m).ok())
                    .filter(|&m| m != 0)
                    .is_some_and(|mask| (cal_bits & mask) == mask);
            let active_var = self
                .workflow_active_variant
                .get(wf_id)
                .cloned()
                .unwrap_or_default();
            let mut active_var_label = String::new();
            let variants_out: Vec<Value> = wf["variants"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| {
                    let vid = v["id"].as_str().unwrap_or("");
                    let vlbl = v["label"].as_str().unwrap_or(vid);
                    if !active_var.is_empty() && vid == active_var {
                        active_var_label = vlbl.to_owned();
                    }
                    let v_done = self.connected
                        && v["completedMask"]
                            .as_u64()
                            .and_then(|m| u32::try_from(m).ok())
                            .filter(|&m| m != 0)
                            .is_some_and(|mask| (cal_bits & mask) == mask);
                    json!({
                        "id": vid,
                        "label": vlbl,
                        "calibrated": v_done
                    })
                })
                .collect();
            let calibrated = self.connected
                && !matches!(
                    phase,
                    WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm
                )
                && if variants_out.is_empty() {
                    hw_calibrated
                        || (wf["completedMask"].is_null()
                            && matches!(phase, WorkflowPhase::Committed))
                } else {
                    variants_out
                        .iter()
                        .all(|variant| variant["calibrated"] == true)
                };
            let (phase_str, progress_tenths, elapsed_seconds) = match phase {
                WorkflowPhase::Idle | WorkflowPhase::Committed => {
                    if calibrated {
                        ("committed", 1000, None)
                    } else {
                        ("idle", 0, None)
                    }
                }
                WorkflowPhase::Running {
                    started,
                    progress_tenths,
                    ..
                } => (
                    "running",
                    progress_tenths,
                    Some(started.elapsed().as_secs()),
                ),
                WorkflowPhase::PendingConfirm => ("pending_confirm", 1000, None),
            };
            let feedback_seen = matches!(
                phase,
                WorkflowPhase::Running {
                    feedback_seen: true,
                    ..
                }
            );
            let stage = if feedback_seen {
                self.txpdo_values
                    .get("pending_calibration_confirm")
                    .copied()
                    .unwrap_or_default() as u8
            } else {
                0
            };
            let title = wf["title"].as_str().unwrap_or(wf_id);
            let default_verb = if title.contains("辨识") {
                "辨识"
            } else if title.contains("标零") {
                "标零"
            } else if title.contains("标定") {
                "标定"
            } else {
                "校准"
            };
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(default_verb);
            let default_re_lbl = format!("重新{action_lbl}");
            let re_action_lbl = wf["reActionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_re_lbl);
            let default_done_lbl = format!("已{action_lbl}");
            let completed_lbl = wf["completedLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_done_lbl);
            let requires_confirm = workflow::requires_confirmation(wf);
            let scatter_len = self.workflow_scatter.get(wf_id).map_or(0, Vec::len);
            out.push(json!({
                "step": idx + 1,
                "id": wf_id,
                "title": title,
                "subtitle": wf["subtitle"].as_str().unwrap_or(""),
                "actionLabel": action_lbl,
                "reActionLabel": re_action_lbl,
                "completedLabel": completed_lbl,
                "phase": phase_str,
                "calibrated": calibrated,
                "variants": variants_out,
                "activeVariant": active_var,
                "activeVariantLabel": active_var_label,
                "progressPct": f64::from(progress_tenths) / 10.,
                "elapsedSeconds": elapsed_seconds,
                "feedbackSeen": feedback_seen,
                "stage": stage,
                "scatterCount": scatter_len,
                "requiresConfirm": requires_confirm,
                "confirmLabel": requires_confirm.then(|| wf["onConfirm"]["label"].as_str().unwrap_or("写入")),
                "discardLabel": wf["onDiscard"]["label"].as_str().unwrap_or("放弃")
            }));
        }
        out
    }

    pub(super) fn serialize_logs(&self) -> Vec<Value> {
        self.logs
            .iter()
            .rev()
            .take(160)
            .map(|entry| {
                json!({
                    "timeS": entry.time_s,
                    "date": entry.date,
                    "timestamp": entry.timestamp,
                    "level": entry.level,
                    "source": entry.source,
                    "message": entry.message
                })
            })
            .collect()
    }

    pub(super) fn compute_status_summary(&self) -> Value {
        let transport = match self.transport.as_str() {
            "ethercat" => "EtherCAT",
            "canfd" => "CAN-FD",
            _ => "J-Link",
        };
        let sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u32;
        let live = &self.diag_poller.latest;
        let diagnostic_faults = if self.connected && !live.stale() {
            live.faults
        } else {
            0
        };
        let raw_fault =
            self.txpdo_values.get("fault_bits").copied().unwrap_or(0.0) as u32 | diagnostic_faults;
        let mut warnings = if self.connected && !live.stale() {
            live.warnings
        } else {
            0
        };
        if sw & 0x0080 != 0 {
            if sw & 0x4000 != 0 {
                warnings |= 1 << 19;
            }
            if sw & 0x8000 != 0 {
                warnings |= 1 << 20;
            }
        }
        let running = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::Running { .. }));
        let pending = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::PendingConfirm));
        let aligning = self.feedback_calibrating()
            || ["electrical_zero", "encoder_joint"].iter().any(|id| {
                matches!(
                    self.workflow_states.get(*id),
                    Some(WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm)
                )
            });
        let fault = if !self.connected {
            0
        } else if aligning {
            raw_fault & !ELECTRICAL_OFFSET
        } else {
            raw_fault
        };
        let offset_only =
            aligning && (raw_fault == ELECTRICAL_OFFSET || self.feedback_calibrating());
        let (short_label, label, tone) = if !self.connected {
            ("未连接", "未连接".to_owned(), "neutral")
        } else if fault != 0 {
            ("故障", format!("故障 0x{fault:05X}"), "danger")
        } else if (sw & 0x0008) != 0 && !offset_only {
            ("故障", "故障".into(), "danger")
        } else if warnings != 0 {
            ("警告", format!("警告 0x{warnings:05X}"), "warning")
        } else if (sw & 0x0080) != 0 {
            ("警告", "警告".into(), "warning")
        } else if running || self.feedback_calibrating() {
            ("校准中", format!("校准中 · {transport}"), "info")
        } else if pending {
            ("待写入", format!("校准完成 · 待写入 · {transport}"), "info")
        } else if (sw & 0x0004) != 0 {
            ("使能", format!("使能 · {transport}"), "success")
        } else {
            ("失能", format!("失能 · {transport}"), "info")
        };
        json!({
            "faultBits": fault,
            "warningBits": warnings,
            "shortLabel": short_label,
            "label": label,
            "tone": tone
        })
    }

    pub(super) fn compute_connection_summary(&self, detected_probe: Option<u32>) -> String {
        if self.transport == "canfd" {
            let adp_lbl = self
                .canfd_adapters
                .iter()
                .find(|a| a["value"].as_str() == Some(self.canfd_adapter.as_str()))
                .and_then(|a| a["label"].as_str())
                .unwrap_or(if self.canfd_adapter.is_empty() {
                    "未检测到适配器"
                } else {
                    self.canfd_adapter.as_str()
                });
            format!(
                "CAN-FD · {} · {}M/{}M · 节点 #{}",
                adp_lbl,
                self.canfd_nominal_bps / 1_000_000,
                self.canfd_data_bps / 1_000_000,
                self.canfd_node_id
            )
        } else if self.transport == "ethercat" {
            if self.ethercat_nic.trim().is_empty() {
                format!("EtherCAT · 从站 #{}", self.ethercat_slave)
            } else {
                format!(
                    "EtherCAT · {} · 从站 #{}",
                    self.ethercat_nic, self.ethercat_slave
                )
            }
        } else {
            let effective_sn = self.jlink_probe.parse::<u32>().ok().or(detected_probe);
            let probe = if let Some(sn) = effective_sn {
                format!("S/N {sn}")
            } else {
                "未连接探针".to_owned()
            };
            let iface = self.jlink_interface.to_uppercase();
            let dev = if self.jlink_device.trim().is_empty() {
                "自动芯片"
            } else {
                self.jlink_device.as_str()
            };
            let spd_txt = if self.jlink_speed_khz >= 1000 && self.jlink_speed_khz % 1000 == 0 {
                format!("{} MHz", self.jlink_speed_khz / 1000)
            } else {
                format!("{} KHz", self.jlink_speed_khz)
            };
            let mode_txt = match self.jlink_mode.as_str() {
                "hss" => "HSS",
                "rtt" => "RTT",
                "rtt-plus" => "RTT-Plus",
                _ => "DMR",
            };
            format!("J-Link · {probe} · {iface} {spd_txt} · {mode_txt} · {dev}")
        }
    }

    pub(super) fn compute_diagnostics(&self, status_summary: &Value) -> Value {
        build_diagnostics_payload(
            self.connected,
            status_summary,
            &self.profile,
            &self.diag_poller.latest,
        )
    }

    pub fn build_full_state(&self) -> Value {
        let detected_serials = &self.probe_serials;
        let mut probes = Vec::with_capacity(detected_serials.len());
        for serial in detected_serials {
            probes.push(json!({
                "value": serial.to_string(),
                "label": format!("J-Link · {serial}"),
                "note": "USB"
            }));
        }
        let effective_jlink_probe = if !self.jlink_probe.is_empty()
            && self.jlink_probe != "auto"
            && (detected_serials.is_empty()
                || detected_serials
                    .iter()
                    .any(|s| s.to_string() == self.jlink_probe))
        {
            self.jlink_probe.clone()
        } else {
            detected_serials
                .first()
                .map(u32::to_string)
                .unwrap_or_default()
        };

        let source = if !self.connected {
            "offline"
        } else if self.has_canfd_pdo() {
            "unsupported"
        } else if !self.has_seqlock_mailbox() {
            "profile"
        } else if parameters::address(&self.profile).is_none() {
            "unsupported"
        } else if self.parameters.failed {
            "failed"
        } else if self.parameters.entries.is_none() {
            "pending"
        } else {
            "firmware"
        };
        let sdo_entries: Vec<Value> = if source == "firmware" {
            self.parameters.entries.clone().unwrap_or_default()
        } else {
            self
            .profile
            .sdo
            .iter()
            .map(|entry| {
                let key = entry.key();
                let (min_val, excl_min) = match entry.min {
                    Some(lo) if lo > 0.0 && lo < 1e-9 => (json!(0.0), true),
                    Some(lo) => (json!(lo), entry.exclusive_min),
                    None => (Value::Null, false),
                };
                let max_val = entry
                    .max
                    .map(|hi| if hi.abs() < 1e-9 { json!(0.0) } else { json!(hi) })
                    .unwrap_or(Value::Null);
                let val = if source == "offline" {
                    entry.default_value.as_ref()
                } else {
                    self.sdo_values.get(key).or(entry.default_value.as_ref())
                }.unwrap_or(&Value::Null);
                let grp = entry.group.as_deref().unwrap_or("通用");
                let layer = entry.layer.as_deref().unwrap_or("应用");
                let section = entry.section.as_deref().unwrap_or("");
                json!({
                    "id": key,
                    "name": entry.name,
                    "label": entry.display_name(),
                    "group": grp,
                    "layer": layer,
                    "section": section,
                    "type": entry.data_type,
                    "unit": entry.unit.as_deref().unwrap_or(""),
                    "min": min_val,
                    "exclusiveMin": excl_min,
                    "max": max_val,
                    "preview": source!="profile" || !self.parameters.confirmed_objects.contains(key),
                    "hidden":entry.hidden,
                    "writable": source == "profile" && entry.writable && self.parameters.confirmed_objects.contains(key),
                    "options": entry.enum_labels,
                    "binding": entry.binding_summary(),
                    "index": entry.effective_index().or_else(|| entry.effective_symbol()).unwrap_or("-"),
                    "value": val
                })
            })
            .collect()
        };

        let format_pdo_entry = |entry: &ObjectEntry, fallback_grp: &str| {
            json!({
                "id": entry.key(),
                "label": entry.display_name(),
                "group": entry.group.as_deref().unwrap_or(fallback_grp),
                "type": entry.data_type,
                "unit": entry.unit.as_deref().unwrap_or(""),
                "format": entry.format,
                "options": entry.enum_labels,
                "binding": entry.binding_summary()
            })
        };

        let txpdo_entries: Vec<Value> = self
            .profile
            .pdo
            .txpdo
            .iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| format_pdo_entry(entry, "反馈"))
            .collect();

        let rxpdo_entries: Vec<Value> = self
            .profile
            .pdo
            .rxpdo
            .iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| format_pdo_entry(entry, "指令"))
            .collect();

        let host_command_entries: Vec<Value> = self
            .profile
            .pdo
            .host_commands
            .iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| format_pdo_entry(entry, "指令"))
            .collect();
        let host_command_values = self.compute_host_command_values();

        let elf_symbols: Vec<Value> = self
            .elf_symbols
            .iter()
            .take(300)
            .map(|(name, addr, ty)| {
                json!({
                    "name": name,
                    "address": format!("0x{addr:08X}"),
                    "type": ty
                })
            })
            .collect();

        let watch_variables: Vec<Value> = if !elf_symbols.is_empty() {
            elf_symbols.clone()
        } else {
            txpdo_entries
                .iter()
                .chain(rxpdo_entries.iter())
                .map(|e| {
                    json!({
                        "name": e["label"].as_str().unwrap_or(""),
                        "type": e["type"].as_str().unwrap_or("f32"),
                        "address": e["binding"].as_str().unwrap_or("-")
                    })
                })
                .collect()
        };

        let (
            effective_mode,
            mode_options,
            target_unit,
            target_max,
            mode_has_vel_ff,
            mode_has_trq_ff,
            effort_unit,
            vel_span,
            effort_span,
        ) = self.compute_mode_capabilities();
        let effort_ff_label = if matches!(effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
            "前馈力矩"
        } else {
            "前馈电流"
        };

        let status_summary = self.compute_status_summary();
        let diagnostics = self.compute_diagnostics(&status_summary);

        json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "connected": self.connected,
            "enabled": self.is_drive_enabled(),
            "actualSampleHz": if self.connected { self.actual_sample_hz } else { 0.0 },
            "transport": self.transport,
            "statusSummary": status_summary,
            "diagnostics": diagnostics,
            "connectionSummary": self.compute_connection_summary(detected_serials.first().copied()),
            "effectiveMode": effective_mode,
            "targetUnit": target_unit,
            "modeOptions": mode_options,
            "targetMax": target_max,
            "modeHasVelFf": mode_has_vel_ff,
            "modeHasTrqFf": mode_has_trq_ff,
            "effortUnit": effort_unit,
            "effortFfLabel": effort_ff_label,
            "velSpan": vel_span,
            "effortSpan": effort_span,
            "profileName": self.profile.name,
            "profilePath": self.profile_path.as_ref().map(|p| p.display().to_string()),
            "connection": {
                "jlinkProbe": effective_jlink_probe,
                "jlinkDevice": self.jlink_device,
                "jlinkInterface": self.jlink_interface,
                "jlinkMode": self.jlink_mode,
                "jlinkSpeedKhz": self.jlink_speed_khz,
                "elfPath": self.elf_path,
                "firmwareFile": self.firmware_file,
                "ethercatNic": self.ethercat_nic,
                "ethercatSlave": if self.ethercat_slave > 0 { json!(self.ethercat_slave) } else { Value::Null },
                "canfdAdapter": self.canfd_adapter,
                "canfdAdapters": self.canfd_adapters,
                "canfdNodeId": self.canfd_node_id,
                "canfdNodes": self.canfd_nodes,
                "canfdNominalBitrate": self.canfd_nominal_bps,
                "canfdDataBitrate": self.canfd_data_bps,
                "canfdTermination": self.canfd_termination,
                "sampleHz": self.configured_sample_hz,
                "probes": probes,
                "adapters": self.network_adapters,
                "slaves": self.scanned_slaves
            },
            "panels": self.profile.panels,
            "sdoSource":source,
            "sdoEntries": sdo_entries,
            "frictionResult": self.parameters.friction,
            "txpdoEntries": txpdo_entries,
            "rxpdoEntries": rxpdo_entries,
            "hostCommandEntries": host_command_entries,
            "txpdoValues": self.txpdo_values,
            "rxpdoActualValues": self.rxpdo_actual_values,
            "hostCommandValues": host_command_values,
            "rxpdoValues": self.rxpdo_values,
            "excitation": {
                "shape": self.excitation_shape,
                "amplitude": self.excitation_amp,
                "frequencyHz": self.excitation_freq_hz
            },
            "waveforms": {
                "running": self.waveform_running,
                "target": self.wave_target.to_json(),
                "velocityFf": self.wave_vel_ff.to_json(),
                "torqueFf": self.wave_trq_ff.to_json()
            },
            "gravity": self.gravity.to_json(&effort_unit),
            "midi": self.midi.to_full_json(),
            "workflows": self.serialize_workflows(),
            "elfSymbols": elf_symbols,
            "watchVariables": watch_variables,
            "logs": self.serialize_logs()
        })
    }

    pub(super) fn full_state_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.profile.name.hash(&mut h);
        self.profile_path.hash(&mut h);
        self.transport.hash(&mut h);
        self.connected.hash(&mut h);
        self.parameters.generation.hash(&mut h);
        self.jlink_probe.hash(&mut h);
        self.probe_serials.hash(&mut h);
        self.network_adapters.hash(&mut h);
        self.jlink_device.hash(&mut h);
        self.jlink_interface.hash(&mut h);
        self.jlink_mode.hash(&mut h);
        self.jlink_speed_khz.hash(&mut h);
        self.elf_path.hash(&mut h);
        self.firmware_file.hash(&mut h);
        self.ethercat_nic.hash(&mut h);
        self.ethercat_slave.hash(&mut h);
        self.scanned_slaves.len().hash(&mut h);
        self.canfd_adapter.hash(&mut h);
        self.canfd_adapters.len().hash(&mut h);
        self.canfd_node_id.hash(&mut h);
        self.canfd_nodes.len().hash(&mut h);
        self.canfd_nominal_bps.hash(&mut h);
        self.canfd_data_bps.hash(&mut h);
        self.canfd_termination.hash(&mut h);
        self.configured_sample_hz.to_bits().hash(&mut h);
        self.excitation_shape.hash(&mut h);
        self.excitation_amp.to_bits().hash(&mut h);
        self.excitation_freq_hz.to_bits().hash(&mut h);
        self.waveform_running.hash(&mut h);
        self.wave_target.hash_into(&mut h);
        self.wave_vel_ff.hash_into(&mut h);
        self.wave_trq_ff.hash_into(&mut h);
        self.gravity.reference_rad.map(f64::to_bits).hash(&mut h);
        self.gravity.swing_deg.to_bits().hash(&mut h);
        self.gravity.damping.to_bits().hash(&mut h);
        self.gravity.max_effort.to_bits().hash(&mut h);
        self.gravity.manual_sin.to_bits().hash(&mut h);
        self.gravity.manual_cos.to_bits().hash(&mut h);
        self.gravity.id_runner.is_some().hash(&mut h);
        self.gravity.pending_model.is_some().hash(&mut h);
        self.gravity.comp_runner.is_some().hash(&mut h);
        self.midi.song.name.hash(&mut h);
        self.midi.track_index.hash(&mut h);
        self.midi.playing.hash(&mut h);
        self.midi.paused.hash(&mut h);
        self.midi.torque_axis.hash(&mut h);
        self.midi.harmonics.hash(&mut h);
        self.midi.polyphony.hash(&mut h);
        self.midi.attack_ms.hash(&mut h);
        self.midi.decay_ms.hash(&mut h);
        self.midi.sustain.to_bits().hash(&mut h);
        self.midi.release_ms.hash(&mut h);
        self.midi.amplitude_a.to_bits().hash(&mut h);
        self.midi.rate.to_bits().hash(&mut h);
        self.midi.volume.to_bits().hash(&mut h);
        self.midi.transpose.hash(&mut h);
        self.rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .unwrap_or(9.0)
            .to_bits()
            .hash(&mut h);
        self.elf_symbols.len().hash(&mut h);
        let cal_mask = if self.connected {
            self.txpdo_values
                .get("completed_calibrations")
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map_or(0u32, |v| v.round() as u32)
        } else {
            0u32
        };
        cal_mask.hash(&mut h);
        for (wf_id, ph) in &self.workflow_states {
            wf_id.hash(&mut h);
            std::mem::discriminant(ph).hash(&mut h);
        }
        for (wf_id, v_id) in &self.workflow_active_variant {
            wf_id.hash(&mut h);
            v_id.hash(&mut h);
        }
        for (k, v) in &self.sdo_values {
            k.hash(&mut h);
            v.hash(&mut h);
        }
        h.finish()
    }

    pub fn build_fast_state(&self) -> Value {
        let (
            effective_mode,
            _,
            target_unit,
            target_max,
            mode_has_vel_ff,
            mode_has_trq_ff,
            effort_unit,
            vel_span,
            effort_span,
        ) = self.compute_mode_capabilities();
        let effort_ff_label = if matches!(effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
            "前馈力矩"
        } else {
            "前馈电流"
        };
        let status_summary = self.compute_status_summary();
        let diagnostics = self.compute_diagnostics(&status_summary);
        let host_command_values = self.compute_host_command_values();
        json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "connected": self.connected,
            "enabled": self.is_drive_enabled(),
            "actualSampleHz": if self.connected { self.actual_sample_hz } else { 0.0 },
            "transport": self.transport,
            "statusSummary": status_summary,
            "diagnostics": diagnostics,
            "connectionSummary": self.compute_connection_summary(None),
            "effectiveMode": effective_mode,
            "targetUnit": target_unit,
            "targetMax": target_max,
            "modeHasVelFf": mode_has_vel_ff,
            "modeHasTrqFf": mode_has_trq_ff,
            "effortUnit": effort_unit,
            "effortFfLabel": effort_ff_label,
            "velSpan": vel_span,
            "effortSpan": effort_span,
            "txpdoValues": self.txpdo_values,
            "rxpdoActualValues": self.rxpdo_actual_values,
            "hostCommandValues": host_command_values,
            "rxpdoValues": self.rxpdo_values,
            "waveforms": {
                "running": self.waveform_running,
                "target": self.wave_target.to_json(),
                "velocityFf": self.wave_vel_ff.to_json(),
                "torqueFf": self.wave_trq_ff.to_json()
            },
            "gravity": self.gravity.to_json(&effort_unit),
            "midi": self.midi.to_fast_json(),
            "workflows": self.serialize_workflows(),
            "logs": self.serialize_logs()
        })
    }
}
