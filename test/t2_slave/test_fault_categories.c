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
    drive.config.fault_warning_mask = FAULT_COMMAND;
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

static void test_software_overvelocity(void) {
    static DriveState drive;
    const DriveMonitor monitor = {0};
    drive.config.selected_fault_policies = true;
    drive.config.fault_enabled_mask = FAULT_OVERVELOCITY | FAULT_GW_OVERVELOCITY;
    drive.config.overvelocity_enabled = true;
    drive.config.overvelocity_latched = true;
    drive.config.overvelocity_limit_rad_s = 10.0f;
    drive.config.overvelocity_duration_us = 2000u;
    drive.command.mode = CONTROL_MODE_CST;
    drive.command.valid = true;
    drive.command.enable = true;
    drive.previous_output.gate_enabled = true;

    drive.previous_output.velocity_rad_s = 10.0f;
    fault_update_diagnostics(&drive, &monitor, 1000u, 1000u);
    assert(drive.overvelocity_elapsed_us == 0u);
    drive.previous_output.velocity_rad_s = -11.0f;
    fault_update_diagnostics(&drive, &monitor, 2000u, 1000u);
    assert(drive.previous_output.faults == 0u);
    assert(drive.previous_output.gate_enabled);
    fault_update_diagnostics(&drive, &monitor, 3000u, 1000u);
    assert(drive.previous_output.faults == FAULT_OVERVELOCITY);
    assert(!drive.previous_output.gate_enabled);

    drive.previous_output.velocity_rad_s = 0.0f;
    drive.command.enable = false;
    fault_update_diagnostics(&drive, &monitor, 4000u, 1000u);
    assert(drive.previous_output.faults == FAULT_OVERVELOCITY);
    drive.reset_pending = true;
    fault_update_diagnostics(&drive, &monitor, 5000u, 1000u);
    assert(!drive.overvelocity_active && drive.overvelocity_elapsed_us == 0u);
    assert(drive.previous_output.faults == 0u);
    assert(!drive.previous_output.gate_enabled);
}

static void test_reason_policies(void) {
    static DriveState d;
    const DriveMonitor monitor = {0};
    DriveSetpoint ref;
    d.config.selected_fault_policies = true;
    d.config.fault_enabled_mask = FAULT_HARDWARE;
    d.config.calibration_fault_policy[CAL_REASON_TORQUE_ZERO_STD] =
        CAL_POLICY_ENABLED | CAL_POLICY_BRAKE;
    d.config.calibration_fault_policy[CAL_REASON_TORQUE_ZERO_DRIFT] =
        CAL_POLICY_ENABLED | CAL_POLICY_WARNING;
    d.config.calibration_fault_policy[CAL_REASON_TORQUE_ZERO_GAP] =
        CAL_POLICY_ENABLED | CAL_POLICY_RESTART;
    d.config.calibration_fault_policy[CAL_REASON_FRICTION_LIMIT] = CAL_POLICY_ENABLED;
    d.config.calibration_fault_policy[SENSORLESS_LOCK_LOST] =
        CAL_POLICY_ENABLED | CAL_POLICY_SILENT;
    d.sample.output.offset_ready = true;
    d.command.valid = true;

    d.previous_output.gate_enabled = d.calibrating = true;
    d.calibration_error = CAL_REASON_FRICTION_TIMEOUT;
    fault_trip(&d, FAULT_CALIBRATION, &d.previous_output);
    assert(!d.faults && !d.calibrating && !d.previous_output.gate_enabled);
    assert(d.previous_output.error_code == 0xff42u);
    d.calibration_error = CAL_REASON_FRICTION_LIMIT;
    fault_trip(&d, FAULT_CALIBRATION, &d.previous_output);
    assert(d.faults == FAULT_CALIBRATION && d.previous_output.error_code == 0xff43u);
    drive_state_setpoint(&d, &ref);
    assert(!ref.enabled && !ref.short_circuit);
    d.reset_pending = true;
    fault_update_diagnostics(&d, &monitor, 1000u, 1000u);
    assert(!d.faults && !d.previous_output.error_code);

    d.torque.zero.failed = true;
    d.torque.zero.error = CAL_REASON_TORQUE_ZERO_DRIFT;
    fault_trip(&d, FAULT_TORQUE_ZERO, &d.previous_output);
    assert(!d.faults && d.previous_output.warnings == FAULT_TORQUE_ZERO);
    assert(d.previous_output.error_code == 0xff87u);
    d.torque.zero.error = CAL_REASON_TORQUE_ZERO_STD;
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
    d.calibration_error = SENSORLESS_LOCK_LOST;
    fault_trip(&d, FAULT_CALIBRATION, &d.previous_output);
    assert(!d.faults && !d.previous_output.warnings && !d.previous_output.error_code);
    d.reset_pending = true;
    fault_update_diagnostics(&d, &monitor, 3000u, 1000u);
    d.torque.zero.failed = true;
    d.torque.zero.error = CAL_REASON_TORQUE_ZERO_GAP;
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
    d.config.encoder_calibration_current_a = d.config.encoder_calibration_velocity_rad_s = 1;
    d.config.pole_pairs = d.config.ratio = d.config.calibration.ramp_s = 1;
    d.calibration_time_s = 2;
    return d;
}

