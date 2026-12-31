#include "drive.h"
#include "fault.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

const DriveConfig project_config = {
    .ratio = 51,
    .pole_pairs = 12,
    .current.current_limit_a = 8,
    .torque_calibration = {.count = 1, .current_a = {1}, .torque_nm = {2}},
    .torque =
        {
            .sensor_enabled = true,
            .sensor_period_us = 250,
            .sensor_gain = 2,
            .zero_nm = 0.5f,
            .velocity_cutoff_hz = 60,
            .controller = {.enabled = true, .kv = 30, .limit_nm = 4},
        },
};

void fault_trip(DriveState *drive, uint32_t faults, DriveOutput *output) {
    assert(output == &drive->previous_output);
    drive->faults |= faults;
}

static DriveState fixture(void) {
    DriveState drive = {
        .config = project_config,
        .encoder_direction = 1,
        .output_encoder_direction = -1,
        .output_direction_ready = true,
    };
    DriveFrame *frame = &drive.sample.frame;
    frame->motor_valid = frame->output_valid = true;
    frame->raw_load_torque_nm = 1.25f;
    frame->load_torque_sample_us = UINT32_MAX - 300u;
    frame->load_torque_sequence = UINT32_MAX - 1u;
    return drive;
}

static void sample(DriveState *drive) {
    DriveFrame *frame = &drive->sample.frame;
    ++frame->load_torque_sequence;
    frame->load_torque_sample_us += 250;
    frame->motor_sample_us = frame->load_torque_sample_us;
    frame->load_torque_valid = true;
    torque_control_sample(drive, 0.00025f);
}

static void wrapped_angles_and_duplicate_sample(void) {
    DriveState drive = fixture();
    DriveFrame *frame = &drive.sample.frame;
    frame->motor_angle_rad = 6.28f;
    frame->output_angle_rad = 0;
    sample(&drive);
    assert(!drive.torque.valid && (drive.torque.feedback_error & TORQUE_FEEDBACK_OUTPUT));
    frame->motor_angle_rad = 0;
    frame->output_angle_rad = 6.28f;
    sample(&drive);
    assert(drive.torque.valid && drive.torque.sample_dt == 0.00025f);
    assert(drive.torque.kv_motor_velocity > 1 && drive.torque.kv_motor_velocity < 1.2f);
    assert(drive.torque.kv_output_velocity == drive.torque.kv_motor_velocity);
    assert(drive.torque.motor_velocity > 1.6f && drive.torque.motor_velocity < 1.8f);
    assert(drive.torque.output_velocity == drive.torque.motor_velocity);
    assert(frame->load_torque_nm == 2);
    frame->raw_load_torque_nm = 4;
    torque_control_sample(&drive, 0.00025f);
    assert(drive.torque.valid && frame->load_torque_nm == 2);
    frame->raw_load_torque_nm = NAN;
    sample(&drive);
    assert(!frame->load_torque_valid && drive.torque.feedback_error == TORQUE_FEEDBACK_NUMBER);
    assert(!drive.torque.controller.ready && !drive.torque.sample_ready);
    frame->raw_load_torque_nm = -0.75f;
    sample(&drive);
    assert(drive.torque.valid && drive.torque.controller.measured_nm == -2);
}

static void sensorless_transition_and_limits(void) {
    DriveState drive = fixture();
    drive.command.sensorless = true;
    drive.sample.sensorless.valid = true;
    drive.sample.sensorless.velocity_rad_s = 12;
    drive.sample.frame.motor_angle_rad = NAN;
    drive.sample.frame.output_angle_rad = NAN;
    sample(&drive);
    sample(&drive);
    assert(drive.torque.valid && drive.torque.motor_velocity == 1);
    drive.command.sensorless = false;
    drive.sample.frame.motor_angle_rad = 0;
    drive.sample.frame.output_angle_rad = 0;
    sample(&drive);
    assert(!drive.torque.valid && (drive.torque.feedback_error & TORQUE_FEEDBACK_MOTOR));
    sample(&drive);
    assert(drive.torque.valid && drive.torque.motor_velocity == 0 &&
           drive.torque.output_velocity == 0);
    float current;
    assert(torque_control_effort(&drive, 20, 0.00025f, &current));
    assert(current == 2 && drive.torque.controller.limited);
}

