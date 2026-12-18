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
    .torque = {
        .sensor_enabled = true,
        .sensor_period_us = 250,
        .sensor_gain = 2,
        .zero_nm = 0.25f,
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
    assert(drive.torque.motor_speed > 1 && drive.torque.motor_speed < 1.2f);
    assert(drive.torque.output_speed == drive.torque.motor_speed);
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
    drive.sample.sensorless.speed_rad_s = 12;
    drive.sample.frame.motor_angle_rad = NAN;
    drive.sample.frame.output_angle_rad = NAN;
    sample(&drive);
    sample(&drive);
    assert(drive.torque.valid && drive.torque.motor_speed == 1);
    drive.command.sensorless = false;
    drive.sample.frame.motor_angle_rad = 0;
    drive.sample.frame.output_angle_rad = 0;
    sample(&drive);
    assert(!drive.torque.valid && (drive.torque.feedback_error & TORQUE_FEEDBACK_MOTOR));
    sample(&drive);
    assert(drive.torque.valid && drive.torque.motor_speed == 0 && drive.torque.output_speed == 0);
    float current;
    assert(torque_control_effort(&drive, 20, 0.00025f, &current));
    assert(current == 2 && drive.torque.controller.limited);
    drive.config.torque.vibration_damping.gain = 1;
    drive.torque.damping_nm = NAN;
    assert(!torque_control_effort(&drive, 1, 0.00025f, &current));
}

static void reporting_filter_is_independent(void) {
    DriveState drive = fixture();
    drive.config.torque.harmonic.gain = 1;
    sample(&drive);
    sample(&drive);
    assert(drive.torque.valid && drive.torque.report_harmonics.ready);
    drive.torque.report_harmonics.weight[0] = 0.125f;
    sample(&drive);
    assert(drive.torque.controller.measured_nm == 2);
    assert(drive.sample.frame.load_torque_nm == 1.875f);
    drive.config.torque.harmonic.gain = 0;
    sample(&drive);
    assert(!drive.torque.report_harmonics.ready);
    assert(drive.torque.controller.measured_nm == drive.sample.frame.load_torque_nm);
}

static void residual_reporting(void) {
    DriveState drive = fixture();
    TorqueControlConfig *c = &drive.config.torque;
    TorqueControlState *t = &drive.torque;
    DriveFrame *f = &drive.sample.frame;
    c->sensor_gain = -2;
    c->zero_output_encoder = true;
    c->zero.output_step_rad = .00001f;
    c->residual.model.positive_raw_nm = -.15f;
    c->residual.mode = RESIDUAL_MEMORY;
    f->raw_load_torque_nm = .1f;
    f->output_angle_rad = .00025f;
    sample(&drive);
    sample(&drive);
    /* Unknown at boot: no implicit tare even though the shaft is still. */
    assert(t->residual.active_mode == RESIDUAL_OFF);
    assert(fabsf(t->reported_nm - .3f) < 1e-6f);
    f->output_angle_rad = 6.283185307f - .00025f; /* negative encoder, positive travel */
    sample(&drive);
    assert(t->residual.active_mode == RESIDUAL_MEMORY);
    assert(fabsf(f->load_torque_nm) < 1e-6f);
    f->raw_load_torque_nm = .2f; /* -0.2 Nm applied against +0.3 Nm preload */
    for (unsigned i = 0; i < 1000; ++i) {
        torque_control_reset_output(t); /* normal disabled control loop */
        sample(&drive);
        assert(fabsf(f->load_torque_nm + .2f) < 1e-6f);
    }
    assert(fabsf(t->uncompensated_nm - .1f) < 1e-6f);
    assert(fabsf(t->controller.measured_nm - .1f) < 1e-6f);
    assert(fabsf(t->corrected_nm - .1f) < 1e-6f);
    c->residual.mode = RESIDUAL_MAXWELL;
    drive.command.enable = true;
    sample(&drive);
    assert(t->residual.active_mode == RESIDUAL_MEMORY); /* unusable fit */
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
    TorqueResidualConfig c = {.mode = RESIDUAL_MAXWELL, .model = {-.15f, 150}};
    TorqueResidualState s = {0};
    const float step = 1e-5f;
    assert(torque_residual_validate(&c, step, 1.2f, -2));
    assert(!torque_residual_validate(&c, 0, 1.2f, -2));
    TorqueResidualConfig attenuated = c;
    attenuated.model.positive_raw_nm = -.7f;
    assert(torque_residual_validate(&attenuated, step, 1.2f, -.5f));
    assert(!torque_residual_validate(&attenuated, step, 1.2f, 1));
    assert(torque_residual_report(&c, &s, step, -2, 0, .3f) == .3f);
    assert(torque_residual_report(&c, &s, step, -2, .0004f, .3f) == .3f);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, .003f, .3f)) < 1e-6f);
    assert(s.active_mode == RESIDUAL_MAXWELL);
    /* +0.30 -> +0.15 residual during a partial reversal. Preserve 0.2 Nm. */
    assert(fabsf(torque_residual_report(&c, &s, step, -2, .0025f, .35f) - .2f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, .00251f, .35f) - .2f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, .002f, .2f) - .2f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, 0, -.1f) - .2f) < 1e-6f);
    c.noise_nm = .01f;
    assert(torque_residual_report(&c, &s, step, -2, 0, -.296f) == 0);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, 0, -.285f) - .0075f) < 1e-6f);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, 0, -.1f) - .2f) < 1e-6f);
    c.model.stiffness_raw_nm_rad = 50;
    s = (TorqueResidualState){.direction = -1};
    assert(torque_residual_report(&c, &s, step, -2, 0, -.3f) == 0);
    assert(fabsf(torque_residual_report(&c, &s, step, -2, .001f, 0) - .2f) < 1e-6f);
    assert(torque_residual_report(&c, &s, step, -2, NAN, .2f) == .2f && !s.tracking);
    c.model.stiffness_raw_nm_rad = 0;
    s = (TorqueResidualState){.direction = -1};
    assert(torque_residual_report(&c, &s, step, -2, 0, -.3f) == 0);
    assert(s.active_mode == RESIDUAL_MEMORY);
    c.model.stiffness_raw_nm_rad = NAN;
    assert(!torque_residual_validate(&c, step, 1.2f, -2));
}

