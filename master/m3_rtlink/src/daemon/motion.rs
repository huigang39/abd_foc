pub(super) mod catalog;
pub(super) mod gravity;
mod jog;
mod reset;
pub(super) mod sensorless;
pub(super) mod tuning;
pub(super) mod waveform;
use super::*;
pub(super) use reset::{PpPhase, PpSetpoint};
pub(super) use sensorless::step_cia402_enable;

#[derive(Default)]
pub(super) struct MotionFeedback {
    last_frame: Option<Instant>,
    last_sequence: Option<u32>,
    pub(super) generation: u64,
}

impl MotionFeedback {
    fn observe(&mut self, now: Instant, sequence: Option<u32>) -> Option<Duration> {
        if sequence.is_some() && sequence == self.last_sequence {
            return None;
        }
        self.last_sequence = sequence;
        self.generation = self.generation.wrapping_add(1);
        self.last_frame
            .replace(now)
            .map(|last| now.saturating_duration_since(last))
    }
}

impl RtlinkDaemonState {
    pub(super) fn fresh_feedback(&self, now: Instant) -> bool {
        self.motion_feedback.last_frame.is_some_and(|t| {
            now.saturating_duration_since(t).as_secs_f64() <= rt_shared::gravity::MAX_FEEDBACK_GAP_S
        })
    }

    pub(super) fn observe_motion_feedback(&mut self, now: Instant, sequence: Option<u32>) {
        self.check_gravity_timeout(now);
        if let Some(elapsed) = self.motion_feedback.observe(now, sequence)
            && self.gravity_running()
            && !elapsed.is_zero()
        {
            self.step_gravity(elapsed.as_secs_f64());
        }
    }

    pub(super) fn motion_mode(&self) -> i64 {
        self.rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
    }

    pub(super) fn compute_effective_motion_commands(
        &self,
        cur_statusword: u16,
        now_s: f64,
    ) -> (f64, f64, f64) {
        let base_target = self
            .rxpdo_values
            .get("target")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_vel_ff = self
            .rxpdo_values
            .get("velocity_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_trq_ff = self
            .rxpdo_values
            .get("torque_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        if self.gravity.running() {
            return (base_target, base_vel_ff, base_trq_ff);
        }
        let (has_vel_ff, has_trq_ff) = self.active_motion_catalog().feedforward(self.motion_mode());
        let eff_v_base = if has_vel_ff { base_vel_ff } else { 0.0 };
        let eff_q_base = if has_trq_ff { base_trq_ff } else { 0.0 };

        if (cur_statusword & 0x0004) != 0 {
            if self.waveform_running {
                let wt = self.waveform_started.elapsed().as_secs_f64();
                let eff_t = self.wave_target.eval_at(wt).unwrap_or(base_target);
                let eff_v = if has_vel_ff {
                    self.wave_vel_ff.eval_at(wt).unwrap_or(eff_v_base)
                } else {
                    0.0
                };
                let eff_q = if has_trq_ff {
                    self.wave_trq_ff.eval_at(wt).unwrap_or(eff_q_base)
                } else {
                    0.0
                };
                return (eff_t, eff_v, eff_q);
            }
            if self.excitation_shape != "none" {
                return (
                    base_target + self.compute_excitation_offset(now_s),
                    eff_v_base,
                    eff_q_base,
                );
            }
            if self.midi.playing
                && !self.midi.paused
                && self.midi.velocity_link == rt_shared::sound::VelocityLinkMode::MusicToVelocity
                && matches!(self.motion_mode(), 3 | 9)
            {
                let span = self.active_motion_catalog().velocity_span.max(0.1);
                let velocity = self.midi.linked_velocity_rad_s.clamp(-span, span);
                return (velocity, 0.0, 0.0);
            }
        }
        (base_target, eff_v_base, eff_q_base)
    }

    pub(super) fn midi_current_limit_a(&self) -> f64 {
        if let Some(lim) = self.diagnostics.sound_current_limit_a() {
            return lim.clamp(0.05, 50.0);
        }
        let sdo_pos = |keys: &[&str]| -> Option<f64> {
            keys.iter()
                .find_map(|k| self.sdo_values.get(*k).and_then(as_f64))
                .filter(|v| v.is_finite() && *v > 0.0)
        };
        let motor_peak = sdo_pos(&["actuator.maxCurrentA"]);
        let board_peak = sdo_pos(&["board.maxCurrentA"]);
        let peak = match (motor_peak, board_peak) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => sdo_pos(&["actuator.ratedCurrentA"]),
        };
        let catalog = self.active_motion_catalog();
        let fallback = if catalog.effort_unit == "A" {
            catalog.effort_span
        } else {
            15.0
        };
        peak.unwrap_or(fallback).clamp(0.05, 50.0)
    }

    fn actual_shaft_velocity_rad_s(&self) -> Option<f64> {
        self.txpdo_values
            .get("output_velocity_rad_s")
            .copied()
            .filter(|v| v.is_finite())
            .or_else(|| {
                self.txpdo_values
                    .get("motor_velocity_rpm")
                    .copied()
                    .filter(|v| v.is_finite())
                    .map(|rpm| rpm * (std::f64::consts::TAU / 60.0))
            })
    }