static void reporting_filter_is_independent(void) {
    DriveState drive = fixture();
    drive.config.torque.filter.cutoff_hz = 10.0f;
    drive.config.torque.filter.tracking_q = 5.0f;
    drive.config.torque.filter.motor_orders[0] = 2.0f;
    drive.sample.frame.raw_load_torque_nm = 2.0f;
    sample(&drive);
    drive.sample.frame.raw_load_torque_nm = 4.0f;
    sample(&drive);
    assert(drive.torque.valid);
    assert(drive.torque.controller.measured_nm > drive.sample.frame.load_torque_nm);
    drive.config.torque.filter.cutoff_hz = 0.0f;
    drive.config.torque.filter.motor_orders[0] = 0.0f;
    torque_filter_reset(&drive.torque.report_filter);
    torque_controller_reset(&drive.torque.controller);
    drive.sample.frame.raw_load_torque_nm = 2.0f;
    sample(&drive);
    assert(drive.torque.controller.measured_nm == drive.sample.frame.load_torque_nm);
}

static void closed_loop_notches_second_harmonic_in_feedback_and_relative_velocity(void) {
    DriveState drive = fixture();
    drive.config.ratio = 51.0f;
    drive.config.torque.sensor_gain = 1.0f;
    drive.config.torque.zero_nm = 0.0f;
    drive.config.torque.controller.enabled = true;
    drive.config.torque.controller.kt = 1.0f;
    drive.config.torque.controller.kv = 30.0f;
    drive.config.torque.controller.measurement_cutoff_hz = 200.0f;
    drive.config.torque.controller.slew_nm_s = 0.0f;
    drive.config.torque.filter.cutoff_hz = 20.0f;
    drive.config.torque.filter.tracking_q = 5.0f;
    drive.config.torque.filter.motor_orders[0] = 2.0f;
    drive.config.torque.filter.motor_orders[1] = 4.0f;
    drive.config.torque.dob.gain = 0.0f;
    drive.config.torque.friction.gain = 0.0f;
    drive.config.torque.cogging.gain = 0.0f;
    drive.output_direction_ready = true;
    drive.output_encoder_direction = 1.0f;
    drive.sample.frame.output_valid = true;
    drive.torque.observer_motor_valid = true;
    drive.torque.observer_output_valid = true;

    const float motor_vel = 72.0f;
    const float dt = 0.001f;
    float max_measured_ripple = 0.0f;
    float max_current_ripple = 0.0f;
    for (unsigned step = 0; step < 600u; ++step) {
        const float theta = motor_vel * (float)step * dt;
        const float s2 = sinf(2.0f * theta);
        const float c2 = cosf(2.0f * theta);
        drive.torque.observer_motor_velocity = motor_vel;
        drive.torque.observer_output_velocity = motor_vel / 51.0f;
        drive.sample.frame.motor_angle_rad = theta;
        drive.sample.frame.output_angle_rad = theta / 51.0f - 0.0005f * c2;
        drive.sample.frame.raw_load_torque_nm = 0.2f * s2;
        drive.sample.frame.load_torque_sample_us += 1000u;
        drive.sample.frame.motor_sample_us = drive.sample.frame.load_torque_sample_us;
        drive.sample.frame.load_torque_valid = true;
        ++drive.sample.frame.load_torque_sequence;
        torque_control_sample(&drive, dt);
        if (step == 0u)
            continue;
        float iq = 0.0f;
        assert(torque_control_effort(&drive, 0.0f, dt, &iq));
        if (step >= 350u) {
            max_measured_ripple =
                fmaxf(max_measured_ripple, fabsf(drive.torque.controller.measured_nm));
            max_current_ripple = fmaxf(max_current_ripple, fabsf(iq));
        }
    }
    assert(max_measured_ripple < 0.02f);
    assert(max_current_ripple < 0.05f);
}