static void calibrated_report_does_not_change_current(float sensor_gain, bool use_harmonic) {
    DriveState drive = fixture();
    TorqueControlConfig *c = &drive.config.torque;
    c->controller.kt = 1;
    c->controller.kv = 0;
    c->sensor_gain = sensor_gain;
    c->zero_nm = -.625f; /* previous tare must not enter the new estimate */
    c->harmonic = (TorqueHarmonicConfig){
        .gain = use_harmonic ? .5f : 0, .limit_nm = 1, .cosine_nm = {0, .25f}};
    const float correction = use_harmonic ? .125f : 0; /* cos(2 * phase) at phase 0 */
    c->zero_enabled = c->zero_output_encoder = true;
    c->zero = (TorqueZeroConfig){
        .samples = 2, .timeout_us = 10000000, .settle_us = 250, .sample_us = 250, .pairs = 2,
        .max_speed_rad_s = .01f, .max_std_nm = .02f, .max_drift_nm = .1f,
        .travel_rad = .02f, .velocity_rad_s = .1f,
        .acceleration_rad_s2 = 1, .position_tolerance_rad = .001f, .sample_current_a = .1f,
        .speed_kp = 1, .pair_gap_nm = 1.2f, .repeat_nm = .1f, .direction_repeat_nm = .1f,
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
        /* Follow the planned S-curve. On return the residual crosses both
         * plateaus over 0.002 rad, giving a slope of 300 Nm/rad. */
        for (unsigned tick = 0; zero->stage == TORQUE_ZERO_PREPARE ||
                                zero->stage == TORQUE_ZERO_APPROACH; ++tick) {
            assert(tick < 8000 && zero->active);
            if (zero->planned) drive.sample.output_position_rad = zero->planned_rad;
            const float distance = .02f + sign * (float)drive.sample.output_position_rad;
            const float fraction = zero->stage == TORQUE_ZERO_APPROACH
                ? fminf(1, fmaxf(0, distance / .002f)) : 0;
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
    assert(fabsf(c->zero_nm - .25f) < 1e-6f);
    assert(fabsf(c->residual.model.positive_raw_nm * sensor_gain - .3f) < 1e-6f);
    assert(fabsf(c->residual.model.stiffness_raw_nm_rad * fabsf(sensor_gain) - 300.f) < .1f);
    assert(fabsf(drive.torque.corrected_nm + .3f) < 1e-6f);
    assert(drive.torque.residual.active_mode == RESIDUAL_MAXWELL);
    assert(fabsf(drive.torque.reported_nm) < 1e-6f);
    if (use_harmonic) {
        /* A quarter turn reverses the second harmonic. It must not have
         * been absorbed into the new zero at the calibration phase. */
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
    /* The controller's default 200 Hz low-pass sees the uncompensated
     * step -0.3 -> -0.1, irrespective of the load torque on the bus. */
    const float k = 6.283185307f * 200 * .00025f;
    const float expected_iq = (.3f - .2f * k / (1 + k)) / 2;
    assert(compensated_iq == bypass_iq);
    assert(fabsf(bypass_iq - expected_iq) < 1e-6f);
}

static void independent_friction_feedforward(void) {
    DriveState drive = fixture();
    drive.config.torque.controller.enabled = false;
    drive.config.torque.friction = (FrictionConfig){.gain = 1, .limit_a = 1, .slew_a_s = 10,
        .transition_rad_s = .05f, .coulomb_a = .5f, .sigma0_a_rad = 500, .sigma1_a_s_rad = .1f};
    drive.torque.motion_reference_valid = true;
    drive.torque.reference_speed_rad_s = .01f;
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

int main(void) {
    assert(torque_control_validate(&project_config.torque));
    wrapped_angles_and_duplicate_sample();
    sensorless_transition_and_limits();
    reporting_filter_is_independent();
    residual_reporting();
    maxwell_reversals();
    calibrated_report_does_not_change_current(-2, false);
    calibrated_report_does_not_change_current(-1.1939f, true);
    calibrated_report_does_not_change_current(.9559f, true);
    invalid_zero_request();
    independent_friction_feedforward();
    puts("Torque control pipeline checks passed");
    return 0;
}
