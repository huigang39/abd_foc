#include "checksum.h"
#include "byte_order.h"
#include "sdo_internal.h"
#include "calibration.h"
#include "event_log.h"
#include <math.h>

static SdoStore *region_store(SdoService *sdo, unsigned region) {
    return region == 0   ? &sdo->store
           : region == 1 ? &sdo->calibration_store
           : region == 2 ? &sdo->fault_store
                         : NULL;
}

static bool
writer_number_versioned(SdoRecordWriter *writer, uint32_t id, float value, uint64_t generation) {
    if (!isfinite(value) || !generation)
        return false;
    uint8_t bytes[4];
    byte_order_write_u32_le(bytes, sdo_float_bits(value));
    return sdo_writer_set(writer, id, 0, SDO_TYPE_FLOAT32, bytes, 4, generation);
}

static bool writer_number(SdoRecordWriter *writer, uint32_t id, float value) {
    return writer_number_versioned(writer, id, value, 1);
}

static uint64_t model_generation(const SdoStore *store, uint32_t first, uint32_t last) {
    uint64_t generation = 1;
    for (uint32_t id = first; id <= last; ++id) {
        const uint8_t *record = sdo_record(store->data, store->length, id, 0);
        if (record) {
            const uint64_t current = byte_order_read_u64_le(record + 16);
            if (current > generation)
                generation = current;
        }
    }
    return generation == UINT64_MAX ? 0 : generation + 1;
}

static bool saved_number(const SdoStore *store, uint32_t id, float *value) {
    const uint8_t *record = sdo_record(store->data, store->length, id, 0);
    if (!record || byte_order_read_u32_le(record + 8) != SDO_TYPE_FLOAT32 ||
        byte_order_read_u32_le(record + 12) != 4)
        return false;
    *value = sdo_float_value(byte_order_read_u32_le(record + 24));
    return isfinite(*value);
}

uint32_t sdo_calibration_context(const DriveConfig *limits, const DriveConfig *config) {
    uint8_t identity[12];
    byte_order_write_u32_le(identity, sdo_float_bits(config->pole_pairs));
    byte_order_write_u32_le(identity + 4, sdo_float_bits(config->ratio));
    byte_order_write_u32_le(identity + 8, sdo_float_bits(limits->current.resistance_ohm));
    return checksum_crc32(identity, sizeof(identity));
}

static void calibration_values(const DriveState *drive, float values[5]) {
    values[0] = drive->electrical_offset_rad;
    values[1] = drive->encoder_direction;
    values[2] = drive->output_encoder_direction;
    values[3] = drive->output_direction_ready ? 1.0f : 0.0f;
    values[4] = drive->aligned ? 1.0f : 0.0f;
}

void sdo_backup_open(SdoService *sdo, const DriveConfig *limits, FlashStorage io) {
    sdo->backup_context = sdo_calibration_context(limits, limits);
    for (unsigned index = 1; index < 3; ++index) {
        FlashStorage selected = {0};
        if (io.select_region)
            (void)io.select_region(io.context, index, &selected);
        selected.acquire = io.acquire;
        selected.release = io.release;
        SdoStore *store = region_store(sdo, index);
        sdo_store_init(store, selected);
        store->access_context = sdo->store.access_context;
        if (!store->generation && store->written_bytes)
            for (unsigned slot = 0; slot < store->slot_count; ++slot)
                if (!store->snapshots[slot].valid &&
                    store->snapshots[slot].problem != SDO_SNAPSHOT_INCOMPLETE)
                    store->readonly = true;
    }
    sdo_log_init(sdo);
}

static void capture_model(SdoService *sdo, const DriveState *drive, bool friction) {
    const uint32_t limit_id = friction ? 0x7102u : 0x7202u;
    const uint32_t model_first = friction ? 0xE201u : 0xE301u;
    float *values =
        friction ? sdo->backup_migrated + 2 : sdo->backup_harmonic_reducer_torque_harmonic;
    const unsigned count = friction ? 10u : 2u + HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS;
    values[0] = sdo_config_value(&drive->config, limit_id);
    for (unsigned i = 1; i < count; ++i)
        values[i] = sdo_config_value(&drive->config, model_first + (i - 1u));
    if (friction) {
        sdo->backup_table = drive->friction_table;
        sdo->backup_friction_pending = true;
    } else
        sdo->backup_harmonic_reducer_torque_ripple_pending = true;
    sdo->backup_calibration_pending = true;
}

