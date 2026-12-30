#include "byte_order.h"
#include "calibration.h"
#include "host.h"
#include "sdo_internal.h"
#include "sdo.h"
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
    SdoService sdo = {.save_client = -1, .completed_calibrations = 7};
    sdo.calibration_store.available = true;
    sdo.calibration_store.readonly = true;
    sdo.backup_observed[0] = drive.electrical_offset_rad;
    sdo.backup_observed[1] = sdo.backup_observed[2] = -1.0f;
    sdo.backup_observed[3] = sdo.backup_observed[4] = 1.0f;
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    HostState host;
    HostMailbox box;
    host_init(&host, &box);
    const uint8_t pulses[] = {0, 0, 132, 0, 1, 0};
    for (unsigned i = 0; i < sizeof(pulses); ++i) {
        drive.command = issue(&host, &box, &drive.config, &out, i ? 6 : 0, 9, pulses[i]);
        assert(drive.command.valid);
        if (drive.command.calibrate) {
            drive.calibrating = true;
            calibration_stage_alignment(&drive);
        }
        sdo_backup_service(&sdo, &drive, !drive.calibrating);
    }
    assert(drive.calibrating && sdo.review_snapshot_valid && sdo.review_hold);
    drive.electrical_offset_rad = -2.8f;
    drive.calibrating = false;
    calibration_commit_alignment(&drive);
    drive.command = issue(&host, &box, &drive.config, &out, 6, 9, 0);
    for (unsigned i = 0; i < 10; ++i)
        sdo_backup_service(&sdo, &drive, true);
    assert(sdo.review_awaiting && sdo.backup_calibration_pending && !sdo.backup_error);
    drive.command = issue(&host, &box, &drive.config, &out, 6, 9, accept ? 130 : 131);
    assert(drive.command.valid);
    sdo_backup_service(&sdo, &drive, true);
    assert(!sdo.review_awaiting);
    assert(drive.electrical_offset_rad == (accept ? -2.8f : -3.0f));
    assert(sdo.backup_calibration_pending == accept);
    assert(sdo.backup_error == (accept ? 1 : 0));
    assert(sdo.completed_calibrations == 7);
}

