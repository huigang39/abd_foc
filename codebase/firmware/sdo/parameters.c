#include "byte_order.h"
#include "parameter_internal.h"
#include <math.h>

bool parameter_calibration_value(uint32_t id) {
    return (id >= 0x6202u && id <= 0x620bu && id != 0x6205u) ||
           (id >= 0x6503u && id <= 0x650fu);
}

bool parameter_model_complete(const ParameterStore *store, uint32_t first, uint32_t last) {
    if (!store) return false;
    uint64_t generation = 0;
    for (uint32_t id = first; id <= last; ++id) {
        if (!parameter_calibration_value(id)) continue;
        const uint8_t *record = parameter_record(store->data, store->length, id, 0);
        if (!record || byte_order_read_u32_le(record + 8) != PARAMETER_FLOAT32 ||
            byte_order_read_u32_le(record + 12) != 4 ||
            !isfinite(parameter_float_value(byte_order_read_u32_le(record + 24)))) return false;
        const uint64_t current = byte_order_read_u64_le(record + 16);
        if (current < 2 || (generation && current != generation)) return false;
        generation = current;
    }
    return generation != 0;
}

const ParameterStore *parameter_value_store(const Parameters *parameters, uint32_t id) {
    if (!parameter_calibration_value(id)) return &parameters->store;
    /* Pre-LuGre snapshots end at 6209. Preserve that curve, but only load
     * dynamics if both words belong to exactly the same calibration. */
    if (id == 0x620au || id == 0x620bu) {
        const ParameterStore *curve = parameter_value_store(parameters, 0x6202u);
        return parameter_model_complete(curve, 0x6202u, 0x620bu) ? curve : NULL;
    }
    /* Legacy calibrations stop at motor order 8. Never mix later pairs
     * from another calibration with these original four orders. */
    if (id >= 0x650cu && id <= 0x650fu) {
        const ParameterStore *base = parameter_value_store(parameters, 0x6503u);
        return parameter_model_complete(base, 0x6503u, 0x650fu) ? base : NULL;
    }
    const uint32_t first = id < 0x6500u ? 0x6202u : 0x6503u;
    const uint32_t last = id < 0x6500u ? 0x6209u : 0x650bu;
    const ParameterStore *store = &parameters->calibration_store;
    for (uint32_t key = first; key <= last; ++key) {
        if (!parameter_calibration_value(key) || !parameter_record(store->data, store->length, key, 0))
            continue;
        return store->tag == 0x324c4143u && store->context == parameters->backup_context &&
               parameter_model_complete(store, first, last) ? store : NULL;
    }
    return &parameters->store;
}

static bool model_snapshot_valid(const Parameters *parameters, uint32_t first, uint32_t last) {
    if (!parameter_model_complete(parameter_value_store(parameters, first), first, last)) return false;
    for (unsigned i = 0; i < parameters->count; ++i)
        if (parameters->definitions[i].id >= first &&
            parameters->definitions[i].id <= last &&
            parameter_calibration_value(parameters->definitions[i].id) && parameters->rejected[i]) return false;
    return true;
}

uint32_t parameter_snapshot_copy(const Parameters *parameters, uint8_t *data, bool output_axis) {
    const ParameterStore *store = &parameters->store;
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        const uint32_t bytes = PARAMETER_RECORD_HEADER + byte_order_read_u32_le(record + 12);
        const bool migrated = parameter_calibration_value(id) &&
            parameter_value_store(parameters, id) == &parameters->calibration_store;
        if (byte_order_read_u32_le(record + 4) ||
            (!migrated && (!output_axis || id != 0x5101u))) {
            memcpy(data + length, record, bytes);
            length += bytes;
        }
        offset += bytes;
    }
    return length;
}

