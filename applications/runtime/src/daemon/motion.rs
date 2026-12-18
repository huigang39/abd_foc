pub(super) mod waveform;
pub(super) mod catalog;
pub(super) mod gravity;
mod reset;
mod jog;
pub(super) use reset::PositionEdge;
use super::*;

impl RtlinkDaemonState {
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
        let (has_vel_ff, has_trq_ff) = self.motion_catalog.feedforward(self.motion_mode());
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
        }
        (base_target, eff_v_base, eff_q_base)
    }

    pub(super) fn step_midi(&mut self) {
        if self.midi.playing || self.midi.stop_pulse_pending {
            let elapsed_midi = self.last_sound_step_at.elapsed().as_secs_f64();
            if elapsed_midi >= 0.004 || self.midi.stop_pulse_pending {
                self.last_sound_step_at = Instant::now();
                let effort_span = self.motion_catalog.effort_span;
                let curr_lim = self
                    .sdo_values
                    .get("actuator.motor.ratedCurrentA")
                    .or_else(|| self.sdo_values.get("board.maxCurrentA"))
                    .and_then(as_f64)
                    .unwrap_or_else(|| effort_span.clamp(0.5, 30.0));
                if let Some(frame) = self
                    .midi
                    .step_mailbox_sound(elapsed_midi.clamp(0.002, 0.05), curr_lim)
                {
                    self.pending_sound_frame = Some(frame);
                    self.sound_frame_dirty = true;
                }
            }
        } else {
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
            "step" => {
                if phase < 0.5 {
                    amp
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
}