static void review_residual_model(bool accept) {
    DriveState drive = {.config.torque = {.zero_nm = .5f,
                                          .zero.output_step_rad = .00001f,
                                          .residual.model = {-.1f, 50}},
                        .command = {.valid = true, .calibration_hold = true}};
    SdoService p = {.save_client = -1,
                    .store.available = true,
                    .calibration_store.available = true,
                    .count = 3};
    const uint16_t ids[] = {0xE401, 0xE402, 0xE403};
    for (unsigned i = 0; i < p.count; ++i) {
        p.definitions[i].id = ids[i];
        p.saved[i] = sdo_config_value(&drive.config, ids[i]);
    }
    sdo_backup_service(&p, &drive, true);
    assert(p.review_snapshot_valid);
    drive.torque.zero.active = true;
    sdo_backup_service(&p, &drive, false);
    drive.torque.zero.active = false;
    drive.torque.zero.completed = true;
    drive.config.torque.zero_nm = .25f;
    drive.config.torque.residual.model = (TorqueResidualModel){-.15f, 150};
    drive.torque.residual.direction = -1;
    sdo_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_torque_zero_pending && p.backup_residual_pending &&
           !p.calibration_store.phase && !p.store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    sdo_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error);
    if (!accept) {
        assert(!p.backup_torque_zero_pending && !p.backup_residual_pending &&
               !p.calibration_store.phase && !p.store.phase && !drive.torque.residual.direction);
        for (unsigned i = 0; i < p.count; ++i)
            assert(sdo_config_value(&drive.config, ids[i]) == p.saved[i]);
        return;
    }
    SdoStore *store = &p.calibration_store;
    assert(store->phase && !p.backup_sdo_saving && !p.store.phase);
    memcpy(store->data, store->pending, store->pending_length);
    store->length = store->pending_length;
    store->tag = SDO_CAL_STORE_TAG;
    store->context = p.backup_context;
    assert(sdo_model_complete(store, 0xE401u, 0xE403u));
    assert(sdo_value_store(&p, 0xDF01u) == &p.store);
    DriveConfig restored = {0};
    for (unsigned i = 0; i < p.count; ++i) {
        assert(sdo_value_store(&p, ids[i]) == store);
        const uint8_t *record = sdo_record(store->data, store->length, ids[i], 0);
        assert(record && byte_order_read_u32_le(record + 8) == SDO_TYPE_FLOAT32);
        const float v = sdo_float_value(byte_order_read_u32_le(record + SDO_RECORD_HEADER));
        sdo_config_assign(&restored, ids[i], v);
    }
    assert(restored.torque.zero_nm == .25f);
    assert(restored.torque.residual.model.positive_nm == -.15f);
    assert(restored.torque.residual.model.stiffness_nm_rad == 150);
    p.completed_calibrations = 0;
    sdo_backup_init(&p, &drive, &drive.config);
    assert((p.completed_calibrations & 8u) == 8u);
    const uint8_t *last = sdo_record(store->data, store->length, 0xE403u, 0);
    assert(last);
    store->data[last - store->data + 16] ^= 1;
    assert(sdo_value_store(&p, 0xE401u) == store);
    assert(!sdo_value_store(&p, 0xE402u) && !sdo_value_store(&p, 0xE403u));
    p.completed_calibrations = 0;
    sdo_backup_init(&p, &drive, &drive.config);
    assert((p.completed_calibrations & 8u) == 0u);
    drive.config.torque.zero.output_step_rad = 0;
    p.completed_calibrations = 0;
    sdo_backup_init(&p, &drive, &drive.config);
    assert((p.completed_calibrations & 8u) == 8u);
    store->phase = 0;
    p.backup_torque_zero_pending = false;
    p.backup_residual_pending = false;
    drive.command.calibration_commit = false;
    drive.torque.zero.active = true;
    drive.torque.zero.completed = false;
    sdo_backup_service(&p, &drive, false);
    drive.torque.zero.active = false;
    drive.torque.zero.completed = true;
    drive.config.torque.zero_nm = -.4f;
    sdo_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_torque_zero_pending && !p.backup_residual_pending);
    drive.command.calibration_commit = true;
    sdo_backup_service(&p, &drive, true);
    assert(store->phase && !p.store.phase);
    const uint8_t *zero_only = sdo_record(store->pending, store->pending_length, 0xE401u, 0);
    assert(zero_only &&
           sdo_float_value(byte_order_read_u32_le(zero_only + SDO_RECORD_HEADER)) == -.4f);
    assert(!sdo_record(store->pending, store->pending_length, 0xE402u, 0));
    assert(!sdo_record(store->pending, store->pending_length, 0xE403u, 0));
}

static void review_position_zero_stays_in_parameter_store(void) {
    DriveState drive = {
        .config = {.output_zero_enabled = true, .position_offset_rad = .1f, .torque.zero_nm = .4f},
        .command = {.valid = true, .calibration_hold = true}};
    SdoService p = {
        .save_client = -1, .store.available = true, .calibration_store.available = true};
    sdo_backup_service(&p, &drive, true);
    assert(p.review_snapshot_valid);
    drive.config.position_offset_rad = 1.25f;
    sdo_backup_service(&p, &drive, true);
    assert(p.review_position_zero && p.review_awaiting && !p.store.phase &&
           !p.calibration_store.phase);
    drive.command.calibration_commit = true;
    sdo_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && p.calibration_store.phase && !p.store.phase);
    assert(
        !sdo_record(p.calibration_store.pending, p.calibration_store.pending_length, 0xDF01u, 0));
    assert(
        !sdo_record(p.calibration_store.pending, p.calibration_store.pending_length, 0xE401u, 0));
    p.calibration_store.phase = 0;
    drive.command.calibration_commit = false;
    sdo_backup_service(&p, &drive, true);
    assert(p.backup_sdo_saving && p.store.phase);
    const uint8_t *offset = sdo_record(p.store.pending, p.store.pending_length, 0xDF01u, 0);
    assert(offset && sdo_float_value(byte_order_read_u32_le(offset + SDO_RECORD_HEADER)) == 1.25f);
    assert(!sdo_record(p.store.pending, p.store.pending_length, 0xE401u, 0));
    assert(!sdo_record(p.store.pending, p.store.pending_length, 0xE402u, 0));
    assert(!sdo_record(p.store.pending, p.store.pending_length, 0xE403u, 0));
}