static void residual_reporting(void) {
    DriveState drive = fixture();
    TorqueControlConfig *c = &drive.config.torque;
    TorqueControlState *t = &drive.torque;
    DriveFrame *f = &drive.sample.frame;
    c->sensor_gain = -2;
    c->zero_nm = -.5f;
    c->zero_output_encoder = true;
    c->zero.output_step_rad = .00001f;
    c->residual.model.positive_nm = .3f;
    c->residual.mode = RESIDUAL_MEMORY;
    f->raw_load_torque_nm = .1f;
    f->output_angle_rad = .00025f;
    sample(&drive);
    sample(&drive);
    assert(t->residual.active_mode == RESIDUAL_OFF);
    assert(fabsf(t->reported_nm - .3f) < 1e-6f);
    f->output_angle_rad = 6.283185307f - .00025f;
    sample(&drive);
    assert(t->residual.active_mode == RESIDUAL_MEMORY);
    assert(fabsf(f->load_torque_nm) < 1e-6f);
    f->raw_load_torque_nm = .2f;
    for (unsigned i = 0; i < 1000; ++i) {
        torque_control_reset_output(t);
        sample(&drive);
        assert(fabsf(f->load_torque_nm + .2f) < 1e-6f);
    }
    assert(fabsf(t->uncompensated_nm - .1f) < 1e-6f);
    assert(fabsf(t->controller.measured_nm - .1f) < 1e-6f);
    assert(fabsf(t->corrected_nm - .1f) < 1e-6f);
    c->residual.mode = RESIDUAL_MAXWELL;
    drive.command.enable = true;
    sample(&drive);
    assert(t->residual.active_mode == RESIDUAL_MEMORY);
    assert(fabsf(f->load_torque_nm + .2f) < 1e-6f);
    c->residual.mode = RESIDUAL_OFF;
    sample(&drive);
    assert(f->load_torque_nm == t->uncompensated_nm);
    c->residual.mode = RESIDUAL_MEMORY;
    f->output_angle_rad = .00025f;
    f->raw_load_torque_nm = .4f;
    sample(&drive);
    assert(fabsf(f->load_torque_nm) < 1e-6f);
    f->output_valid = false;
    c->controller.kv = 0;
    sample(&drive);
    assert(!t->residual.tracking && f->load_torque_valid);
    assert(fabsf(f->load_torque_nm + .3f) < 1e-6f);
    f->output_valid = true;
    sample(&drive);
    sample(&drive);
    assert(t->residual.active_mode == RESIDUAL_OFF);
}

static void maxwell_reversals(void) {
    TorqueResidualConfig c = {.mode = RESIDUAL_MAXWELL, .model = {.3f, 300}};
    TorqueResidualState s = {0};
    const float step = 1e-5f;
    assert(torque_residual_validate(&c, step, 1.2f));
    assert(!torque_residual_validate(&c, 0, 1.2f));
    TorqueResidualConfig excessive = c;
    excessive.model.positive_nm = -.7f;
    assert(torque_residual_validate(&excessive, step, 1.6f));
    assert(!torque_residual_validate(&excessive, step, 1.2f));
    assert(torque_residual_report(&c, &s, step, 0, .3f) == .3f);
    assert(torque_residual_report(&c, &s, step, .0004f, .3f) == .3f);
    assert(fabsf(torque_residual_report(&c, &s, step, .003f, .3f)) < 1e-6f);
    assert(s.active_mode == RESIDUAL_MAXWELL);
    assert(fabsf(torque_residual_report(&c, &s, step, .0025f, .35f) - .2f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, .00251f, .35f) - .2f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, .002f, .2f) - .2f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, 0, -.1f) - .2f) < 1e-6f);
    c.noise_nm = .01f;
    assert(torque_residual_report(&c, &s, step, 0, -.296f) == 0);
    assert(fabsf(torque_residual_report(&c, &s, step, 0, -.285f) - .0075f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, 0, -.1f) - .2f) < 1e-6f);
    c.model.stiffness_nm_rad = 100;
    s = (TorqueResidualState){.direction = -1};
    assert(torque_residual_report(&c, &s, step, 0, -.3f) == 0);
    assert(fabsf(torque_residual_report(&c, &s, step, .001f, 0) - .2f) < 1e-6f);
    assert(torque_residual_report(&c, &s, step, NAN, .2f) == .2f && !s.tracking);
    c.model.stiffness_nm_rad = 0;
    s = (TorqueResidualState){.direction = -1};
    assert(torque_residual_report(&c, &s, step, 0, -.3f) == 0);
    assert(s.active_mode == RESIDUAL_MEMORY);
    c.model.stiffness_nm_rad = NAN;
    assert(!torque_residual_validate(&c, step, 1.2f));
}

