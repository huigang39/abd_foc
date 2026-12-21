#include "byte_order.h"
#include "calibration.h"
#include "host.h"
#include "parameter_internal.h"
#include "parameters.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static DriveCommand issue(HostState *host,
                          HostMailbox *box,
                          const DriveConfig *cfg,
                          const DriveOutput *out,
                          uint16_t control,
                          int8_t mode,
                          uint8_t flags) {
    box->commit += 2;
    box->session = 7;
    box->lease_us = 500000;
    box->request = 1;
    box->controlword = control;
    box->mode = mode;
    box->flags = flags;
    box->reserved = host_request_checksum(box);
    return host_command(host, box, box->commit * 1000u, cfg, out);
}

static void encoder_feedback_during_alignment(void) {
    DriveState drive = {.aligned = true,
                        .encoder_direction = -1.0f,
                        .config.pole_pairs = 14.0f,
                        .electrical_offset_rad = -3.0f};
    assert(isnan(calibration_encoder_angle(&drive)));
    drive.sample.frame.motor_valid = true;
    drive.sample.frame.motor_angle_rad = 0.3f;
    const float initial = calibration_encoder_angle(&drive);
    assert(fabsf(initial + 1.2f) < 1e-5f);
    calibration_stage_alignment(&drive);
    drive.aligned = false;
    drive.calibrating = true;
    drive.calibration_angle_rad = 2.5f;
    drive.sample.angle_rad = 2.5f;
    drive.electrical_offset_rad = 0.1f;
    drive.encoder_direction = 1.0f;
    assert(calibration_encoder_angle(&drive) == initial);
    drive.sample.frame.motor_angle_rad += 0.01f;
    assert(fabsf(calibration_encoder_angle(&drive) - initial + 0.14f) < 1e-5f);
    calibration_commit_alignment(&drive);
    assert(fabsf(calibration_encoder_angle(&drive) - remainderf(4.24f, 6.2831853f)) < 1e-5f);
}

static void review_electrical_zero(bool accept) {
    DriveState drive = {
        .config = {.supported_modes = CONTROL_MODE_ALL,
                   .calibration_enabled = true,
                   .current.current_limit_a = 8.0f},
        .aligned = true,
        .electrical_offset_rad = -3.0f,
        .encoder_direction = -1.0f,
        .output_encoder_direction = -1.0f,
        .output_direction_ready = true,
    };
    Parameters params = {.save_client = -1, .completed_calibrations = 7};
    params.calibration_store.available = true;
    params.calibration_store.readonly = true;
    params.backup_observed[0] = drive.electrical_offset_rad;
    params.backup_observed[1] = params.backup_observed[2] = -1.0f;
    params.backup_observed[3] = params.backup_observed[4] = 1.0f;
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    HostState host;
    HostMailbox box;
    host_init_checked(&host, &box);
    const uint8_t pulses[] = {0, 0, 132, 0, 1, 0};
    for (unsigned i = 0; i < sizeof(pulses); ++i) {
        drive.command = issue(&host, &box, &drive.config, &out, i ? 6 : 0, 9, pulses[i]);
        assert(drive.command.valid);
        if (drive.command.calibrate) {
            drive.calibrating = true;
            calibration_stage_alignment(&drive);
        }
        parameters_backup_service(&params, &drive, !drive.calibrating);
    }
    assert(drive.calibrating && params.review_snapshot_valid && params.review_hold);
    drive.electrical_offset_rad = -2.8f;
    drive.calibrating = false;
    calibration_commit_alignment(&drive);
    drive.command = issue(&host, &box, &drive.config, &out, 6, 9, 0);
    for (unsigned i = 0; i < 10; ++i)
        parameters_backup_service(&params, &drive, true);
    assert(params.review_awaiting && params.backup_calibration_pending && !params.backup_error);
    drive.command = issue(&host, &box, &drive.config, &out, 6, 9, accept ? 130 : 131);
    assert(drive.command.valid);
    parameters_backup_service(&params, &drive, true);
    assert(!params.review_awaiting);
    assert(drive.electrical_offset_rad == (accept ? -2.8f : -3.0f));
    assert(params.backup_calibration_pending == accept);
    assert(params.backup_error == (accept ? 1 : 0));
    assert(params.completed_calibrations == 7);
}