static void calibration_saved(SdoService *sdo) {
    for (unsigned i = sdo_lower_bound(sdo, 0xE201u);
         i < sdo->count && sdo->definitions[i].id <= 0xE403u;
         ++i) {
        const uint32_t id = sdo->definitions[i].id;
        if (!sdo_calibration_value(id))
            continue;
        if (id >= 0xE201u && id <= 0xE209u && sdo->backup_friction_pending)
            sdo->saved[i] = sdo->backup_migrated[3 + (id - 0xE201u)];
        else if (id >= 0xE301u && id <= 0xE30du &&
                 sdo->backup_harmonic_reducer_torque_ripple_pending)
            sdo->saved[i] = sdo->backup_harmonic_reducer_torque_harmonic[1 + (id - 0xE301u)];
        else if (id == 0xE401u && sdo->backup_torque_zero_pending)
            sdo->saved[i] = sdo->backup_migrated[1];
        else if (id == 0xE402u && sdo->backup_residual_pending)
            sdo->saved[i] = sdo->backup_residual.positive_nm;
        else if (id == 0xE403u && sdo->backup_residual_pending)
            sdo->saved[i] = sdo->backup_residual.stiffness_nm_rad;
        else
            continue;
        sdo->rejected[i] = false;
        if (sdo->values[i] == sdo->saved[i])
            sdo->edited[i] = false;
    }
    sdo->backup_friction_pending = false;
    sdo->backup_harmonic_reducer_torque_ripple_pending = false;
    sdo->backup_cogging_pending = false;
    sdo->backup_torque_zero_pending = false;
    sdo->backup_residual_pending = false;
}

static bool calibration_id_rejected(const SdoService *sdo, uint32_t first, uint32_t last) {
    for (unsigned i = sdo_lower_bound(sdo, first); i < sdo->count && sdo->definitions[i].id <= last;
         ++i)
        if (sdo_calibration_value(sdo->definitions[i].id) && sdo->rejected[i])
            return true;
    return false;
}

static FrictionTable load_table(const SdoStore *store, unsigned mask) {
    FrictionTable table = {0};
    if (!mask || !sdo_model_complete(store, 0xE201u, 0xE209u))
        return table;
    const uint8_t *base = sdo_record(store->data, store->length, 0xE201u, 0);
    const uint64_t generation = byte_order_read_u64_le(base + 16);
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        if (!(mask & (1u << i)))
            continue;
        for (unsigned j = 0; j < FT_FIELDS; ++j) {
            const uint32_t id = 0xE211u + i * 0x10u + j;
            const uint8_t *record = sdo_record(store->data, store->length, id, 0);
            if (!record || byte_order_read_u64_le(record + 16) != generation ||
                !saved_number(store, id, &table.point[i][j]))
                return (FrictionTable){0};
        }
        if (!friction_point_valid(table.point[i], i))
            return (FrictionTable){0};
    }
    table.mask = mask;
    return table;
}

static bool load_cogging(const SdoStore *store, CoggingConfig *out) {
    if (!store || !out)
        return false;
    const uint8_t *r_dom = sdo_record(store->data, store->length, 0xE501u, 0u);
    const uint8_t *r_scale = sdo_record(store->data, store->length, 0xE502u, 0u);
    const uint8_t *r_blob = sdo_record(store->data, store->length, 0xE503u, 0u);
    if (!r_dom || !r_scale || !r_blob)
        return false;
    const uint64_t gen = byte_order_read_u64_le(r_dom + 16);
    if (gen < 2u || byte_order_read_u64_le(r_scale + 16) != gen ||
        byte_order_read_u64_le(r_blob + 16) != gen)
        return false;
    if (byte_order_read_u32_le(r_blob + 8) != SDO_TYPE_CURVE ||
        byte_order_read_u32_le(r_blob + 12) != COGGING_MAP_SIZE * 2u)
        return false;
    float domain_f = 0.0f, scale_a = 0.0f;
    if (!saved_number(store, 0xE501u, &domain_f) || !saved_number(store, 0xE502u, &scale_a))
        return false;
    if (domain_f != (float)COGGING_DOMAIN_MECHANICAL &&
        domain_f != (float)COGGING_DOMAIN_ELECTRICAL)
        return false;
    return cogging_unpack_q15(out, (uint8_t)domain_f, scale_a, r_blob + SDO_RECORD_HEADER);
}

