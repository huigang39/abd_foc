#include "calibration.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <assert.h>
#include <math.h>

static void test_fault_categories(void) {
    static DriveState drive;
    const DriveMonitor monitor = {.phase_peak_a = 2.0f};
    const uint32_t policy = FAULT_CURRENT | FAULT_ELECTRICAL_OFFSET;
    drive.config.fault_enabled_mask = FAULT_ENCODER_TIMEOUT | policy | FAULT_COMMAND;
    drive.config.fault_ignore_mask = FAULT_COMMAND;
    drive.config.angle_source = ANGLE_ENCODER;
    drive.config.electrical_fault_enabled = true;
    drive.config.phase_current_protection_enabled = true;
    drive.config.current.current_limit_a = 1.0f;

    drive.command.mode = CONTROL_MODE_CSV;
    drive.command.enable = true;
    drive.command.valid = false;
    drive.sample.frame.motor_valid = false;
    drive.aligned = false;
    drive.previous_output.gate_enabled = true;
    fault_update_diagnostics(&drive, &monitor, 1000u, 1000u);

    assert(drive.faults == FAULT_ENCODER_TIMEOUT);
    assert(drive.policy_faults == policy);
    assert(drive.previous_output.faults == (FAULT_ENCODER_TIMEOUT | policy));
    assert(drive.previous_output.warnings == FAULT_COMMAND);
    assert(!drive.previous_output.gate_enabled);
}

static void test_software_overspeed(void) {
    static DriveState drive;
    const DriveMonitor monitor = {0};
    drive.config.selected_fault_policies = true;
    drive.config.fault_enabled_mask = FAULT_OVERSPEED | FAULT_GW_OVERSPEED;
    drive.config.overspeed_enabled = true;
    drive.config.overspeed_latched = true;
    drive.config.overspeed_limit_rad_s = 10.0f;
    drive.config.overspeed_duration_us = 2000u;
    drive.command.mode = CONTROL_MODE_CST;
    drive.command.valid = true;
    drive.command.enable = true;
    drive.previous_output.gate_enabled = true;

    drive.previous_output.speed_rad_s = 10.0f;
    fault_update_diagnostics(&drive, &monitor, 1000u, 1000u);
    assert(drive.overspeed_elapsed_us == 0u);
    drive.previous_output.speed_rad_s = -11.0f;
    fault_update_diagnostics(&drive, &monitor, 2000u, 1000u);
    assert(drive.previous_output.faults == 0u);
    assert(drive.previous_output.gate_enabled);
    fault_update_diagnostics(&drive, &monitor, 3000u, 1000u);
    assert(drive.previous_output.faults == FAULT_OVERSPEED);
    assert(!drive.previous_output.gate_enabled);

    drive.previous_output.speed_rad_s = 0.0f;
    drive.command.enable = false;
    fault_update_diagnostics(&drive, &monitor, 4000u, 1000u);
    assert(drive.previous_output.faults == FAULT_OVERSPEED);
    drive.reset_pending = true;
    fault_update_diagnostics(&drive, &monitor, 5000u, 1000u);
    assert(!drive.overspeed_active && drive.overspeed_elapsed_us == 0u);
    assert(drive.previous_output.faults == 0u);
    assert(!drive.previous_output.gate_enabled);
}