static void review_residual_model(bool accept) {
    DriveState drive = {.config.torque = {.zero_nm = .5f,
                                          .zero.output_step_rad = .00001f,
                                          .residual.model = {-.1f, 50}},
                        .command = {.valid = true, .calibration_hold = true}};
    Parameters p = {.save_client = -1, .store.available = true, .count = 3};
    const uint16_t ids[] = {0x6102, 0x6104, 0x6105};
    for (unsigned i = 0; i < p.count; ++i) {
        p.definitions[i].id = ids[i];
        p.saved[i] = parameter_config_value(&drive.config, ids[i]);
    }
    parameters_backup_service(&p, &drive, true);
    assert(p.review_snapshot_valid);
    drive.torque.zero.active = true;
    parameters_backup_service(&p, &drive, false);
    drive.torque.zero.active = false;
    drive.torque.zero.completed = true;
    drive.config.torque.zero_nm = .25f;
    drive.config.torque.residual.model = (TorqueResidualModel){-.15f, 150};
    drive.torque.residual.direction = -1;
    parameters_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_residual_pending && !p.store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    parameters_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error);
    if (!accept) {
        assert(!p.backup_residual_pending && !p.store.phase && !drive.torque.residual.direction);
        for (unsigned i = 0; i < p.count; ++i)
            assert(parameter_config_value(&drive.config, ids[i]) == p.saved[i]);
        return;
    }
    assert(p.backup_parameter_saving && p.store.phase);
    DriveConfig restored = {0};
    for (unsigned i = 0; i < p.count; ++i) {
        const uint8_t *record =
            parameter_record(p.store.pending, p.store.pending_length, ids[i], 0);
        assert(record && byte_order_read_u32_le(record + 8) == PARAMETER_FLOAT32);
        const float v =
            parameter_float_value(byte_order_read_u32_le(record + PARAMETER_RECORD_HEADER));
        parameter_config_assign(&restored, ids[i], v);
    }
    assert(restored.torque.zero_nm == .25f);
    assert(restored.torque.residual.model.positive_nm == -.15f);
    assert(restored.torque.residual.model.stiffness_nm_rad == 150);
}

static void review_lugre(bool accept) {
    DriveState drive = {.config.torque.friction = {.sigma0_a_rad = 250, .sigma1_a_s_rad = 1},
                        .command = {.valid = true, .calibration_hold = true}};
    Parameters p = {.save_client = -1, .calibration_store.available = true};
    parameters_backup_service(&p, &drive, true);
    drive.config.friction_configured = true;
    drive.friction_table =
        (FrictionTable){.mask = 1, .point = {{26, .2f, .04f, .4f, .4f, .1f, 250, 1}}};
    parameters_backup_service(&p, &drive, true);
    drive.friction_identification.active = true;
    parameters_backup_service(&p, &drive, false);
    drive.friction_identification.active = false;
    drive.friction_identification.completed = true;
    drive.calibration_kind = 4;
    drive.encoder_calibration_progress = (0x5eu << 16) | 1000u;
    drive.friction_table.mask |= 4;
    const float point[] = {64.5f, .3f, .05f, .45f, .44f, .1f, 700, .25f};
    memcpy(drive.friction_table.point[2], point, sizeof(point));
    drive.config.torque.friction.sigma0_a_rad = 700;
    drive.config.torque.friction.sigma1_a_s_rad = .25f;
    parameters_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_friction_pending && !p.calibration_store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    parameters_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error);
    assert(!drive.encoder_calibration_progress);
    if (!accept) {
        assert(!p.backup_friction_pending && !p.calibration_store.phase);
        assert(drive.friction_table.mask == 1 && !drive.friction_table.point[2][FT_SIGMA0]);
        assert(drive.config.torque.friction.sigma0_a_rad == 250);
        assert(drive.config.torque.friction.sigma1_a_s_rad == 1);
        return;
    }
    ParameterStore *store = &p.calibration_store;
    assert(store->phase);
    memcpy(store->data, store->pending, store->pending_length);
    store->length = store->pending_length;
    store->tag = 0x324c4143u;
    store->context = p.backup_context;
    assert(parameter_model_complete(store, 0x6202, 0x620b));
    assert(parameter_value_store(&p, 0x620a) == store);
    for (unsigned id = 0x620a; id <= 0x620b; ++id) {
        const uint8_t *r = parameter_record(store->data, store->length, id, 0);
        assert(r && parameter_float_value(byte_order_read_u32_le(r + PARAMETER_RECORD_HEADER)) ==
                        parameter_config_value(&drive.config, id));
    }
    drive.friction_table = (FrictionTable){0};
    p.completed_calibrations = 0;
    parameters_backup_init(&p, &drive, &drive.config);
    assert(drive.friction_table.mask == 5 && drive.friction_table.point[0][FT_SIGMA0] == 250);
    assert(!memcmp(drive.friction_table.point[2], point, sizeof(point)));
    const uint8_t *partial = parameter_record(store->data, store->length, 0x6227, 0);
    assert(partial);
    store->data[partial - store->data + 16] ^= 1;
    parameters_backup_init(&p, &drive, &drive.config);
    assert(!drive.friction_table.mask && !(p.completed_calibrations & 0xf00));
    const uint8_t *last = parameter_record(store->data, store->length, 0x620b, 0);
    store->data[last - store->data + 16] ^= 1;
    assert(parameter_value_store(&p, 0x6202) == store);
    assert(!parameter_value_store(&p, 0x620a) && !parameter_value_store(&p, 0x620b));
}

