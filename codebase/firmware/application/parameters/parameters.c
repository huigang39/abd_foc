#include "parameter_internal.h"

static bool model_snapshot_valid(const Parameters *parameters, uint32_t first, uint32_t last) {
    uint64_t generation = 0;
    for (uint32_t id = first; id <= last; ++id) {
        const uint8_t *record = parameter_record(parameters->store.data,
                                                parameters->store.length, id, 0);
        if (!record || parameter_read_u32(record + 8) != PARAMETER_FLOAT32 ||
            parameter_read_u32(record + 12) != 4) return false;
        const uint64_t current = parameter_read_u64(record + 16);
        if (current < 2 || (generation && current != generation)) return false;
        generation = current;
    }
    for (unsigned i = 0; i < parameters->count; ++i)
        if (parameters->definitions[i].id >= first &&
            parameters->definitions[i].id <= last && parameters->rejected[i]) return false;
    return true;
}

uint32_t parameter_snapshot_copy(const ParameterStore *store, uint8_t *data, bool output_axis) {
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t bytes = PARAMETER_RECORD_HEADER + parameter_read_u32(record + 12);
        if (!output_axis || parameter_read_u32(record) != 0x5101u || parameter_read_u32(record + 4)) {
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
    DriveConfig candidate = *limits;
    for (unsigned i = 0; i < parameters->count; ++i) {
        const ParameterDefinition *definition = &parameters->definitions[i];
        const uint8_t *record =
            parameter_record(parameters->store.data, parameters->store.length, definition->id, 0);
        float v = definition->default_value;
        if (record && !(definition->flags & PARAMETER_READ_ONLY)) {
            if (parameter_read_u32(record + 8) == 0 && parameter_read_u32(record + 12) == 0) {

            } else if (parameter_read_u32(record + 8) == definition->type &&
                       parameter_read_u32(record + 12) == 4 &&
                       parameter_value_valid(
                           definition,
                           parameter_decode(definition, parameter_read_u32(record + 24)))) {
                v = parameter_decode(definition, parameter_read_u32(record + 24));
                parameter_config_assign(&candidate, definition->id, v);
            } else
                parameters->rejected[i] = true;
        }
        parameters->saved[i] = v;
        parameters->values[i] = v;
    }
    if ((candidate.torque.friction.static_positive_nm != 0 ||
         candidate.torque.friction.static_negative_nm != 0 ||
         candidate.torque.friction.stribeck_rad_s != 0) && !model_snapshot_valid(parameters, 0x6202u, 0x6209u)) {
        candidate.torque.friction.static_positive_nm = 0;
        candidate.torque.friction.static_negative_nm = 0;
        candidate.torque.friction.stribeck_rad_s = 0;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id >= 0x6207 && parameters->definitions[i].id <= 0x6209) {
                parameters->values[i] = parameters->saved[i] = 0;
                parameters->rejected[i] = true;
            }
    }
    bool harmonic_changed = false;
    for (uint32_t id = 0x6502u; id <= 0x650bu; ++id)
        harmonic_changed |= parameter_config_value(&candidate, id) != parameter_config_value(limits, id);
    if (harmonic_changed && !model_snapshot_valid(parameters, 0x6502u, 0x650bu)) {
        candidate.torque.harmonic = limits->torque.harmonic;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id >= 0x6501u && parameters->definitions[i].id <= 0x650bu) {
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
    parameters_backup_init(parameters, drive, limits, io);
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