static void test_reason_policies(void) {
    static DriveState d;
    const DriveMonitor monitor = {0};
    DriveSetpoint ref;
    d.config.selected_fault_policies = true;
    d.config.fault_enabled_mask = FAULT_HARDWARE;
    d.config.calibration_fault_policy[0x44] = CAL_POLICY_ENABLED | CAL_POLICY_BRAKE;
    d.config.calibration_fault_policy[0x45] = CAL_POLICY_ENABLED | CAL_POLICY_REPORT;
    d.config.calibration_fault_policy[0x46] = CAL_POLICY_ENABLED | CAL_POLICY_RESTART;
    d.config.calibration_fault_policy[0x52] = CAL_POLICY_ENABLED;
    d.config.calibration_fault_policy[0xf6] = CAL_POLICY_ENABLED | CAL_POLICY_WARNING;
    d.sample.output.offset_ready = true;
    d.command.valid = true;

    d.previous_output.gate_enabled = d.calibrating = true;
    d.calibration_error = 0x51u;
    fault_trip(&d, FAULT_CALIBRATION, &d.previous_output);
    assert(!d.faults && !d.calibrating && !d.previous_output.gate_enabled);
    assert(d.previous_output.error_code == 0xff42u);
    d.calibration_error = 0x52u;
    fault_trip(&d, FAULT_CALIBRATION, &d.previous_output);
    assert(d.faults == FAULT_CALIBRATION && d.previous_output.error_code == 0xff43u);
    drive_state_setpoint(&d, &ref);
    assert(!ref.enabled && !ref.short_circuit);
    d.reset_pending = true;
    fault_update_diagnostics(&d, &monitor, 1000u, 1000u);
    assert(!d.faults && !d.previous_output.error_code);

    d.torque.zero.failed = true;
    d.torque.zero.error = 0x45u;
    fault_trip(&d, FAULT_TORQUE_ZERO, &d.previous_output);
    assert(!d.faults && d.previous_output.warnings == FAULT_TORQUE_ZERO);
    assert(d.previous_output.error_code == 0xff87u);
    d.torque.zero.error = 0x44u;
    fault_trip(&d, FAULT_TORQUE_ZERO, &d.previous_output);
    assert(d.faults == FAULT_TORQUE_ZERO && d.previous_output.error_code == 0xff86u);
    drive_state_setpoint(&d, &ref);
    assert(ref.enabled && ref.short_circuit);
    fault_trip(&d, FAULT_HARDWARE, &d.previous_output);
    drive_state_setpoint(&d, &ref);
    assert(!ref.enabled && !ref.short_circuit && (d.faults & FAULT_HARDWARE));
    d.reset_pending = true;
    fault_update_diagnostics(&d, &monitor, 2000u, 1000u);
    assert(!d.faults && !fault_words_any(d.reason_brake_words) && !d.previous_output.warnings);
    d.calibration_error = 0xf6u;
    fault_trip(&d, FAULT_CALIBRATION, &d.previous_output);
    assert(d.faults == FAULT_SENSORLESS_CONTROL &&
           d.previous_output.warnings == FAULT_SENSORLESS_CONTROL);
    d.reset_pending = true;
    fault_update_diagnostics(&d, &monitor, 3000u, 1000u);
    d.torque.zero.failed = true;
    d.torque.zero.error = 0x46u;
    fault_trip(&d, FAULT_TORQUE_ZERO, &d.previous_output);
    d.reset_pending = true;
    fault_update_diagnostics(&d, &monitor, 4000u, 1000u);
    drive_state_setpoint(&d, &ref);
    assert(d.faults == FAULT_TORQUE_ZERO && !ref.enabled && !ref.short_circuit);
    assert(d.previous_output.error_code == 0xff88u);
}

static DriveState encoder_test_state(void) {
    DriveState d = {0};
    d.command.valid = d.command.calibrate = d.config.encoder_calibration_enabled = true;
    d.command.calibration_kind = d.calibration_kind = 2u;
    d.calibrating = d.was_calibrate = true;
    d.previous_output.offset_ready = d.sample.output.offset_ready = true;
    d.config.encoder_calibration_observer = ROTOR_OBSERVER_FLUX;
    d.config.current.current_limit_a = 2;
    d.config.encoder_calibration_current_a = d.config.encoder_calibration_speed_rad_s = 1;
    d.config.pole_pairs = d.config.ratio = d.config.calibration.ramp_s = 1;
    d.calibration_time_s = 2;
    return d;
}