static void review_lugre(bool accept) {
    DriveState drive = {.config.torque.friction = {.sigma0_a_rad = 250, .sigma1_a_s_rad = 1},
                        .command = {.valid = true, .calibration_hold = true}};
    SdoService p = {.save_client = -1, .calibration_store.available = true};
    sdo_backup_service(&p, &drive, true);
    drive.config.friction_configured = true;
    drive.friction_table =
        (FrictionTable){.mask = 1, .point = {{26, .2f, .04f, .4f, .4f, .1f, 250, 1}}};
    sdo_backup_service(&p, &drive, true);
    drive.friction_identification.active = true;
    sdo_backup_service(&p, &drive, false);
    drive.friction_identification.active = false;
    drive.friction_identification.completed = true;
    drive.calibration_kind = 4;
    drive.encoder_calibration_progress = (0x5eu << 16) | 1000u;
    drive.friction_table.mask |= 4;
    const float point[] = {64.5f, .3f, .05f, .45f, .44f, .1f, 700, .25f};
    memcpy(drive.friction_table.point[2], point, sizeof(point));
    drive.config.torque.friction.sigma0_a_rad = 700;
    drive.config.torque.friction.sigma1_a_s_rad = .25f;
    sdo_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_friction_pending && !p.calibration_store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    sdo_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error);
    assert(!drive.encoder_calibration_progress);
    if (!accept) {
        assert(!p.backup_friction_pending && !p.calibration_store.phase);
        assert(drive.friction_table.mask == 1 && !drive.friction_table.point[2][FT_SIGMA0]);
        assert(drive.config.torque.friction.sigma0_a_rad == 250);
        assert(drive.config.torque.friction.sigma1_a_s_rad == 1);
        return;
    }
    SdoStore *store = &p.calibration_store;
    assert(store->phase);
    memcpy(store->data, store->pending, store->pending_length);
    store->length = store->pending_length;
    store->tag = SDO_CAL_STORE_TAG;
    store->context = p.backup_context;
    assert(sdo_model_complete(store, 0xE201u, 0xE209u));
    assert(sdo_value_store(&p, 0xE208u) == store);
    for (unsigned id = 0xE208u; id <= 0xE209u; ++id) {
        const uint8_t *r = sdo_record(store->data, store->length, id, 0);
        assert(r && sdo_float_value(byte_order_read_u32_le(r + SDO_RECORD_HEADER)) ==
                        sdo_config_value(&drive.config, id));
    }
    drive.friction_table = (FrictionTable){0};
    p.completed_calibrations = 0;
    sdo_backup_init(&p, &drive, &drive.config);
    assert(drive.friction_table.mask == 5 && drive.friction_table.point[0][FT_SIGMA0] == 250);
    assert(!memcmp(drive.friction_table.point[2], point, sizeof(point)));
    const uint8_t *partial = sdo_record(store->data, store->length, 0xE231u, 0);
    assert(partial);
    store->data[partial - store->data + 16] ^= 1;
    sdo_backup_init(&p, &drive, &drive.config);
    assert(!drive.friction_table.mask && !(p.completed_calibrations & 0xf00));
    const uint8_t *last = sdo_record(store->data, store->length, 0xE209u, 0);
    store->data[last - store->data + 16] ^= 1;
    assert(sdo_value_store(&p, 0xE201u) == store);
    assert(!sdo_value_store(&p, 0xE208u) && !sdo_value_store(&p, 0xE209u));
}

