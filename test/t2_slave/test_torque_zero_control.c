#include "fault.h"
#include "torque_zero_control.h"
#include <assert.h>
#include <math.h>

static const TorqueMotion ready = {.motor_ready = true, .output_ready = true};

void fault_trip(DriveState *drive, uint32_t faults, DriveOutput *output) {
    assert(output == &drive->previous_output);
    drive->faults |= faults;
}

static DriveState fixture(void) {
    DriveState drive = {
        .config =
            {
                .ratio = 50,
                .angle_source = ANGLE_ENCODER,
                .calibration_current_a = 1,
                .current.current_limit_a = 2,
                .torque_calibration = {.count = 1, .current_a = {1}, .torque_nm = {2}},
                .torque =
                    {
                        .sensor_enabled = true,
                        .zero_enabled = true,
                        .sensor_gain = 1,
                        .zero_nm = -0.5f,
                        .zero =
                            {
                                .samples = 2,
                                .timeout_us = 100000,
                                .settle_us = 1000,
                                .sample_us = 1000,
                                .pairs = 2,
                                .max_velocity_rad_s = .01f,
                                .max_std_nm = .02f,
                                .max_drift_nm = .1f,
                                .travel_rad = .02f,
                                .velocity_rad_s = .1f,
                                .acceleration_rad_s2 = 2,
                                .position_tolerance_rad = .001f,
                                .sample_current_a = .1f,
                                .velocity_kp = 2000,
                                .pair_gap_nm = .1f,
                                .repeat_nm = .1f,
                                .direction_repeat_nm = .1f,
                            },
                    },
            },
        .sample =
            {
                .output_position_rad = 2,
                .motor_position_rad = 25,
                .frame = {.load_torque_valid = true,
                          .raw_load_torque_nm = .25f,
                          .now_us = UINT32_MAX - 1700u,
                          .load_torque_sequence = UINT32_MAX},
                .output = {.offset_ready = true,
                           .motor_position_valid = true,
                           .motor_position_rad = 25,
                           .output_position_valid = true,
                           .output_position_rad = 2},
            },
        .aligned = true,
        .command.valid = true,
        .torque.zero_requested = true,
    };
    assert(torque_zero_validate(&drive.config.torque.zero));
    return drive;
}

static bool advance(DriveState *drive) {
    drive->sample.frame.now_us += 1000;
    ++drive->sample.frame.load_torque_sequence;
    return torque_zero_control_step(drive, ready, .001f);
}

static bool finish_leg(DriveState *drive) {
    TorqueZeroState *s = &drive->torque.zero;
    drive->config.torque.zero.timeout_us = 10000000;
    const TorqueZeroStage before = s->stage;
    for (unsigned tick = 0; tick < 1000; ++tick) {
        if (advance(drive))
            return true;
        if (s->stage != before || !s->active)
            return false;
    }
    assert(0);
    return false;
}

static void prepare_and_cancel(void) {
    DriveState drive = fixture();
    drive.config.offset_on_enable = true;
    drive.config.offset_samples = 10;
    drive.config.sample_period_us = 100;
    drive.config.task_period_us[TASK_CONTROL] = 500;
    assert(!advance(&drive));
    assert(drive.torque.zero.active && drive.torque.zero.origin == .5f);
    assert(drive.torque.zero_prepare_us == 2000);
    assert(!advance(&drive) && drive.torque.zero_current_a == 0);
    assert(!advance(&drive) && drive.torque.zero_current_a < 0);
    assert(drive.torque.zero_current_a > -.05f);
    assert(drive.torque.zero.effort > -.1f);
    for (unsigned i = 0; i < 4; ++i) {
        DriveState stop = drive;
        stop.command.cancel_zero = i == 0;
        stop.command.enable = i == 1;
        stop.command.calibrate = i == 2;
        stop.reset_pending = i == 3;
        assert(!advance(&stop));
        assert(!stop.torque.zero.active && !stop.torque.zero_requested);
        assert(stop.torque.zero_current_a == 0 && stop.config.torque.zero_nm == -.5f);
        assert(!stop.faults);
    }
}

