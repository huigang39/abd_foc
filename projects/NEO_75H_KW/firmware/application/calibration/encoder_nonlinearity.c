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
            (state->faults & FAULT_CALIBRATION))
            state->calibration_error = 0xf6u;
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
        state->calibration_observer_elapsed_us = 0;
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
    const float ramp = fminf(1.0f, fmaxf(0.0f,
        (state->calibration_time_s + config->calibration.start_s) / config->calibration.ramp_s));
    state->calibration_id_a = config->encoder_calibration_current_a * ramp * ramp * (3 - 2 * ramp);
    const float speed_ramp = fminf(1.0f, fmaxf(0.0f,
        state->calibration_time_s / config->calibration.ramp_s));
    state->forced_speed_rad_s = config->encoder_calibration_speed_rad_s * config->ratio *
                               config->pole_pairs * speed_ramp;
    state->encoder_calibration_ready = !config->encoder_calibration_observer && speed_ramp >= 1;
    if (state->encoder_calibration_requested) {
        state->encoder_calibration_progress = frame->encoder_calibration_progress;
        const float timeout_s = state->calibration_kind == 1u ? 360.0f : 180.0f;
        if (frame->encoder_calibration_failed || state->calibration_time_s > timeout_s) {
            state->calibration_error = frame->encoder_calibration_failed
                                           ? frame->encoder_calibration_progress >> 24 : 0xe7u;
            state->calibrating = false;
            drive_state_disable(state, out);
            fault_trip(state, FAULT_CALIBRATION, out);
            return;
        }
        if (frame->encoder_calibration_completed) {
            calibration_commit_alignment(state);
            if (state->aligned) {
                state->faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
                state->policy_faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
            }
            state->calibrating = false;
            state->encoder_calibration_progress = 1000u | (5u << 16);
            drive_state_disable(state, out);
            drive_state_update(state, out);
            return;
        }
    }
    if (config->encoder_calibration_observer &&
        ((frame->encoder_calibration_progress >> 16) & 0xffu) != 0x3fu &&
        !sensorless_calibration_step(state, elapsed_us)) {
        state->calibrating = false;
        state->encoder_calibration_ready = false;
        drive_state_disable(state, out);
        fault_trip(state, FAULT_CALIBRATION, out);
        return;
    }
    drive_state_update(state, out);
}