static void review_ripple(bool accept) {
    DriveState drive = {
        .config.torque.harmonic_reducer_torque_harmonic = {.gain = .4f, .limit_nm = 1},
        .command = {.valid = true, .calibration_hold = true}};
    SdoService p = {.save_client = -1, .calibration_store.available = true};
    sdo_backup_service(&p, &drive, true);
    drive.harmonic_reducer_torque_ripple_identification.active = true;
    sdo_backup_service(&p, &drive, false);
    drive.harmonic_reducer_torque_ripple_identification.active = false;
    drive.harmonic_reducer_torque_ripple_identification.completed = true;
    drive.calibration_kind = 5;
    drive.encoder_calibration_progress = (5u << 16) | 1000u;
    for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS; ++i) {
        drive.config.torque.harmonic_reducer_torque_harmonic.cosine_nm[i] = .001f * (i + 1);
        drive.config.torque.harmonic_reducer_torque_harmonic.sine_nm[i] = -.002f * (i + 1);
    }
    sdo_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_harmonic_reducer_torque_ripple_pending &&
           !p.calibration_store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    sdo_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error && !drive.encoder_calibration_progress);
    assert(drive.config.torque.harmonic_reducer_torque_harmonic.gain == .4f);
    if (!accept) {
        assert(!p.backup_harmonic_reducer_torque_ripple_pending && !p.calibration_store.phase);
        for (unsigned id = 0xE302u; id <= 0xE30du; ++id)
            assert(sdo_config_value(&drive.config, id) == 0);
        return;
    }
    SdoStore *store = &p.calibration_store;
    assert(store->phase);
    memcpy(store->data, store->pending, store->pending_length);
    store->length = store->pending_length;
    store->tag = SDO_CAL_STORE_TAG;
    store->context = p.backup_context;
    assert(sdo_model_complete(store, 0xE301u, 0xE30du));
    DriveConfig restored = {0};
    for (unsigned id = 0xE302u; id <= 0xE30du; ++id) {
        assert(sdo_value_store(&p, id) == store);
        const uint8_t *r = sdo_record(store->data, store->length, id, 0);
        assert(r);
        sdo_config_assign(&restored, id, sdo_float_value(byte_order_read_u32_le(r + 24)));
        assert(sdo_config_value(&restored, id) == sdo_config_value(&drive.config, id));
        assert(sdo_config_value(&restored, id) != 0);
    }
    const uint8_t *last = sdo_record(store->data, store->length, 0xE30du, 0);
    store->data[last - store->data + 16] ^= 1;
    assert(sdo_value_store(&p, 0xE309u) == store);
    for (unsigned id = 0xE30au; id <= 0xE30du; ++id)
        assert(!sdo_value_store(&p, id));
}