static void review_ripple(bool accept) {
    DriveState drive = {.config.torque.harmonic = {.gain = .4f, .limit_nm = 1},
                        .command = {.valid = true, .calibration_hold = true}};
    Parameters p = {.save_client = -1, .calibration_store.available = true};
    parameters_backup_service(&p, &drive, true);
    drive.torque_ripple_identification.active = true;
    parameters_backup_service(&p, &drive, false);
    drive.torque_ripple_identification.active = false;
    drive.torque_ripple_identification.completed = true;
    drive.calibration_kind = 5;
    drive.encoder_calibration_progress = (5u << 16) | 1000u;
    for (unsigned i = 0; i < TORQUE_HARMONIC_ORDERS; ++i) {
        drive.config.torque.harmonic.cosine_nm[i] = .001f * (i + 1);
        drive.config.torque.harmonic.sine_nm[i] = -.002f * (i + 1);
    }
    parameters_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_ripple_pending && !p.calibration_store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    parameters_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error && !drive.encoder_calibration_progress);
    assert(drive.config.torque.harmonic.gain == .4f);
    if (!accept) {
        assert(!p.backup_ripple_pending && !p.calibration_store.phase);
        for (unsigned id = 0x6504; id <= 0x650f; ++id)
            assert(parameter_config_value(&drive.config, id) == 0);
        return;
    }
    ParameterStore *store = &p.calibration_store;
    assert(store->phase);
    memcpy(store->data, store->pending, store->pending_length);
    store->length = store->pending_length;
    store->tag = 0x324c4143u;
    store->context = p.backup_context;
    assert(parameter_model_complete(store, 0x6503, 0x650f));
    DriveConfig restored = {0};
    for (unsigned id = 0x6504; id <= 0x650f; ++id) {
        assert(parameter_value_store(&p, id) == store);
        const uint8_t *r = parameter_record(store->data, store->length, id, 0);
        assert(r);
        parameter_config_assign(
            &restored, id, parameter_float_value(byte_order_read_u32_le(r + 24)));
        assert(parameter_config_value(&restored, id) == parameter_config_value(&drive.config, id));
        assert(parameter_config_value(&restored, id) != 0);
    }
    const uint8_t *last = parameter_record(store->data, store->length, 0x650f, 0);
    store->data[last - store->data + 16] ^= 1;
    assert(parameter_value_store(&p, 0x650b) == store);
    for (unsigned id = 0x650c; id <= 0x650f; ++id)
        assert(!parameter_value_store(&p, id));
}

static void encoder_recalibration_clears_zero_completion(void) {
    DriveState drive = {
        .aligned = true,
        .electrical_offset_rad = -1.6f,
        .encoder_direction = 1.0f,
        .output_encoder_direction = 1.0f,
        .output_direction_ready = true,
        .calibrating = true,
        .calibration_kind = 2u,
    };
    Parameters params = {.save_client = -1, .completed_calibrations = 7};
    params.backup_observed[0] = drive.electrical_offset_rad;
    params.backup_observed[1] = params.backup_observed[2] = 1.0f;
    params.backup_observed[3] = params.backup_observed[4] = 1.0f;
    calibration_stage_alignment(&drive);
    parameters_backup_service(&params, &drive, false);
    drive.aligned = false;
    drive.electrical_offset_rad = 0.0f;
    drive.encoder_calibration_progress = (0x11u << 16) | 1000u;
    calibration_commit_alignment(&drive);
    drive.calibrating = false;
    parameters_backup_service(&params, &drive, true);
    assert((params.completed_calibrations & 1u) == 0u);
    assert((params.completed_calibrations & 2u) != 0u);
    assert(params.backup_calibration_pending);
    assert(!params.review_awaiting);
}