static void calibrated_report_does_not_change_current(float sensor_gain, bool use_harmonic) {
    DriveState drive = fixture();
    TorqueControlConfig *c = &drive.config.torque;
    c->controller.kt = 1;
    c->controller.kv = 0;
    c->sensor_gain = sensor_gain;
    c->zero_nm = -.625f;
    c->harmonic_reducer_torque_harmonic = (HarmonicReducerTorqueHarmonicConfig){
        .gain = use_harmonic ? .5f : 0, .limit_nm = 1, .cosine_nm = {0, .25f}};
    const float correction = use_harmonic ? .125f : 0;
    c->zero_enabled = c->zero_output_encoder = true;
    c->zero = (TorqueZeroConfig){
        .samples = 2,
        .timeout_us = 10000000,
        .settle_us = 250,
        .sample_us = 250,
        .pairs = 2,
        .max_velocity_rad_s = .01f,
        .max_std_nm = .02f,
        .max_drift_nm = .1f,
        .travel_rad = .02f,
        .velocity_rad_s = .1f,
        .acceleration_rad_s2 = 1,
        .position_tolerance_rad = .001f,
        .sample_current_a = .1f,
        .velocity_kp = 1,
        .pair_gap_nm = 1.2f,
        .repeat_nm = .1f,
        .direction_repeat_nm = .1f,
        .output_step_rad = .00001f,
    };
    c->residual.mode = RESIDUAL_MAXWELL;
    assert(torque_control_validate(c));
    drive.config.calibration_current_a = 1;
    drive.config.angle_source = ANGLE_ENCODER;
    drive.aligned = drive.command.valid = true;
    drive.sample.output.offset_ready = drive.sample.output.output_position_valid = true;
    sample(&drive);
    sample(&drive);
    drive.torque.zero_requested = true;
    sample(&drive);
    for (unsigned leg = 0; leg < 4; ++leg) {
        const float sign = (leg % 2) ? -1.f : 1.f;
        const float residual = sign * .3f;
        TorqueZeroState *zero = &drive.torque.zero;
        for (unsigned tick = 0;
             zero->stage == TORQUE_ZERO_PREPARE || zero->stage == TORQUE_ZERO_APPROACH;
             ++tick) {
            assert(tick < 8000 && zero->active);
            if (zero->planned)
                drive.sample.output_position_rad = zero->planned_rad;
            const float distance = .02f + sign * (float)drive.sample.output_position_rad;
            const float fraction =
                zero->stage == TORQUE_ZERO_APPROACH ? fminf(1, fmaxf(0, distance / .002f)) : 0;
            drive.sample.frame.raw_load_torque_nm =
                .25f + (correction + residual * (2 * fraction - 1)) / sensor_gain;
            drive.sample.frame.now_us += 250;
            sample(&drive);
        }
        assert(zero->stage == TORQUE_ZERO_SETTLE);
        for (unsigned i = 0; i < 2; ++i) {
            drive.sample.frame.now_us += 250;
            sample(&drive);
            assert(fabsf(drive.torque.harmonic_nm - correction) < 1e-6f);
            if (!i)
                assert(fabs(zero->mean - (.25f * sensor_gain + residual)) < 1e-6);
        }
    }
    assert(drive.torque.zero.completed);
    assert(fabsf(c->zero_nm - .25f * sensor_gain) < 1e-6f);
    assert(fabsf(c->residual.model.positive_nm - .3f) < 1e-6f);
    assert(fabsf(c->residual.model.stiffness_nm_rad - 300.f) < .1f);
    assert(fabsf(drive.torque.corrected_nm + .3f) < 1e-6f);
    assert(drive.torque.residual.active_mode == RESIDUAL_MAXWELL);
    assert(fabsf(drive.torque.reported_nm) < 1e-6f);
    if (use_harmonic) {
        DriveState rotated = drive;
        rotated.sample.frame.motor_angle_rad = 1.570796327f;
        rotated.sample.frame.raw_load_torque_nm = .25f - correction / sensor_gain;
        sample(&rotated);
        assert(rotated.torque.valid && fabsf(rotated.torque.harmonic_nm + correction) < 1e-6f);
        assert(fabsf(rotated.torque.corrected_nm) < 1e-6f);
    }
    drive.command.enable = true;
    drive.sample.frame.raw_load_torque_nm = .25f + (correction - .1f) / sensor_gain;
    DriveState bypass = drive;
    bypass.config.torque.residual.mode = RESIDUAL_OFF;
    sample(&drive);
    sample(&bypass);
    assert(fabsf(drive.sample.frame.load_torque_nm - .2f) < 1e-6f);
    assert(fabsf(bypass.sample.frame.load_torque_nm + .1f) < 1e-6f);
    float compensated_iq, bypass_iq;
    assert(torque_control_effort(&drive, 0, .00025f, &compensated_iq));
    assert(torque_control_effort(&bypass, 0, .00025f, &bypass_iq));
    const float k = 6.283185307f * 200 * .00025f;
    const float expected_iq = (.3f - .2f * k / (1 + k)) / 2;
    assert(compensated_iq == bypass_iq);
    assert(fabsf(bypass_iq - expected_iq) < 1e-6f);
}

