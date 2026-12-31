#include "calibration.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include "host.h"
#include "sdo.h"
#include "sdo_internal.h"
#include <assert.h>
#include <math.h>
#include <stddef.h>
#include <stdio.h>

void friction_calibration_step(DriveState *drive, uint32_t dt) {
    (void)drive;
    (void)dt;
    assert(false);
}

void harmonic_reducer_torque_ripple_calibration_step(DriveState *drive, uint32_t dt) {
    (void)drive;
    (void)dt;
    assert(false);
}

void encoder_nonlinearity_step(DriveState *drive, uint32_t dt) {
    (void)drive;
    (void)dt;
    assert(false);
}

void fault_trip(DriveState *drive, uint32_t faults, DriveOutput *out) {
    assert(out == &drive->previous_output);
    drive->faults |= faults;
}

const DriveConfig project_config = {
    .ratio = 51,
    .pole_pairs = 10,
    .supported_modes = CONTROL_MODE_ALL,
    .calibration_enabled = true,
    .encoder_calibration_enabled = true,
    .calibration_current_a = 1,
    .current.current_limit_a = 8,
    .calibration = {.start_s = .02f,
                    .ramp_s = .01f,
                    .sweep_s = .10f,
                    .hold_s = .01f,
                    .repeat_tolerance_rad = .1f,
                    .reverse_tolerance_rad = .1f,
                    .output_min_ratio = .8f,
                    .output_max_ratio = 1.2f,
                    .coherence_min = .95f},
    .torque = {.sensor_enabled = true,
               .sensor_period_us = 1000,
               .sensor_gain = -1,
               .velocity_cutoff_hz = 60,
               .controller = {.kv = 65, .limit_nm = 4}},
};

static DriveState initial(void) {
    DriveState drive = {.config = project_config,
                        .policy_faults = FAULT_ELECTRICAL_OFFSET,
                        .encoder_direction = 1,
                        .output_encoder_direction = 1};
    drive.sample.output.offset_ready = true;
    drive.sample.frame.motor_valid = drive.sample.frame.output_valid = true;
    drive.sample.frame.raw_load_torque_nm = 4.53f;
    drive_state_update(&drive, &drive.previous_output);
    return drive;
}

static void sample(DriveState *drive) {
    DriveFrame *f = &drive->sample.frame;
    f->load_torque_valid = true;
    ++f->load_torque_sequence;
    f->motor_sample_us = f->load_torque_sample_us += 1000;
    torque_control_sample(drive, .001f);
}

static void guards(void) {
    DriveState d = initial();
    bool pending = true;
    DriveCommand cmd = {.valid = true, .calibrate = true};
    sample(&d);
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    sample(&d);
    assert(!d.torque.valid && d.torque.feedback_error == TORQUE_FEEDBACK_OUTPUT);
    for (unsigned k = 0; k <= 5; ++k) {
        cmd.calibration_kind = (uint8_t)k;
        assert(drive_state_resume_feedback(&d, &cmd, true, &pending) == (k <= 3));
        assert(pending && !d.torque.valid);
    }
    cmd.calibration_kind = 0;
    assert(!drive_state_resume_feedback(&d, &cmd, false, &pending));
    DriveCommand reject[] = {
        {.valid = true, .enable = true},
        {.valid = true, .zero_torque = true},
        {.calibrate = true},
        {.valid = true, .calibrate = true, .enable = true},
        {.valid = true, .calibrate = true, .reset_fault = true},
        {.valid = true, .calibrate = true, .sensorless = true},
        {.valid = true, .calibrate = true, .zero_torque = true},
        {.valid = true, .calibrate = true, .zero_position = true},
    };
    for (unsigned i = 0; i < sizeof(reject) / sizeof(*reject); ++i)
        assert(!drive_state_resume_feedback(&d, &reject[i], true, &pending));
    d.sample.frame.output_valid = false;
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    d.sample.frame.output_valid = true;
    d.sample.frame.motor_encoder_faults = FAULT_ENCODER_TIMEOUT;
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    d.config.fault_enabled_mask = FAULT_GW_OVERVELOCITY;
    d.config.fault_warning_mask = FAULT_GW_OVERVELOCITY;
    d.sample.frame.motor_encoder_faults = FAULT_GW_OVERVELOCITY;
    assert(drive_state_resume_feedback(&d, &cmd, true, &pending));
    d.config.fault_warning_mask = 0;
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    d.config.fault_enabled_mask = 0;
    d.sample.frame.motor_encoder_faults = 0;
    d.policy_faults |= FAULT_MOTOR_TEMPERATURE;
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    d.policy_faults = FAULT_ELECTRICAL_OFFSET;
    d.torque.feedback_error |= TORQUE_FEEDBACK_TIME;
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    d.sample.frame.raw_load_torque_nm = NAN;
    sample(&d);
    assert(!drive_state_resume_feedback(&d, &cmd, true, &pending));
    assert(pending);
    DriveState sl = initial();
    sl.command.valid = true;
    sl.command.sensorless = true;
    sample(&sl);
    sample(&sl);
    assert(!sl.torque.valid &&
           sl.torque.feedback_error == (TORQUE_FEEDBACK_MOTOR | TORQUE_FEEDBACK_OUTPUT));
    DriveCommand sl_en = {.valid = true, .enable = true, .sensorless = true};
    bool sl_pending = true;
    assert(drive_state_resume_feedback(&sl, &sl_en, true, &sl_pending) && !sl_pending);
    sl_pending = true;
    sl.config.torque.controller.enabled = true;
    assert(drive_state_resume_feedback(&sl, &sl_en, true, &sl_pending) && !sl_pending);
    sl_pending = true;
    assert(!drive_state_resume_feedback(&sl, &sl_en, false, &sl_pending) && sl_pending);
    d.config.torque.sensor_enabled = false;
    assert(drive_state_resume_feedback(&d, &cmd, false, &pending) && !pending);
}

