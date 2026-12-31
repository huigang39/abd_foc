#include "angle_math.h"
#include "cogging_identification.h"
#include "detection_limits.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>
#include <string.h>

static uint32_t
cogging_sweep_cycles(bool sensorless_hfi, double poles, double ratio, float velocity_rad_s) {
    if (sensorless_hfi) {
        const uint32_t p = (uint32_t)poles;
        return p < 4u ? 4u : p;
    }
    uint32_t cycles = 2u;
    const float motor_vel = velocity_rad_s * (float)ratio;
    if (motor_vel > 6.0f) {
        const uint32_t extra = (uint32_t)ceilf(motor_vel / 3.0f);
        if (extra > cycles)
            cycles = extra > 8u ? 8u : extra;
    }
    return cycles;
}

static bool start_calibration_phases(DriveState *drive,
                                     const FrictionIdentificationConfig *active_friction,
                                     const FrictionIdentificationInput *friction_in,
                                     const FrictionHeatInput *heat,
                                     const CoggingIdentificationConfig *active_cog,
                                     uint8_t cog_domain,
                                     uint32_t cog_cycles,
                                     bool want_friction,
                                     bool want_cogging) {
    FrictionIdentificationState *state = &drive->friction_identification;
    FrictionThermal *thermal = &drive->thermal;
    CoggingIdentificationState *cog_state = &drive->cogging_identification;
    if (!want_friction && drive->command.friction_points != 0u) {
        state->error = CAL_REASON_FRICTION_THERMAL_CONFIG;
        return false;
    }
    if (want_friction) {
        friction_identification_begin(active_friction, state, friction_in);
        friction_thermal_begin(
            thermal, drive->command.friction_points, &drive->friction_table, state, heat);
        if (!state->active)
            return false;
    }
    if (want_cogging) {
        if (want_friction) {
            *state = (FrictionIdentificationState){0};
            *thermal = (FrictionThermal){0};
        }
        if (!cogging_identification_begin(
                active_cog, cog_state, cog_domain, cog_cycles, friction_in->now_us)) {
            state->error = (uint8_t)cog_state->error;
            return false;
        }
    }
    return true;
}