static void review_cogging(bool accept) {
    DriveConfig limits = {.friction_configured = true,
                          .cogging_configured = true,
                          .angle_source = ANGLE_ENCODER,
                          .pole_pairs = 7.0f,
                          .ratio = 1.0f,
                          .current = {.resistance_ohm = 0.165f, .current_limit_a = 10.0f},
                          .torque = {.friction = {.gain = 1.0f, .limit_a = 1.0f},
                                     .cogging = {.gain = 0.85f, .limit_a = 1.0f}}};
    DriveState drive = {.config = limits, .command = {.valid = true, .calibration_hold = true}};
    SdoService p = {.save_client = -1, .calibration_store.available = true};
    p.backup_context = sdo_calibration_context(&limits, &limits);
    sdo_backup_service(&p, &drive, true);
    drive.calibrating = true;
    drive.calibration_kind = 4u;
    drive.cogging_identification.active = true;
    sdo_backup_service(&p, &drive, false);
    drive.cogging_identification.active = false;
    drive.cogging_identification.completed = true;
    drive.cogging_captured_this_run = true;
    drive.friction_identification.active = true;
    sdo_backup_service(&p, &drive, false);
    assert(!p.review_awaiting);
    drive.friction_identification.active = false;
    drive.friction_identification.completed = true;
    drive.calibrating = false;
    drive.encoder_calibration_progress = (94u << 16) | 1000u;
    drive.config.torque.friction = (FrictionConfig){.gain = 1.0f,
                                                    .limit_a = 0.5f,
                                                    .coulomb_a = 0.22f,
                                                    .viscous_a_s = 0.03f,
                                                    .transition_rad_s = 0.05f,
                                                    .slew_a_s = 5.0f};
    drive.friction_table = (FrictionTable){
        .mask = 1u << 1,
        .point[1] = {50.2f, 0.22f, 0.03f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f},
    };
    float synth_map[COGGING_MAP_SIZE];
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i)
        synth_map[i] = 0.35f * sinf(6.28318530718f * (float)i / (float)COGGING_MAP_SIZE);
    cogging_quantize_map(&drive.config.torque.cogging, COGGING_DOMAIN_MECHANICAL, synth_map);
    drive.config.torque.cogging.limit_a = 0.4375f;
    sdo_backup_service(&p, &drive, true);
    assert(p.review_awaiting && p.backup_cogging_pending && p.backup_friction_pending &&
           !p.calibration_store.phase);
    drive.command.calibration_commit = accept;
    drive.command.calibration_discard = !accept;
    sdo_backup_service(&p, &drive, true);
    assert(!p.review_awaiting && !p.backup_error && !drive.encoder_calibration_progress);
    assert(drive.config.torque.cogging.gain == 0.85f);
    if (!accept) {
        assert(!p.backup_cogging_pending && !p.backup_friction_pending &&
               !p.calibration_store.phase);
        assert(!drive.config.torque.cogging.valid && !drive.cogging_captured_this_run);
        assert(drive.friction_table.mask == 0u);
        assert((p.completed_calibrations & (16u | COGGING_COMPLETED_BIT)) == 0u);
        return;
    }
    SdoStore *store = &p.calibration_store;
    assert(store->phase);
    const uint32_t expected_bits = 16u | ((1u << 1) << FT_COMPLETED_SHIFT) | COGGING_COMPLETED_BIT;
    assert((p.completed_calibrations & expected_bits) == expected_bits);
    memcpy(store->data, store->pending, store->pending_length);
    store->length = store->pending_length;
    store->tag = SDO_CAL_STORE_TAG;
    store->context = p.backup_context;
    store->flags = 0u;
    DriveState reloaded = {.config = limits};
    reloaded.configured = true;
    SdoService p2 = {
        .save_client = -1, .backup_context = p.backup_context, .calibration_store = *store};
    sdo_backup_init(&p2, &reloaded, &limits);
    assert((p2.completed_calibrations & expected_bits) == expected_bits);
    assert(reloaded.friction_table.mask == (1u << 1));
    assert(reloaded.config.torque.cogging.valid);
    assert(reloaded.config.torque.cogging.domain == COGGING_DOMAIN_MECHANICAL);
    for (unsigned i = 0u; i < COGGING_MAP_SIZE; ++i) {
        assert(reloaded.config.torque.cogging.map_q15[i] == drive.config.torque.cogging.map_q15[i]);
    }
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
    SdoService sdo = {.save_client = -1, .completed_calibrations = 7};
    sdo.backup_observed[0] = drive.electrical_offset_rad;
    sdo.backup_observed[1] = sdo.backup_observed[2] = 1.0f;
    sdo.backup_observed[3] = sdo.backup_observed[4] = 1.0f;
    calibration_stage_alignment(&drive);
    sdo_backup_service(&sdo, &drive, false);
    drive.aligned = false;
    drive.electrical_offset_rad = 0.0f;
    drive.encoder_calibration_progress = (0x11u << 16) | 1000u;
    calibration_commit_alignment(&drive);
    drive.calibrating = false;
    sdo_backup_service(&sdo, &drive, true);
    assert((sdo.completed_calibrations & 1u) == 0u);
    assert((sdo.completed_calibrations & 2u) != 0u);
    assert(sdo.backup_calibration_pending);
    assert(!sdo.review_awaiting);
}