static void sweep(bool controller_enabled) {
    DriveState d = initial();
    d.config.torque.controller.enabled = controller_enabled;
    SdoService sdo = {.save_client = -1};
    HostState host;
    HostMailbox box;
    host_init(&host, &box);
    bool pending = true;
    const uint8_t flags[] = {0, 0, 0x84, 0, 0x01, 0};
    float last_angle = 0;
    unsigned stages = 0;
    for (unsigned i = 0; i < 2500; ++i) {
        sample(&d);
        box.commit += 2;
        box.session = 7;
        box.lease_us = 500000;
        box.request = 1;
        box.controlword = i ? 6 : 0;
        box.mode = 9;
        box.flags = i < sizeof(flags) ? flags[i] : 0;
        box.reserved = host_request_checksum(&box);
        DriveCommand cmd = host_command(&host, &box, 1000u * i, &d.config, &d.previous_output);
        const bool ready = !pending || drive_state_resume_feedback(&d, &cmd, true, &pending);
        sdo_guard_power(&sdo, &cmd, !d.calibrating, ready);
        drive_state_command(&d, &cmd);
        calibration_step(&d, 1000);
        DriveSetpoint ref;
        drive_state_setpoint(&d, &ref);
        assert(!cmd.enable && !d.faults && !d.calibration_error);
        if (i < 4) {
            assert(!d.calibrating && !ref.enabled && pending);
            continue;
        }
        if (d.aligned) {
            assert(!ref.enabled && !d.calibrating && !pending && d.torque.valid);
            assert(d.output_direction_ready && d.output_encoder_direction == -1);
            assert(d.calibration_cycles == 20 && !d.policy_faults);
            assert((stages & 0x1eu) == 0x1eu);
            return;
        }
        assert(d.calibrating && ref.enabled && ref.forced && ref.iq_a == 0);
        if (!d.output_direction_ready)
            assert(pending && !d.torque.valid);
        const unsigned stage = (d.previous_output.calibration_progress >> 16) & 0xffu;
        assert(stage >= 1 && stage <= 4);
        stages |= 1u << stage;
        const float delta = remainderf(ref.angle_rad - last_angle, 6.2831853f) / 10;
        last_angle = ref.angle_rad;
        d.sample.frame.motor_angle_rad += delta;
        d.sample.frame.output_angle_rad -= delta / 51;
    }
    assert(false);
}

