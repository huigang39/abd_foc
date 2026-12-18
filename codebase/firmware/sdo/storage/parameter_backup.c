#include "checksum.h"
#include "byte_order.h"
#include "parameter_internal.h"
#include "calibration.h"
#include <math.h>

static ParameterStore *region_store(Parameters *parameters, unsigned region) {
    return region == 0 ? &parameters->store : region == 1 ? &parameters->calibration_store :
           region == 2 ? &parameters->fault_store : NULL;
}

static bool number_versioned(uint8_t *data, uint32_t *length, uint32_t id, float value,
                              uint64_t generation) {
    if (!isfinite(value) || !generation) return false;
    uint8_t bytes[4];
    byte_order_write_u32_le(bytes, parameter_float_bits(value));
    return parameter_record_set(data, length, id, 0, PARAMETER_FLOAT32, bytes, 4, generation);
}

static bool number(uint8_t *data, uint32_t *length, uint32_t id, float value) {
    return number_versioned(data, length, id, value, 1);
}

static uint64_t model_generation(const ParameterStore *store, uint32_t first, uint32_t last) {
    uint64_t generation = 1;
    for (uint32_t id = first; id <= last; ++id) {
        const uint8_t *record = parameter_record(store->data, store->length, id, 0);
        if (record) {
            const uint64_t current = byte_order_read_u64_le(record + 16);
            if (current > generation) generation = current;
        }
    }
    return generation == UINT64_MAX ? 0 : generation + 1;
}

static bool saved_number(const ParameterStore *store, uint32_t id, float *value) {
    const uint8_t *record = parameter_record(store->data, store->length, id, 0);
    if (!record || byte_order_read_u32_le(record + 8) != PARAMETER_FLOAT32 ||
        byte_order_read_u32_le(record + 12) != 4) return false;
    *value = parameter_float_value(byte_order_read_u32_le(record + 24));
    return isfinite(*value);
}

uint32_t parameter_calibration_context(const DriveConfig *limits, const DriveConfig *config) {
    uint8_t identity[12];
    byte_order_write_u32_le(identity, parameter_float_bits(config->pole_pairs));
    byte_order_write_u32_le(identity + 4, parameter_float_bits(config->ratio));
    /* Preserve the firmware identity across resistance tuning. */
    byte_order_write_u32_le(identity + 8, parameter_float_bits(limits->current.resistance_ohm));
    return checksum_crc32(identity, sizeof(identity));
}

static void calibration_values(const DriveState *drive, float values[5]) {
    values[0] = drive->electrical_offset_rad;
    values[1] = drive->encoder_direction;
    values[2] = drive->output_encoder_direction;
    values[3] = drive->output_direction_ready ? 1.0f : 0.0f;
    values[4] = drive->aligned ? 1.0f : 0.0f;
}

void parameters_backup_open(Parameters *parameters, const DriveConfig *limits, ParameterStorage io) {
    parameters->backup_context = parameter_calibration_context(limits, limits);
    for (unsigned index = 1; index < 3; ++index) {
        ParameterStorage selected = {0};
        if (io.select_region) (void)io.select_region(io.context, index, &selected);
        selected.acquire = io.acquire;
        selected.release = io.release;
        ParameterStore *store = region_store(parameters, index);
        parameter_store_init(store, selected);
        store->access_context = parameters->store.access_context;
        if (!store->generation && store->written_bytes)
            for (unsigned slot = 0; slot < store->slot_count; ++slot)
                if (!store->snapshots[slot].valid &&
                    store->snapshots[slot].problem != PARAMETER_SNAPSHOT_INCOMPLETE)
                    store->readonly = true;
    }
    parameter_log_init(parameters);
}