static void log_omits_legacy_uptime_seconds(void) {
    SdoService sdo = {.save_client = -1, .boot = 3};
    sdo.fault_store.available = true;
    sdo.fault_store.tag = UINT32_MAX;
    sdo.backup_uptime_us = 123456789u;
    sdo_log_init(&sdo);
    sdo_log_service(&sdo, true);
    assert(sdo.fault_store.phase);
    const uint8_t *pending = sdo.fault_store.pending;
    const uint32_t length = sdo.fault_store.pending_length;
    assert(!sdo_record(pending, length, 0xa015, 0));
    const uint8_t *uptime = sdo_record(pending, length, 0xF301, 0);
    assert(uptime && byte_order_read_u32_le(uptime + 8) == 4u &&
           byte_order_read_u32_le(uptime + 12) == 8u &&
           byte_order_read_u64_le(uptime + SDO_RECORD_HEADER) == 123456789u);
    assert(sdo_record(pending, length, 0xF302, 0));
    assert(sdo_record(pending, length, 0xF303, 0));
    for (unsigned w = 0u; w < FAULT_WORD_COUNT; ++w) {
        assert(!sdo_record(pending, length, 0xF201u + w, 0));
        assert(!sdo_record(pending, length, 0xF211u + w, 0));
    }

    SdoService seq = {.save_client = -1, .boot = 4};
    seq.fault_store.available = true;
    seq.fault_store.tag = UINT32_MAX;
    sdo_log_init(&seq);
    seq.backup_log_count = 0u;
    DriveState drive = {0};
    drive.previous_output.fault_words[1] = 1u << 0;
    sdo_log_capture(&seq, &drive, 52000u);
    drive.previous_output.fault_words[1] |= 1u << 1;
    sdo_log_capture(&seq, &drive, 53000u);
    drive.previous_output.warning_words[1] = 1u << 4;
    drive.previous_output.faults = FAULT_NUMERIC;
    drive.torque.fault_reason = 5u;
    sdo_log_capture(&seq, &drive, 120000u);
    seq.backup_log_head = (seq.backup_log_head + seq.backup_log_count - 1u) % SDO_LOG_QUEUE;
    seq.backup_log_count = 1u;
    sdo_log_service(&seq, true);
    const uint8_t *wp = seq.fault_store.pending;
    const uint32_t wl = seq.fault_store.pending_length;
    const uint8_t *e1 = sdo_record(wp, wl, 0xF201u, 0);
    const uint8_t *e2 = sdo_record(wp, wl, 0xF202u, 0);
    const uint8_t *e3 = sdo_record(wp, wl, 0xF203u, 0);
    const uint8_t *tq = sdo_record(wp, wl, 0xF204u, 0);
    assert(e1 && byte_order_read_u32_le(e1 + 8) == 7u && byte_order_read_u32_le(e1 + 12) == 12u);
    assert(byte_order_read_u64_le(e1 + SDO_RECORD_HEADER) == 52000u);
    assert((uint16_t)(e1[SDO_RECORD_HEADER + 8] | (e1[SDO_RECORD_HEADER + 9] << 8)) == 32u);
    assert(e1[SDO_RECORD_HEADER + 10] == 0u);
    assert(e2 && byte_order_read_u64_le(e2 + SDO_RECORD_HEADER) == 53000u);
    assert((uint16_t)(e2[SDO_RECORD_HEADER + 8] | (e2[SDO_RECORD_HEADER + 9] << 8)) == 33u);
    assert(e2[SDO_RECORD_HEADER + 10] == 0u);
    assert(e3 && byte_order_read_u64_le(e3 + SDO_RECORD_HEADER) == 120000u);
    assert((uint16_t)(e3[SDO_RECORD_HEADER + 8] | (e3[SDO_RECORD_HEADER + 9] << 8)) == 36u);
    assert(e3[SDO_RECORD_HEADER + 10] == 1u);
    assert(tq && byte_order_read_u32_le(tq + 8) == 3u && byte_order_read_u32_le(tq + 12) == 4u &&
           byte_order_read_u32_le(tq + SDO_RECORD_HEADER) == 5u);
    assert(!sdo_record(wp, wl, 0xF205u, 0));
    assert(!sdo_record(wp, wl, 0xF261u, 0));
    assert(!sdo_record(wp, wl, 0xF262u, 0));

    SdoService op_fail = {.save_client = -1, .boot = 5, .backup_error_code = 0x0603u};
    op_fail.fault_store.available = true;
    op_fail.fault_store.tag = UINT32_MAX;
    op_fail.backup_uptime_us = 250000u;
    sdo_log_init(&op_fail);
    sdo_log_service(&op_fail, true);
    const uint8_t *ep = op_fail.fault_store.pending;
    const uint32_t el = op_fail.fault_store.pending_length;
    const uint8_t *code = sdo_record(ep, el, 0xF201u, 0);
    assert(code && byte_order_read_u32_le(code + 8) == 7u &&
           byte_order_read_u32_le(code + 12) == 12u);
    assert(byte_order_read_u64_le(code + SDO_RECORD_HEADER) == 250000u);
    assert((uint16_t)(code[SDO_RECORD_HEADER + 8] | (code[SDO_RECORD_HEADER + 9] << 8)) == 0x0603u);
    assert(code[SDO_RECORD_HEADER + 10] == 2u);
    assert(!sdo_record(ep, el, 0xF261u, 0));
}