void friction_calibration_step(DriveState *drive, uint32_t elapsed_us) {
    FrictionIdentificationState *state = &drive->friction_identification;
    CoggingIdentificationState *cog_state = &drive->cogging_identification;
    const FrictionIdentificationConfig *config = &drive->config.friction_identification;
    const CoggingIdentificationConfig *cog_config = &drive->config.cogging_identification;
    const bool want_friction = drive->config.friction_configured;
    const bool want_cogging = drive->config.cogging_configured;
    DriveOutput *out = &drive->previous_output;
    const DriveFrame *frame = &drive->sample.frame;
    const DriveOutput *sample = &drive->sample.output;
    const bool sensorless_hfi = drive->config.angle_source == ANGLE_SENSORLESS &&
                                drive->config.sensorless.source != 0u &&
                                drive->config.sensorless.startup == 1u;
    const uint32_t policy_blocking =
        sensorless_hfi ? (drive->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET)
                       : drive->policy_faults;
    if (!drive->command.calibrate || drive->command.calibration_kind != 4u ||
        !drive->command.valid || drive->command.enable || drive->reset_pending || drive->faults ||
        policy_blocking) {
        if (state->active || cog_state->active || drive->friction_waiting_sensorless) {
            friction_identification_cancel(state);
            cogging_identification_cancel(cog_state);
            drive->friction_waiting_sensorless = false;
            drive->friction_sensorless_settle_us = 0u;
            drive->calibration_cogging_ff_a = 0.0f;
            drive->thermal.heater.id = drive->thermal.heater.iq = 0;
            drive->thermal.phase = FT_IDLE;
            drive->thermal.finished = 0;
            drive->calibration_id_a = drive->calibration_iq_a = 0;
            drive_state_disable(drive, out);
        }
        const bool any_completed =
            state->completed || (!want_friction && drive->cogging_captured_this_run);
        if (!any_completed && !drive->calibration_error && drive->calibration_kind == 4u) {
            drive->encoder_calibration_progress = 0;
            drive->calibration_kind = 0;
        }
        drive->calibrating = false;
        drive_state_update(drive, out);
        return;
    }

    float limit_a = drive->config.current.current_limit_a;
    if (isfinite(drive->config.board_rated_current_a) && drive->config.board_rated_current_a > 0.0f)
        limit_a = fminf(limit_a, drive->config.board_rated_current_a);
    if (isfinite(drive->config.actuator_rated_current_a) &&
        drive->config.actuator_rated_current_a > 0.0f)
        limit_a = fminf(limit_a, drive->config.actuator_rated_current_a);
    const float cog_limit_a = fminf(cog_config->current_a, drive->config.current.current_limit_a);
    const uint8_t cog_domain =
        sensorless_hfi ? COGGING_DOMAIN_ELECTRICAL : COGGING_DOMAIN_MECHANICAL;
    const double ratio =
        (isfinite(drive->config.ratio) && drive->config.ratio > 0.0f) ? drive->config.ratio : 1.0;
    const double poles = (isfinite(drive->config.pole_pairs) && drive->config.pole_pairs >= 1.0f)
                             ? drive->config.pole_pairs
                             : 1.0;
    const double elec_scale = poles * ratio;
    const float raw_sensorless_vel = drive->sample.sensorless.velocity_rad_s / (float)elec_scale;
    const float id_sample = (sensorless_hfi && drive->sample.filtered_current_valid)
                                ? drive->sample.id_filtered_a
                                : sample->id_a;
    const float iq_sample = (sensorless_hfi && drive->sample.filtered_current_valid)
                                ? drive->sample.iq_filtered_a
                                : sample->iq_a;
    const bool enabled_ok =
        drive->config.friction_identification_enabled && (want_friction || want_cogging);
    const bool base_feedback_ok =
        enabled_ok &&
        (sensorless_hfi
             ? (drive->sample.sensorless.valid && drive->sample.sensorless.stage >= 2u)
             : (drive->aligned && drive->config.angle_source == ANGLE_ENCODER &&
                sample->motor_position_valid && frame->motor_valid && drive->torque.angles_ready));
    FrictionIdentificationInput input = {
        .now_us = frame->now_us,
        .sequence = sensorless_hfi ? frame->now_us : frame->motor_sample_us,
        .position_sample_us = sensorless_hfi ? frame->now_us : frame->motor_sample_us,
        .position_rad = sensorless_hfi ? (drive->sample.sensorless.position_rad / elec_scale)
                                       : (drive->sample.motor_position_rad / ratio),
        .velocity_rad_s = sensorless_hfi
                              ? (state->active ? state->mean_velocity_rad_s : raw_sensorless_vel)
                              : (drive->torque.motor_velocity / (float)ratio),
        .id_a = id_sample,
        .iq_a = iq_sample - drive->calibration_cogging_ff_a,
        .limit_a = limit_a,
        .valid = base_feedback_ok};
    CoggingIdentificationInput cog_input = {
        .now_us = frame->now_us,
        .sequence = sensorless_hfi ? frame->now_us : frame->motor_sample_us,
        .position_rad = input.position_rad,
        .phase_rad = sensorless_hfi ? drive->sample.sensorless.angle_rad
                                    : (frame->motor_angle_rad * drive->encoder_direction),
        .iq_a = iq_sample,
        .velocity_rad_s =
            sensorless_hfi ? raw_sensorless_vel : (drive->torque.motor_velocity / (float)ratio),
        .limit_a = cog_limit_a,
        .domain = cog_domain,
        .valid = base_feedback_ok &&
                 (sensorless_hfi || !fault_encoder_flags(frame->motor_valid,
                                                         frame->motor_angle_rad,
                                                         frame->motor_encoder_faults))};
    FrictionThermal *thermal = &drive->thermal;
    const DriveConfig *cfg = &drive->config;
    const FrictionHeatInput heat = {.motor_c = frame->motor_temperature_c,
                                    .board_c = frame->inverter_temperature_c,
                                    .temperatures_valid = frame->motor_temperature_valid &&
                                                          frame->inverter_temperature_valid,
                                    .trip_motor_c = cfg->motor_temperature.trip_c,
                                    .trip_board_c = cfg->inverter_temperature.trip_c,
                                    .resistance = cfg->current.resistance_ohm,
                                    .imax = cfg->current.current_limit_a,
                                    .rated = limit_a,
                                    .velocity_limit = cfg->open_loop.velocity_limit_rad_s,
                                    .modulation = drive->sample.modulation_fraction,
                                    .heat_limit = cfg->friction_heat_limit_a,
                                    .heat_rate = cfg->friction_heat_rate,
                                    .gate = sample->gate_enabled};
    FrictionIdentificationConfig active = *config;
    active.current_a = limit_a;
    if (sensorless_hfi)
        active.model = FRICTION_MODEL_COULOMB_VISCOUS;
    CoggingIdentificationConfig active_cog = *cog_config;
    active_cog.current_a = cog_limit_a;
    const float max_vel_cap = (isfinite(cfg->open_loop.velocity_limit_rad_s) &&
                               cfg->open_loop.velocity_limit_rad_s > 0.01f)
                                  ? cfg->open_loop.velocity_limit_rad_s
                                  : 1.0f;
    if (!isfinite(active_cog.velocity_rad_s) || active_cog.velocity_rad_s < 0.01f)
        active_cog.velocity_rad_s = fminf(max_vel_cap, fmaxf(0.10f, 1.0f / (float)ratio));
    if (want_friction && isfinite(active.velocity_rad_s) && active.velocity_rad_s >= 0.01f &&
        active.velocity_rad_s < active_cog.velocity_rad_s)
        active_cog.velocity_rad_s = active.velocity_rad_s;
    if (!isfinite(active_cog.acceleration_rad_s2) || active_cog.acceleration_rad_s2 <= 0.0f)
        active_cog.acceleration_rad_s2 =
            fmaxf(0.3f, fminf(10.0f, active_cog.velocity_rad_s * 3.0f));
#ifdef VELOCITY_CONTROLLER_H
    if (isfinite(drive->config.velocity.kp) && drive->config.velocity.kp > 0.0f &&
        isfinite(drive->config.velocity.ki) && drive->config.velocity.ki >= 0.0f) {
        float kt = 1.0f;
        if (drive->config.torque_calibration.count > 0u) {
            const uint32_t last_idx = drive->config.torque_calibration.count - 1u;
            const float table_max_a = fabsf(drive->config.torque_calibration.current_a[last_idx]);
            float probe_a = fminf(1.0f, 0.5f * limit_a);
            if (table_max_a > 0.0f)
                probe_a = fminf(probe_a, table_max_a);
            float effort = 0.0f;
            if (probe_a > 1e-4f &&
                actuator_current_to_effort(&drive->config.torque_calibration, probe_a, &effort) &&
                isfinite(effort) && effort > 1e-5f * probe_a) {
                kt = effort / probe_a;
            } else {
                kt = 1.0f;
            }
        }
        const float v_kp = fminf(200.0f, fmaxf(0.05f, drive->config.velocity.kp / kt));
        const float v_ki = fminf(200.0f, fmaxf(0.0f, drive->config.velocity.ki / kt));
        active.velocity_kp = v_kp;
        active.velocity_ki = v_ki;
        active_cog.velocity_kp = v_kp;
        active_cog.velocity_ki = v_ki;
    }
#endif
    const uint32_t cog_cycles =
        cogging_sweep_cycles(sensorless_hfi, poles, ratio, active_cog.velocity_rad_s);

    if (!drive->was_calibrate) {
        drive->calibration_kind = 4u;
        drive->calibration_error = 0;
        drive->encoder_calibration_ready = false;
        drive->calibrating = true;
        drive->was_calibrate = true;
        drive->calibration_time_s = 0;
        drive->calibration_time_comp_s = 0.0f;
        drive->calibration_iq_a = 0;
        drive->calibration_id_a = 0;
        drive->calibration_cogging_ff_a = 0.0f;
        drive->cogging_captured_this_run = false;
        ++drive->mode_sequence;
        *cog_state = (CoggingIdentificationState){0};
        *state = (FrictionIdentificationState){0};
        *thermal = (FrictionThermal){0};
        drive->friction_waiting_sensorless = false;
        drive->friction_sensorless_settle_us = 0u;
        drive->friction_sensorless_anchor_rad = input.position_rad;
        if (sensorless_hfi) {
            if (!enabled_ok || (want_friction && !friction_identification_validate(&active)) ||
                (want_cogging && !cogging_identification_validate(&active_cog)) ||
                (!want_friction && drive->command.friction_points != 0u)) {
                state->error = (!want_friction && drive->command.friction_points != 0u)
                                   ? CAL_REASON_FRICTION_THERMAL_CONFIG
                                   : CAL_REASON_FRICTION_PRECONDITION;
            } else {
                state->started_us = frame->now_us;
                drive->friction_waiting_sensorless = true;
            }
        } else if (!enabled_ok ||
                   (!drive->aligned || drive->config.angle_source != ANGLE_ENCODER)) {
            state->error = CAL_REASON_FRICTION_PRECONDITION;
        } else {
            (void)start_calibration_phases(drive,
                                           &active,
                                           &input,
                                           &heat,
                                           &active_cog,
                                           cog_domain,
                                           cog_cycles,
                                           want_friction,
                                           want_cogging);
        }
    }

    const uint32_t ready_limit_us =
        sensorless_hfi && FRICTION_READY_US < 3500000u ? 3500000u : FRICTION_READY_US;
    const float prepare =
        drive->config.offset_on_enable
            ? (float)drive->config.offset_samples * drive->config.sample_period_us * 1e-6f + .1f
            : .1f;

    if (drive->friction_waiting_sensorless) {
        drive_kahan_add(
            &drive->calibration_time_s, &drive->calibration_time_comp_s, (float)elapsed_us * 1e-6f);
        bool settled_hfi = false;
        if (sample->offset_ready && drive->calibration_time_s >= prepare && base_feedback_ok) {
            if (drive->friction_sensorless_settle_us == 0u)
                drive->friction_sensorless_anchor_rad = input.position_rad;
            const bool velocity_idle =
                sensorless_hfi
                    ? (fabs(input.position_rad - drive->friction_sensorless_anchor_rad) <= 0.08)
                    : (fabsf(input.velocity_rad_s) <= FRICTION_IDLE_VELOCITY);
            if (!velocity_idle || hypotf(id_sample, iq_sample) > FRICTION_IDLE_CURRENT) {
                drive->friction_sensorless_settle_us = 0u;
                drive->friction_sensorless_anchor_rad = input.position_rad;
            } else {
                drive->friction_sensorless_settle_us += elapsed_us;
                settled_hfi = drive->friction_sensorless_settle_us >= 150000u;
            }
        } else {
            drive->friction_sensorless_settle_us = 0u;
            drive->friction_sensorless_anchor_rad = input.position_rad;
        }
        if (drive->sample.friction_overcurrent) {
            drive->friction_waiting_sensorless = false;
            state->error = CAL_REASON_FRICTION_LIMIT;
        } else if (settled_hfi) {
            drive->friction_waiting_sensorless = false;
            FrictionIdentificationInput begin_in = input;
            if (sensorless_hfi)
                begin_in.velocity_rad_s = 0.0f;
            begin_in.iq_a = iq_sample;
            const bool run_cog = want_cogging && !drive->cogging_captured_this_run;
            (void)start_calibration_phases(drive,
                                           &active,
                                           &begin_in,
                                           &heat,
                                           &active_cog,
                                           cog_domain,
                                           cog_cycles,
                                           want_friction,
                                           run_cog);
        } else if (frame->now_us - state->started_us > ready_limit_us) {
            drive->friction_waiting_sensorless = false;
            state->error = CAL_REASON_FRICTION_PRECONDITION;
        }
    } else if (cog_state->active) {
        drive_kahan_add(
            &drive->calibration_time_s, &drive->calibration_time_comp_s, (float)elapsed_us * 1e-6f);
        if (drive->sample.friction_overcurrent) {
            cogging_identification_cancel(cog_state);
            state->error = CAL_REASON_FRICTION_LIMIT;
            drive->calibration_iq_a = 0.0f;
        } else if (!sample->offset_ready || drive->calibration_time_s < prepare) {
            cog_state->previous_us = frame->now_us;
            cog_state->mean_started_us = frame->now_us;
            if (frame->now_us - cog_state->started_us > ready_limit_us) {
                cogging_identification_cancel(cog_state);
                state->error = CAL_REASON_FRICTION_PRECONDITION;
            }
        } else if (cogging_identification_step(&active_cog, cog_state, &cog_input)) {
            const float gain = drive->config.torque.cogging.gain;
            drive->config.torque.cogging = cog_state->result;
            drive->config.torque.cogging.gain = gain;
            drive->cogging_captured_this_run = true;
            if (want_friction) {
                state->started_us = frame->now_us;
                drive->friction_waiting_sensorless = true;
                drive->friction_sensorless_settle_us = 0u;
                drive->friction_sensorless_anchor_rad = input.position_rad;
            }
        } else if (!cog_state->active && cog_state->error) {
            state->error = (uint8_t)cog_state->error;
        }
    } else if (state->active) {
        drive_kahan_add(
            &drive->calibration_time_s, &drive->calibration_time_comp_s, (float)elapsed_us * 1e-6f);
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
        } else if (thermal->requested
                       ? friction_thermal_step(thermal, &active, state, &input, &heat)
                       : friction_identification_step(&active, state, &input)) {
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

    drive->calibrating = state->active || cog_state->active || drive->friction_waiting_sensorless;
    drive->calibration_error = state->error;
    if (drive->friction_waiting_sensorless) {
        drive->calibration_id_a = 0.0f;
        drive->calibration_iq_a = 0.0f;
        drive->calibration_cogging_ff_a = 0.0f;
    } else if (cog_state->active) {
        drive->calibration_id_a = 0.0f;
        drive->calibration_iq_a = cog_state->effort_a;
        drive->calibration_cogging_ff_a = 0.0f;
    } else if (state->active) {
        const bool heating = thermal->requested && thermal->phase != FT_MEASURE;
        float cog_ff_a = 0.0f;
        if (!heating && (state->phase == FRICTION_VELOCITY || state->phase == FRICTION_STOP) &&
            drive->config.torque.cogging.valid &&
            drive->config.torque.cogging.domain == cog_domain) {
            const float saved_gain = drive->config.torque.cogging.gain;
            const float saved_limit = drive->config.torque.cogging.limit_a;
            drive->config.torque.cogging.gain = 1.0f;
            drive->config.torque.cogging.limit_a = limit_a;
            (void)cogging_step(
                &drive->config.torque.cogging, cog_input.phase_rad, cog_domain, &cog_ff_a);
            drive->config.torque.cogging.gain = saved_gain;
            drive->config.torque.cogging.limit_a = saved_limit;
        }
        const float id = heating ? thermal->heater.id : 0.0f;
        const float iq = heating ? thermal->heater.iq
                                 : fmaxf(-limit_a, fminf(limit_a, state->effort_a + cog_ff_a));
        const float cap = heating ? thermal->heater.vector_limit : limit_a;
        if (!isfinite(id) || !isfinite(iq) || !isfinite(cap) || cap <= 0 ||
            angle_vector_norm(id, iq) > cap + .001f) {
            friction_identification_cancel(state);
            drive->calibration_error = state->error = CAL_REASON_FRICTION_FEEDBACK;
            drive->calibrating = false;
            drive->calibration_cogging_ff_a = 0.0f;
        } else {
            drive->calibration_id_a = id;
            drive->calibration_iq_a = iq;
            drive->calibration_cogging_ff_a = heating ? 0.0f : (iq - state->effort_a);
        }
    } else {
        drive->calibration_cogging_ff_a = 0.0f;
    }

    if (drive->friction_waiting_sensorless && drive->cogging_captured_this_run) {
        drive->encoder_calibration_progress = (90u << 16) | 950u;
    } else if (cog_state->active ||
               (!want_friction && (cog_state->completed || cog_state->error))) {
        drive->encoder_calibration_progress = cogging_identification_progress(cog_state);
    } else {
        drive->encoder_calibration_progress = friction_thermal_progress(thermal, state);
    }
    if (!drive->calibrating) {
        drive->calibration_id_a = drive->calibration_iq_a = 0;
        drive->calibration_cogging_ff_a = 0.0f;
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