static void capture_model(Parameters *parameters, const DriveState *drive, bool friction) {
    const uint32_t first = friction ? 0x6202u : 0x6502u;
    float *values = friction ? parameters->backup_migrated + 2 : parameters->backup_harmonic;
    const unsigned count = friction ? 10u : 2u + TORQUE_HARMONIC_TERMS;
    for (unsigned i = 0; i < count; ++i)
        values[i] = parameter_config_value(&drive->config, first + i);
    if (friction) {
        parameters->backup_table = drive->friction_table;
        parameters->backup_friction_pending = true;
    }
    else parameters->backup_ripple_pending = true;
    parameters->backup_calibration_pending = true;
}

static void calibration_saved(Parameters *parameters) {
    for (unsigned i = 0; i < parameters->count; ++i) {
        const uint32_t id = parameters->definitions[i].id;
        if (!parameter_calibration_value(id)) continue;
        if (id < 0x6500u && parameters->backup_friction_pending)
            parameters->saved[i] = parameters->backup_migrated[2 + id - 0x6202u];
        else if (id >= 0x6500u && parameters->backup_ripple_pending)
            parameters->saved[i] = parameters->backup_harmonic[id - 0x6502u];
        else continue;
        parameters->rejected[i] = false;
        if (parameters->values[i] == parameters->saved[i]) parameters->edited[i] = false;
    }
    parameters->backup_friction_pending = false;
    parameters->backup_ripple_pending = false;
    parameters->backup_parameter_cleanup = true;
}

/* 6210..622f hold only occupied slots. All fields, the validity mask and
 * the legacy base curve are committed in the same calibration snapshot. */
static FrictionTable load_table(const ParameterStore *store, unsigned mask) {
    FrictionTable table = {0};
    if (!mask || !parameter_model_complete(store, 0x6202u, 0x620bu)) return table;
    const uint8_t *base = parameter_record(store->data, store->length, 0x6202u, 0);
    const uint64_t generation = byte_order_read_u64_le(base + 16);
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        if (!(mask & (1u << i))) continue;
        for (unsigned j = 0; j < FT_FIELDS; ++j) {
            const uint32_t id = 0x6210u + i * FT_FIELDS + j;
            const uint8_t *record = parameter_record(store->data, store->length, id, 0);
            if (!record || byte_order_read_u64_le(record + 16) != generation ||
                !saved_number(store, id, &table.point[i][j])) return (FrictionTable){0};
        }
        if (!friction_point_valid(table.point[i], i)) return (FrictionTable){0};
    }
    table.mask = mask;
    return table;
}