static void test_encoder_error_sources(void) {
    DriveState d = encoder_test_state();
    d.was_calibrate = false;
    d.config.encoder_calibration_current_a = 0;
    encoder_nonlinearity_step(&d, 1000u);
    assert(d.previous_output.error_code == 0xff05u);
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
    assert(d.previous_output.error_code == 0xff06u);
    const uint32_t stages[] = {0x36u, 0x3fu};
    const uint32_t replies[] = {0u,
                                0x36u,
                                0x3fu,
                                CAL_REASON_GW_E1,
                                CAL_REASON_GW_E7,
                                CAL_REASON_ENCODER_QUERY_TIMEOUT,
                                CAL_REASON_ENCODER_COMM_LOST,
                                CAL_REASON_ENCODER_CHECKSUM,
                                CAL_ENCODER_INVALID_REPLY};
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
                   fault_default_reason_code(
                       (uint8_t)(j < 3 ? CAL_ENCODER_INVALID_REPLY : replies[j])));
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
            static const uint8_t reasons[] = {SENSORLESS_CONFIG_INVALID,
                                              SENSORLESS_INPUT_INVALID,
                                              SENSORLESS_INPUT_INVALID,
                                              SENSORLESS_HFI_POLARITY};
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
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED | CAL_POLICY_WARNING;
            fault_update_diagnostics(&d, &m, 5000, 1000);
            assert(!d.faults && d.previous_output.warnings == bit);
            assert(d.previous_output.error_code == fault_default_reason_code(reason));
            d = (DriveState){0};
            d.config.calibration_fault_policy[reason] = CAL_POLICY_ENABLED | CAL_POLICY_SILENT;
            fault_update_diagnostics(&d, &m, 5500, 1000);
            assert(!d.faults && !d.previous_output.warnings && !d.previous_output.error_code);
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
    failed.sample.frame.encoder_calibration_progress = CAL_REASON_GW_E1 << 24;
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
    custom[10] = 1u;
    custom[0] = 34u;
    custom[18] = 192u;
    custom[47] = 15u;
    assert(fault_word_bits_valid(custom));
    uint32_t single[FAULT_WORD_COUNT] = {0};
    fault_words_from_core(FAULT_CURRENT, NULL, single);
    fault_words_encode(single, custom, wire);
    assert(wire[0] == (1u << 0) && !wire[1]);
    fault_words_from_core(FAULT_ELECTRICAL_OFFSET, NULL, single);
    fault_words_encode(single, custom, wire);
    assert(wire[5] == (1u << 31) && !wire[2]);
    uint32_t zero_word[FAULT_WORD_COUNT] = {0};
    fault_words_set_slot(zero_word, fault_canonical_slot(47u));
    fault_words_encode(zero_word, custom, wire);
    assert(wire[0] == (1u << 14) && !wire[4]);

    fault_words_from_core(FAULT_CURRENT | FAULT_CURRENT_OFFSET, NULL, canonical);
    assert(fault_error_code_mapped(canonical, identity) == 0x5211u);
    assert(fault_error_code_mapped(canonical, custom) == 0x2310u);

    uint8_t duplicate[FAULT_CANONICAL_COUNT] = {0};
    duplicate[10] = 1u;
    assert(!fault_word_bits_valid(duplicate));
}