static void independent_friction_feedforward(void) {
    DriveState drive = fixture();
    drive.config.torque.controller.enabled = false;
    drive.config.torque.friction = (FrictionConfig){.gain = 1,
                                                    .limit_a = 1,
                                                    .slew_a_s = 10,
                                                    .transition_rad_s = .05f,
                                                    .coulomb_a = .5f,
                                                    .sigma0_a_rad = 500,
                                                    .sigma1_a_s_rad = .1f};
    drive.torque.motion_reference_valid = true;
    drive.torque.reference_velocity_rad_s = .01f;
    float iq;
    for (unsigned i = 0; i < 1200; ++i)
        assert(torque_control_effort(&drive, 0, .001f, &iq));
    assert(fabsf(iq - .5f) < .0001f);
    drive.config.torque.controller.enabled = true;
    drive.torque.valid = drive.torque.controller.ready = true;
    assert(torque_control_effort(&drive, 0, .001f, &iq));
    assert(fabsf(iq - .5f) < .0001f);
    torque_control_reset_output(&drive.torque);
    assert(!drive.torque.friction.output_a && !drive.torque.friction.bristle_a);
}

static void invalid_zero_request(void) {
    DriveState drive = fixture();
    drive.torque.zero_requested = true;
    sample(&drive);
    assert(drive.faults == FAULT_TORQUE_ZERO && !drive.torque.zero.active);
    assert(drive.torque.zero_current_a == 0 && drive.torque.zero.failed);
    assert((drive.torque.zero_invalid_flags & 3u) == 3u);
    drive.command.enable = true;
    sample(&drive);
    assert(!drive.torque.zero.failed && drive.faults == FAULT_TORQUE_ZERO);
}

static void open_loop_soft_limit_and_damping_clamp(void) {
    DriveState drive = fixture();
    drive.config.torque.controller.enabled = false;
    drive.config.torque.controller.limit_nm = 3.0f;
    float iq = 0;
    assert(torque_control_effort(&drive, 10.0f, 0.001f, &iq));
    assert(fabsf(iq - 1.5f) < 1e-6f && drive.torque.controller.limited);
    assert(torque_control_effort(&drive, -10.0f, 0.001f, &iq));
    assert(fabsf(iq + 1.5f) < 1e-6f && drive.torque.controller.limited);
    assert(torque_control_effort(&drive, 2.0f, 0.001f, &iq));
    assert(fabsf(iq - 1.0f) < 1e-6f && !drive.torque.controller.limited);
    drive.config.torque.controller.limit_nm = 50.0f;
    assert(torque_control_effort(&drive, 25.0f, 0.001f, &iq));
    assert(fabsf(iq - 8.0f) < 1e-6f && drive.torque.controller.limited);
    drive.config.torque.controller.limit_nm = 0.0f;
    assert(torque_control_effort(&drive, 12.0f, 0.001f, &iq));
    assert(fabsf(iq - 6.0f) < 1e-6f && !drive.torque.controller.limited);
    drive.config.torque.controller.limit_nm = -1.0f;
    assert(!torque_control_effort(&drive, 1.0f, 0.001f, &iq));
}