static void invalid_input_and_timeout(void) {
    DriveState drive = fixture();
    drive.config.torque.zero_output_encoder = true;
    drive.sample.output.output_position_valid = false;
    drive.sample.frame.motor_encoder_faults = 1;
    drive.sample.frame.output_encoder_faults = 4;
    assert(!advance(&drive));
    assert(drive.torque.zero_invalid_flags == 1024 && drive.torque.zero_encoder_faults == 5);
    assert(drive.torque.zero.error == CAL_REASON_TORQUE_ZERO_PRECONDITION &&
           drive.faults == FAULT_TORQUE_ZERO);
    drive = fixture();
    assert(!advance(&drive));
    drive.sample.frame.raw_load_torque_nm = NAN;
    assert(!advance(&drive));
    assert(drive.torque.zero.error == CAL_REASON_TORQUE_ZERO_FEEDBACK &&
           drive.torque.zero_current_a == 0);
    drive = fixture();
    drive.config.offset_on_enable = true;
    drive.config.offset_samples = 100000;
    drive.config.sample_period_us = 50000;
    assert(!advance(&drive) && drive.torque.zero_prepare_us == 0x7fffffffu);
    drive.sample.frame.now_us += drive.config.torque.zero.timeout_us - 1000u;
    assert(!advance(&drive));
    assert(drive.torque.zero.error == CAL_REASON_TORQUE_ZERO_TIMEOUT &&
           drive.faults == FAULT_TORQUE_ZERO);
}

static void invalid_calibration_scale(void) {
    for (unsigned i = 0; i < 4; ++i) {
        DriveState drive = fixture();
        if (i == 0)
            drive.config.torque.sensor_gain = 0;
        if (i == 1)
            drive.config.torque.sensor_gain = NAN;
        if (i >= 2) {
            assert(!advance(&drive) && drive.torque.zero.active);
            if (i == 2)
                drive.config.torque.sensor_gain = -1.1939f;
            if (i == 3)
                drive.torque.feedback_error = TORQUE_FEEDBACK_HARMONIC;
        }
        assert(!advance(&drive) && drive.torque.zero.failed);
        assert(drive.config.torque.zero_nm == -.5f && !drive.torque.zero_current_a);
        assert(drive.faults == FAULT_TORQUE_ZERO);
    }
}

static void pair_gap_in_output_units(float gain, float raw_half_gap, bool pass) {
    DriveState drive = fixture();
    TorqueControlConfig *c = &drive.config.torque;
    c->zero_output_encoder = true;
    c->zero.output_step_rad = .00001f;
    c->zero.pair_gap_nm = 1.2f;
    c->sensor_gain = gain;
    assert(!advance(&drive));
    for (unsigned leg = 0; leg < 4; ++leg) {
        const float sign = leg % 2 ? -1.f : 1.f;
        drive.sample.output_position_rad = 2 - sign * .02f;
        drive.sample.frame.raw_load_torque_nm = .25f + sign * raw_half_gap;
        assert(!finish_leg(&drive));
        drive.sample.output_position_rad = 2;
        assert(!finish_leg(&drive));
        assert(!advance(&drive));
        assert(advance(&drive) == (leg == 3));
        if (!pass && leg == 1) {
            assert(drive.torque.zero.error == CAL_REASON_TORQUE_ZERO_GAP && c->zero_nm == -.5f);
            return;
        }
    }
    assert(pass && !drive.faults && fabsf(c->zero_nm - .25f * gain) < 1e-6f);
    assert(fabsf(c->residual.model.positive_nm - raw_half_gap * gain) < 1e-6f);
}

static void feedback_sequence(bool noisy) {
    DriveState drive = fixture();
    drive.config.torque.sensor_gain = -1.1939f;
    drive.config.torque.zero_output_encoder = true;
    drive.config.torque.zero.output_step_rad = .00001f;
    drive.config.torque.residual.model = (TorqueResidualModel){.03f, 100};
    assert(!advance(&drive));
    TorqueZeroState *zero = &drive.torque.zero;
    assert(zero->active && zero->origin == 2);
    for (unsigned leg = 0; leg < 4; ++leg) {
        drive.sample.output_position_rad = zero->origin + (leg % 2 ? .02f : -.02f);
        assert(!finish_leg(&drive) && zero->stage == TORQUE_ZERO_APPROACH);
        drive.sample.output_position_rad = zero->origin;
        assert(!finish_leg(&drive) && zero->stage == TORQUE_ZERO_SETTLE);
        assert(!advance(&drive) && zero->count == 1);
        if (noisy) {
            drive.sample.frame.raw_load_torque_nm += .018f * sqrtf(2);
            assert(!advance(&drive));
            assert(zero->error == CAL_REASON_TORQUE_ZERO_STD && drive.faults == FAULT_TORQUE_ZERO);
            assert(drive.config.torque.zero_nm == -.5f);
            assert(drive.config.torque.residual.model.positive_nm == .03f);
            assert(drive.config.torque.residual.model.stiffness_nm_rad == 100);
            return;
        }
        assert(advance(&drive) == (leg == 3));
    }
    assert(zero->completed && !zero->active && !drive.faults);
    assert(fabsf(drive.config.torque.zero_nm - .25f * -1.1939f) < 1e-6f &&
           drive.torque.zero_current_a == 0);
    assert(drive.config.torque.residual.model.positive_nm == 0);
    assert(drive.config.torque.residual.model.stiffness_nm_rad == 0);
    assert(!advance(&drive));
}