static void test_nan_and_calibration_kind_guards(void) {
    static DriveState d;
    memset(&d, 0, sizeof d);
    d.config.fault_enabled_mask =
        FAULT_OVERVOLTAGE | FAULT_UNDERVOLTAGE | FAULT_CURRENT | FAULT_ADC | FAULT_NUMERIC;
    d.config.bus_protection_enabled = true;
    d.config.bus_min_v = 18.0f;
    d.config.bus_max_v = 60.0f;
    d.config.phase_current_protection_enabled = true;
    d.config.current.current_limit_a = 10.0f;
    d.config.adc_rail = 0.05f;
    d.sample.frame.bus_v = NAN;
    const DriveMonitor nan_mon = {.sampled = true,
                                  .bus_min_v = NAN,
                                  .bus_max_v = NAN,
                                  .phase_peak_a = NAN,
                                  .adc_min = NAN,
                                  .adc_max = 0.5f};
    fault_update_diagnostics(&d, &nan_mon, 1000u, 1000u);
    assert((d.faults & FAULT_ADC) != 0u);
    assert((d.faults & FAULT_NUMERIC) != 0u);

    memset(&d, 0, sizeof d);
    d.config.fault_enabled_mask = FAULT_ADC;
    d.config.bus_protection_enabled = true;
    d.config.bus_min_v = 18.0f;
    d.config.bus_max_v = 60.0f;
    d.sample.frame.bus_v = NAN;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 1000u, 1000u);
    assert((d.faults & FAULT_ADC) != 0u);

    memset(&d, 0, sizeof d);
    d.config.fault_enabled_mask = FAULT_COMMAND;
    d.config.calibration_enabled = false;
    d.config.encoder_calibration_enabled = false;
    d.config.friction_identification_enabled = true;
    d.config.harmonic_reducer_torque_ripple_identification_enabled = false;
    d.command.valid = true;
    d.command.calibrate = true;
    d.command.calibration_kind = 4u;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 1000u, 1000u);
    assert((d.faults & FAULT_COMMAND) == 0u);
    d.command.calibration_kind = 5u;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 2000u, 1000u);
    assert((d.faults & FAULT_COMMAND) != 0u);
    d.reset_pending = true;
    d.command.calibrate = false;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 3000u, 1000u);
    d.config.harmonic_reducer_torque_ripple_identification_enabled = true;
    d.command.calibrate = true;
    d.command.calibration_kind = 5u;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 4000u, 1000u);
    assert((d.faults & FAULT_COMMAND) == 0u);
    d.command.calibration_kind = 6u;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 4500u, 500u);
    assert((d.faults & FAULT_COMMAND) != 0u);
    d.faults = 0u;
    d.command.calibration_kind = 99u;
    fault_update_diagnostics(&d, &(DriveMonitor){0}, 5000u, 1000u);
    assert((d.faults & FAULT_COMMAND) != 0u);
}

static void test_stall_protection(void) {
    const StallCurve empty = {0};
    assert(actuator_stall_validate(&empty));
    assert(actuator_stall_duration_s(&empty, 20.0f) == 0.0f);

    const StallCurve invalid_order = {
        .count = 2u, .current_a = {20.0f, 15.0f}, .duration_s = {5.0f, 10.0f}};
    assert(!actuator_stall_validate(&invalid_order));
    const StallCurve invalid_time = {
        .count = 2u, .current_a = {15.0f, 20.0f}, .duration_s = {5.0f, 10.0f}};
    assert(!actuator_stall_validate(&invalid_time));

    const StallCurve curve = {
        .count = 3u,
        .current_a = {10.0f, 20.0f, 30.0f},
        .duration_s = {2.0f, 1.0f, 0.5f},
    };
    assert(actuator_stall_validate(&curve));
    assert(actuator_stall_duration_s(&curve, 9.9f) == 0.0f);
    assert(fabsf(actuator_stall_duration_s(&curve, 15.0f) - 1.5f) < 1e-5f);
    assert(fabsf(actuator_stall_duration_s(&curve, 40.0f) - 0.5f) < 1e-5f);

    static DriveState d;
    memset(&d, 0, sizeof d);
    d.config.selected_fault_policies = true;
    d.config.fault_enabled_mask = FAULT_STALL;
    d.config.fault_latched_mask = FAULT_STALL;
    d.config.stall_enabled = true;
    d.config.stall_latched = true;
    d.config.stall_curve = curve;
    d.command.valid = true;
    d.command.enable = true;
    d.previous_output.gate_enabled = true;
    d.previous_output.velocity_rad_s = 1.0f;
    d.sample.output.iq_a = 20.0f;

    for (unsigned i = 0u; i < 150u; ++i)
        fault_update_diagnostics(&d, &(DriveMonitor){0}, (i + 1u) * 10000u, 10000u);
    assert((d.policy_faults & FAULT_STALL) == 0u);

    d.previous_output.velocity_rad_s = 0.05f;
    for (unsigned i = 0u; i < 95u; ++i)
        fault_update_diagnostics(&d, &(DriveMonitor){0}, (i + 1u) * 10000u, 10000u);
    assert((d.policy_faults & FAULT_STALL) == 0u);
    for (unsigned i = 0u; i < 10u; ++i)
        fault_update_diagnostics(&d, &(DriveMonitor){0}, (i + 96u) * 10000u, 10000u);
    assert((d.policy_faults & FAULT_STALL) != 0u);
    assert(d.previous_output.error_code == 0x8311u);
    assert((d.previous_output.fault_words[2] & (1u << 6)) != 0u);

    memset(&d, 0, sizeof d);
    d.config.selected_fault_policies = true;
    d.config.fault_enabled_mask = FAULT_STALL;
    d.config.fault_warning_mask = FAULT_STALL;
    d.config.stall_enabled = true;
    d.config.stall_curve = curve;
    d.command.valid = true;
    d.command.enable = true;
    d.previous_output.gate_enabled = true;
    d.previous_output.velocity_rad_s = 0.0f;
    d.sample.output.iq_a = 30.0f;
    for (unsigned i = 0u; i < 60u; ++i)
        fault_update_diagnostics(&d, &(DriveMonitor){0}, (i + 1u) * 10000u, 10000u);
    assert((d.policy_faults & FAULT_STALL) == 0u);
    assert((d.ignored_faults & FAULT_STALL) != 0u);
    assert((d.previous_output.warning_words[2] & (1u << 6)) != 0u);
    assert(d.previous_output.error_code == 0u);
}