void sdo_backup_init(SdoService *sdo, DriveState *drive, const DriveConfig *limits) {
    SdoStore *store = &sdo->calibration_store;
    float values[5] = {0};
    bool valid = false;
    if (store->tag == SDO_CAL_STORE_TAG) {
        valid = store->context == sdo->backup_context && !(store->flags & ~3u);
        for (unsigned i = 0; i < 3; ++i)
            valid = saved_number(store, 0xE101u + i, &values[i]) && valid;
        values[3] = (store->flags & 2u) ? 1.0f : 0.0f;
        values[4] = (store->flags & 1u) ? 1.0f : 0.0f;
    }
    if (store->tag != UINT32_MAX && store->tag != SDO_CAL_STORE_TAG)
        store->readonly = true;
    if (valid && values[4] == 1.0f) {
        (void)calibration_restore_alignment(drive, values[0], values[1], values[2], values[3]);
        sdo->completed_calibrations |= 1u;
    }
    float saved_mask = 0.0f;
    if (valid && saved_number(store, 0xE001u, &saved_mask) && saved_mask >= 0.0f &&
        saved_mask <= 65535.0f) {
        sdo->completed_calibrations |= (uint32_t)saved_mask;
    }
    if (!drive->aligned)
        sdo->completed_calibrations &= ~1u;
    if (!valid || !sdo_value_store(sdo, 0xE401u) ||
        calibration_id_rejected(sdo, 0xE401u, 0xE401u) ||
        (limits->torque.zero.output_step_rad > 0 &&
         (!sdo_value_store(sdo, 0xE402u) || calibration_id_rejected(sdo, 0xE401u, 0xE403u))))
        sdo->completed_calibrations &= ~8u;
    const unsigned raw_points = (sdo->completed_calibrations >> FT_COMPLETED_SHIFT) & 0xfu;
    const unsigned points = (raw_points & ~FT_ALL) ? 0u : raw_points;
    sdo->completed_calibrations &= ~(0xfu << FT_COMPLETED_SHIFT);
    drive->friction_table = (FrictionTable){0};
    if (valid && limits->friction_configured && store->tag == SDO_CAL_STORE_TAG &&
        (sdo->completed_calibrations & 16u))
        drive->friction_table = load_table(store, points);
    sdo->completed_calibrations |= (uint32_t)drive->friction_table.mask << FT_COMPLETED_SHIFT;
    drive->config.torque.cogging.valid = false;
    drive->config.torque.cogging.domain = COGGING_DOMAIN_NONE;
    drive->config.torque.cogging.scale_a = 0.0f;
    memset(drive->config.torque.cogging.map_q15, 0, sizeof(drive->config.torque.cogging.map_q15));
    if (valid && limits->cogging_configured && store->tag == SDO_CAL_STORE_TAG &&
        (sdo->completed_calibrations & COGGING_COMPLETED_BIT)) {
        if (load_cogging(store, &drive->config.torque.cogging)) {
            if (limits->angle_source == ANGLE_SENSORLESS &&
                drive->config.torque.cogging.domain != COGGING_DOMAIN_ELECTRICAL) {
                drive->config.torque.cogging.valid = false;
                drive->config.torque.cogging.domain = COGGING_DOMAIN_NONE;
                drive->config.torque.cogging.scale_a = 0.0f;
                memset(drive->config.torque.cogging.map_q15,
                       0,
                       sizeof(drive->config.torque.cogging.map_q15));
            }
        }
    }
    if (!drive->config.torque.cogging.valid)
        sdo->completed_calibrations &= ~COGGING_COMPLETED_BIT;
    calibration_values(drive, sdo->backup_observed);
}

void sdo_backup_poll(SdoService *sdo) {
    if (sdo->backup_sdo_saving) {
        const int result = sdo_store_poll(&sdo->store);
        if (result) {
            sdo->backup_sdo_saving = false;
            sdo->backup_error = result < 0 ? 3u : 0u;
            event_log_record_fg((uint8_t)EVENT_KIND_STORAGE_RESULT,
                                result > 0 ? (uint8_t)EVENT_LEVEL_INFO : (uint8_t)EVENT_LEVEL_ERROR,
                                (uint8_t)EVENT_STORE_SDO,
                                sdo->diagnostics[1],
                                (uint32_t)(result > 0 ? 1u : 0u) | ((uint32_t)EVENT_STORE_SDO << 8),
                                sdo->store.written_bytes);
            if (result > 0) {
                if (sdo->backup_sdo_pending) {
                    const unsigned idx = sdo_find_entry(sdo, 0xDF01u);
                    if (idx < sdo->count) {
                        sdo->saved[idx] = sdo->backup_migrated[0];
                        if (sdo->values[idx] == sdo->saved[idx])
                            sdo->edited[idx] = false;
                    }
                }
                if (!sdo->backup_friction_pending && sdo->backup_friction_limit_pending) {
                    const unsigned idx = sdo_find_entry(sdo, 0x7102u);
                    if (idx < sdo->count) {
                        sdo->saved[idx] = sdo->backup_migrated[2];
                        if (sdo->values[idx] == sdo->saved[idx])
                            sdo->edited[idx] = false;
                    }
                }
                if (!sdo->backup_harmonic_reducer_torque_ripple_pending &&
                    sdo->backup_harmonic_reducer_torque_ripple_limit_pending) {
                    const unsigned idx = sdo_find_entry(sdo, 0x7202u);
                    if (idx < sdo->count) {
                        sdo->saved[idx] = sdo->backup_harmonic_reducer_torque_harmonic[0];
                        if (sdo->values[idx] == sdo->saved[idx])
                            sdo->edited[idx] = false;
                    }
                }
                if (!sdo->backup_cogging_pending && sdo->backup_cogging_limit_pending) {
                    const unsigned idx = sdo_find_entry(sdo, 0x7104u);
                    if (idx < sdo->count) {
                        sdo->saved[idx] = sdo->backup_cogging.limit_a;
                        if (sdo->values[idx] == sdo->saved[idx])
                            sdo->edited[idx] = false;
                    }
                }
                sdo->backup_sdo_pending = false;
                if (!sdo->backup_friction_pending)
                    sdo->backup_friction_limit_pending = false;
                if (!sdo->backup_harmonic_reducer_torque_ripple_pending)
                    sdo->backup_harmonic_reducer_torque_ripple_limit_pending = false;
                if (!sdo->backup_cogging_pending)
                    sdo->backup_cogging_limit_pending = false;
            }
        }
        return;
    }
    if (sdo->calibration_store.phase) {
        const int result = sdo_store_poll(&sdo->calibration_store);
        if (result) {
            sdo->backup_error = result < 0 ? 1u : 0u;
            event_log_record_fg((uint8_t)EVENT_KIND_STORAGE_RESULT,
                                result > 0 ? (uint8_t)EVENT_LEVEL_INFO : (uint8_t)EVENT_LEVEL_ERROR,
                                (uint8_t)EVENT_STORE_CALIBRATION,
                                sdo->diagnostics[1],
                                (uint32_t)(result > 0 ? 1u : 0u) |
                                    ((uint32_t)EVENT_STORE_CALIBRATION << 8),
                                sdo->calibration_store.written_bytes);
            if (result > 0)
                calibration_saved(sdo);
            else
                sdo->backup_calibration_pending = true;
        }
        return;
    }
    sdo_log_poll(sdo);
}

