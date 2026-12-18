//! The full and fast RPC snapshots share the same live fields. Only full
//! snapshots include connection options and the potentially large object lists.

use super::*;

mod connection;
mod objects;
mod revision;
mod workflows;

impl RtlinkDaemonState {
    pub fn build_fast_state(&self) -> Value {
        self.live_state(None, self.midi.to_fast_json())
    }

    pub fn build_full_state(&self) -> Value {
        let mut state = self.live_state(
            self.probe_serials.first().copied(),
            self.midi.to_full_json(),
        );
        state["modeOptions"] = json!(self.motion_catalog.options);
        state["assistedControlVersion"] = json!(1);
        state["diagnosticProfile"] = json!(self.profile.diagnostics);
        state["profileName"] = json!(self.profile.name);
        state["profilePath"] = json!(self.profile_path.as_ref().map(|p| p.display().to_string()));
        state["deviceRoot"] = json!(self.device_root());
        state["connection"] = self.connection_snapshot();
        state["panels"] = json!(self.profile.panels);
        state["frictionResult"] = self.parameters.friction.clone();
        state["electricalZeroRad"] = json!(self.parameters.electrical_zero_rad);
        state["excitation"] = json!({
            "shape": self.excitation_shape,
            "amplitude": self.excitation_amp,
            "frequencyHz": self.excitation_freq_hz
        });
        self.add_objects(&mut state);
        state
    }

    fn live_state(&self, detected_probe: Option<u32>, midi: Value) -> Value {
        let effective_mode = self.motion_mode();
        let modes = &self.motion_catalog;
        let (target_unit, target_max) = modes.target(effective_mode);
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
            "connected": self.connected,
            "faultResetPending":self.fault_reset.is_some(),
            "enabled": self.is_drive_enabled(),
            "disableAvailable": self.disable_available(),
            "actualSampleHz": if self.connected { self.actual_sample_hz } else { 0.0 },
            "transport": self.transport,
            "connectionSummary": self.compute_connection_summary(detected_probe),
            "deviceSn": self.device_session.as_ref().and_then(|s| s.sn.as_deref()),
            "deviceSessionId": self.device_session.as_ref().map(|s| s.id),
            "sessionDir": self.scope_session_dir,
            "recording": self.connected && self.device_session.is_some() && self.recording_error().is_none(),
            "recordingError": self.recording_error(),
            "effectiveMode": effective_mode,
            "motionResetRevision": self.motion_reset_revision,
            "jogActive": self.jog_deadline.is_some(),
            "targetUnit": target_unit,
            "targetMax": target_max,
            "modeHasVelFf": mode_has_vel_ff,
            "modeHasTrqFf": mode_has_trq_ff,
            "effortUnit": effort_unit,
            "effortFfLabel": effort_ff_label,
            "velSpan": modes.velocity_span,
            "effortSpan": modes.effort_span,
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
        });
        // Assign prebuilt values directly. Nesting them inside json! would
        // serialize all their strings, maps and arrays a second time.
        state["midi"] = midi;
        state["gravity"] = self.gravity.to_json(effort_unit);
        state["diagnostics"] = self.diagnostics.snapshot();
        state["statusSummary"] = self.compute_status_summary();
        state["workflows"] = Value::Array(self.serialize_workflows());
        state["logs"] = Value::Array(self.logs.iter().rev().take(160).map(|e| json!(e)).collect());
        state
    }
}