static void test_phase_overcurrent_decoupled_margin(void) {
    static DriveState d;
    memset(&d, 0, sizeof d);
    d.config.fault_enabled_mask = FAULT_CURRENT;
    d.config.phase_current_protection_enabled = true;
    d.config.current.current_limit_a = 8.0f;
    d.config.adc_current_scale_a[0] = d.config.adc_current_scale_a[1] =
        d.config.adc_current_scale_a[2] = 165.0f;
    d.config.adc_rail = 0.002f;
    d.previous_output.gate_enabled = true;

    const DriveMonitor within_margin = {.sampled = true,
                                        .bus_min_v = 48.0f,
                                        .bus_max_v = 48.0f,
                                        .adc_min = 0.4f,
                                        .adc_max = 0.6f,
                                        .phase_peak_a = 9.5f};
    fault_update_diagnostics(&d, &within_margin, 1000u, 1000u);
    assert((d.policy_faults & FAULT_CURRENT) == 0u);

    const DriveMonitor over_margin = {.sampled = true,
                                      .bus_min_v = 48.0f,
                                      .bus_max_v = 48.0f,
                                      .adc_min = 0.4f,
                                      .adc_max = 0.6f,
                                      .phase_peak_a = 10.2f};
    fault_update_diagnostics(&d, &over_margin, 2000u, 1000u);
    assert((d.policy_faults & FAULT_CURRENT) != 0u);

    DriveSetpoint ref;
    drive_state_setpoint(&d, &ref);
    assert(fabsf(ref.phase_overcurrent_limit_a - 10.0f) < 1e-4f);
}

static void test_sub_ulp_stall_and_kahan_accumulation(void) {
    static DriveState d;
    memset(&d, 0, sizeof d);
    d.config.fault_enabled_mask = FAULT_STALL;
    d.config.stall_enabled = true;
    d.config.stall_latched = true;
    d.config.stall_curve = (StallCurve){
        .count = 1u,
        .current_a = {10.0f},
        .duration_s = {10000.0f},
    };
    d.command.valid = true;
    d.command.enable = true;
    d.previous_output.gate_enabled = true;
    d.previous_output.velocity_rad_s = 0.0f;
    d.sample.output.iq_a = 15.0f;
    d.stall_accumulator = 0.5f;
    d.stall_accumulator_comp = 0.0f;
    for (unsigned i = 0u; i < 4000u; ++i)
        fault_update_diagnostics(&d, &(DriveMonitor){0}, (i + 1u) * 250u, 250u);
    assert(d.stall_accumulator > 0.50009f);

    d.stall_accumulator = 0.9999f;
    d.stall_accumulator_comp = 0.0f;
    for (unsigned i = 0u; i < 4500u; ++i)
        fault_update_diagnostics(&d, &(DriveMonitor){0}, 2000000u + i * 250u, 250u);
    assert(d.stall_active && (d.policy_faults & FAULT_STALL) != 0u);

    float cal_t = 100.0f;
    float cal_comp = 0.0f;
    for (unsigned i = 0u; i < 10000u; ++i)
        drive_kahan_add(&cal_t, &cal_comp, 1e-6f);
    assert(fabsf(cal_t - 100.01f) < 2e-5f);
}

int main(void) {
    test_fault_word_mapping();
    test_sensorless_software_faults();
    test_encoder_error_sources();
    test_encoder_recalibration_invalidates_electrical_zero();
    test_reason_policies();
    assert(FAULT_SENSORLESS_CONTROL == (1u << 23));
    assert((FAULT_ALL & FAULT_SENSORLESS_CONTROL) != 0u);
    test_fault_categories();
    test_phase_overcurrent_decoupled_margin();
    test_software_overvelocity();
    test_stall_protection();
    test_sub_ulp_stall_and_kahan_accumulation();
    test_nan_and_calibration_kind_guards();
    return 0;
}
