#include "byte_order.h"
#include "checksum.h"
#include "sdo_internal.h"
#include <math.h>

COLD_RAM DriveConfig sdo_scratch_candidate;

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

bool sdo_curve_id(uint32_t id) {
    return id == SDO_TORQUE_TABLE_ID || id == SDO_STALL_TABLE_ID;
}

static bool curve_arrays_equal(
    uint32_t ca, const float *ax, const float *ay, uint32_t cb, const float *bx, const float *by) {
    if (ca != cb)
        return false;
    for (uint32_t i = 0u; i < ca; ++i)
        if (sdo_float_bits(ax[i]) != sdo_float_bits(bx[i]) ||
            sdo_float_bits(ay[i]) != sdo_float_bits(by[i]))
            return false;
    return true;
}

bool sdo_torque_table_equal(const TorqueCalibration *a, const TorqueCalibration *b) {
    return curve_arrays_equal(
        a->count, a->current_a, a->torque_nm, b->count, b->current_a, b->torque_nm);
}

bool sdo_stall_table_equal(const StallCurve *a, const StallCurve *b) {
    return curve_arrays_equal(
        a->count, a->current_a, a->duration_s, b->count, b->current_a, b->duration_s);
}

static uint32_t
curve_encode(uint32_t count, const float *x, const float *y, uint32_t max_points, uint8_t *out) {
    const uint32_t n = count <= max_points ? count : max_points;
    byte_order_write_u32_le(out, n);
    for (uint32_t i = 0u; i < n; ++i) {
        byte_order_write_u32_le(out + 4u + i * 8u, sdo_float_bits(x[i]));
        byte_order_write_u32_le(out + 8u + i * 8u, sdo_float_bits(y[i]));
    }
    return 4u + n * 8u;
}

static bool curve_decode(
    const uint8_t *blob, uint32_t bytes, uint32_t max_points, uint32_t *count, float *x, float *y) {
    if (!blob || bytes < 4u)
        return false;
    const uint32_t n = byte_order_read_u32_le(blob);
    if (n > max_points || bytes != 4u + n * 8u)
        return false;
    *count = n;
    for (uint32_t i = 0u; i < n; ++i) {
        x[i] = sdo_float_value(byte_order_read_u32_le(blob + 4u + i * 8u));
        y[i] = sdo_float_value(byte_order_read_u32_le(blob + 8u + i * 8u));
    }
    return true;
}

uint32_t sdo_torque_table_encode(const TorqueCalibration *table, uint8_t *out) {
    return curve_encode(
        table->count, table->current_a, table->torque_nm, ACTUATOR_TORQUE_POINTS, out);
}

uint32_t sdo_stall_table_encode(const StallCurve *table, uint8_t *out) {
    return curve_encode(
        table->count, table->current_a, table->duration_s, ACTUATOR_STALL_POINTS, out);
}

bool sdo_torque_table_decode(const uint8_t *blob, uint32_t bytes, TorqueCalibration *out) {
    if (!out)
        return false;
    memset(out, 0, sizeof(*out));
    return curve_decode(
               blob, bytes, ACTUATOR_TORQUE_POINTS, &out->count, out->current_a, out->torque_nm) &&
           actuator_torque_validate(out);
}

bool sdo_stall_table_decode(const uint8_t *blob, uint32_t bytes, StallCurve *out) {
    if (!out)
        return false;
    memset(out, 0, sizeof(*out));
    return curve_decode(
               blob, bytes, ACTUATOR_STALL_POINTS, &out->count, out->current_a, out->duration_s) &&
           actuator_stall_validate(out);
}

bool sdo_calibration_value(uint32_t id) {
    return (id >= 0xE201u && id <= 0xE209u) || (id >= 0xE301u && id <= 0xE30du) ||
           (id >= 0xE401u && id <= 0xE403u);
}