static void bumpless_closed_loop_toggle(void) {
    DriveState drive = fixture();
    drive.config.torque.controller.enabled = true;
    drive.config.torque.controller.kt = 1.0f;
    drive.config.torque.controller.kv = 0.0f;
    drive.config.torque.controller.limit_nm = 10.0f;
    sample(&drive);
    sample(&drive);
    assert(drive.torque.valid && drive.torque.controller.ready);
    assert(fabsf(drive.torque.controller.measured_nm - 2.0f) < 1e-6f);
    drive.torque.compensation_nm = 1.0f;

    float iq = 0;
    assert(torque_control_effort(&drive, 4.0f, 0.001f, &iq));
    assert(fabsf(iq - 3.5f) < 1e-5f);
    assert(drive.torque.last_effort_valid && fabsf(drive.torque.last_effort_nm - 7.0f) < 1e-5f);

    drive.config.torque.controller.enabled = false;
    torque_control_transition_loop(&drive.torque, &drive.config.torque);
    assert(drive.torque.controller.ready &&
           fabsf(drive.torque.controller.measured_nm - 2.0f) < 1e-6f);
    assert(drive.torque.transition_pending);
    float prev_iq = iq;
    for (unsigned i = 0; i < 60; ++i) {
        assert(torque_control_effort(&drive, 4.0f, 0.001f, &iq));
        assert(fabsf(iq - prev_iq) <= 0.031f);
        assert(iq <= prev_iq + 1e-6f);
        prev_iq = iq;
    }
    assert(fabsf(iq - 2.0f) < 1e-5f && drive.torque.transition_remaining_s == 0.0f);

    drive.config.torque.controller.enabled = true;
    drive.config.torque.controller.slew_nm_s = 10.0f;
    drive.config.torque.controller.reference_cutoff_hz = 20.0f;
    torque_control_transition_loop(&drive.torque, &drive.config.torque);
    assert(fabsf(drive.torque.controller.reference_nm - 4.0f) < 1e-5f);
    assert(fabsf(drive.torque.controller.filtered_reference_nm - 4.0f) < 1e-5f);
    assert(drive.torque.controller.ready && drive.torque.transition_pending);
    prev_iq = iq;
    for (unsigned i = 0; i < 60; ++i) {
        assert(torque_control_effort(&drive, 4.0f, 0.001f, &iq));
        assert(fabsf(iq - prev_iq) <= 0.021f);
        assert(iq >= prev_iq - 1e-6f);
        prev_iq = iq;
    }
    assert(fabsf(iq - 3.0f) < 1e-5f);

    drive.config.torque.controller.enabled = false;
    torque_control_transition_loop(&drive.torque, &drive.config.torque);
    for (unsigned i = 0; i < 10; ++i)
        assert(torque_control_effort(&drive, 4.0f, 0.001f, &iq));
    const float mid_iq = iq;
    drive.config.torque.controller.enabled = true;
    torque_control_transition_loop(&drive.torque, &drive.config.torque);
    assert(torque_control_effort(&drive, 4.0f, 0.001f, &iq));
    assert(fabsf(iq - mid_iq) <= 0.025f);

    torque_control_reset_output(&drive.torque);
    assert(!drive.torque.last_effort_valid && !drive.torque.transition_pending);
    assert(drive.torque.transition_remaining_s == 0.0f &&
           drive.torque.transition_offset_nm == 0.0f);
}

static void kv_cutoff_decoupled_from_general_motion_velocity(void) {
    DriveState a = fixture();
    DriveState b = fixture();
    a.config.torque.velocity_cutoff_hz = 10.0f;
    b.config.torque.velocity_cutoff_hz = 180.0f;
    a.sample.frame.motor_angle_rad = b.sample.frame.motor_angle_rad = 0.0f;
    a.sample.frame.output_angle_rad = b.sample.frame.output_angle_rad = 0.0f;
    sample(&a);
    sample(&b);
    a.sample.frame.motor_angle_rad = b.sample.frame.motor_angle_rad = 0.02f;
    sample(&a);
    sample(&b);
    assert(fabsf(a.torque.motor_velocity - b.torque.motor_velocity) < 1e-6f);
    assert(b.torque.kv_motor_velocity > a.torque.kv_motor_velocity * 5.0f);

    a.torque.observer_motor_valid = true;
    a.torque.observer_motor_velocity = 12.5f;
    a.sample.frame.motor_angle_rad = 0.04f;
    sample(&a);
    assert(fabsf(a.torque.motor_velocity - 12.5f) < 1e-6f);
    assert(a.torque.kv_motor_velocity < 5.0f);

    TorqueControlConfig open_loop_cfg = a.config.torque;
    open_loop_cfg.controller.configured = false;
    open_loop_cfg.controller.enabled = false;
    open_loop_cfg.velocity_cutoff_hz = 0.0f;
    assert(torque_control_validate(&open_loop_cfg));
}

int main(void) {
    assert(torque_control_validate(&project_config.torque));
    wrapped_angles_and_duplicate_sample();
    kv_cutoff_decoupled_from_general_motion_velocity();
    sensorless_transition_and_limits();
    reporting_filter_is_independent();
    closed_loop_notches_second_harmonic_in_feedback_and_relative_velocity();
    residual_reporting();
    maxwell_reversals();
    calibrated_report_does_not_change_current(-2, false);
    calibrated_report_does_not_change_current(-1.1939f, true);
    calibrated_report_does_not_change_current(.9559f, true);
    invalid_zero_request();
    independent_friction_feedforward();
    open_loop_soft_limit_and_damping_clamp();
    bumpless_closed_loop_toggle();
    puts("Torque control pipeline checks passed");
    return 0;
}