static void test_encoder_error_sources(void) {
    DriveState d = encoder_test_state();
    d.was_calibrate = false;
    d.config.encoder_calibration_current_a = 0;
    encoder_nonlinearity_step(&d, 1000u);
    assert(d.previous_output.error_code == 0xff0cu);
    d = encoder_test_state();
    d.calibration_time_s = 20;
    encoder_nonlinearity_step(&d, 1000u);
    assert(d.previous_output.error_code == 0x6201u);
    d = encoder_test_state();
    d.encoder_calibration_requested = d.observer_handoff_started = true;
    encoder_nonlinearity_step(&d, 1000u);
    assert(d.previous_output.error_code == 0x6202u);
    d = encoder_test_state();
    d.calibration_time_s = 181;
    d.encoder_calibration_requested = true;
    encoder_nonlinearity_step(&d, 1000u);
    assert(d.previous_output.error_code == 0xff0du);
    const uint32_t stages[] = {0x36u, 0x3fu};
    const uint32_t replies[] = {0u, 0x36u, 0x3fu, 0xe1u, 0xe7u, 0xf0u, 0xf1u, 0xf2u, 0xf3u};
    for (unsigned i = 0; i < 2; ++i) {
        for (unsigned j = 0; j < sizeof replies / sizeof *replies; ++j) {
            d = encoder_test_state();
            d.encoder_calibration_requested = d.observer_handoff_started = true;
            d.sample.frame.encoder_calibration_progress = stages[i] << 16;
            encoder_nonlinearity_step(&d, 1000u);
            assert(d.calibrating && !d.calibration_error);
            d.sample.frame.encoder_calibration_failed = true;
            d.sample.frame.encoder_calibration_progress |= replies[j] << 24;
            encoder_nonlinearity_step(&d, 1000u);
            assert(!d.calibrating && !d.previous_output.gate_enabled);
            assert(d.previous_output.error_code ==
                   fault_default_reason_code((uint8_t)(j < 3 ? 0xf3u : replies[j])));
            assert((d.previous_output.calibration_progress >> 16) == stages[i]);
        }
    }
}