static void log_omits_legacy_uptime_seconds(void) {
    Parameters params = {.save_client = -1, .boot = 3};
    params.fault_store.available = true;
    params.fault_store.tag = UINT32_MAX;
    params.backup_uptime_us = 123456789u;
    parameter_log_init(&params);
    parameter_log_service(&params, true);
    assert(params.fault_store.phase);
    const uint8_t *pending = params.fault_store.pending;
    const uint32_t length = params.fault_store.pending_length;
    assert(!parameter_record(pending, length, 0xa015, 0));
    const uint8_t *uptime = parameter_record(pending, length, 0xa020, 0);
    assert(uptime && byte_order_read_u32_le(uptime + 8) == 4u &&
           byte_order_read_u32_le(uptime + 12) == 8u &&
           byte_order_read_u64_le(uptime + PARAMETER_RECORD_HEADER) == 123456789u);
    assert(parameter_record(pending, length, 0xa016, 0));
    assert(parameter_record(pending, length, 0xa017, 0));
}

int main(void) {
    log_omits_legacy_uptime_seconds();
    encoder_recalibration_clears_zero_completion();
    review_ripple(false);
    review_ripple(true);
    review_lugre(true);
    review_lugre(false);
    encoder_feedback_during_alignment();
    review_electrical_zero(false);
    review_electrical_zero(true);
    review_residual_model(false);
    review_residual_model(true);
    DriveConfig cfg = {.supported_modes = CONTROL_MODE_ALL,
                       .pd_enabled = true,
                       .calibration_enabled = true,
                       .current.current_limit_a = 8.0f};
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    HostState host;
    HostMailbox box;
    cfg.friction_identification_enabled = true;
    for (unsigned i = 0; i <= 4; ++i) {
        host_init_checked(&host, &box);
        assert(issue(&host, &box, &cfg, &out, 0, 9, 0).valid);
        assert(issue(&host, &box, &cfg, &out, 6, 9, 132).calibration_hold);
        DriveCommand cmd = issue(&host, &box, &cfg, &out, 6, 9, 144 + i);
        assert(cmd.valid && cmd.calibrate && cmd.calibration_kind == 4 && !cmd.enable);
        assert(cmd.friction_points == (i ? 1u << (i - 1) : 15u));
    }
    host_init_checked(&host, &box);
    assert(issue(&host, &box, &cfg, &out, 0, 9, 0).valid);
    DriveCommand hold = issue(&host, &box, &cfg, &out, 6, 9, 132);
    assert(hold.valid && hold.calibration_hold && !hold.pd_override && !hold.enable);
    assert(issue(&host, &box, &cfg, &out, 6, 9, 0).calibration_hold);
    DriveCommand zero = issue(&host, &box, &cfg, &out, 6, 9, 1);
    assert(zero.valid && zero.calibrate && zero.calibration_hold);
    out.calibrating = out.gate_enabled = true;
    assert(!issue(&host, &box, &cfg, &out, 6, 9, 130).valid);
    DriveCommand cancel = issue(&host, &box, &cfg, &out, 6, 9, 131);
    assert(cancel.valid && cancel.calibration_discard && !cancel.calibrate && !cancel.enable);
    out.calibrating = out.gate_enabled = false;
    cfg.calibration_enabled = false;
    assert(issue(&host, &box, &cfg, &out, 6, 9, 0).valid);
    assert(issue(&host, &box, &cfg, &out, 6, 9, 131).calibration_discard);
    assert(issue(&host, &box, &cfg, &out, 6, 9, 130).calibration_commit);
    assert(!issue(&host, &box, &cfg, &out, 6, 9, 4).valid);
    assert(issue(&host, &box, &cfg, &out, 6, -128, 4).pd_override);
    assert(!issue(&host, &box, &cfg, &out, 6, -128, 132).pd_override);
    assert(!issue(&host, &box, &cfg, &out, 15, 9, 132).valid);
    puts("calibration review and PD flags passed");
    return 0;
}
