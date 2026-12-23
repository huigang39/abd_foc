#include "detection_limits.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>

void friction_calibration_step(DriveState *drive, uint32_t elapsed_us) {
    FrictionIdentificationState *state = &drive->friction_identification;
    FrictionIdentificationConfig *config = &drive->config.friction_identification;
    DriveOutput *out = &drive->previous_output;
    const DriveFrame *frame = &drive->sample.frame;
    const DriveOutput *sample = &drive->sample.output;
    if (!drive->command.calibrate || drive->command.calibration_kind != 4u ||
        !drive->command.valid || drive->command.enable || drive->reset_pending || drive->faults ||
        drive->policy_faults) {
        if (state->active) {
            friction_identification_cancel(state);
            drive->thermal.heater.id = drive->thermal.heater.iq = 0;
            drive->thermal.phase = FT_IDLE;
            drive->thermal.finished = 0;
            drive->calibration_id_a = drive->calibration_iq_a = 0;
            drive_state_disable(drive, out);
        }
        drive->calibrating = false;
        drive_state_update(drive, out);
        return;
    }
    const float limit_a = fminf(config->current_a, drive->config.current.current_limit_a);
    FrictionIdentificationInput input = {
        .now_us = frame->now_us,
        .sequence = frame->motor_sample_us,
        .position_sample_us = frame->motor_sample_us,
        .position_rad = drive->sample.motor_position_rad / drive->config.ratio,
        .velocity_rad_s = drive->torque.motor_velocity / drive->config.ratio,
        .id_a = sample->id_a,
        .iq_a = sample->iq_a,
        .limit_a = limit_a,
        .valid = drive->config.friction_identification_enabled && drive->aligned &&
                 drive->config.angle_source == ANGLE_ENCODER && sample->motor_position_valid &&
                 frame->motor_valid && drive->torque.angles_ready};
    FrictionThermal *thermal = &drive->thermal;
    const DriveConfig *cfg = &drive->config;
    const FrictionHeatInput heat = {
        .motor_c = frame->motor_temperature_c,
        .board_c = frame->inverter_temperature_c,
        .temperatures_valid = frame->motor_temperature_valid && frame->inverter_temperature_valid,
        .trip_motor_c = cfg->motor_temperature.trip_c,
        .trip_board_c = cfg->inverter_temperature.trip_c,
        .resistance = cfg->current.resistance_ohm,
        .imax = cfg->current.current_limit_a,
        .rated = fminf(cfg->board_rated_current_a, cfg->actuator_rated_current_a),
        .velocity_limit = cfg->open_loop.velocity_limit_rad_s,
        .modulation = drive->sample.modulation_fraction,
        .heat_limit = cfg->friction_heat_limit_a,
        .heat_rate = cfg->friction_heat_rate,
        .gate = sample->gate_enabled};
    if (!drive->was_calibrate) {
        drive->calibration_kind = 4u;
        drive->calibration_error = 0;
        drive->encoder_calibration_ready = false;
        drive->calibrating = true;
        drive->was_calibrate = true;
        drive->calibration_time_s = 0;
        drive->calibration_iq_a = 0;
        ++drive->mode_sequence;
        drive->calibration_id_a = 0;
        friction_identification_begin(config, state, &input);
        friction_thermal_begin(
            thermal, drive->command.friction_points, &drive->friction_table, state, &heat);
    }
    if (state->active) {
        drive->calibration_time_s += (float)elapsed_us * 1e-6f;
        const float prepare =
            drive->config.offset_on_enable
                ? (float)drive->config.offset_samples * drive->config.sample_period_us * 1e-6f + .1f
                : .1f;
        if (drive->sample.friction_overcurrent) {
            friction_identification_cancel(state);
            state->error = CAL_REASON_FRICTION_LIMIT;
            drive->calibration_iq_a = 0;
        } else if (!sample->offset_ready || drive->calibration_time_s < prepare) {
            thermal->previous_us = state->previous_us = frame->now_us;
            state->previous_sample_us = input.position_sample_us;
            state->previous_rad = state->rest_rad = input.position_rad;
            state->feedback_velocity_rad_s = state->mean_velocity_rad_s = input.velocity_rad_s;
            state->filtered_velocity_rad_s = input.velocity_rad_s;
            if (frame->now_us - state->started_us > FRICTION_READY_US) {
                friction_identification_cancel(state);
                state->error = CAL_REASON_FRICTION_PRECONDITION;
            }
        } else if (thermal->requested ? friction_thermal_step(thermal, config, state, &input, &heat)
                                      : friction_identification_step(config, state, &input)) {
            drive->friction_table = thermal->candidate;
            FrictionConfig *friction = &drive->config.torque.friction;
            friction->coulomb_a = state->result.coulomb_a;
            friction->viscous_a_s = state->result.viscous_a_s;
            friction->static_positive_a = state->result.static_positive_a;
            friction->static_negative_a = state->result.static_negative_a;
            friction->stribeck_rad_s = state->result.stribeck_rad_s;
            friction->sigma0_a_rad = state->result.sigma0_a_rad;
            friction->sigma1_a_s_rad = state->result.sigma1_a_s_rad;
            drive->torque.friction = (FrictionState){0};
            friction->transition_rad_s = fminf(.05f, config->velocity_rad_s / 10);
            friction->limit_a = fmaxf(
                .001f,
                fminf(limit_a,
                      1.25f * fmaxf(fmaxf(friction->static_positive_a, friction->static_negative_a),
                                    friction->coulomb_a +
                                        friction->viscous_a_s * config->velocity_rad_s)));
            for (unsigned i = 0; i < FT_POINTS; ++i) {
                if (!(drive->friction_table.mask & (1u << i)))
                    continue;
                const float *p = drive->friction_table.point[i];
                const float peak = fmaxf(fmaxf(p[FT_POSITIVE], p[FT_NEGATIVE]),
                                         p[FT_COULOMB] + p[FT_VISCOUS] * config->velocity_rad_s);
                friction->limit_a = fmaxf(friction->limit_a, fminf(limit_a, 1.25f * peak));
            }
            friction->slew_a_s = fmaxf(.01f, 10 * friction->limit_a);
        }
    }
    drive->calibrating = state->active;
    drive->calibration_error = state->error;
    if (state->active) {
        const bool heating = thermal->requested && thermal->phase != FT_MEASURE;
        const float id = heating ? thermal->heater.id : 0;
        const float iq = heating ? thermal->heater.iq : state->effort_a;
        const float cap = heating ? thermal->heater.vector_limit : limit_a;
        if (!isfinite(id) || !isfinite(iq) || !isfinite(cap) || cap <= 0 ||
            hypotf(id, iq) > cap + .001f) {
            friction_identification_cancel(state);
            drive->calibration_error = state->error = CAL_REASON_FRICTION_FEEDBACK;
            drive->calibrating = false;
        } else {
            drive->calibration_id_a = id;
            drive->calibration_iq_a = iq;
        }
    }
    drive->encoder_calibration_progress = friction_thermal_progress(thermal, state);
    if (!drive->calibrating) {
        drive->calibration_id_a = drive->calibration_iq_a = 0;
        if (state->error) {
            thermal->finished = 0;
            thermal->heater.id = thermal->heater.iq = 0;
            thermal->phase = FT_IDLE;
        }
        drive_state_disable(drive, out);
    }
    if (drive->calibration_error)
        fault_trip(drive, FAULT_CALIBRATION, out);
    drive_state_update(drive, out);
}