    pub(super) fn step_midi(&mut self) {
        self.midi.set_output_scale(self.system_volume.gain());
        if self.midi.stop_pulse_pending {
            self.last_sound_step_at = Instant::now();
            let curr_lim = self.midi_current_limit_a();
            if let Some(frame) = self
                .midi
                .step_mailbox_sound_with_velocity(0.004, curr_lim, None)
            {
                self.pending_sound_frame = Some(frame);
                self.sound_frame_dirty = true;
            }
            return;
        }
        if self.midi.playing && !self.midi.paused {
            if !self.is_drive_enabled() {
                self.midi.settings_dirty = true;
                self.last_sound_step_at = Instant::now();
                return;
            }
            let was_playing = self.midi.playing;
            let use_pcm_fx = self.has_seqlock_mailbox()
                && self.pcm_stream_addr().is_some()
                && self.midi.needs_pcm_fx();
            let elapsed_midi = self.last_sound_step_at.elapsed().as_secs_f64();
            if use_pcm_fx {
                if !self.audio.is_midi_pcm_active() {
                    self.pending_sound_frame = Some(self.midi.silence_mailbox_frame());
                    self.sound_frame_dirty = true;
                    self.audio.set_tone(self.midi.tone);
                }
                if elapsed_midi >= 0.004 || !self.audio.is_midi_pcm_active() {
                    self.last_sound_step_at = Instant::now();
                    let actual_velocity = self.actual_shaft_velocity_rad_s();
                    if let Some(frame) = self
                        .midi
                        .step_pcm_fx_frame(elapsed_midi.clamp(0.001, 0.05), actual_velocity)
                    {
                        self.audio.midi_sync_frame(&frame);
                    } else {
                        self.audio.midi_release();
                    }
                }
            } else {
                if self.audio.is_midi_pcm_active() {
                    self.audio.midi_reset();
                    self.midi.mark_tone_dirty();
                }
                let urgent_flush = !self.sound_frame_dirty && self.midi.has_urgent_frame();
                if elapsed_midi >= 0.004 || urgent_flush {
                    self.last_sound_step_at = Instant::now();
                    let curr_lim = self.midi_current_limit_a();
                    let actual_velocity = self.actual_shaft_velocity_rad_s();
                    if let Some(frame) = self.midi.step_mailbox_sound_with_velocity(
                        elapsed_midi.clamp(0.001, 0.05),
                        curr_lim,
                        actual_velocity,
                    ) {
                        self.pending_sound_frame = Some(frame);
                        self.sound_frame_dirty = true;
                    }
                }
            }
            if was_playing && !self.midi.playing && self.midi_preview_auto_disable {
                self.midi_preview_auto_disable = false;
                if self.is_drive_enabled() {
                    let mut writes = serde_json::Map::new();
                    writes.insert("rxpdo.controlword".into(), json!(0));
                    self.apply_declarative_writes(&writes);
                }
            }
        } else if self.midi.is_live_active() {
            if !self.is_drive_enabled() {
                self.midi.settings_dirty = true;
                self.last_sound_step_at = Instant::now();
                return;
            }
            let elapsed = self.last_sound_step_at.elapsed().as_secs_f64();
            let urgent = !self.sound_frame_dirty && self.midi.has_live_urgent();
            if elapsed >= 0.004 || urgent {
                self.last_sound_step_at = Instant::now();
                let curr_lim = self.midi_current_limit_a();
                if let Some(frame) = self
                    .midi
                    .step_live_mailbox_sound(elapsed.clamp(0.001, 0.05), curr_lim)
                {
                    self.pending_sound_frame = Some(frame);
                    self.sound_frame_dirty = true;
                }
            }
        } else {
            if !self.midi.playing {
                self.midi_preview_auto_disable = false;
            }
            self.midi.linked_velocity_rad_s = 0.0;
            self.last_sound_step_at = Instant::now();
        }
    }

    pub(super) fn compute_excitation_offset(&self, now_s: f64) -> f64 {
        let amp = self.excitation_amp;
        let freq = self.excitation_freq_hz.max(0.01);
        if !amp.is_finite() || amp.abs() < 1e-9 {
            return 0.0;
        }
        let phase = (now_s * freq).fract();
        match self.excitation_shape.as_str() {
            "sine" => amp * (std::f64::consts::TAU * phase).sin(),
            "square" => {
                if phase < 0.5 {
                    amp
                } else {
                    -amp
                }
            }
            "triangle" => {
                if phase < 0.25 {
                    amp * (phase * 4.0)
                } else if phase < 0.75 {
                    amp * (2.0 - phase * 4.0)
                } else {
                    amp * (phase * 4.0 - 4.0)
                }
            }
            "step" if phase < 0.5 => amp,
            _ => 0.0,
        }
    }
}
