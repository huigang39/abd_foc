use super::*;

mod connection;
mod objects;
mod revision;
mod workflows;

impl RtlinkDaemonState {
    pub(super) fn build_feedback_state(&self) -> Value {
        json!({
            "connected": self.connected,
            "zhifangConnected": self.bench.latest_zhifang_scope().is_some(),
            "deviceSessionId": self.device_session.as_ref().map(|s| s.id),
            "enabled": self.is_drive_enabled(),
            "feedbackFresh": self.connected && self.fresh_feedback(Instant::now()),
            "feedbackSequence": self.motion_feedback.generation,
            "txpdoValues": self.txpdo_values,
            "statusSummary": self.compute_status_summary(),
            "remote": self.remote_status.to_json()
        })
    }

    pub fn build_fast_state(&self) -> Value {
        let mut midi = self.midi.to_fast_json();
        midi["audio"] = self.audio.to_fast_json();
        let mut band = self.band.to_fast_json();
        band["ensemble"] = self.ensemble.to_fast_json();
        midi["band"] = band;
        midi["acoustic"] = self.acoustic.to_fast_json();
        self.live_state(None, midi)
    }

    pub fn build_full_state(&self) -> Value {
        let mut midi = self.midi.to_full_json();
        midi["currentLimitA"] = json!(self.midi_current_limit_a());
        let pcm_supported = self.supports_pcm_audio();
        let transport_supported = self.transport_supports_pcm_audio();
        midi["audio"] = self.audio.to_full_json(pcm_supported, transport_supported);
        let mut band = self.band.to_full_json();
        band["ensemble"] = self.ensemble.to_full_json();
        midi["band"] = band;
        midi["acoustic"] = self.acoustic.to_full_json();
        midi["startupSound"] = if !self.connected {
            Value::Null
        } else if !self.has_seqlock_mailbox() || sdo::address(&self.profile).is_none() {
            json!({
                "supported": false,
                "stored": false,
                "enabled": false,
                "reason": "当前连接方式暂不支持在线写入上电音效, 请使用调试器连接"
            })
        } else {
            self.sdo.startup_sound.clone()
        };
        let mut state = self.live_state(self.probe_serials.first().copied(), midi);
        state["modeOptions"] = json!(self.active_motion_catalog().options);
        state["assistedControlVersion"] = json!(1);
        state["diagnosticProfile"] = self.active_diagnostics_profile().clone();
        if let Some(f) = &self.fsa_active {
            state["tuningGroups"] = Value::Array(f.tuning_groups.clone());
        } else if let Some(c) = &self.canopen_active {
            state["tuningGroups"] = Value::Array(c.tuning_groups.clone());
        } else if let Some(tchl) = &self.tchl_active {
            state["tuningGroups"] = Value::Array(tchl.tuning_groups.clone());
        } else if let Some(huayan) = &self.huayan_active {
            state["tuningGroups"] = Value::Array(huayan.tuning_groups.clone());
        } else if let Some(yita) = &self.yita_active {
            state["tuningGroups"] = Value::Array(yita.tuning_groups.clone());
        } else if self.ethercat_pdo_active && self.ethercat_fsaneo_tuning {
            state["tuningGroups"] = Value::Array(ethercat_pdo::fsaneo_tuning_groups());
        }
        state["profileName"] = json!(self.profile.name);
        state["profilePath"] = json!(self.profile_path.as_ref().map(|p| p.display().to_string()));
        state["deviceRoot"] = json!(self.device_root());
        state["recordsDb"] = json!(self.records_db_path());
        state["deviceModel"] = json!(self.device_model_key());
        state["deviceTargetName"] = json!(self.device_target_name());
        state["deviceProjectBound"] = json!(self.device_project_bound());
        state["connection"] = self.connection_snapshot();
        state["panels"] = json!(self.profile.panels);
        state["frictionResult"] = self.sdo.friction.clone();
        state["electricalZeroRad"] = json!(self.sdo.electrical_zero_rad);
        state["excitation"] = json!({
            "shape": self.excitation_shape,
            "amplitude": self.excitation_amp,
            "frequencyHz": self.excitation_freq_hz
        });
        state["trajectory"] = self
            .trajectory
            .to_full_json(self.current_trajectory_mode_spec());
        self.add_objects(&mut state);
        state
    }