void parameters_backup_init(Parameters *parameters, DriveState *drive, const DriveConfig *limits) {
    ParameterStore *store = &parameters->calibration_store;
    float values[5] = {0};
    bool valid = false;
    if (store->tag == 0x324c4143u) {
        valid = store->context == parameters->backup_context && !(store->flags & ~3u);
        for (unsigned i = 0; i < 3; ++i)
            valid = saved_number(store, 0x9101 + i, &values[i]) && valid;
        values[3] = (store->flags & 2u) ? 1.0f : 0.0f;
        values[4] = (store->flags & 1u) ? 1.0f : 0.0f;
    } else if (store->tag == UINT32_MAX) {
        float legacy[8], pairs, ratio, resistance;
        valid = store->length && saved_number(store, 0x9201, &pairs) &&
                saved_number(store, 0x9202, &ratio) && saved_number(store, 0x9203, &resistance) &&
                pairs == drive->config.pole_pairs && ratio == drive->config.ratio &&
                resistance == limits->current.resistance_ohm;
        for (unsigned i = 0; i < 8; ++i)
            valid = saved_number(store, 0x9101 + i, &legacy[i]) && valid;
        if (valid) {
            memcpy(values, legacy, 4 * sizeof(float));
            values[4] = legacy[6];
            if (!drive->config.position_output_axis) drive->config.position_offset_rad = legacy[4];
            if (legacy[7] == drive->config.torque.sensor_gain)
                drive->config.torque.zero_nm = legacy[5];
            parameters->backup_migrated[0] = drive->config.position_offset_rad;
            parameters->backup_migrated[1] = drive->config.torque.zero_nm;
            parameters->backup_parameter_pending = true;
            parameters->backup_calibration_pending = true;
            for (unsigned i = 0; i < parameters->count; ++i) {
                const uint32_t id = parameters->definitions[i].id;
                if (id == (drive->config.position_output_axis ? 0x5102u : 0x5101u) || id == 0x6102u) {
                    parameters->values[i] = parameter_config_value(&drive->config, id);
                    parameters->edited[i] = parameters->values[i] != parameters->saved[i];
                }
            }
        }
    }
    if (store->tag != UINT32_MAX && store->tag != 0x324c4143u) store->readonly = true;
    if (valid && values[4] == 1.0f) {
        (void)calibration_restore_alignment(drive, values[0], values[1], values[2], values[3]);
        parameters->completed_calibrations |= 1u;
    }
    float saved_mask = 0.0f;
    if (valid && saved_number(store, 0x9109u, &saved_mask) && saved_mask >= 0.0f &&
        saved_mask <= 65535.0f) {
        parameters->completed_calibrations |= (uint32_t)saved_mask;
    }
    const unsigned points = (parameters->completed_calibrations >> FT_COMPLETED_SHIFT) & FT_ALL;
    drive->friction_table = (FrictionTable){0};
    if (valid && limits->friction_configured && store->tag == 0x324c4143u &&
        (parameters->completed_calibrations & 16u))
        drive->friction_table = load_table(store, points);
    if (!drive->friction_table.mask) parameters->completed_calibrations &= ~(FT_ALL << FT_COMPLETED_SHIFT);
    calibration_values(drive, parameters->backup_observed);
    if (limits->friction_configured && parameter_value_store(parameters, 0x6202u) == &parameters->store) {
        bool legacy = true;
        for (uint32_t id = 0x6202u; id <= 0x6204u; ++id) {
            float value;
            legacy &= saved_number(&parameters->store, id, &value);
            for (unsigned i = 0; i < parameters->count; ++i)
                if (parameters->definitions[i].id == id) legacy &= !parameters->rejected[i];
        }
        if (legacy) capture_model(parameters, drive, true);
    }
    if (limits->harmonic_configured && parameter_value_store(parameters, 0x6503u) == &parameters->store &&
        parameter_model_complete(&parameters->store, 0x6503u, 0x650bu))
        capture_model(parameters, drive, false);
    for (uint32_t offset = 0; offset < parameters->store.length;) {
        const uint8_t *record = parameters->store.data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        if (parameter_calibration_value(id) &&
            parameter_value_store(parameters, id) == &parameters->calibration_store)
            parameters->backup_parameter_cleanup = true;
        offset += PARAMETER_RECORD_HEADER + byte_order_read_u32_le(record + 12);
    }
}

void parameters_backup_poll(Parameters *parameters) {
    if (parameters->backup_parameter_saving) {
        const int result = parameter_store_poll(&parameters->store);
        if (result) {
            parameters->backup_parameter_saving = false;
            parameters->backup_error = result < 0 ? 3u : 0u;
            if (result > 0) {
                for (unsigned i = 0; i < parameters->count; ++i) {
                    const uint32_t id = parameters->definitions[i].id;
                    if (parameters->backup_parameter_pending &&
                        (id == 0x5101u || id == 0x5102u || id == 0x6102u)) {
                        parameters->saved[i] = parameters->backup_migrated[id == 0x6102u];
                        if (parameters->values[i] == parameters->saved[i]) parameters->edited[i] = false;
                    }
                    if (parameters->backup_residual_pending && (id == 0x6104u || id == 0x6105u)) {
                        parameters->saved[i] = id == 0x6104u ? parameters->backup_residual.positive_raw_nm
                                                            : parameters->backup_residual.stiffness_raw_nm_rad;
                        parameters->rejected[i] = false;
                        if (parameters->values[i] == parameters->saved[i]) parameters->edited[i] = false;
                    }
                    if (!parameters->backup_friction_pending && parameters->backup_friction_limit_pending && id == 0x6205u) {
                        parameters->saved[i] = parameters->backup_migrated[5];
                        if (parameters->values[i] == parameters->saved[i]) parameters->edited[i] = false;
                    }
                    if (!parameters->backup_ripple_pending && parameters->backup_ripple_limit_pending && id == 0x6502u) {
                        parameters->saved[i] = parameters->backup_harmonic[0];
                        if (parameters->values[i] == parameters->saved[i]) parameters->edited[i] = false;
                    }
                }
                parameters->backup_parameter_pending = false;
                parameters->backup_residual_pending = false;
                parameters->backup_parameter_cleanup = false;
                if (!parameters->backup_friction_pending) parameters->backup_friction_limit_pending = false;
                if (!parameters->backup_ripple_pending) parameters->backup_ripple_limit_pending = false;
            }
        }
        return;
    }
    if (parameters->calibration_store.phase) {
        const int result = parameter_store_poll(&parameters->calibration_store);
        if (result) {
            parameters->backup_error = result < 0 ? 1u : 0u;
            if (result > 0) calibration_saved(parameters);
            else parameters->backup_calibration_pending = true;
        }
        return;
    }
    parameter_log_poll(parameters);
}