static void repeated_alignment(float motor_sign) {
    DriveState d = initial();
    const float tau = 6.283185307f;
    const float offsets[] = {-1.62379f, -1.62379f, -1.59700f};
    for (unsigned pass = 0; pass < 3; ++pass) {
        const float old = d.electrical_offset_rad;
        const float actual = offsets[pass];
        float last = 0;
        double phase = 0;
        d.sample.frame.motor_angle_rad = motor_sign * actual / d.config.pole_pairs;
        d.sample.frame.output_angle_rad = 0;
        d.command = (DriveCommand){.valid = true, .calibrate = true};
        d.was_calibrate = false;
        for (unsigned i = 0; i < 2500; ++i) {
            calibration_step(&d, 1000);
            assert(!d.faults && !d.calibration_error);
            if (!d.calibrating)
                break;
            const float raw = d.calibration_backup.encoder_direction *
                              d.sample.frame.motor_angle_rad * d.config.pole_pairs;
            assert(fabsf(remainderf(calibration_telemetry_angle(&d) - raw, tau)) < 1e-5f);
            if (i == 0 && pass) {
                assert(fabsf(calibration_telemetry_angle(&d) - actual) < 1e-5f);
                DriveState stopped = d;
                stopped.command.calibrate = false;
                calibration_step(&stopped, 1000);
                assert(!stopped.calibrating);
                assert(fabsf(calibration_telemetry_angle(&stopped) - (actual - old)) < 1e-5f);
                for (unsigned kind = 1; kind <= 5; ++kind) {
                    DriveState other = d;
                    other.calibration_kind = (uint8_t)kind;
                    assert(fabsf(calibration_telemetry_angle(&other) - (actual - old)) < 1e-5f);
                }
                assert(fabsf(calibration_encoder_angle(&d) - (actual - old)) < 1e-5f);
                assert(fabsf(d.calibration_start_angle_rad - (actual - old)) < 1e-5f);
            }
            const float angle = d.calibration_angle_rad;
            phase += remainderf(angle - last, tau);
            last = angle;
            d.sample.frame.motor_angle_rad =
                remainderf((float)(motor_sign * (phase + actual) / d.config.pole_pairs), tau);
            d.sample.frame.output_angle_rad =
                (float)(-phase / d.config.pole_pairs / d.config.ratio);
        }
        assert(d.calibration_cycles == 20 && d.aligned && !d.calibrating);
        assert(d.encoder_direction == motor_sign);
        assert(fabsf(calibration_telemetry_angle(&d)) < 1e-5f);
        assert(fabsf(d.electrical_offset_rad - actual) < 1e-5f);
        printf("sign=%+.0f pass=%u prior=%.6f absolute=%.6f result=%.6f\n",
               motor_sign,
               pass + 1,
               old,
               actual,
               d.electrical_offset_rad);
    }
}

static void unified_diagnostics(void) {
    _Static_assert(sizeof(HostMailbox) == 256, "mailbox size");
    _Static_assert(offsetof(HostMailbox, feedback.calibration_progress) == 180, "progress");
    _Static_assert(offsetof(HostMailbox, feedback.tuning_status) == 188, "tuning reply");
    _Static_assert(offsetof(HostMailbox, feedback.error_code) == 190, "primary error");
    _Static_assert(offsetof(HostMailbox, command_echo.features) == 251, "features");
    DriveState d = initial();
    d.policy_faults = 0;
    d.calibration_kind = 4;
    d.encoder_calibration_progress = 0x5f0000u;
    d.calibration_error = CAL_REASON_FRICTION_HOT;
    DriveOutput *out = &d.previous_output;
    drive_state_update(&d, out);
    assert(out->error_code == 0xff4e && !out->faults && out->calibration_progress == 0x5f0000u);
    d.faults = FAULT_CURRENT | FAULT_CONTROL_OSCILLATION;
    drive_state_update(&d, out);
    assert(out->faults == d.faults && out->error_code == 0x2310);
    d.calibration_error = 0;
    drive_state_update(&d, out);
    assert(out->error_code == 0x2310);
    d.faults = FAULT_CONTROL_OSCILLATION;
    drive_state_update(&d, out);
    assert(out->error_code == 0x8611);
    d.faults = 0;
    d.torque.zero.failed = true;
    d.torque.zero.error = CAL_REASON_TORQUE_ZERO_STD;
    drive_state_update(&d, out);
    assert(out->error_code == 0xff86 && !out->calibration_progress);
    d.torque.zero.failed = false;
    d.calibration_kind = 0;
    d.calibration_error = CAL_REASON_ALIGN_FEEDBACK;
    drive_state_update(&d, out);
    assert(out->error_code == 0xff26 && out->calibration_progress >> 16 == 6);
    d.calibration_error = 0;
    drive_state_update(&d, out);
    assert(!out->error_code);
}

int main(void) {
    unified_diagnostics();
    repeated_alignment(-1);
    repeated_alignment(1);
    guards();
    sweep(false);
    sweep(true);
    puts("Post-storage alignment and feedback checks passed");
    return 0;
}