static void paired_reversals(unsigned ramp_directions, bool reverse_sensor, bool recoil) {
    DriveState drive = fixture();
    TorqueControlConfig *t = &drive.config.torque;
    t->zero_output_encoder = true;
    t->zero.output_step_rad = .00001f;
    t->zero.pair_gap_nm = 1.2f;
    t->sensor_gain = reverse_sensor ? -2 : 2;
    t->harmonic_reducer_torque_harmonic.gain = 1;
    if (recoil)
        drive.sample.output_position_rad = 13027.125;
    assert(!advance(&drive));
    TorqueZeroState *z = &drive.torque.zero;
    const float residual = reverse_sensor ? -.15f : .15f;
    for (unsigned leg = 0; leg < 4; ++leg) {
        const float sign = leg % 2 ? -1.f : 1.f;
        const double start = z->origin - sign * .02;
        drive.sample.output_position_rad = start;
        drive.sample.frame.raw_load_torque_nm = .25f - sign * residual;
        assert(!finish_leg(&drive) && z->stage == TORQUE_ZERO_APPROACH);
        if ((leg % 2) < ramp_directions) {
            for (unsigned i = 1; i <= 10; ++i) {
                drive.sample.output_position_rad = start + sign * i * .0002f;
                drive.torque.harmonic_nm = .015f * i;
                drive.sample.frame.raw_load_torque_nm = .25f + sign * residual * (.2f * i - 1) +
                                                        drive.torque.harmonic_nm / t->sensor_gain;
                assert(!advance(&drive));
                if (leg >= 2 && i == 4) {
                    unsigned count = z->reversal.count;
                    --drive.sample.frame.load_torque_sequence;
                    drive.sample.frame.raw_load_torque_nm = 2;
                    assert(!advance(&drive) && z->reversal.count == count);
                }
            }
        }
        drive.sample.output_position_rad = z->origin;
        drive.torque.harmonic_nm = 0;
        drive.sample.frame.raw_load_torque_nm = .25f + sign * residual;
        assert(!finish_leg(&drive) && z->stage == TORQUE_ZERO_SETTLE);
        if (recoil) {
            const double distance = leg % 2 ? .00008 : .00016;
            drive.sample.output_position_rad -= sign * distance;
            drive.sample.frame.raw_load_torque_nm -= sign * copysignf(150, residual) * distance;
        }
        assert(!advance(&drive) && z->count == 1);
        assert(advance(&drive) == (leg == 3));
    }
    assert(!drive.faults && z->completed && fabsf(t->zero_nm - .25f * t->sensor_gain) < 1e-6f);
    assert(fabsf(t->residual.model.positive_nm - .3f) < 1e-6f);
    assert(drive.torque.residual.direction == -1);
    const float expected_k = ramp_directions == 2 ? 300 : 0;
    assert(fabsf(t->residual.model.stiffness_nm_rad - expected_k) < .1f);
    if (recoil) {
        assert(drive.torque.residual.tracking);
        assert(fabsf(drive.torque.residual.lower + .92f) < 1e-4f);
        assert(drive.torque.residual.lower == drive.torque.residual.upper);
    }
}

int main(void) {
    prepare_and_cancel();
    invalid_input_and_timeout();
    invalid_calibration_scale();
    pair_gap_in_output_units(-1.1939f, .55f, false);
    pair_gap_in_output_units(.9559f, .62f, true);
    feedback_sequence(false);
    feedback_sequence(true);
    paired_reversals(2, true, false);
    paired_reversals(2, false, false);
    paired_reversals(1, false, false);
    paired_reversals(0, true, false);
    paired_reversals(2, true, true);
    paired_reversals(2, false, true);
    return 0;
}