static void test_sensorless_software_faults(void) {
    const uint32_t bit = FAULT_SENSORLESS_CONTROL;
    for (unsigned hfi = 0; hfi <= 1; ++hfi) {
        const SensorlessConfig cfg = {.source = 1,
                                      .startup = hfi,
                                      .current_a = 1,
                                      .switch_rad_s = 20,
                                      .acceleration_rad_s2 = 100,
                                      .blend_s = .2f,
                                      .lock_us = 50000,
                                      .timeout_us = 1000000,
                                      .hfi = {.frequency_hz = 1000,
                                              .voltage_v = 1,
                                              .bandwidth_hz = 10,
                                              .signal_floor_a = .05f,
                                              .polarity_current_a = 1,
                                              .polarity_contrast = .1f,
                                              .lock_us = 50000,
                                              .timeout_us = 1000000}};
        for (unsigned item = 0; item < (hfi ? 4u : 2u); ++item) {
            SensorlessConfig test = cfg;
            SensorlessState sensor = {0};
            if (item == 0)
                test.current_a = 0;
            if (item == 3) {
                sensor.hfi_active = true;
                sensor.hfi.stage = 2;
                sensor.hfi.stage_us = 40000;
            }
            assert(!sensorless_drive_step(&test,
                                          &sensor,
                                          (RotorObserverFeedback){0},
                                          item == 2 ? NAN : 0,
                                          0,
                                          item == 1 ? NAN : 100,
                                          0,
                                          50));
            static const uint8_t errors[] = {4, 2, 10, 12};
            static const uint8_t reasons[] = {0xf8, 0xf9, 0xf9, 0xfa};
            assert(sensor.output.error == errors[item]);
            const uint8_t reason = sensorless_failure_reason(sensor.output.error);
            assert(reason == reasons[item]);
            DriveState d = {0};
            d.config.fault_enabled_mask = bit;
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED | CAL_POLICY_BRAKE;
            const DriveMonitor m = {.events = bit, .sensorless_reason = reason};
            fault_update_diagnostics(&d, &m, 1000, 1000);
            assert(d.faults == bit && drive_requests_brake(&d, d.faults));
            assert(d.previous_output.error_code == fault_default_reason_code(reason));
        }
        for (unsigned lost = 0; lost <= 1; ++lost) {
            SensorlessState s = {0};
            if (hfi) {
                s.hfi_active = true;
                s.hfi.elapsed_us = cfg.hfi.timeout_us;
                s.hfi.acquired = lost;
                s.hfi.lost_us = 50000u;
            } else if (lost) {
                s.blend = 1;
                s.lost_us = 9950u;
            } else
                s.startup_us = cfg.timeout_us;
            assert(!sensorless_drive_step(&cfg, &s, (RotorObserverFeedback){0}, 0, 0, 100, 0, 50));
            assert(s.output.error == (hfi ? 10u : 0u) + (lost ? 3u : 1u));
            const uint8_t reason = sensorless_failure_reason(s.output.error);
            assert(reason == (lost ? SENSORLESS_LOCK_LOST : SENSORLESS_LOCK_TIMEOUT));
            const DriveMonitor m = {.events = bit, .sensorless_reason = reason};
            DriveState d = {0};
            d.command.valid = d.command.enable = d.command.sensorless = true;
            d.sample.output.offset_ready = true;
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED | CAL_POLICY_BRAKE;
            fault_update_diagnostics(&d, &m, 1000, 1000);
            assert(!d.calibration_error && d.faults == bit && !d.calibrating);
            assert(d.previous_output.error_code == fault_default_reason_code(reason));
            DriveSetpoint ref;
            drive_state_setpoint(&d, &ref);
            assert(ref.enabled && ref.short_circuit);
            d.command.enable = false;
            d.reset_pending = true;
            fault_update_diagnostics(&d, &(DriveMonitor){0}, 2000, 1000);
            assert(!d.faults && !d.previous_output.error_code);
            d.sample.reset_sequence = d.reset_sequence;
            d.config.fault_enabled_mask = d.config.fault_brake_mask = d.config.fault_restart_mask =
                bit;
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED;
            fault_update_diagnostics(&d, &m, 3000, 1000);
            drive_state_setpoint(&d, &ref);
            assert(d.faults == bit && !ref.enabled && !ref.short_circuit);
            d.reset_pending = true;
            fault_update_diagnostics(&d, &(DriveMonitor){0}, 4000, 1000);
            assert(!d.faults);
            d.sample.reset_sequence = d.reset_sequence;
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED | CAL_POLICY_REPORT;
            fault_update_diagnostics(&d, &m, 5000, 1000);
            assert(!d.faults && d.previous_output.warnings == bit);
            assert(d.previous_output.error_code == fault_default_reason_code(reason));
            d = (DriveState){0};
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED | CAL_POLICY_RESTART;
            fault_update_diagnostics(&d, &m, 6000, 1000);
            d.reset_pending = true;
            fault_update_diagnostics(&d, &(DriveMonitor){0}, 7000, 1000);
            assert(d.faults == bit &&
                   d.previous_output.error_code == fault_default_reason_code(reason));
            d = (DriveState){0};
            d.config.fault_enabled_mask = bit;
            fault_update_diagnostics(&d, &(DriveMonitor){.events = bit}, 8000, 1000);
            assert(!d.faults && !d.previous_output.error_code);
        }
    }
    assert(!sensorless_failure_reason(0) && !sensorless_reason(CAL_ENCODER_FLOW_TIMEOUT));
}