void parameters_backup_service(Parameters *parameters, DriveState *drive, bool disabled) {
    calibration_settle_alignment(drive);
    if (drive->command.valid) {
        if (drive->command.calibration_hold)
            parameters->review_hold = true;
        parameters->review_commit_pending |= drive->command.calibration_commit;
        parameters->review_discard_pending |= drive->command.calibration_discard;
    }
    const uint32_t now = parameters->diagnostics[1];
    parameter_log_capture(parameters, drive, now);
    const bool encoder_done = parameters->calibration_seen && !drive->calibrating &&
        !drive->calibration_error && drive->calibration_kind >= 1u && drive->calibration_kind <= 3u &&
        (drive->encoder_calibration_progress & 0xffffu) == 1000u;
    if (encoder_done) {
        if (drive->calibration_kind == 1u || drive->calibration_kind == 2u)
            parameters->completed_calibrations |= 2u;
        if (drive->calibration_kind == 1u || drive->calibration_kind == 3u)
            parameters->completed_calibrations |= 4u;
        parameters->backup_calibration_pending = true;
    }
    const bool motor_calibrated = encoder_done &&
        (drive->calibration_kind == 1u || drive->calibration_kind == 2u);
    const bool direction_changed = drive->aligned && !drive->calibrating &&
        drive->encoder_direction != parameters->backup_observed[1];
    const bool output_calibrated = encoder_done &&
        (drive->calibration_kind == 1u || drive->calibration_kind == 3u);
    const bool output_direction_changed = !drive->calibrating && drive->output_direction_ready &&
        drive->output_encoder_direction != parameters->backup_observed[2] &&
        parameters->backup_observed[3] != 0;
    if (drive->config.harmonic_configured && (motor_calibrated || direction_changed)) {
        memset(drive->config.torque.harmonic.cosine_nm, 0, sizeof(drive->config.torque.harmonic.cosine_nm));
        memset(drive->config.torque.harmonic.sine_nm, 0, sizeof(drive->config.torque.harmonic.sine_nm));
        parameters->completed_calibrations &= ~32u;
        capture_model(parameters, drive, false);
    } else if (drive->config.harmonic_configured && (output_calibrated || output_direction_changed)) {
        drive->config.torque.harmonic.cosine_nm[TORQUE_OUTPUT_SECOND] = 0;
        drive->config.torque.harmonic.sine_nm[TORQUE_OUTPUT_SECOND] = 0;
        parameters->completed_calibrations &= ~32u;
        capture_model(parameters, drive, false);
    }
    if (parameters->calibration_seen && !drive->calibrating && !drive->calibration_error &&
        drive->aligned && drive->calibration_backup.committed) {
        parameters->completed_calibrations |= 1u;
        parameters->backup_calibration_pending = true;
        if (parameters->review_hold && !encoder_done) parameters->review_awaiting = true;
    }
    parameters->calibration_seen = drive->calibrating && drive->calibration_kind < 4u;
    if (parameters->torque_zero_seen && !drive->torque.zero.active && drive->torque.zero.completed) {
        parameters->completed_calibrations |= 8u;
        parameters->backup_calibration_pending = true;
        parameters->backup_migrated[0] = drive->config.position_offset_rad;
        parameters->backup_migrated[1] = drive->config.torque.zero_nm;
        parameters->backup_residual = drive->config.torque.residual.model;
        parameters->backup_residual_pending = drive->config.torque.zero.output_step_rad > 0;
        parameters->backup_parameter_pending = true;
        if (parameters->review_hold) parameters->review_awaiting = true;
    }
    parameters->torque_zero_seen = drive->torque.zero.active;
    if (parameters->friction_seen && !drive->friction_identification.active &&
        drive->friction_identification.completed) {
        parameters->completed_calibrations &= ~(FT_ALL << FT_COMPLETED_SHIFT);
        parameters->completed_calibrations |= 16u | (drive->friction_table.mask << FT_COMPLETED_SHIFT);
        capture_model(parameters, drive, true);
        parameters->backup_friction_limit_pending = true;
        if (parameters->review_hold) parameters->review_awaiting = true;
    }
    parameters->friction_seen = drive->friction_identification.active;
    if (parameters->ripple_seen && !drive->torque_ripple_identification.active &&
        drive->torque_ripple_identification.completed) {
        parameters->completed_calibrations |= 32u;
        capture_model(parameters, drive, false);
        parameters->backup_ripple_limit_pending = true;
        if (parameters->review_hold) parameters->review_awaiting = true;
    }
    parameters->ripple_seen = drive->torque_ripple_identification.active;
    if (!drive->calibrating && !drive->torque.zero.active) {
        float values[5];
        calibration_values(drive, values);
        if (memcmp(values, parameters->backup_observed, sizeof(values))) {
            parameters->backup_calibration_pending = true;
            if (parameters->review_hold && !encoder_done) parameters->review_awaiting = true;
            memcpy(parameters->backup_observed, values, sizeof(values));
        }
    }
    if (parameters->review_hold && parameters->review_snapshot_valid &&
        !parameters->review_awaiting && !drive->position_zero_requested &&
        drive->config.position_offset_rad != parameters->review_position_offset_rad) {
        parameters->review_position_zero = true;
        parameters->review_awaiting = true;
    }
    /* The host polls the progress stage for acknowledgement. A completed
     * identification leaves 0x5e (or the harmonic stage) latched until the
     * review pulse. Release it for both commit and rollback, keeping the
     * completed calibration mask and the result samples independent. */
    if ((parameters->review_commit_pending || parameters->review_discard_pending) &&
        parameters->review_awaiting && !drive->calibrating && !drive->torque.zero.active) {
        if (drive->calibration_kind == 4u || drive->calibration_kind == 5u)
            drive->encoder_calibration_progress = 0;
        else if (!drive->calibration_kind)
            drive->calibration_cycles = 0;
    }
    if (parameters->review_discard_pending) {
        parameters->review_discard_pending = false;
        parameters->review_commit_pending = false;
        if (parameters->review_awaiting && parameters->review_snapshot_valid) {
            parameters->review_awaiting = false;
            parameters->review_position_zero = false;
            parameters->backup_calibration_pending = false;
            parameters->backup_friction_pending = false;
            parameters->backup_ripple_pending = false;
            parameters->backup_friction_limit_pending = false;
            parameters->backup_ripple_limit_pending = false;
            parameters->backup_parameter_pending = false;
            parameters->backup_residual_pending = false;
            drive->config.torque.friction = parameters->review_friction;
            drive->friction_table = parameters->review_table;
            drive->thermal.finished = 0;
            drive->config.torque.harmonic = parameters->review_harmonic;
            if (drive->config.position_offset_rad != parameters->review_position_offset_rad) {
                drive->config.position_offset_rad = parameters->review_position_offset_rad;
                drive->position_origin_ready = false;
            }
            drive->config.torque.zero_nm = parameters->review_zero_nm;
            drive->config.torque.residual.model = parameters->review_residual;
            drive->torque.residual = (TorqueResidualState){0};
            drive->electrical_offset_rad = parameters->review_alignment[0];
            drive->encoder_direction = parameters->review_alignment[1];
            drive->output_encoder_direction = parameters->review_alignment[2];
            drive->output_direction_ready = parameters->review_alignment[3] == 1.0f;
            drive->aligned = parameters->review_alignment[4] == 1.0f;
            drive->faults =
                (drive->faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) | parameters->review_faults;
            drive->policy_faults = (drive->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) |
                                   parameters->review_policy_faults;
            drive->calibration_backup.staged = false;
            drive->calibration_backup.committed = false;
            memcpy(parameters->backup_observed,
                   parameters->review_alignment,
                   sizeof(parameters->backup_observed));
            parameters->completed_calibrations = parameters->review_completed;
            for (unsigned i = 0; i < parameters->count; ++i) {
                const ParameterDefinition *def = &parameters->definitions[i];
                if (def->flags & PARAMETER_READ_ONLY) continue;
                const float v = parameter_config_value(&drive->config, def->id);
                if (v == parameters->observed[i]) continue;
                parameters->values[i] = parameters->observed[i] = v;
                parameters->edited[i] = v != parameters->saved[i];
            }
            if (parameters->revision < UINT32_MAX) parameters->revision++;
        }
    }
    if (parameters->review_commit_pending) {
        parameters->review_commit_pending = false;
        if (parameters->review_awaiting) {
            if (parameters->review_position_zero) {
                parameters->review_position_zero = false;
                parameters->backup_migrated[0] = drive->config.position_offset_rad;
                parameters->backup_migrated[1] = drive->config.torque.zero_nm;
                parameters->backup_parameter_pending = true;
                parameters->completed_calibrations |= 64u;
                parameters->backup_calibration_pending = true;
            }
            parameters->review_awaiting = false;
        }
    }
    if (!drive->calibrating && !drive->torque.zero.active && !drive->position_zero_requested &&
        !drive->command.calibrate && !drive->command.zero_torque && !drive->command.zero_position &&
        !parameters->review_awaiting && !parameters->backup_calibration_pending &&
        !parameters->backup_parameter_pending && !parameters->backup_friction_limit_pending &&
        !parameters->backup_ripple_limit_pending && !parameters->backup_parameter_saving &&
        !parameters->calibration_store.phase) {
        parameters->review_friction = drive->config.torque.friction;
        parameters->review_table = drive->friction_table;
        parameters->review_harmonic = drive->config.torque.harmonic;
        parameters->review_position_offset_rad = drive->config.position_offset_rad;
        parameters->review_zero_nm = drive->config.torque.zero_nm;
        parameters->review_residual = drive->config.torque.residual.model;
        calibration_values(drive, parameters->review_alignment);
        parameters->review_faults = drive->faults & FAULT_ELECTRICAL_OFFSET;
        parameters->review_policy_faults = drive->policy_faults & FAULT_ELECTRICAL_OFFSET;
        parameters->review_completed = parameters->completed_calibrations;
        parameters->review_snapshot_valid = true;
    }
    if (parameters->review_awaiting) return;
    if (parameters->save_client >= 0 || parameters->external_save) return;
    if (parameters->backup_parameter_saving || parameters->calibration_store.phase || parameters->fault_store.phase) {
        parameters_backup_poll(parameters);
        return;
    }
    if (!disabled) {
        if (parameters->backup_log_preparing && !drive->sample.output.gate_enabled &&
            !drive->command.enable && !drive->command.calibrate &&
            !drive->calibrating && !drive->torque.zero.active)
            parameter_log_service(parameters, true);
        return;
    }
    uint32_t length = 0;
    if (parameters->backup_calibration_pending && parameters->calibration_store.available) {
        ParameterStore *store = &parameters->calibration_store;
        if (store->readonly || store->failed) { parameters->backup_error = 1; return; }
        for (uint32_t offset = 0; offset < store->length;) {
            const uint8_t *record = store->data + offset;
            const uint32_t id = byte_order_read_u32_le(record);
            const uint32_t bytes = PARAMETER_RECORD_HEADER + byte_order_read_u32_le(record + 12);
            const bool legacy = (id >= 0x9104u && id <= 0x9109u) ||
                                (id >= 0x9201u && id <= 0x9203u) || id == 0x9301u || id == 0x9302u ||
                                id == 0x6201u || id == 0x6205u || id == 0x6501u || id == 0x6502u ||
                                (id >= 0x6210u && id <= 0x622fu && (parameters->backup_friction_pending ||
                                    store->context != parameters->backup_context)) ||
                                (parameter_calibration_value(id) && store->context != parameters->backup_context);
            if (!legacy) {
                memcpy(parameters->buffer + length, record, bytes);
                length += bytes;
            }
            offset += bytes;
        }
        float values[5];
        calibration_values(drive, values);
        bool valid = true;
        if (parameters->backup_friction_pending) {
            const uint64_t generation = model_generation(store, 0x6202u, 0x620bu);
            for (unsigned i = 0; i < 10; ++i)
                if (parameter_calibration_value(0x6202u + i))
                    valid = number_versioned(parameters->buffer, &length, 0x6202u + i,
                        parameters->backup_migrated[2 + i], generation) && valid;
            const FrictionTable *table = &parameters->backup_table;
            for (unsigned i = 0; i < FT_POINTS; ++i) {
                if (!(table->mask & (1u << i))) continue;
                valid = valid && friction_point_valid(table->point[i], i);
                for (unsigned j = 0; j < FT_FIELDS; ++j)
                    valid = valid && number_versioned(parameters->buffer, &length,
                        0x6210u + i * FT_FIELDS + j, table->point[i][j], generation);
            }
        }
        if (parameters->backup_ripple_pending) {
            const uint64_t generation = model_generation(store, 0x6503u, 0x650fu);
            for (unsigned i = 1; i < 2u + TORQUE_HARMONIC_TERMS; ++i)
                valid = number_versioned(parameters->buffer, &length, 0x6502u + i,
                    parameters->backup_harmonic[i], generation) && valid;
        }
        for (unsigned i = 0; i < 3; ++i)
            valid = number(parameters->buffer, &length, 0x9101 + i, values[i]) && valid;
        if (drive->aligned) parameters->completed_calibrations |= 1u;
        valid = number(parameters->buffer, &length, 0x9109u,
                       (float)(parameters->completed_calibrations & 0xffffu)) && valid;
        const uint32_t flags = (drive->aligned ? 1u : 0u) | (drive->output_direction_ready ? 2u : 0u);
        if (!valid || !parameter_store_begin_tagged(store, parameters->buffer, length,
                0x324c4143u, parameters->backup_context, flags)) {
            parameters->backup_error = 1;
            return;
        }
        parameters->backup_calibration_pending = false;
        if (!store->phase) calibration_saved(parameters);
        return;
    }
    if (parameters->backup_parameter_pending || parameters->backup_parameter_cleanup ||
        ((!parameters->backup_friction_pending && parameters->backup_friction_limit_pending) ||
         (!parameters->backup_ripple_pending && parameters->backup_ripple_limit_pending))) {
        ParameterStore *store = &parameters->store;
        if (!store->available || store->readonly || store->failed) {
            parameters->backup_error = 3;
            return;
        }
        length = parameter_snapshot_copy(parameters, parameters->buffer, drive->config.position_output_axis);
        bool valid = true;
        if (parameters->backup_parameter_pending)
            valid = number(parameters->buffer, &length, drive->config.position_output_axis ? 0x5102 : 0x5101,
                           parameters->backup_migrated[0]) &&
                    number(parameters->buffer, &length, 0x6102, parameters->backup_migrated[1]);
        if (parameters->backup_residual_pending)
            valid = valid &&
                    number(parameters->buffer, &length, 0x6104, parameters->backup_residual.positive_raw_nm) &&
                    number(parameters->buffer, &length, 0x6105, parameters->backup_residual.stiffness_raw_nm_rad);
        if (!parameters->backup_friction_pending && parameters->backup_friction_limit_pending)
            valid = number(parameters->buffer, &length, 0x6205, parameters->backup_migrated[5]) && valid;
        if (!parameters->backup_ripple_pending && parameters->backup_ripple_limit_pending)
            valid = number(parameters->buffer, &length, 0x6502, parameters->backup_harmonic[0]) && valid;
        if (!valid || !parameter_store_begin(store, parameters->buffer, length)) {
            parameters->backup_error = 3;
            return;
        }
        parameters->backup_parameter_saving = true;
        return;
    }
    parameter_log_service(parameters, true);
}

