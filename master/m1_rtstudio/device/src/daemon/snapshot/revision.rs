use super::*;

impl RtlinkDaemonState {
    pub(in crate::daemon) fn full_state_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.profile_revision.hash(&mut h);
        self.profile.name.hash(&mut h);
        self.profile_path.hash(&mut h);
        self.profile.base_dir.hash(&mut h);
        self.device_root().hash(&mut h);
        self.records_db_path().hash(&mut h);
        self.device_model_key().hash(&mut h);
        self.device_target_name().hash(&mut h);
        self.device_project_bound().hash(&mut h);
        self.scope_session_dir.hash(&mut h);
        self.device_session.as_ref().map(|s| s.id).hash(&mut h);
        self.recording_error().hash(&mut h);
        self.transport.hash(&mut h);
        self.connected.hash(&mut h);
        self.sdo.generation.hash(&mut h);
        self.tchl_active
            .as_ref()
            .map(|t| {
                (
                    t.sdo.generation,
                    t.metadata_generation,
                    t.mit_mapped,
                    t.info.mit_torque_closed_loop,
                )
            })
            .hash(&mut h);
        self.huayan_active
            .as_ref()
            .map(|hy| (hy.sdo.generation, hy.metadata_generation))
            .hash(&mut h);
        self.yita_active
            .as_ref()
            .map(|yita| (yita.sdo.generation, yita.metadata_generation))
            .hash(&mut h);
        self.fsa_active
            .as_ref()
            .map(|f| (f.sdo.generation, f.metadata_generation))
            .hash(&mut h);
        self.canopen_active
            .as_ref()
            .map(|c| (c.sdo.generation, c.metadata_generation))
            .hash(&mut h);
        self.jlink_probe.hash(&mut h);
        self.probe_serials.hash(&mut h);
        self.network_adapters.hash(&mut h);
        self.jlink_device.hash(&mut h);
        self.jlink_interface.hash(&mut h);
        self.jlink_mode.hash(&mut h);
        self.jlink_speed_khz.hash(&mut h);
        self.elf_path.hash(&mut h);
        self.firmware_file.hash(&mut h);
        self.flash_overwrite_parameters.hash(&mut h);
        self.flash_clear_calibration.hash(&mut h);
        self.flash_clear_logs.hash(&mut h);
        self.ethernet_protocol.hash(&mut h);
        self.ethernet_host.hash(&mut h);
        self.ethernet_devices.len().hash(&mut h);
        self.fsa_current_version.hash(&mut h);
        self.fsa_v3_ota_version.hash(&mut h);
        self.fsa_v3_ota_versions.len().hash(&mut h);
        self.fsa_v2_comm_ota_version.hash(&mut h);
        self.fsa_v2_comm_ota_versions.len().hash(&mut h);
        self.fsa_v2_driver_ota_version.hash(&mut h);
        self.fsa_v2_driver_ota_versions.len().hash(&mut h);
        self.fsa_ota_file.hash(&mut h);
        self.ethercat_nic.hash(&mut h);
        self.ethercat_slave.hash(&mut h);
        self.ethercat_pdo_profile.hash(&mut h);
        self.scanned_slaves.len().hash(&mut h);
        self.can_protocol.hash(&mut h);
        self.canfd_adapter.hash(&mut h);
        self.canfd_adapters.len().hash(&mut h);
        self.canfd_node_id.hash(&mut h);
        self.canfd_nodes.len().hash(&mut h);
        self.canfd_nominal_bps.hash(&mut h);
        self.canfd_data_bps.hash(&mut h);
        self.canfd_termination.hash(&mut h);
        self.serial_settings.device_id.hash(&mut h);
        self.serial_settings.port.hash(&mut h);
        self.serial_settings.baud_rate.hash(&mut h);
        self.serial_settings.data_bits.hash(&mut h);
        self.serial_settings.parity.as_str().hash(&mut h);
        self.serial_settings.stop_bits.as_u8().hash(&mut h);
        self.serial_settings.address.hash(&mut h);
        self.serial_ports.len().hash(&mut h);
        self.external_device
            .as_ref()
            .map(|d| d.sdo_generation())
            .hash(&mut h);
        self.configured_sample_hz.to_bits().hash(&mut h);
        self.realtime_mode.hash(&mut h);
        self.realtime_core.hash(&mut h);
        self.excitation_shape.hash(&mut h);
        self.excitation_amp.to_bits().hash(&mut h);
        self.excitation_freq_hz.to_bits().hash(&mut h);
        self.waveform_running.hash(&mut h);
        self.command_shaft.hash(&mut h);
        self.active_reducer_ratio().to_bits().hash(&mut h);
        self.manual_ramp.running.hash(&mut h);
        self.manual_ramp.duration_s.to_bits().hash(&mut h);
        self.host_capabilities.hash(&mut h);
        self.host_features.hash(&mut h);
        self.pdo_tuning_supported().hash(&mut h);
        self.wave_target.hash_into(&mut h);
        self.wave_vel_ff.hash_into(&mut h);
        self.wave_trq_ff.hash_into(&mut h);
        self.trajectory.hash_into(&mut h);
        self.gravity.mode.hash(&mut h);
        self.gravity.reference_rad.map(f64::to_bits).hash(&mut h);
        self.gravity.manual_sin.to_bits().hash(&mut h);
        self.gravity.manual_cos.to_bits().hash(&mut h);
        self.gravity.identifying().hash(&mut h);
        self.gravity.pending_model.is_some().hash(&mut h);
        self.gravity.compensating().hash(&mut h);
        self.sysid.revision.hash(&mut h);
        self.sysid.config.hash_into(&mut h);
        self.midi.song.name.hash(&mut h);
        self.midi.track_index.hash(&mut h);
        self.midi.playing.hash(&mut h);
        self.midi.paused.hash(&mut h);
        self.midi.loop_enabled.hash(&mut h);
        self.midi.axis_mode.hash(&mut h);
        self.midi.harmonics.hash(&mut h);
        self.midi.polyphony.hash(&mut h);
        self.midi.attack_ms.hash(&mut h);
        self.midi.decay_ms.hash(&mut h);
        self.midi.sustain.to_bits().hash(&mut h);
        self.midi.release_ms.hash(&mut h);
        self.midi.tone.effects_mask.hash(&mut h);
        self.midi.tone.voice_pitch_st.hash(&mut h);
        self.midi.drum_mode.hash(&mut h);
        self.midi.song.drums.len().hash(&mut h);
        self.midi.velocity_link.hash(&mut h);
        self.midi.velocity_link_bidirectional.hash(&mut h);
        self.midi_current_limit_a().to_bits().hash(&mut h);
        self.audio
            .track
            .as_ref()
            .map(|t| (&t.name, t.ulaw_samples.len()))
            .hash(&mut h);
        self.audio.playing.hash(&mut h);
        self.audio.paused.hash(&mut h);
        self.audio.mic_active.hash(&mut h);
        self.audio.mic_noise_gate.hash(&mut h);
        self.audio.recording.hash(&mut h);
        self.audio.record_device_id.hash(&mut h);
        self.audio.live_source.as_str().hash(&mut h);
        self.audio.live_device_id.hash(&mut h);
        self.audio.live_label.hash(&mut h);
        self.audio.live_devices.len().hash(&mut h);
        self.audio.last_error.hash(&mut h);
        self.pcm_stream_addr().hash(&mut h);
        self.ethercat_has_rx_tuning.hash(&mut h);
        self.ethercat_fsaneo_tuning.hash(&mut h);
        self.ethercat_fsaneo_torque_bank.hash(&mut h);
        self.band.active.hash(&mut h);
        self.band.playing.hash(&mut h);
        self.band.paused.hash(&mut h);
        self.band.loop_enabled.hash(&mut h);
        self.ensemble.revision.hash(&mut h);
        self.ensemble.connected.hash(&mut h);
        self.ensemble.playing.hash(&mut h);
        self.acoustic.fingerprint().hash(&mut h);
        self.band.active_track.hash(&mut h);
        self.band.active_vowel.hash(&mut h);
        self.band.project.name.hash(&mut h);
        self.band.project.bars.hash(&mut h);
        self.band
            .project
            .vocal_clip
            .as_ref()
            .map(|c| {
                (
                    &c.name,
                    c.ulaw_samples.len(),
                    c.offset_s.to_bits(),
                    c.gain.to_bits(),
                )
            })
            .hash(&mut h);
        for tr in &self.band.project.tracks {
            tr.preset.hash(&mut h);
            tr.mute.hash(&mut h);
            tr.solo.hash(&mut h);
            tr.octave_shift.hash(&mut h);
            tr.motor_target.hash(&mut h);
            tr.notes.len().hash(&mut h);
            tr.drum_hits.len().hash(&mut h);
        }
        for tune_key in [
            "mode",
            "pd_kp",
            "pd_kd",
            "velocity_kp",
            "velocity_ki",
            "position_kp",
            "torque_kt",
            "torque_ks",
            "torque_kv",
            "torque_limit",
        ] {
            self.rxpdo_values
                .get(tune_key)
                .and_then(as_f64)
                .map(f64::to_bits)
                .hash(&mut h);
        }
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
        self.remote_status.generation().hash(&mut h);
        h.finish()
    }
}
