#include "byte_order.h"
#include "checksum.h"
#include "sdo_internal.h"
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

void sdo_startup_sound_load(const SdoStore *store, DriveState *drive, bool arm_pending) {
    if (!drive)
        return;
    memset(&drive->startup_sound, 0, sizeof(drive->startup_sound));
    for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s)
        drive->startup_sound.voice_slots[s] = -1;
    if (!store)
        return;
    const uint8_t *record = sdo_record(store->data, store->length, STARTUP_SOUND_RECORD_ID, 0);
    if (!record)
        return;
    if (byte_order_read_u32_le(record + 8) != STARTUP_SOUND_RECORD_TYPE)
        return;
    const uint32_t bytes = byte_order_read_u32_le(record + 12);
    const uint8_t *blob = record + SDO_RECORD_HEADER;
    if (bytes < STARTUP_SOUND_HEADER_BYTES || bytes > STARTUP_SOUND_MAX_BYTES)
        return;
    const uint32_t crc = checksum_crc32(blob, bytes);
    if (startup_sound_parse(blob, bytes, crc, &drive->startup_sound.data) && arm_pending &&
        drive->startup_sound.data.enabled) {
        drive->startup_sound.pending = true;
    }
}

bool sdo_calibration_value(uint32_t id) {
    return (id >= 0x8103u && id <= 0x810fu) || (id >= 0x8203u && id <= 0x820bu);
}

bool sdo_model_complete(const SdoStore *store, uint32_t first, uint32_t last) {
    if (!store)
        return false;
    uint64_t generation = 0;
    for (uint32_t id = first; id <= last; ++id) {
        if (!sdo_calibration_value(id))
            continue;
        const uint8_t *record = sdo_record(store->data, store->length, id, 0);
        if (!record || byte_order_read_u32_le(record + 8) != SDO_TYPE_FLOAT32 ||
            byte_order_read_u32_le(record + 12) != 4 ||
            !isfinite(sdo_float_value(byte_order_read_u32_le(record + 24))))
            return false;
        const uint64_t current = byte_order_read_u64_le(record + 16);
        if (current < 2 || (generation && current != generation))
            return false;
        generation = current;
    }
    return generation != 0;
}

const SdoStore *sdo_value_store(const SdoService *sdo, uint32_t id) {
    if (!sdo_calibration_value(id))
        return &sdo->store;
    if (id == 0x820au || id == 0x820bu) {
        const SdoStore *curve = sdo_value_store(sdo, 0x8203u);
        return sdo_model_complete(curve, 0x8203u, 0x820bu) ? curve : NULL;
    }
    if (id >= 0x810cu && id <= 0x810fu) {
        const SdoStore *base = sdo_value_store(sdo, 0x8103u);
        return sdo_model_complete(base, 0x8103u, 0x810fu) ? base : NULL;
    }
    const uint32_t first = id >= 0x8200u ? 0x8203u : 0x8103u;
    const uint32_t last = id >= 0x8200u ? 0x8209u : 0x810bu;
    const SdoStore *store = &sdo->calibration_store;
    return store->tag == SDO_CAL_STORE_TAG && store->context == sdo->backup_context &&
                   sdo_model_complete(store, first, last)
               ? store
               : NULL;
}

static bool model_snapshot_valid(const SdoService *sdo, uint32_t first, uint32_t last) {
    if (!sdo_model_complete(sdo_value_store(sdo, first), first, last))
        return false;
    for (unsigned i = 0; i < sdo->count; ++i)
        if (sdo->definitions[i].id >= first && sdo->definitions[i].id <= last &&
            sdo_calibration_value(sdo->definitions[i].id) && sdo->rejected[i])
            return false;
    return true;
}

uint32_t sdo_snapshot_copy_filtered(const SdoService *sdo,
                                    uint8_t *data,
                                    bool output_axis,
                                    bool skip_startup_sound) {
    const SdoStore *store = &sdo->store;
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        const uint32_t instance = byte_order_read_u32_le(record + 4);
        const uint32_t bytes = SDO_RECORD_HEADER + byte_order_read_u32_le(record + 12);
        const bool skip_output_pos = instance == 0u && output_axis && id == 0x9601u;
        const bool skip_startup =
            skip_startup_sound && instance == 0u && id == STARTUP_SOUND_RECORD_ID;
        if (!skip_output_pos && !skip_startup) {
            if (data)
                memcpy(data + length, record, bytes);
            length += bytes;
        }
        offset += bytes;
    }
    return length;
}

uint32_t sdo_snapshot_copy(const SdoService *sdo, uint8_t *data, bool output_axis) {
    return sdo_snapshot_copy_filtered(sdo, data, output_axis, false);
}