static bool model_complete_indexed(const SdoStore *store,
                                   const SdoRecordIndex *index,
                                   bool index_valid,
                                   uint32_t first,
                                   uint32_t last) {
    if (!store)
        return false;
    uint64_t generation = 0;
    for (uint32_t id = first; id <= last; ++id) {
        if (!sdo_calibration_value(id))
            continue;
        const uint8_t *record = index_valid ? sdo_index_find(index, id, 0u)
                                            : sdo_record(store->data, store->length, id, 0u);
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

bool sdo_model_complete(const SdoStore *store, uint32_t first, uint32_t last) {
    return model_complete_indexed(store, NULL, false, first, last);
}

const SdoStore *sdo_value_store(const SdoService *sdo, uint32_t id) {
    if (!sdo_calibration_value(id))
        return &sdo->store;
    if (id == 0xE401u) {
        const SdoStore *store = &sdo->calibration_store;
        return store->tag == SDO_CAL_STORE_TAG && store->context == sdo->backup_context &&
                       sdo_model_complete(store, 0xE401u, 0xE401u)
                   ? store
                   : NULL;
    }
    if (id == 0xE402u || id == 0xE403u) {
        const SdoStore *base = sdo_value_store(sdo, 0xE401u);
        return sdo_model_complete(base, 0xE401u, 0xE403u) ? base : NULL;
    }
    if (id == 0xE208u || id == 0xE209u) {
        const SdoStore *curve = sdo_value_store(sdo, 0xE201u);
        return sdo_model_complete(curve, 0xE201u, 0xE209u) ? curve : NULL;
    }
    if (id >= 0xE30au && id <= 0xE30du) {
        const SdoStore *base = sdo_value_store(sdo, 0xE301u);
        return sdo_model_complete(base, 0xE301u, 0xE30du) ? base : NULL;
    }
    const uint32_t first = id < 0xE300u ? 0xE201u : 0xE301u;
    const uint32_t last = id < 0xE300u ? 0xE207u : 0xE309u;
    const SdoStore *store = &sdo->calibration_store;
    return store->tag == SDO_CAL_STORE_TAG && store->context == sdo->backup_context &&
                   sdo_model_complete(store, first, last)
               ? store
               : NULL;
}

static bool model_snapshot_valid(const SdoService *sdo, uint32_t first, uint32_t last) {
    if (!sdo_model_complete(sdo_value_store(sdo, first), first, last))
        return false;
    for (unsigned i = sdo_lower_bound(sdo, first); i < sdo->count && sdo->definitions[i].id <= last;
         ++i)
        if (sdo_calibration_value(sdo->definitions[i].id) && sdo->rejected[i])
            return false;
    return true;
}

uint32_t sdo_snapshot_copy_filtered(const SdoService *sdo, uint8_t *data, bool skip_startup_sound) {
    const SdoStore *store = &sdo->store;
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        const uint32_t instance = byte_order_read_u32_le(record + 4);
        const uint32_t bytes = SDO_RECORD_HEADER + byte_order_read_u32_le(record + 12);
        const bool skip_startup =
            skip_startup_sound && instance == 0u && id == STARTUP_SOUND_RECORD_ID;
        if (!skip_startup) {
            if (data)
                memcpy(data + length, record, bytes);
            length += bytes;
        }
        offset += bytes;
    }
    return length;
}

uint32_t sdo_snapshot_copy(const SdoService *sdo, uint8_t *data) {
    return sdo_snapshot_copy_filtered(sdo, data, false);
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
    sdo->torque_table = limits->torque_calibration;
    sdo->saved_torque_table = limits->torque_calibration;
    sdo->stall_table = limits->stall_curve;
    sdo->saved_stall_table = limits->stall_curve;
    sdo_scratch_candidate = *limits;
    SdoRecordIndex store_index;
    const bool store_indexed = sdo_index_open(&store_index, sdo->store.data, sdo->store.length);
    const uint32_t context_ids[2] = {0x1101u, 0x1201u};
    for (unsigned k = 0u; k < 2u; ++k) {
        const unsigned idx = sdo_find_entry(sdo, context_ids[k]);
        if (idx >= sdo->count)
            continue;
        const SdoDefinition *definition = &sdo->definitions[idx];
        const uint8_t *record =
            store_indexed ? sdo_index_find(&store_index, definition->id, 0u)
                          : sdo_record(sdo->store.data, sdo->store.length, definition->id, 0u);
        if (record && !(definition->flags & SDO_FLAG_READ_ONLY) &&
            byte_order_read_u32_le(record + 8) == definition->type &&
            byte_order_read_u32_le(record + 12) == 4) {
            const float v = sdo_decode(definition, byte_order_read_u32_le(record + 24));
            if (sdo_value_valid(definition, v))
                sdo_config_assign(&sdo_scratch_candidate, definition->id, v);
        }
    }
    sdo->backup_context = sdo_calibration_context(limits, &sdo_scratch_candidate);
    SdoRecordIndex cal_index;
    const bool cal_indexed =
        sdo_index_open(&cal_index, sdo->calibration_store.data, sdo->calibration_store.length);
    const bool cal_ctx_ok = sdo->calibration_store.tag == SDO_CAL_STORE_TAG &&
                            sdo->calibration_store.context == sdo->backup_context;
    const bool cal_e207 =
        cal_ctx_ok &&
        model_complete_indexed(&sdo->calibration_store, &cal_index, cal_indexed, 0xE201u, 0xE207u);
    const bool cal_e209 =
        cal_e207 &&
        model_complete_indexed(&sdo->calibration_store, &cal_index, cal_indexed, 0xE201u, 0xE209u);
    const bool cal_e309 =
        cal_ctx_ok &&
        model_complete_indexed(&sdo->calibration_store, &cal_index, cal_indexed, 0xE301u, 0xE309u);
    const bool cal_e30d =
        cal_e309 &&
        model_complete_indexed(&sdo->calibration_store, &cal_index, cal_indexed, 0xE301u, 0xE30du);
    const bool cal_e401 =
        cal_ctx_ok &&
        model_complete_indexed(&sdo->calibration_store, &cal_index, cal_indexed, 0xE401u, 0xE401u);
    const bool cal_e403 =
        cal_e401 &&
        model_complete_indexed(&sdo->calibration_store, &cal_index, cal_indexed, 0xE401u, 0xE403u);
    for (unsigned i = 0; i < sdo->count; ++i) {
        const SdoDefinition *definition = &sdo->definitions[i];
        const uint32_t id = definition->id;
        const SdoStore *store = NULL;
        if (!sdo_calibration_value(id)) {
            store = &sdo->store;
        } else {
            const bool ok = id == 0xE401u                      ? cal_e401
                            : (id == 0xE402u || id == 0xE403u) ? cal_e403
                            : (id == 0xE208u || id == 0xE209u) ? cal_e209
                            : (id >= 0xE30au && id <= 0xE30du) ? cal_e30d
                            : (id < 0xE300u)                   ? cal_e207
                                                               : cal_e309;
            store = ok ? &sdo->calibration_store : NULL;
        }
        const uint8_t *record = NULL;
        if (store == &sdo->store) {
            record = store_indexed ? sdo_index_find(&store_index, id, 0u)
                                   : sdo_record(store->data, store->length, id, 0u);
        } else if (store == &sdo->calibration_store) {
            record = cal_indexed ? sdo_index_find(&cal_index, id, 0u)
                                 : sdo_record(store->data, store->length, id, 0u);
        }
        float v = definition->default_value;
        if (definition->type == SDO_TYPE_CURVE) {
            if (record && !(definition->flags & SDO_FLAG_READ_ONLY)) {
                const uint32_t rtype = byte_order_read_u32_le(record + 8);
                const uint32_t rlen = byte_order_read_u32_le(record + 12);
                const uint8_t *body = record + SDO_RECORD_HEADER;
                if (rtype == 0 && rlen == 0) {
                } else if (rtype == SDO_TYPE_CURVE && definition->id == SDO_TORQUE_TABLE_ID) {
                    TorqueCalibration parsed;
                    if (sdo_torque_table_decode(body, rlen, &parsed)) {
                        sdo_scratch_candidate.torque_calibration = parsed;
                        sdo->torque_table = parsed;
                        sdo->saved_torque_table = parsed;
                        v = (float)parsed.count;
                    } else
                        sdo->rejected[i] = true;
                } else if (rtype == SDO_TYPE_CURVE && definition->id == SDO_STALL_TABLE_ID) {
                    StallCurve parsed;
                    if (sdo_stall_table_decode(body, rlen, &parsed)) {
                        sdo_scratch_candidate.stall_curve = parsed;
                        sdo->stall_table = parsed;
                        sdo->saved_stall_table = parsed;
                        v = (float)parsed.count;
                    } else
                        sdo->rejected[i] = true;
                } else
                    sdo->rejected[i] = true;
            }
            sdo->saved[i] = v;
            sdo->values[i] = v;
            continue;
        }
        if (record && !(definition->flags & SDO_FLAG_READ_ONLY)) {
            if (byte_order_read_u32_le(record + 8) == 0 &&
                byte_order_read_u32_le(record + 12) == 0) {

            } else if (byte_order_read_u32_le(record + 8) == definition->type &&
                       byte_order_read_u32_le(record + 12) == 4 &&
                       sdo_value_valid(
                           definition,
                           sdo_decode(definition, byte_order_read_u32_le(record + 24)))) {
                v = sdo_decode(definition, byte_order_read_u32_le(record + 24));
                sdo_config_assign(&sdo_scratch_candidate, definition->id, v);
            } else
                sdo->rejected[i] = true;
        }
        sdo->saved[i] = v;
        sdo->values[i] = v;
    }
    if ((sdo_scratch_candidate.torque.residual.model.positive_nm !=
             limits->torque.residual.model.positive_nm ||
         sdo_scratch_candidate.torque.residual.model.stiffness_nm_rad !=
             limits->torque.residual.model.stiffness_nm_rad) &&
        !model_snapshot_valid(sdo, 0xE401u, 0xE403u)) {
        sdo_scratch_candidate.torque.residual.model = limits->torque.residual.model;
        for (unsigned i = sdo_lower_bound(sdo, 0xE402u);
             i < sdo->count && sdo->definitions[i].id <= 0xE403u;
             ++i) {
            sdo->values[i] = sdo->saved[i] = sdo->definitions[i].default_value;
            sdo->rejected[i] = true;
        }
    }
    if ((sdo_scratch_candidate.torque.friction.static_positive_a != 0 ||
         sdo_scratch_candidate.torque.friction.static_negative_a != 0 ||
         sdo_scratch_candidate.torque.friction.stribeck_rad_s != 0) &&
        !model_snapshot_valid(sdo, 0xE201u, 0xE207u)) {
        sdo_scratch_candidate.torque.friction.static_positive_a = 0;
        sdo_scratch_candidate.torque.friction.static_negative_a = 0;
        sdo_scratch_candidate.torque.friction.stribeck_rad_s = 0;
        for (unsigned i = sdo_lower_bound(sdo, 0xE205u);
             i < sdo->count && sdo->definitions[i].id <= 0xE207u;
             ++i) {
            sdo->values[i] = sdo->saved[i] = 0;
            sdo->rejected[i] = true;
        }
    }
    if ((sdo_scratch_candidate.torque.friction.sigma0_a_rad != 0 ||
         sdo_scratch_candidate.torque.friction.sigma1_a_s_rad != 0) &&
        (!model_snapshot_valid(sdo, 0xE201u, 0xE209u) ||
         sdo_scratch_candidate.torque.friction.sigma0_a_rad <= 0)) {
        sdo_scratch_candidate.torque.friction.sigma0_a_rad = 0;
        sdo_scratch_candidate.torque.friction.sigma1_a_s_rad = 0;
        for (unsigned i = sdo_lower_bound(sdo, 0xE208u);
             i < sdo->count && sdo->definitions[i].id <= 0xE209u;
             ++i) {
            sdo->values[i] = sdo->saved[i] = 0;
            sdo->rejected[i] = true;
        }
    }
    if (!model_snapshot_valid(sdo, 0xE301u, 0xE30du)) {
        for (unsigned i = sdo_lower_bound(sdo, 0xE30au);
             i < sdo->count && sdo->definitions[i].id <= 0xE30du;
             ++i) {
            const uint32_t id = sdo->definitions[i].id;
            sdo_config_assign(&sdo_scratch_candidate, id, 0);
            sdo->values[i] = sdo->saved[i] = 0;
        }
    }
    bool harmonic_changed = false;
    for (uint32_t id = 0xE301u; id <= 0xE309u; ++id)
        harmonic_changed |=
            sdo_config_value(&sdo_scratch_candidate, id) != sdo_config_value(limits, id);
    if (harmonic_changed && !model_snapshot_valid(sdo, 0xE301u, 0xE309u)) {
        const float gain = sdo_scratch_candidate.torque.harmonic_reducer_torque_harmonic.gain,
                    limit = sdo_scratch_candidate.torque.harmonic_reducer_torque_harmonic.limit_nm;
        sdo_scratch_candidate.torque.harmonic_reducer_torque_harmonic =
            limits->torque.harmonic_reducer_torque_harmonic;
        sdo_scratch_candidate.torque.harmonic_reducer_torque_harmonic.gain = gain;
        sdo_scratch_candidate.torque.harmonic_reducer_torque_harmonic.limit_nm = limit;
        for (unsigned i = sdo_lower_bound(sdo, 0xE301u);
             i < sdo->count && sdo->definitions[i].id <= 0xE30du;
             ++i) {
            sdo->values[i] = sdo->saved[i] = sdo->definitions[i].default_value;
            sdo->rejected[i] = true;
        }
    }
    if (sdo_config_valid(&sdo_scratch_candidate))
        sdo_config_apply(drive, &sdo_scratch_candidate);
    else {
        memset(sdo->rejected, true, sdo->count);
        sdo->torque_table = limits->torque_calibration;
        sdo->saved_torque_table = limits->torque_calibration;
        sdo->stall_table = limits->stall_curve;
        sdo->saved_stall_table = limits->stall_curve;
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