void sdo_backup_service(SdoService *sdo, DriveState *drive, bool disabled) {
    calibration_settle_alignment(drive);
    if (drive->command.valid) {
        if (drive->command.calibration_hold)
            sdo->review_hold = true;
        sdo->review_commit_pending |= drive->command.calibration_commit;
        sdo->review_discard_pending |= drive->command.calibration_discard;
    }
    const uint32_t now = sdo->diagnostics[1];
    sdo_log_capture(sdo, drive, now);
    const bool encoder_done = sdo->calibration_seen && !drive->calibrating &&
                              !drive->calibration_error && drive->calibration_kind >= 1u &&
                              drive->calibration_kind <= 3u &&
                              (drive->encoder_calibration_progress & 0xffffu) == 1000u;
    if (encoder_done) {
        if (drive->calibration_kind == 1u || drive->calibration_kind == 2u) {
            sdo->completed_calibrations |= 2u;
            sdo->completed_calibrations &= ~1u;
        }
        if (drive->calibration_kind == 1u || drive->calibration_kind == 3u)
            sdo->completed_calibrations |= 4u;
        sdo->backup_calibration_pending = true;
    }
    const bool motor_calibrated =
        encoder_done && (drive->calibration_kind == 1u || drive->calibration_kind == 2u);
    const bool direction_changed = drive->aligned && !drive->calibrating &&
                                   drive->encoder_direction != sdo->backup_observed[1];
    const bool output_calibrated =
        encoder_done && (drive->calibration_kind == 1u || drive->calibration_kind == 3u);
    const bool output_direction_changed =
        !drive->calibrating && drive->output_direction_ready &&
        drive->output_encoder_direction != sdo->backup_observed[2] && sdo->backup_observed[3] != 0;
    if (drive->config.harmonic_reducer_torque_harmonic_configured &&
        (motor_calibrated || direction_changed)) {
        memset(drive->config.torque.harmonic_reducer_torque_harmonic.cosine_nm,
               0,
               sizeof(drive->config.torque.harmonic_reducer_torque_harmonic.cosine_nm));
        memset(drive->config.torque.harmonic_reducer_torque_harmonic.sine_nm,
               0,
               sizeof(drive->config.torque.harmonic_reducer_torque_harmonic.sine_nm));
        sdo->completed_calibrations &= ~32u;
        capture_model(sdo, drive, false);
    } else if (drive->config.harmonic_reducer_torque_harmonic_configured &&
               (output_calibrated || output_direction_changed)) {
        drive->config.torque.harmonic_reducer_torque_harmonic
            .cosine_nm[HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND] = 0;
        drive->config.torque.harmonic_reducer_torque_harmonic
            .sine_nm[HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND] = 0;
        sdo->completed_calibrations &= ~32u;
        capture_model(sdo, drive, false);
    }
    if (drive->config.cogging_configured &&
        drive->config.torque.cogging.domain == COGGING_DOMAIN_MECHANICAL &&
        (motor_calibrated || direction_changed)) {
        memset(
            drive->config.torque.cogging.map_q15, 0, sizeof(drive->config.torque.cogging.map_q15));
        drive->config.torque.cogging.valid = false;
        drive->config.torque.cogging.domain = COGGING_DOMAIN_NONE;
        drive->config.torque.cogging.scale_a = 0.0f;
        sdo->completed_calibrations &= ~COGGING_COMPLETED_BIT;
        sdo->backup_cogging = drive->config.torque.cogging;
        sdo->backup_cogging_pending = true;
        sdo->backup_calibration_pending = true;
    }
    if (sdo->calibration_seen && !drive->calibrating && !drive->calibration_error &&
        drive->aligned && drive->calibration_backup.committed) {
        sdo->completed_calibrations |= 1u;
        sdo->backup_calibration_pending = true;
        if (sdo->review_hold && !encoder_done)
            sdo->review_awaiting = true;
    }
    sdo->calibration_seen = drive->calibrating && drive->calibration_kind < 4u;
    if (sdo->torque_zero_seen && !drive->torque.zero.active && drive->torque.zero.completed) {
        sdo->completed_calibrations |= 8u;
        sdo->backup_migrated[1] = drive->config.torque.zero_nm;
        sdo->backup_torque_zero_pending = true;
        sdo->backup_residual = drive->config.torque.residual.model;
        sdo->backup_residual_pending = drive->config.torque.zero.output_step_rad > 0;
        sdo->backup_calibration_pending = true;
        if (sdo->review_hold)
            sdo->review_awaiting = true;
    }
    sdo->torque_zero_seen = drive->torque.zero.active;
    const bool friction_cal_running = (drive->calibrating && drive->calibration_kind == 4u) ||
                                      drive->friction_identification.active ||
                                      drive->cogging_identification.active;
    if (sdo->friction_seen && !friction_cal_running && !drive->calibration_error) {
        bool staged_any = false;
        if (drive->config.friction_configured && drive->friction_identification.completed) {
            sdo->completed_calibrations &= ~(0xfu << FT_COMPLETED_SHIFT);
            sdo->completed_calibrations |=
                16u | ((uint32_t)drive->friction_table.mask << FT_COMPLETED_SHIFT);
            capture_model(sdo, drive, true);
            sdo->backup_friction_limit_pending = true;
            staged_any = true;
        }
        if (drive->config.cogging_configured && drive->cogging_captured_this_run &&
            drive->config.torque.cogging.valid) {
            sdo->completed_calibrations |= COGGING_COMPLETED_BIT;
            sdo->backup_cogging = drive->config.torque.cogging;
            sdo->backup_cogging_pending = true;
            sdo->backup_cogging_limit_pending = true;
            sdo->backup_calibration_pending = true;
            staged_any = true;
        }
        if (staged_any && sdo->review_hold)
            sdo->review_awaiting = true;
    }
    sdo->friction_seen = friction_cal_running;
    if (sdo->harmonic_reducer_torque_ripple_seen &&
        !drive->harmonic_reducer_torque_ripple_identification.active &&
        drive->harmonic_reducer_torque_ripple_identification.completed) {
        sdo->completed_calibrations |= 32u;
        capture_model(sdo, drive, false);
        if (drive->config.torque.sensor_enabled &&
            (!drive->config.torque.zero_enabled || !drive->config.torque.zero.output_step_rad)) {
            sdo->backup_migrated[1] = drive->config.torque.zero_nm;
            sdo->backup_torque_zero_pending = true;
        }
        sdo->backup_harmonic_reducer_torque_ripple_limit_pending = true;
        if (sdo->review_hold)
            sdo->review_awaiting = true;
    }
    sdo->harmonic_reducer_torque_ripple_seen =
        drive->harmonic_reducer_torque_ripple_identification.active;
    if (!drive->calibrating && !drive->torque.zero.active) {
        float values[5];
        calibration_values(drive, values);
        if (memcmp(values, sdo->backup_observed, sizeof(values))) {
            sdo->backup_calibration_pending = true;
            if (sdo->review_hold && !encoder_done)
                sdo->review_awaiting = true;
            memcpy(sdo->backup_observed, values, sizeof(values));
        }
    }
    if (sdo->review_hold && sdo->review_snapshot_valid && !sdo->review_awaiting &&
        !drive->position_zero_requested &&
        drive->config.position_offset_rad != sdo->review_position_offset_rad) {
        sdo->review_position_zero = true;
        sdo->review_awaiting = true;
    }
    if ((sdo->review_commit_pending || sdo->review_discard_pending) && sdo->review_awaiting &&
        !drive->calibrating && !drive->torque.zero.active) {
        if (drive->calibration_kind == 4u || drive->calibration_kind == 5u)
            drive->encoder_calibration_progress = 0;
        else if (!drive->calibration_kind)
            drive->calibration_cycles = 0;
    }
    if (sdo->review_discard_pending) {
        sdo->review_discard_pending = false;
        sdo->review_commit_pending = false;
        if (sdo->review_awaiting && sdo->review_snapshot_valid) {
            sdo->review_awaiting = false;
            sdo->review_position_zero = false;
            sdo->backup_calibration_pending = false;
            sdo->backup_friction_pending = false;
            sdo->backup_harmonic_reducer_torque_ripple_pending = false;
            sdo->backup_cogging_pending = false;
            sdo->backup_torque_zero_pending = false;
            sdo->backup_residual_pending = false;
            sdo->backup_friction_limit_pending = false;
            sdo->backup_harmonic_reducer_torque_ripple_limit_pending = false;
            sdo->backup_cogging_limit_pending = false;
            sdo->backup_sdo_pending = false;
            drive->config.torque.friction = sdo->review_friction;
            drive->friction_table = sdo->review_table;
            drive->thermal.finished = 0;
            drive->cogging_captured_this_run = false;
            drive->config.torque.harmonic_reducer_torque_harmonic =
                sdo->review_harmonic_reducer_torque_harmonic;
            drive->config.torque.cogging = sdo->review_cogging;
            if (drive->config.position_offset_rad != sdo->review_position_offset_rad) {
                drive->config.position_offset_rad = sdo->review_position_offset_rad;
                drive->position_origin_ready = false;
            }
            drive->config.torque.zero_nm = sdo->review_zero_nm;
            drive->config.torque.residual.model = sdo->review_residual;
            drive->torque.residual = (TorqueResidualState){0};
            drive->electrical_offset_rad = sdo->review_alignment[0];
            drive->encoder_direction = sdo->review_alignment[1];
            drive->output_encoder_direction = sdo->review_alignment[2];
            drive->output_direction_ready = sdo->review_alignment[3] == 1.0f;
            drive->aligned = sdo->review_alignment[4] == 1.0f;
            drive->faults =
                (drive->faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) | sdo->review_faults;
            drive->policy_faults = (drive->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) |
                                   sdo->review_policy_faults;
            drive->calibration_backup.staged = false;
            drive->calibration_backup.committed = false;
            memcpy(sdo->backup_observed, sdo->review_alignment, sizeof(sdo->backup_observed));
            sdo->completed_calibrations = sdo->review_completed;
            for (unsigned i = 0; i < sdo->count; ++i) {
                const SdoDefinition *def = &sdo->definitions[i];
                if (def->flags & SDO_FLAG_READ_ONLY)
                    continue;
                const float v = sdo_config_value(&drive->config, def->id);
                if (v == sdo->observed[i])
                    continue;
                sdo->values[i] = sdo->observed[i] = v;
                sdo->edited[i] = v != sdo->saved[i];
            }
            if (sdo->revision < UINT32_MAX)
                sdo->revision++;
        }
    }
    if (sdo->review_commit_pending) {
        sdo->review_commit_pending = false;
        if (sdo->review_awaiting) {
            if (sdo->review_position_zero) {
                sdo->review_position_zero = false;
                sdo->review_position_offset_rad = drive->config.position_offset_rad;
                sdo->backup_migrated[0] = drive->config.position_offset_rad;
                sdo->backup_sdo_pending = true;
                sdo->completed_calibrations |= 64u;
                sdo->backup_calibration_pending = true;
            }
            sdo->review_awaiting = false;
        }
    }
    if (!drive->calibrating && !drive->torque.zero.active && !drive->position_zero_requested &&
        !drive->command.calibrate && !drive->command.zero_torque && !drive->command.zero_position &&
        !sdo->review_awaiting && !sdo->backup_calibration_pending && !sdo->backup_sdo_pending &&
        !sdo->backup_friction_limit_pending &&
        !sdo->backup_harmonic_reducer_torque_ripple_limit_pending &&
        !sdo->backup_cogging_limit_pending && !sdo->backup_sdo_saving &&
        !sdo->calibration_store.phase) {
        sdo->review_friction = drive->config.torque.friction;
        sdo->review_table = drive->friction_table;
        sdo->review_harmonic_reducer_torque_harmonic =
            drive->config.torque.harmonic_reducer_torque_harmonic;
        sdo->review_cogging = drive->config.torque.cogging;
        sdo->review_position_offset_rad = drive->config.position_offset_rad;
        sdo->review_zero_nm = drive->config.torque.zero_nm;
        sdo->review_residual = drive->config.torque.residual.model;
        calibration_values(drive, sdo->review_alignment);
        sdo->review_faults = drive->faults & FAULT_ELECTRICAL_OFFSET;
        sdo->review_policy_faults = drive->policy_faults & FAULT_ELECTRICAL_OFFSET;
        sdo->review_completed = sdo->completed_calibrations;
        sdo->review_snapshot_valid = true;
    }
    if (sdo->review_awaiting)
        return;
    if (sdo->save_client >= 0 || sdo->external_save)
        return;
    if (sdo->backup_sdo_saving || sdo->calibration_store.phase || sdo->fault_store.phase) {
        sdo_backup_poll(sdo);
        return;
    }
    if (!disabled) {
        if (sdo->backup_log_preparing && !drive->sample.output.gate_enabled &&
            !drive->command.enable && !drive->command.calibrate && !drive->calibrating &&
            !drive->torque.zero.active)
            sdo_log_service(sdo, true);
        return;
    }
    uint32_t length = 0;
    if (sdo->backup_calibration_pending && sdo->calibration_store.available) {
        SdoStore *store = &sdo->calibration_store;
        if (store->readonly || store->failed) {
            sdo->backup_error = 1;
            return;
        }
        for (uint32_t offset = 0; offset < store->length;) {
            const uint8_t *record = store->data + offset;
            const uint32_t id = byte_order_read_u32_le(record);
            const uint32_t bytes = SDO_RECORD_HEADER + byte_order_read_u32_le(record + 12);
            const bool replaced =
                id == 0xE001u ||
                (id >= 0xE211u && id <= 0xE248u &&
                 (sdo->backup_friction_pending || store->context != sdo->backup_context)) ||
                (id >= 0xE501u && id <= 0xE503u &&
                 (sdo->backup_cogging_pending || store->context != sdo->backup_context)) ||
                ((id == 0xE402u || id == 0xE403u) && sdo->backup_torque_zero_pending &&
                 !sdo->backup_residual_pending) ||
                (sdo_calibration_value(id) && store->context != sdo->backup_context);
            if (!replaced) {
                memcpy(sdo->buffer + length, record, bytes);
                length += bytes;
            }
            offset += bytes;
        }
        float values[5];
        calibration_values(drive, values);
        SdoRecordWriter writer;
        bool valid = sdo_writer_open(&writer, sdo->buffer, length);
        if (valid && sdo->backup_friction_pending) {
            const uint64_t generation = model_generation(store, 0xE201u, 0xE209u);
            for (unsigned i = 1; i < 10; ++i)
                valid = writer_number_versioned(
                            &writer, 0xE201u + (i - 1u), sdo->backup_migrated[2 + i], generation) &&
                        valid;
            const FrictionTable *table = &sdo->backup_table;
            for (unsigned i = 0; i < FT_POINTS; ++i) {
                if (!(table->mask & (1u << i)))
                    continue;
                valid = valid && friction_point_valid(table->point[i], i);
                for (unsigned j = 0; j < FT_FIELDS; ++j)
                    valid = valid &&
                            writer_number_versioned(
                                &writer, 0xE211u + i * 0x10u + j, table->point[i][j], generation);
            }
        }
        if (valid && sdo->backup_harmonic_reducer_torque_ripple_pending) {
            const uint64_t generation = model_generation(store, 0xE301u, 0xE30du);
            for (unsigned i = 1; i < 2u + HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS; ++i)
                valid = writer_number_versioned(&writer,
                                                0xE301u + (i - 1u),
                                                sdo->backup_harmonic_reducer_torque_harmonic[i],
                                                generation) &&
                        valid;
        }
        if (valid && sdo->backup_cogging_pending && sdo->backup_cogging.valid) {
            const uint64_t generation = model_generation(store, 0xE501u, 0xE503u);
            uint8_t packed_q15[COGGING_MAP_SIZE * 2u];
            float scale_a = 0.0f;
            cogging_pack_q15(&sdo->backup_cogging, packed_q15, &scale_a);
            valid = writer_number_versioned(
                        &writer, 0xE501u, (float)sdo->backup_cogging.domain, generation) &&
                    writer_number_versioned(&writer, 0xE502u, scale_a, generation) &&
                    sdo_writer_set(&writer,
                                   0xE503u,
                                   0u,
                                   SDO_TYPE_CURVE,
                                   packed_q15,
                                   sizeof(packed_q15),
                                   generation) &&
                    valid;
        }
        if (valid && sdo->backup_torque_zero_pending) {
            const uint64_t generation = model_generation(store, 0xE401u, 0xE403u);
            valid =
                writer_number_versioned(&writer, 0xE401u, sdo->backup_migrated[1], generation) &&
                valid;
            if (sdo->backup_residual_pending)
                valid = writer_number_versioned(
                            &writer, 0xE402u, sdo->backup_residual.positive_nm, generation) &&
                        writer_number_versioned(
                            &writer, 0xE403u, sdo->backup_residual.stiffness_nm_rad, generation) &&
                        valid;
        }
        if (drive->aligned)
            sdo->completed_calibrations |= 1u;
        else
            sdo->completed_calibrations &= ~1u;
        valid = valid &&
                writer_number(&writer, 0xE001u, (float)(sdo->completed_calibrations & 0xffffu));
        for (unsigned i = 0; i < 3; ++i)
            valid = valid && writer_number(&writer, 0xE101u + i, values[i]);
        length = writer.size;
        const uint32_t flags =
            (drive->aligned ? 1u : 0u) | (drive->output_direction_ready ? 2u : 0u);
        if (!valid ||
            !sdo_store_begin_tagged(
                store, sdo->buffer, length, SDO_CAL_STORE_TAG, sdo->backup_context, flags)) {
            sdo->backup_error = 1;
            return;
        }
        sdo->backup_calibration_pending = false;
        if (!store->phase)
            calibration_saved(sdo);
        return;
    }
    if (sdo->backup_sdo_pending ||
        ((!sdo->backup_friction_pending && sdo->backup_friction_limit_pending) ||
         (!sdo->backup_harmonic_reducer_torque_ripple_pending &&
          sdo->backup_harmonic_reducer_torque_ripple_limit_pending) ||
         (!sdo->backup_cogging_pending && sdo->backup_cogging_limit_pending))) {
        SdoStore *store = &sdo->store;
        if (!store->available || store->readonly || store->failed) {
            sdo->backup_error = 3;
            return;
        }
        length = sdo_snapshot_copy(sdo, sdo->buffer);
        SdoRecordWriter writer;
        bool valid = sdo_writer_open(&writer, sdo->buffer, length);
        if (valid && sdo->backup_sdo_pending)
            valid = !drive->config.output_zero_enabled ||
                    writer_number(&writer, 0xDF01u, sdo->backup_migrated[0]);
        if (valid && !sdo->backup_friction_pending && sdo->backup_friction_limit_pending)
            valid = writer_number(&writer, 0x7102u, sdo->backup_migrated[2]);
        if (valid && !sdo->backup_harmonic_reducer_torque_ripple_pending &&
            sdo->backup_harmonic_reducer_torque_ripple_limit_pending)
            valid =
                writer_number(&writer, 0x7202u, sdo->backup_harmonic_reducer_torque_harmonic[0]);
        if (valid && !sdo->backup_cogging_pending && sdo->backup_cogging_limit_pending)
            valid = writer_number(&writer, 0x7104u, sdo->backup_cogging.limit_a);
        length = writer.size;
        if (!valid || !sdo_store_begin(store, sdo->buffer, length)) {
            sdo->backup_error = 3;
            return;
        }
        sdo->backup_sdo_saving = true;
        return;
    }
    sdo_log_service(sdo, true);
}