void parameters_init(Parameters *parameters,
                     DriveState *drive,
                     const DriveConfig *limits,
                     ParameterStorage io,
                     uint32_t boot) {
    memset(parameters, 0, sizeof(*parameters));
    parameters->boot = boot;
    parameters->revision = 1;
    parameters->saved_revision = 1;
    parameters->save_client = -1;
    parameter_catalog_init(parameters, limits);
    parameter_store_init(&parameters->store, io);
    parameters_backup_open(parameters, limits, io);
    DriveConfig candidate = *limits;
    for (unsigned i = 0; i < parameters->count; ++i) {
        const ParameterDefinition *definition = &parameters->definitions[i];
        const ParameterStore *store = parameter_value_store(parameters, definition->id);
        const uint8_t *record = store ? parameter_record(store->data, store->length, definition->id, 0) : NULL;
        float v = definition->default_value;
        if (record && !(definition->flags & PARAMETER_READ_ONLY)) {
            if (byte_order_read_u32_le(record + 8) == 0 && byte_order_read_u32_le(record + 12) == 0) {

            } else if (byte_order_read_u32_le(record + 8) == definition->type &&
                       byte_order_read_u32_le(record + 12) == 4 &&
                       parameter_value_valid(
                           definition,
                           parameter_decode(definition, byte_order_read_u32_le(record + 24)))) {
                v = parameter_decode(definition, byte_order_read_u32_le(record + 24));
                parameter_config_assign(&candidate, definition->id, v);
                /* The actuator group precedes the calibrated models in wire-index order. */
                if (definition->id == 0x7007u || definition->id == 0x700Bu)
                    parameters->backup_context = parameter_calibration_context(limits, &candidate);
            } else
                parameters->rejected[i] = true;
        }
        parameters->saved[i] = v;
        parameters->values[i] = v;
    }
    if ((candidate.torque.friction.static_positive_a != 0 ||
         candidate.torque.friction.static_negative_a != 0 ||
         candidate.torque.friction.stribeck_rad_s != 0) && !model_snapshot_valid(parameters, 0x6202u, 0x6209u)) {
        candidate.torque.friction.static_positive_a = 0;
        candidate.torque.friction.static_negative_a = 0;
        candidate.torque.friction.stribeck_rad_s = 0;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id >= 0x6207 && parameters->definitions[i].id <= 0x6209) {
                parameters->values[i] = parameters->saved[i] = 0;
                parameters->rejected[i] = true;
            }
    }
    if ((candidate.torque.friction.sigma0_a_rad != 0 ||
         candidate.torque.friction.sigma1_a_s_rad != 0) &&
        (!model_snapshot_valid(parameters, 0x6202u, 0x620bu) ||
         candidate.torque.friction.sigma0_a_rad <= 0)) {
        candidate.torque.friction.sigma0_a_rad = 0;
        candidate.torque.friction.sigma1_a_s_rad = 0;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id == 0x620au || parameters->definitions[i].id == 0x620bu) {
                parameters->values[i] = parameters->saved[i] = 0;
                parameters->rejected[i] = true;
            }
    }
    if (!model_snapshot_valid(parameters, 0x6503u, 0x650fu)) {
        for (unsigned i = 0; i < parameters->count; ++i) {
            const uint32_t id = parameters->definitions[i].id;
            if (id >= 0x650cu && id <= 0x650fu) {
                parameter_config_assign(&candidate, id, 0);
                parameters->values[i] = parameters->saved[i] = 0;
            }
        }
    }
    bool harmonic_changed = false;
    for (uint32_t id = 0x6503u; id <= 0x650bu; ++id)
        harmonic_changed |= parameter_config_value(&candidate, id) != parameter_config_value(limits, id);
    if (harmonic_changed && !model_snapshot_valid(parameters, 0x6503u, 0x650bu)) {
        const float gain = candidate.torque.harmonic.gain, limit = candidate.torque.harmonic.limit_nm;
        candidate.torque.harmonic = limits->torque.harmonic;
        candidate.torque.harmonic.gain = gain;
        candidate.torque.harmonic.limit_nm = limit;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id >= 0x6503u && parameters->definitions[i].id <= 0x650fu) {
                parameters->values[i] = parameters->saved[i] = parameters->definitions[i].default_value;
                parameters->rejected[i] = true;
            }
    }
    if (parameter_config_valid(&candidate))
        parameter_config_apply(drive, &candidate);
    else {
        memset(parameters->rejected, true, parameters->count);
        for (unsigned i = 0; i < parameters->count; ++i)
            parameters->values[i] = parameters->saved[i] = parameters->definitions[i].default_value;
    }
    parameters->backup_context = parameter_calibration_context(limits, &drive->config);
    parameters_backup_init(parameters, drive, limits);
    for (unsigned i = 0; i < parameters->count; ++i) {
        parameters->observed[i] =
            parameter_config_value(&drive->config, parameters->definitions[i].id);
        if (parameters->definitions[i].flags & PARAMETER_READ_ONLY)
            parameters->values[i] = parameters->saved[i] = parameters->observed[i];
    }
}

bool parameters_saving(const Parameters *parameters) {
    return parameters_control_saving(parameters) || parameters->fault_store.phase ||
           parameters->backup_log_preparing;
}

bool parameters_control_saving(const Parameters *parameters) {
    return parameters->save_client >= 0 || parameters->external_save ||
           parameters->backup_parameter_saving ||
           parameters->calibration_store.phase;
}