    fn live_state(&self, detected_probe: Option<u32>, midi: Value) -> Value {
        let effective_mode = self.motion_mode();
        let modes = self.active_motion_catalog();
        let (target_unit, raw_target_max) = modes.target(effective_mode);
        let target_max = raw_target_max * self.target_shaft_scale(effective_mode);
        let vel_span = modes.velocity_span * self.velocity_shaft_scale();
        let effort_span = modes.effort_span * self.effort_shaft_scale();
        let target_bounds = self.motion_target_bounds(effective_mode);
        let vel_bounds = self.motion_velocity_bounds();
        let effort_bounds = self.motion_effort_bounds();
        let mode_has_id = self.mode_supports_id_target(effective_mode);
        let id_span = self.motion_id_span();
        let id_bounds = self.motion_id_bounds();
        let (mode_has_vel_ff, mode_has_trq_ff) = modes.feedforward(effective_mode);
        let effort_unit = &modes.effort_unit;
        let effort_ff_label = if matches!(effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
            "前馈力矩"
        } else {
            "前馈电流"
        };
        let host_command_values = self.compute_host_command_values();
        let mut state = json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "faultResetPending":self.fault_reset.is_some(),
            "disableAvailable": self.disable_available(),
            "actualSampleHz": if self.connected { self.actual_sample_hz } else { 0.0 },
            "transport": self.transport,
            "deviceKind": self.active_device_kind(),
            "capabilities": self.device_capabilities(),
            "deviceCapabilities": self.active_device_capabilities(),
            "devicePanel": self.active_device_panel(),
            "connectionSummary": self.compute_connection_summary(detected_probe),
            "deviceSn": self.device_session.as_ref().and_then(|s| s.sn.as_deref()),
            "deviceLabel": self.active_device_label,
            "mcuUid": self.active_mcu_uid,
            "sessionDir": self.scope_session_dir,
            "recording": self.connected && self.device_session.is_some() && self.recording_error().is_none(),
            "recordingError": self.recording_error(),
            "effectiveMode": effective_mode,
            "commandShaft": self.command_shaft.as_str(),
            "reducerRatio": self.active_reducer_ratio(),
            "motionResetRevision": self.motion_reset_revision,
            "jogActive": self.jog_deadline.is_some(),
            "pdoTuningSupported": self.pdo_tuning_supported(),
            "targetUnit": target_unit,
            "targetMax": target_max,
            "targetBounds": target_bounds.map(|(lo, hi)| json!([lo, hi])),
            "modeHasVelFf": mode_has_vel_ff,
            "modeHasTrqFf": mode_has_trq_ff,
            "modeHasId": mode_has_id,
            "effortUnit": effort_unit,
            "effortFfLabel": effort_ff_label,
            "velSpan": vel_span,
            "velBounds": vel_bounds.map(|(lo, hi)| json!([lo, hi])),
            "effortSpan": effort_span,
            "effortBounds": effort_bounds.map(|(lo, hi)| json!([lo, hi])),
            "idSpan": id_span,
            "idBounds": id_bounds.map(|(lo, hi)| json!([lo, hi])),
            "rxpdoActualValues": self.rxpdo_actual_values,
            "hostCommandValues": host_command_values,
            "rxpdoValues": self.rxpdo_values,
            "waveforms": {
                "running": self.waveform_running,
                "target": self.wave_target.to_json(),
                "velocityFf": self.wave_vel_ff.to_json(),
                "torqueFf": self.wave_trq_ff.to_json()
            },
            "trajectory": self.trajectory.to_fast_json(),
            "manualRamp": self.manual_ramp.to_fast_json(Instant::now()),
        });
        state["sound"] = midi;
        state["gravity"] = self.gravity.to_json(effort_unit);
        state["sysid"] = self.sysid.to_json();
        state["diagnostics"] = if let Some(dev) = &self.external_device {
            dev.diagnostics_snapshot()
        } else {
            self.diagnostics.snapshot()
        };
        state["communication"] = self.communication_snapshot();
        if let Value::Object(feedback) = self.build_feedback_state() {
            state.as_object_mut().unwrap().extend(feedback);
        }
        state["workflows"] = Value::Array(self.serialize_workflows());
        state["logs"] = Value::Array(self.logs_json.iter().rev().take(160).cloned().collect());
        state["remote"] = self.remote_status.to_json();
        state
    }
}