int main(void) {
    log_omits_legacy_uptime_seconds();
    encoder_recalibration_clears_zero_completion();
    review_ripple(false);
    review_ripple(true);
    review_cogging(false);
    review_cogging(true);
    review_lugre(true);
    review_lugre(false);
    encoder_feedback_during_alignment();
    review_electrical_zero(false);
    review_electrical_zero(true);
    review_residual_model(false);
    review_residual_model(true);
    review_position_zero_stays_in_parameter_store();
    DriveConfig cfg = {.supported_modes = CONTROL_MODE_ALL,
                       .pd_enabled = true,
                       .calibration_enabled = true,
                       .current.current_limit_a = 8.0f};
    DriveOutput out = {.offset_ready = true, .alignment_ready = true};
    HostState host;
    HostMailbox box;
    cfg.friction_identification_enabled = true;
    for (unsigned i = 0; i <= FT_POINTS; ++i) {
        host_init(&host, &box);
        assert(issue(&host, &box, &cfg, &out, 0, 9, 0).valid);
        assert(issue(&host, &box, &cfg, &out, 6, 9, 132).calibration_hold);
        DriveCommand cmd = issue(&host, &box, &cfg, &out, 6, 9, 144 + i);
        assert(cmd.valid && cmd.calibrate && cmd.calibration_kind == 4 && !cmd.enable);
        assert(cmd.friction_points == (i ? 1u << (i - 1) : FT_ALL));
    }
    host_init(&host, &box);
    assert(issue(&host, &box, &cfg, &out, 0, 9, 0).valid);
    assert(issue(&host, &box, &cfg, &out, 6, 9, 132).calibration_hold);
    assert(!issue(&host, &box, &cfg, &out, 6, 9, 148).valid);
    host_init(&host, &box);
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
    assert(!issue(&host, &box, &cfg, &out, 6, 9, 133).valid);
    cfg.angle_source = ANGLE_SENSORLESS;
    cfg.sensorless.source = ROTOR_OBSERVER_FLUX;
    cfg.sensorless.startup = 1u;
    cfg.fault_enabled_mask = FAULT_SENSORLESS_CONTROL;
    out.alignment_ready = false;
    out.faults = FAULT_ELECTRICAL_OFFSET;
    host_init(&host, &box);
    assert(issue(&host, &box, &cfg, &out, 0, 9, 0).valid);
    DriveCommand sl_fric = issue(&host, &box, &cfg, &out, 6, 9, 128);
    assert(sl_fric.valid && sl_fric.calibrate && sl_fric.calibration_kind == 4u &&
           sl_fric.sensorless);
    puts("calibration review and PD flags passed");
    return 0;
}