void sdo_backup_response(SdoService *sdo, uint32_t response[64], const uint32_t request[16]) {
    response[59] = 0x314a4b42u;
    response[60] = sdo->backup_error | (sdo->store.available ? 0x100u : 0u) |
                   (sdo->calibration_store.available ? 0x200u : 0u) |
                   (sdo->fault_store.available ? 0x400u : 0u) |
                   (sdo->calibration_store.readonly ? 0x800u : 0u) |
                   (sdo->fault_store.readonly ? 0x1000u : 0u) |
                   ((sdo->completed_calibrations & 0xffffu) << 16);
    response[61] = (uint32_t)sdo->calibration_store.generation;
    response[62] = (uint32_t)sdo->fault_store.generation;
    for (unsigned index = 1; index < 3; ++index) {
        SdoStore *store = region_store(sdo, index);
        SdoFlashUsage usage;
        if (store->available)
            response[52 + 3 * index] =
                sdo_store_usage(store, &usage) ? usage.written_bytes : UINT32_MAX;
    }
    if (response[1] != SDO_OK ||
        (request[2] != SDO_OP_HISTORY && request[2] != SDO_OP_HISTORY_READ))
        return;
    SdoStore *store = region_store(sdo, request[3]);
    if (!store || !store->available) {
        response[1] = SDO_UNSUPPORTED;
        return;
    }
    if (store->phase) {
        response[1] = SDO_BUSY;
        return;
    }
    const unsigned slots = store->slot_count ? store->slot_count : SDO_MAX_SLOTS;
    if (request[4] >= slots) {
        response[1] = SDO_INVALID;
        return;
    }
    response[8] = request[3];
    if (request[2] == SDO_OP_HISTORY) {
        response[7] = 0x31545348u;
        response[9] = slots;
        response[10] = request[4];
        response[11] = slots - request[4] < 4 ? slots - request[4] : 4;
        for (unsigned i = 0; i < response[11]; ++i) {
            const unsigned slot = request[4] + i;
            const SdoSnapshot *snapshot = sdo_store_snapshot_info(store, slot);
            if (!snapshot) {
                response[1] = SDO_STORAGE_ERROR;
                return;
            }
            uint32_t *entry = response + 12 + 8 * i;
            entry[0] = slot;
            entry[1] = snapshot->valid ? (snapshot->written_bytes ? 1u : 0u) : 2u;
            entry[2] = (uint32_t)snapshot->sequence;
            entry[3] = (uint32_t)(snapshot->sequence >> 32);
            entry[4] = snapshot->length;
            entry[5] = snapshot->valid ? snapshot->checksum : 0;
            entry[6] = snapshot->written_bytes;
            entry[7] = snapshot->problem;
        }
    } else {
        const SdoSnapshot *snapshot = sdo_store_snapshot_info(store, request[4]);
        if (!snapshot || !snapshot->valid || !snapshot->sequence ||
            snapshot->sequence != ((uint64_t)request[7] << 32 | request[6])) {
            response[1] = SDO_CONFLICT;
            return;
        }
        const uint32_t offset = request[5];
        if (offset > snapshot->length) {
            response[1] = SDO_INVALID;
            return;
        }
        response[7] = 0x31445348u;
        response[9] = request[4];
        response[10] = (uint32_t)snapshot->sequence;
        response[11] = (uint32_t)(snapshot->sequence >> 32);
        response[12] = snapshot->length;
        response[13] = offset;
        response[14] = snapshot->length - offset < 112 ? snapshot->length - offset : 112;
        response[15] = snapshot->checksum;
        if (!sdo_store_snapshot_read(
                store, request[4], snapshot->sequence, offset, response + 16, response[14]))
            response[1] = SDO_STORAGE_ERROR;
    }
}