void sdo_init(
    SdoService *sdo, DriveState *drive, const DriveConfig *limits, FlashStorage io, uint32_t boot) {
    memset(sdo, 0, sizeof(*sdo));
    sdo->boot = boot;
    sdo->revision = 1;
    sdo->saved_revision = 1;
    sdo->save_client = -1;
    sdo_catalog_init(sdo, limits);
    sdo_store_init(&sdo->store, io);
    sdo_backup_open(sdo, limits, io);
    DriveConfig candidate = *limits;
    for (unsigned i = 0; i < sdo->count; ++i) {
        const SdoDefinition *definition = &sdo->definitions[i];
        if (definition->id != 0x1107u && definition->id != 0x1301u)
            continue;
        const uint8_t *record = sdo_record(sdo->store.data, sdo->store.length, definition->id, 0);
        if (record && !(definition->flags & SDO_FLAG_READ_ONLY) &&
            byte_order_read_u32_le(record + 8) == definition->type &&
            byte_order_read_u32_le(record + 12) == 4) {
            const float v = sdo_decode(definition, byte_order_read_u32_le(record + 24));
            if (sdo_value_valid(definition, v))
                sdo_config_assign(&candidate, definition->id, v);
        }
    }
    sdo->backup_context = sdo_calibration_context(limits, &candidate);
    for (unsigned i = 0; i < sdo->count; ++i) {
        const SdoDefinition *definition = &sdo->definitions[i];
        const SdoStore *store = sdo_value_store(sdo, definition->id);
        const uint8_t *record =
            store ? sdo_record(store->data, store->length, definition->id, 0) : NULL;
        float v = definition->default_value;
        if (record && !(definition->flags & SDO_FLAG_READ_ONLY)) {
            if (byte_order_read_u32_le(record + 8) == 0 &&
                byte_order_read_u32_le(record + 12) == 0) {

            } else if (byte_order_read_u32_le(record + 8) == definition->type &&
                       byte_order_read_u32_le(record + 12) == 4 &&
                       sdo_value_valid(
                           definition,
                           sdo_decode(definition, byte_order_read_u32_le(record + 24)))) {
                v = sdo_decode(definition, byte_order_read_u32_le(record + 24));
                sdo_config_assign(&candidate, definition->id, v);
            } else
                sdo->rejected[i] = true;
        }
        sdo->saved[i] = v;
        sdo->values[i] = v;
    }
    if ((candidate.torque.friction.static_positive_a != 0 ||
         candidate.torque.friction.static_negative_a != 0 ||
         candidate.torque.friction.stribeck_rad_s != 0) &&
        !model_snapshot_valid(sdo, 0x8203u, 0x8209u)) {
        candidate.torque.friction.static_positive_a = 0;
        candidate.torque.friction.static_negative_a = 0;
        candidate.torque.friction.stribeck_rad_s = 0;
        for (unsigned i = 0; i < sdo->count; ++i)
            if (sdo->definitions[i].id >= 0x8207u && sdo->definitions[i].id <= 0x8209u) {
                sdo->values[i] = sdo->saved[i] = 0;
                sdo->rejected[i] = true;
            }
    }
    if ((candidate.torque.friction.sigma0_a_rad != 0 ||
         candidate.torque.friction.sigma1_a_s_rad != 0) &&
        (!model_snapshot_valid(sdo, 0x8203u, 0x820bu) ||
         candidate.torque.friction.sigma0_a_rad <= 0)) {
        candidate.torque.friction.sigma0_a_rad = 0;
        candidate.torque.friction.sigma1_a_s_rad = 0;
        for (unsigned i = 0; i < sdo->count; ++i)
            if (sdo->definitions[i].id == 0x820au || sdo->definitions[i].id == 0x820bu) {
                sdo->values[i] = sdo->saved[i] = 0;
                sdo->rejected[i] = true;
            }
    }
    if (!model_snapshot_valid(sdo, 0x8103u, 0x810fu)) {
        for (unsigned i = 0; i < sdo->count; ++i) {
            const uint32_t id = sdo->definitions[i].id;
            if (id >= 0x810cu && id <= 0x810fu) {
                sdo_config_assign(&candidate, id, 0);
                sdo->values[i] = sdo->saved[i] = 0;
            }
        }
    }
    bool harmonic_changed = false;
    for (uint32_t id = 0x8103u; id <= 0x810bu; ++id)
        harmonic_changed |= sdo_config_value(&candidate, id) != sdo_config_value(limits, id);
    if (harmonic_changed && !model_snapshot_valid(sdo, 0x8103u, 0x810bu)) {
        const float gain = candidate.torque.harmonic.gain,
                    limit = candidate.torque.harmonic.limit_nm;
        candidate.torque.harmonic = limits->torque.harmonic;
        candidate.torque.harmonic.gain = gain;
        candidate.torque.harmonic.limit_nm = limit;
        for (unsigned i = 0; i < sdo->count; ++i)
            if (sdo->definitions[i].id >= 0x8103u && sdo->definitions[i].id <= 0x810fu) {
                sdo->values[i] = sdo->saved[i] = sdo->definitions[i].default_value;
                sdo->rejected[i] = true;
            }
    }
    if (sdo_config_valid(&candidate))
        sdo_config_apply(drive, &candidate);
    else {
        memset(sdo->rejected, true, sdo->count);
        for (unsigned i = 0; i < sdo->count; ++i)
            sdo->values[i] = sdo->saved[i] = sdo->definitions[i].default_value;
    }
    sdo->backup_context = sdo_calibration_context(limits, &drive->config);
    sdo_backup_init(sdo, drive, limits);
    for (unsigned i = 0; i < sdo->count; ++i) {
        sdo->observed[i] = sdo_config_value(&drive->config, sdo->definitions[i].id);
        if (sdo->definitions[i].flags & SDO_FLAG_READ_ONLY)
            sdo->values[i] = sdo->saved[i] = sdo->observed[i];
    }
    sdo_startup_sound_load(&sdo->store, drive, true);
}

bool sdo_saving(const SdoService *sdo) {
    return sdo_control_saving(sdo) || sdo->fault_store.phase || sdo->backup_log_preparing;
}

bool sdo_control_saving(const SdoService *sdo) {
    return sdo->save_client >= 0 || sdo->external_save || sdo->backup_sdo_saving ||
           sdo->calibration_store.phase;
}