static void test_encoder_recalibration_invalidates_electrical_zero(void) {
    for (uint8_t kind = 1u; kind <= 3u; ++kind) {
        DriveState d = encoder_test_state();
        d.command.calibration_kind = d.calibration_kind = kind;
        d.config.encoder_calibration_observer = 0;
        d.config.angle_source = ANGLE_ENCODER;
        d.config.electrical_fault_enabled = true;
        d.config.fault_enabled_mask = FAULT_ELECTRICAL_OFFSET;
        d.aligned = true;
        d.electrical_offset_rad = -1.6f;
        d.encoder_direction = 1.0f;
        d.calibration_cycles = 20u;
        d.position_origin_ready = true;
        calibration_stage_alignment(&d);
        d.encoder_calibration_requested = true;
        d.sample.frame.encoder_calibration_completed = true;
        encoder_nonlinearity_step(&d, 2000000u);
        calibration_settle_alignment(&d);
        assert(!d.calibrating && d.encoder_calibration_progress == ((0x11u << 16) | 1000u));
        d.command.calibrate = false;
        fault_update_diagnostics(&d, &(DriveMonitor){0}, 1000u, 1000u);
        if (kind == 1u || kind == 2u) {
            assert(!d.aligned && d.electrical_offset_rad == 0.0f && d.calibration_cycles == 0u);
            assert(!d.position_origin_ready);
            assert((d.policy_faults & FAULT_ELECTRICAL_OFFSET) != 0u);
        } else {
            assert(d.aligned && d.electrical_offset_rad == -1.6f);
            assert((d.policy_faults & FAULT_ELECTRICAL_OFFSET) == 0u);
        }
    }
    DriveState failed = encoder_test_state();
    failed.command.calibration_kind = failed.calibration_kind = 2u;
    failed.aligned = true;
    failed.electrical_offset_rad = -1.6f;
    failed.encoder_direction = 1.0f;
    calibration_stage_alignment(&failed);
    failed.encoder_calibration_requested = true;
    failed.sample.frame.encoder_calibration_failed = true;
    failed.sample.frame.encoder_calibration_progress = 0xe1u << 24;
    encoder_nonlinearity_step(&failed, 1000u);
    calibration_settle_alignment(&failed);
    assert(!failed.calibrating && failed.aligned && failed.electrical_offset_rad == -1.6f);
}

static void test_fault_word_mapping(void) {
    uint8_t identity[FAULT_CANONICAL_COUNT] = {0};
    assert(fault_word_bits_valid(identity));
    uint32_t canonical[FAULT_WORD_COUNT] = {0};
    uint32_t wire[FAULT_WORD_COUNT] = {0};
    fault_words_from_core(FAULT_CURRENT | FAULT_OVERVOLTAGE, NULL, canonical);
    fault_words_encode(canonical, identity, wire);
    assert(wire[1] == ((1u << 1) | (1u << 2)));

    uint8_t custom[FAULT_CANONICAL_COUNT] = {0};
    custom[11] = 1u;
    custom[0] = 34u;
    custom[2] = 160u;
    custom[46] = 15u;
    assert(fault_word_bits_valid(custom));
    uint32_t single[FAULT_WORD_COUNT] = {0};
    fault_words_from_core(FAULT_CURRENT, NULL, single);
    fault_words_encode(single, custom, wire);
    assert(wire[0] == (1u << 0) && !wire[1]);
    fault_words_from_core(FAULT_ELECTRICAL_OFFSET, NULL, single);
    fault_words_encode(single, custom, wire);
    assert(wire[4] == (1u << 31) && !wire[0]);
    uint32_t zero_word[FAULT_WORD_COUNT] = {0};
    fault_words_set_slot(zero_word, fault_canonical_slot(46u));
    fault_words_encode(zero_word, custom, wire);
    assert(wire[0] == (1u << 14) && !wire[3]);

    uint16_t codes[FAULT_CANONICAL_COUNT] = {0};
    codes[10] = 0x2210u;
    codes[11] = 0x2310u;
    fault_words_from_core(FAULT_CURRENT | FAULT_CURRENT_OFFSET, NULL, canonical);
    assert(fault_error_code_mapped(canonical, codes, identity) == 0x2210u);
    assert(fault_error_code_mapped(canonical, codes, custom) == 0x2310u);

    uint8_t duplicate[FAULT_CANONICAL_COUNT] = {0};
    duplicate[11] = 1u;
    assert(!fault_word_bits_valid(duplicate));
}

int main(void) {
    test_fault_word_mapping();
    test_sensorless_software_faults();
    test_encoder_error_sources();
    test_encoder_recalibration_invalidates_electrical_zero();
    test_reason_policies();
    assert(FAULT_SENSORLESS_CONTROL == (1u << 22));
    assert(FAULT_SENSORLESS == FAULT_SENSORLESS_CONTROL);
    assert((FAULT_ALL & FAULT_SENSORLESS_CONTROL) != 0u);
    test_fault_categories();
    test_software_overspeed();
    return 0;
}
