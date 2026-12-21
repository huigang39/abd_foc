#include "../../../application/fault/detection_limits.h"
#include "calibration.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include "sensorless_calibration.h"
#include <math.h>

void encoder_nonlinearity_step(DriveState *state, uint32_t elapsed_us) {
    const DriveCommand *command = &state->command;
    const DriveConfig *config = &state->config;
    const DriveFrame *frame = &state->sample.frame;
    DriveOutput *out = &state->previous_output;
    if (!command->valid || !command->calibrate || command->enable ||
        !config->encoder_calibration_enabled || !command->calibration_kind ||
        command->calibration_kind > 3u || state->reset_pending || state->faults ||
        (state->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET)) {
        if (state->observer_handoff_started && !state->calibration_error &&
            (state->faults & FAULT_SENSORLESS_CONTROL) &&
            sensorless_reason(state->sensorless_fault_reason))
            state->calibration_error = state->sensorless_fault_reason;
        state->calibrating = false;
        if ((state->encoder_calibration_progress & 0xffffu) != 1000u && !state->calibration_error)
            state->calibration_kind = 0;
        state->encoder_calibration_requested = false;
        state->encoder_calibration_ready = false;
        drive_state_disable(state, out);
        drive_state_update(state, out);
        return;
    }
    if (!out->offset_ready)
        return;
    if (!state->was_calibrate) {
        if (!isfinite(config->encoder_calibration_current_a) ||
            config->encoder_calibration_current_a <= 0 ||
            config->encoder_calibration_current_a > config->current.current_limit_a ||
            !isfinite(config->encoder_calibration_speed_rad_s) ||
            config->encoder_calibration_speed_rad_s <= 0) {
            state->calibration_error = 0xf4u;
            fault_trip(state, FAULT_CALIBRATION, out);
            return;
        }
        state->calibration_kind = command->calibration_kind;
        state->encoder_calibration_requested = false;
        state->encoder_calibration_progress = 0;
        state->encoder_calibration_ready = state->observer_handoff_started = false;
        state->calibration_observer_blend = state->calibration_iq_a = 0;
        state->calibration_observer_elapsed_us = state->encoder_release_us = 0;
        state->calibration_time_s = -config->calibration.start_s;
        state->calibration_angle_rad = 0;
        state->calibration_error = 0;
        calibration_stage_alignment(state);
        state->calibrating = state->was_calibrate = true;
        ++state->mode_sequence;
    }
    if (!state->calibrating)
        return;
    state->calibration_time_s += (float)elapsed_us * 1e-6f;
    const float ramp = fminf(1.0f,
                             fmaxf(0.0f,
                                   (state->calibration_time_s + config->calibration.start_s) /
                                       config->calibration.ramp_s));
    state->calibration_id_a = config->encoder_calibration_current_a * calibration_blend(ramp);
    const float speed_ramp =
        fminf(1.0f, fmaxf(0.0f, state->calibration_time_s / config->calibration.ramp_s));
    state->forced_speed_rad_s = config->encoder_calibration_speed_rad_s * config->ratio *
                                config->pole_pairs * calibration_blend(speed_ramp);
    state->encoder_calibration_ready = !config->encoder_calibration_observer && speed_ramp >= 1;
    if (state->encoder_calibration_requested) {
        state->encoder_calibration_progress = frame->encoder_calibration_progress;
        const float timeout_s = state->calibration_kind == 1u ? ABD_ENCODER_BOTH_US * 1e-6f
                                                              : ABD_ENCODER_SINGLE_US * 1e-6f;
        if (frame->encoder_calibration_failed || state->calibration_time_s > timeout_s) {
            const uint32_t reason = frame->encoder_calibration_progress >> 24;
            const bool valid_reason = (reason >= 0xe1u && reason <= 0xe7u) ||
                                      (reason >= 0xf0u && reason <= 0xf4u) ||
                                      reason == CAL_ENCODER_FLOW_TIMEOUT;
            state->calibration_error = CAL_ENCODER_FLOW_TIMEOUT;
            if (frame->encoder_calibration_failed)
                state->calibration_error = valid_reason ? reason : CAL_ENCODER_INVALID_REPLY;
            state->calibrating = false;
            drive_state_disable(state, out);
            fault_trip(state, FAULT_CALIBRATION, out);
            return;
        }
        if (frame->encoder_calibration_completed || state->encoder_release_us) {
            if (!state->encoder_release_us)
                state->encoder_release_iq_a = state->calibration_iq_a;
            state->encoder_release_us += elapsed_us;
            const bool observer = state->calibration_observer_blend >= 1;
            const float span =
                observer ? fminf(.15f, config->calibration.ramp_s) : config->calibration.ramp_s;
            const float u = state->encoder_release_us * 1e-6f / span;
            state->forced_speed_rad_s *= 1 - calibration_blend(u);
            state->calibration_id_a *= 1 - calibration_blend(u - 1);
            state->calibration_iq_a = state->encoder_release_iq_a * (1 - calibration_blend(u));
            const bool observer_valid =
                !observer ||
                current_loop_observer_feedback(&state->sample, config->encoder_calibration_observer)
                    .valid;
            if (u < (observer ? 1 : 2) && observer_valid) {
                state->encoder_calibration_progress = (0x10u << 16) | 999u;
                drive_state_update(state, out);
                return;
            }
            state->encoder_calibration_progress = (0x11u << 16) | 1000u;
            if (state->calibration_kind == 1u || state->calibration_kind == 2u) {
                state->aligned = false;
                state->electrical_offset_rad = 0.0f;
                state->calibration_cycles = 0u;
                state->position_origin_ready = false;
            }
            calibration_commit_alignment(state);
            if (state->aligned) {
                state->faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
                state->policy_faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
            }
            state->calibrating = false;
            drive_state_disable(state, out);
            drive_state_update(state, out);
            return;
        }
    }
#include "composition/encoder_observer_step.inc"
    drive_state_update(state, out);
}
