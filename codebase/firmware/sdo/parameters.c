#include "byte_order.h"
#include "checksum.h"
#include "parameter_internal.h"
#include <math.h>

bool startup_sound_parse(const uint8_t *blob,
                         uint32_t size,
                         uint32_t crc32,
                         StartupSoundData *out) {
    if (!blob || !out || size < STARTUP_SOUND_HEADER_BYTES || size > STARTUP_SOUND_MAX_BYTES)
        return false;
    if (byte_order_read_u32_le(blob) != STARTUP_SOUND_MAGIC)
        return false;
    if (blob[4] != STARTUP_SOUND_VERSION)
        return false;
    const uint8_t flags = blob[5];
    const uint8_t attack_ms = blob[6];
    const uint8_t release_ms = blob[7];
    const uint16_t amplitude_ma = byte_order_read_u16_le(blob + 8);
    const uint16_t duration_ms = byte_order_read_u16_le(blob + 10);
    const uint16_t note_count = byte_order_read_u16_le(blob + 12);
    const uint8_t decay_ms = blob[14];
    const uint8_t sustain_u8 = blob[15];
    if (note_count == 0u || note_count > STARTUP_SOUND_MAX_NOTES)
        return false;
    if (duration_ms == 0u || duration_ms > STARTUP_SOUND_MAX_DURATION_MS)
        return false;
    if (amplitude_ma < 50u || amplitude_ma > STARTUP_SOUND_MAX_AMPLITUDE_MA)
        return false;
    if (size != STARTUP_SOUND_HEADER_BYTES + (uint32_t)note_count * STARTUP_SOUND_NOTE_BYTES)
        return false;
    StartupSoundData parsed;
    memset(&parsed, 0, sizeof(parsed));
    parsed.stored = true;
    parsed.enabled = (flags & STARTUP_SOUND_FLAG_ENABLED) != 0u;
    parsed.harmonics = (flags & STARTUP_SOUND_FLAG_HARMONICS) != 0u;
    parsed.attack_ms = attack_ms < 2u ? 2u : attack_ms;
    parsed.decay_ms = decay_ms < 2u ? 2u : decay_ms;
    parsed.release_ms = release_ms < 4u ? 4u : release_ms;
    parsed.sustain_u8 = sustain_u8;
    parsed.amplitude_ma = amplitude_ma;
    parsed.duration_ms = duration_ms;
    parsed.note_count = note_count;
    parsed.total_bytes = size;
    parsed.crc32 = crc32;
    memcpy(parsed.name, blob + 16, STARTUP_SOUND_NAME_BYTES);
    uint16_t prev_start = 0;
    for (unsigned i = 0; i < note_count; ++i) {
        const uint8_t *entry = blob + STARTUP_SOUND_HEADER_BYTES + i * STARTUP_SOUND_NOTE_BYTES;
        const uint16_t start_ms = byte_order_read_u16_le(entry);
        const uint16_t dur_ms = byte_order_read_u16_le(entry + 2);
        const uint8_t pitch = entry[4];
        const uint8_t velocity = entry[5];
        if (start_ms < prev_start || start_ms > duration_ms || dur_ms == 0u ||
            dur_ms > STARTUP_SOUND_MAX_DURATION_MS || pitch < 12u || pitch > 118u ||
            velocity == 0u || velocity > 127u)
            return false;
        prev_start = start_ms;
        parsed.notes[i] = (StartupSoundNote){
            .start_ms = start_ms,
            .duration_ms = dur_ms,
            .pitch = pitch,
            .velocity = velocity,
        };
    }
    *out = parsed;
    return true;
}

void parameter_startup_sound_load(const ParameterStore *store,
                                  DriveState *drive,
                                  bool arm_pending) {
    if (!drive)
        return;
    memset(&drive->startup_sound, 0, sizeof(drive->startup_sound));
    for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s)
        drive->startup_sound.voice_slots[s] = -1;
    if (!store)
        return;
    const uint8_t *record =
        parameter_record(store->data, store->length, STARTUP_SOUND_RECORD_ID, 0);
    if (!record)
        return;
    if (byte_order_read_u32_le(record + 8) != STARTUP_SOUND_RECORD_TYPE)
        return;
    const uint32_t bytes = byte_order_read_u32_le(record + 12);
    const uint8_t *blob = record + PARAMETER_RECORD_HEADER;
    if (bytes < STARTUP_SOUND_HEADER_BYTES || bytes > STARTUP_SOUND_MAX_BYTES)
        return;
    const uint32_t crc = checksum_crc32(blob, bytes);
    if (startup_sound_parse(blob, bytes, crc, &drive->startup_sound.data) && arm_pending &&
        drive->startup_sound.data.enabled) {
        drive->startup_sound.pending = true;
    }
}

bool parameter_calibration_value(uint32_t id) {
    return (id >= 0x6202u && id <= 0x620bu && id != 0x6205u) || (id >= 0x6503u && id <= 0x650fu);
}