void parameters_backup_response(Parameters *parameters, uint32_t response[64],
                                 const uint32_t request[16]) {
    response[59] = 0x314a4b42u;
    response[60] = parameters->backup_error | (parameters->store.available ? 0x100u : 0u) |
                   (parameters->calibration_store.available ? 0x200u : 0u) |
                   (parameters->fault_store.available ? 0x400u : 0u) |
                   ((parameters->completed_calibrations & 0xffffu) << 16);
    response[61] = (uint32_t)parameters->calibration_store.generation;
    response[62] = (uint32_t)parameters->fault_store.generation;
    for (unsigned index = 1; index < 3; ++index) {
        ParameterStore *store = region_store(parameters, index);
        ParameterFlashUsage usage;
        if (store->available)
            response[52 + 3 * index] = parameter_store_usage(store, &usage) ?
                                      usage.written_bytes : UINT32_MAX;
    }
    if (response[1] != PARAMETER_OK ||
        (request[2] != PARAMETER_HISTORY && request[2] != PARAMETER_HISTORY_READ)) return;
    ParameterStore *store = region_store(parameters, request[3]);
    if (!store || !store->available) { response[1] = PARAMETER_UNSUPPORTED; return; }
    if (store->phase) { response[1] = PARAMETER_BUSY; return; }
    const unsigned slots = store->slot_count ? store->slot_count : PARAMETER_MAX_SLOTS;
    if (request[4] >= slots) { response[1] = PARAMETER_INVALID; return; }
    response[8] = request[3];
    if (request[2] == PARAMETER_HISTORY) {
        response[7] = 0x31545348u;
        response[9] = slots;
        response[10] = request[4];
        response[11] = slots - request[4] < 4 ? slots - request[4] : 4;
        for (unsigned i = 0; i < response[11]; ++i) {
            const unsigned slot = request[4] + i;
            const ParameterSnapshot *snapshot = parameter_store_snapshot_info(store, slot);
            if (!snapshot) { response[1] = PARAMETER_STORAGE_ERROR; return; }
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
        const ParameterSnapshot *snapshot = parameter_store_snapshot_info(store, request[4]);
        if (!snapshot || !snapshot->valid || !snapshot->sequence ||
            snapshot->sequence != ((uint64_t)request[7] << 32 | request[6])) {
            response[1] = PARAMETER_CONFLICT;
            return;
        }
        const uint32_t offset = request[5];
        if (offset > snapshot->length) { response[1] = PARAMETER_INVALID; return; }
        response[7] = 0x31445348u;
        response[9] = request[4];
        response[10] = (uint32_t)snapshot->sequence;
        response[11] = (uint32_t)(snapshot->sequence >> 32);
        response[12] = snapshot->length;
        response[13] = offset;
        response[14] = snapshot->length - offset < 112 ? snapshot->length - offset : 112;
        response[15] = snapshot->checksum;
        if (!parameter_store_snapshot_read(store, request[4], snapshot->sequence, offset,
                                            response + 16, response[14]))
            response[1] = PARAMETER_STORAGE_ERROR;
    }
}