bool parameter_model_complete(const ParameterStore *store, uint32_t first, uint32_t last) {
    if (!store)
        return false;
    uint64_t generation = 0;
    for (uint32_t id = first; id <= last; ++id) {
        if (!parameter_calibration_value(id))
            continue;
        const uint8_t *record = parameter_record(store->data, store->length, id, 0);
        if (!record || byte_order_read_u32_le(record + 8) != PARAMETER_FLOAT32 ||
            byte_order_read_u32_le(record + 12) != 4 ||
            !isfinite(parameter_float_value(byte_order_read_u32_le(record + 24))))
            return false;
        const uint64_t current = byte_order_read_u64_le(record + 16);
        if (current < 2 || (generation && current != generation))
            return false;
        generation = current;
    }
    return generation != 0;
}

const ParameterStore *parameter_value_store(const Parameters *parameters, uint32_t id) {
    if (!parameter_calibration_value(id))
        return &parameters->store;
    if (id == 0x620au || id == 0x620bu) {
        const ParameterStore *curve = parameter_value_store(parameters, 0x6202u);
        return parameter_model_complete(curve, 0x6202u, 0x620bu) ? curve : NULL;
    }
    if (id >= 0x650cu && id <= 0x650fu) {
        const ParameterStore *base = parameter_value_store(parameters, 0x6503u);
        return parameter_model_complete(base, 0x6503u, 0x650fu) ? base : NULL;
    }
    const uint32_t first = id < 0x6500u ? 0x6202u : 0x6503u;
    const uint32_t last = id < 0x6500u ? 0x6209u : 0x650bu;
    const ParameterStore *store = &parameters->calibration_store;
    return store->tag == 0x324c4143u && store->context == parameters->backup_context &&
                   parameter_model_complete(store, first, last)
               ? store
               : NULL;
}

static bool model_snapshot_valid(const Parameters *parameters, uint32_t first, uint32_t last) {
    if (!parameter_model_complete(parameter_value_store(parameters, first), first, last))
        return false;
    for (unsigned i = 0; i < parameters->count; ++i)
        if (parameters->definitions[i].id >= first && parameters->definitions[i].id <= last &&
            parameter_calibration_value(parameters->definitions[i].id) && parameters->rejected[i])
            return false;
    return true;
}

uint32_t parameter_snapshot_copy(const Parameters *parameters, uint8_t *data, bool output_axis) {
    const ParameterStore *store = &parameters->store;
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        const uint32_t bytes = PARAMETER_RECORD_HEADER + byte_order_read_u32_le(record + 12);
        if (byte_order_read_u32_le(record + 4) || !output_axis || id != 0x5101u) {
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
        const uint8_t *record =
            store ? parameter_record(store->data, store->length, definition->id, 0) : NULL;
        float v = definition->default_value;
        if (record && !(definition->flags & PARAMETER_READ_ONLY)) {
            if (byte_order_read_u32_le(record + 8) == 0 &&
                byte_order_read_u32_le(record + 12) == 0) {

            } else if (byte_order_read_u32_le(record + 8) == definition->type &&
                       byte_order_read_u32_le(record + 12) == 4 &&
                       parameter_value_valid(
                           definition,
                           parameter_decode(definition, byte_order_read_u32_le(record + 24)))) {
                v = parameter_decode(definition, byte_order_read_u32_le(record + 24));
                parameter_config_assign(&candidate, definition->id, v);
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
         candidate.torque.friction.stribeck_rad_s != 0) &&
        !model_snapshot_valid(parameters, 0x6202u, 0x6209u)) {
        candidate.torque.friction.static_positive_a = 0;
        candidate.torque.friction.static_negative_a = 0;
        candidate.torque.friction.stribeck_rad_s = 0;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id >= 0x6207 &&
                parameters->definitions[i].id <= 0x6209) {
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
            if (parameters->definitions[i].id == 0x620au ||
                parameters->definitions[i].id == 0x620bu) {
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
        harmonic_changed |=
            parameter_config_value(&candidate, id) != parameter_config_value(limits, id);
    if (harmonic_changed && !model_snapshot_valid(parameters, 0x6503u, 0x650bu)) {
        const float gain = candidate.torque.harmonic.gain,
                    limit = candidate.torque.harmonic.limit_nm;
        candidate.torque.harmonic = limits->torque.harmonic;
        candidate.torque.harmonic.gain = gain;
        candidate.torque.harmonic.limit_nm = limit;
        for (unsigned i = 0; i < parameters->count; ++i)
            if (parameters->definitions[i].id >= 0x6503u &&
                parameters->definitions[i].id <= 0x650fu) {
                parameters->values[i] = parameters->saved[i] =
                    parameters->definitions[i].default_value;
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
    parameter_startup_sound_load(&parameters->store, drive, true);
}

bool parameters_saving(const Parameters *parameters) {
    return parameters_control_saving(parameters) || parameters->fault_store.phase ||
           parameters->backup_log_preparing;
}

bool parameters_control_saving(const Parameters *parameters) {
    return parameters->save_client >= 0 || parameters->external_save ||
           parameters->backup_parameter_saving || parameters->calibration_store.phase;
}
