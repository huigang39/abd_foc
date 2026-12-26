#include "byte_order.h"
#include "checksum.h"
#include "sdo_internal.h"
#include "profiler.h"
#include "event_log.h"
#include <stdatomic.h>

static void
staged_config(DriveConfig *candidate, const DriveConfig *limits, const SdoService *sdo) {
    *candidate = *limits;
    candidate->torque_calibration = sdo->torque_table;
    candidate->stall_curve = sdo->stall_table;
    for (unsigned i = 0; i < sdo->count; ++i) {
        const SdoDefinition *def = &sdo->definitions[i];
        if (def->type == SDO_TYPE_CURVE)
            continue;
        if (!(def->flags & SDO_FLAG_READ_ONLY) &&
            (sdo->values[i] != def->default_value || def->id == 0x2105u))
            sdo_config_assign(candidate, def->id, sdo->values[i]);
    }
}

static bool scaled_input(uint32_t id) {
    switch (id) {
    case 0x9202u:
    case 0x3102u:
    case 0x6108u:
        return true;
    default:
        return false;
    }
}

static bool pdo_tuned_id(uint16_t id) {
    switch (id) {
    case 0x4202u:
    case 0x4203u:
    case 0x4204u:
    case 0x4205u:
    case 0x420Cu:
    case 0x4302u:
    case 0x4303u:
    case 0x4304u:
    case 0x4305u:
    case 0x4402u:
    case 0x4403u:
    case 0x4404u:
    case 0x4405u:
    case 0x4503u:
        return true;
    default:
        return false;
    }
}

static uint32_t
snapshot_copy_for_save(const SdoService *sdo, const DriveConfig *limits, uint8_t *data) {
    const SdoStore *store = &sdo->store;
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        const uint32_t instance = byte_order_read_u32_le(record + 4);
        const uint32_t bytes = SDO_RECORD_HEADER + byte_order_read_u32_le(record + 12);
        bool drop = false;
        if (instance == 0u && !sdo_calibration_value(id)) {
            if (id == SDO_TORQUE_TABLE_ID) {
                drop = sdo_torque_table_equal(&sdo->torque_table, &limits->torque_calibration);
            } else if (id == SDO_STALL_TABLE_ID) {
                drop = sdo_stall_table_equal(&sdo->stall_table, &limits->stall_curve);
            } else {
                const unsigned idx = sdo_find_entry(sdo, id);
                if (idx < sdo->count) {
                    const SdoDefinition *def = &sdo->definitions[idx];
                    if (!(def->flags & SDO_FLAG_READ_ONLY) &&
                        sdo->values[idx] == def->default_value)
                        drop = true;
                }
            }
        }
        if (!drop) {
            if (data)
                memcpy(data + length, record, bytes);
            length += bytes;
        }
        offset += bytes;
    }
    return length;
}

static bool begin_save(SdoService *sdo, const DriveConfig *limits) {
    uint32_t length = snapshot_copy_for_save(sdo, limits, sdo->buffer);
    SdoRecordWriter writer;
    if (!sdo_writer_open(&writer, sdo->buffer, length))
        return false;
    const uint64_t generation = sdo->store.generation + 1;
    for (unsigned i = 0; i < sdo->count; ++i) {
        const SdoDefinition *def = &sdo->definitions[i];
        if ((def->flags & SDO_FLAG_READ_ONLY) || sdo_calibration_value(def->id) ||
            def->type == SDO_TYPE_CURVE)
            continue;
        if (sdo->values[i] == def->default_value)
            continue;
        const uint32_t encoded = sdo_encode(def, sdo->values[i]);
        if (!sdo_writer_update(&writer, def->id, (uint16_t)def->type, encoded, generation))
            return false;
    }
    if (!sdo_torque_table_equal(&sdo->torque_table, &limits->torque_calibration)) {
        uint8_t blob[SDO_TABLE_MAX_BYTES];
        const uint32_t blob_len = sdo_torque_table_encode(&sdo->torque_table, blob);
        if (!sdo_writer_set(
                &writer, SDO_TORQUE_TABLE_ID, 0u, SDO_TYPE_CURVE, blob, blob_len, generation))
            return false;
    }
    if (!sdo_stall_table_equal(&sdo->stall_table, &limits->stall_curve)) {
        uint8_t blob[SDO_TABLE_MAX_BYTES];
        const uint32_t blob_len = sdo_stall_table_encode(&sdo->stall_table, blob);
        if (!sdo_writer_set(
                &writer, SDO_STALL_TABLE_ID, 0u, SDO_TYPE_CURVE, blob, blob_len, generation))
            return false;
    }
    return sdo_store_begin(&sdo->store, sdo->buffer, writer.size);
}

static uint32_t snapshot_copy_without_startup_sound(const SdoService *sdo, uint8_t *data) {
    return sdo_snapshot_copy_filtered(sdo, data, true);
}

uint32_t sdo_startup_sound_free_bytes(const SdoService *sdo) {
    if (!sdo)
        return 0u;
    const uint32_t used = snapshot_copy_without_startup_sound(sdo, NULL);
    if (SDO_DATA_MAX <= used + SDO_RECORD_HEADER)
        return 0u;
    const uint32_t avail = SDO_DATA_MAX - used - SDO_RECORD_HEADER;
    return avail > STARTUP_SOUND_MAX_BYTES ? STARTUP_SOUND_MAX_BYTES : avail;
}

static bool begin_startup_sound_save(SdoService *sdo, const uint8_t *blob, uint32_t blob_len) {
    sdo->startup_sound_error_cause = 0u;
    sdo->startup_sound_error_needed = blob_len;
    if (SDO_DATA_MAX < STARTUP_SOUND_MAX_BYTES + 256u) {
        sdo->startup_sound_error_cause = 1u;
        return false;
    }
    uint32_t length = snapshot_copy_without_startup_sound(sdo, sdo->buffer);
    const uint64_t generation = sdo->store.generation + 1u;
    if (blob && blob_len > 0u) {
        if (blob_len > SDO_DATA_MAX - SDO_RECORD_HEADER ||
            length + SDO_RECORD_HEADER + blob_len > SDO_DATA_MAX ||
            !sdo_record_set(sdo->buffer,
                            &length,
                            STARTUP_SOUND_RECORD_ID,
                            0u,
                            STARTUP_SOUND_RECORD_TYPE,
                            blob,
                            blob_len,
                            generation)) {
            sdo->startup_sound_error_cause = 1u;
            return false;
        }
    }
    if (!sdo_store_begin(&sdo->store, sdo->buffer, length)) {
        sdo->startup_sound_error_cause = 2u;
        return false;
    }
    return true;
}

#if defined(__GNUC__) || defined(__clang__)
typedef uint32_t __attribute__((__may_alias__)) ConfigWord;
#endif

static void config_digest(const void *data, size_t size, uint32_t *out_a, uint32_t *out_b) {
    uint32_t h0 = 2166136261u;
    uint32_t h1 = 0x9e3779b9u;
    const uint8_t *bytes = data;
#if defined(__GNUC__) || defined(__clang__)
    if (((uintptr_t)bytes & 3u) == 0u) {
        const ConfigWord *words = data;
        const size_t count = size >> 2;
        const size_t count4 = count & ~(size_t)3u;
        uint32_t a0 = 2166136261u, a1 = 0x85ebca6bu;
        uint32_t b0 = 0x9e3779b9u, b1 = 0xc2b2ae35u;
        for (size_t i = 0u; i < count4; i += 4u) {
            const uint32_t w0 = words[i];
            const uint32_t w1 = words[i + 1u];
            const uint32_t w2 = words[i + 2u];
            const uint32_t w3 = words[i + 3u];
            a0 = (a0 ^ w0) * 16777619u;
            a1 = (a1 ^ w1) * 16777619u;
            b0 = (((b0 << 5) | (b0 >> 27)) ^ w2) * 2246822519u;
            b1 = (((b1 << 5) | (b1 >> 27)) ^ w3) * 2246822519u;
        }
        h0 = ((a0 ^ ((b0 << 7) | (b0 >> 25))) * 16777619u) ^ a1;
        h1 = (((b1 << 11) | (b1 >> 21)) ^ b0) * 2246822519u ^ a0;
        for (size_t i = count4; i < count; ++i) {
            const uint32_t w = words[i];
            h0 = (h0 ^ w) * 16777619u;
            h1 = (((h1 << 5) | (h1 >> 27)) ^ w) * 2246822519u;
        }
        bytes += count << 2;
        size &= 3u;
    }
#endif
    for (size_t i = 0u; i < size; ++i) {
        const uint32_t b = bytes[i];
        h0 = (h0 ^ b) * 16777619u;
        h1 = (((h1 << 5) | (h1 >> 27)) ^ b) * 2246822519u;
    }
    h0 ^= h0 >> 16;
    h0 *= 2246822507u;
    h0 ^= h0 >> 13;
    h1 ^= h1 >> 16;
    h1 *= 3266489917u;
    h1 ^= h1 >> 13;
    *out_a = h0;
    *out_b = h1;
}

static void sync_observed_config(SdoService *sdo, const DriveState *drive) {
    uint32_t cfg_crc = 0u;
    uint32_t cfg_fnv = 0u;
    config_digest(&drive->config, sizeof(drive->config), &cfg_crc, &cfg_fnv);
    if (!sdo->observed_config_valid || cfg_crc != sdo->observed_config_crc ||
        cfg_fnv != sdo->observed_config_fnv) {
        sdo->observed_config_crc = cfg_crc;
        sdo->observed_config_fnv = cfg_fnv;
        sdo->observed_config_valid = true;
        bool changed = false;
        for (unsigned i = 0; i < sdo->count; ++i) {
            const SdoDefinition *def = &sdo->definitions[i];
            if (def->type == SDO_TYPE_CURVE)
                continue;
            const float current = sdo_config_value(&drive->config, def->id);
            if (sdo_float_bits(current) != sdo_float_bits(sdo->observed[i])) {
                sdo->observed[i] = current;
                if (!pdo_tuned_id(def->id)) {
                    sdo->values[i] = current;
                    sdo->edited[i] = sdo_float_bits(current) != sdo_float_bits(sdo->saved[i]);
                    sdo->reset_to_default[i] = false;
                }
                changed = true;
            }
        }
        if (changed && sdo->revision < UINT32_MAX)
            sdo->revision++;
    }
}

void sdo_service(SdoService *sdo,
                 DriveState *drive,
                 const DriveConfig *limits,
                 volatile SdoMailbox *mailbox,
                 unsigned client,
                 uint32_t owner,
                 uint32_t applied_revision,
                 bool authorized,
                 bool disabled) {
    if (client > 1)
        return;
    const bool pending_reply =
        sdo->requests[client][0] != 0u && sdo->requests[client][0] != sdo->sequence[client];
    const uint32_t head_peek = mailbox->request[0];
    const bool has_request = head_peek != 0u && (head_peek != sdo->sequence[client] ||
                                                 mailbox->request[1] != sdo->requests[client][1]);
    if (client == 0) {
        sdo_backup_service(sdo, drive, disabled);
        const bool immediate_sync = !sdo->observed_config_valid || has_request || pending_reply ||
                                    sdo->save_client >= 0 || drive->calibrating ||
                                    drive->torque.zero.active || sdo->backup_calibration_pending ||
                                    sdo->backup_sdo_pending || sdo->review_awaiting ||
                                    ((++sdo->config_poll_divider & 15u) == 0u);
        if (immediate_sync)
            sync_observed_config(sdo, drive);
    } else {
        if (!sdo->observed_config_valid || sdo->save_client == (int)client || pending_reply ||
            has_request)
            sync_observed_config(sdo, drive);
        else
            return;
    }
    if (sdo->save_client == (int)client) {
        const int result = sdo_store_poll(&sdo->store);
        if (!result)
            return;
        const bool was_startup_sound = sdo->startup_sound_saving;
        sdo->startup_sound_saving = false;
        if (result > 0) {
            if (was_startup_sound) {
                sdo->startup_sound_error_cause = 0u;
                sdo->startup_sound_error_needed = 0u;
                sdo_startup_sound_load(&sdo->store, drive, false);
            } else {
                sdo->saved_revision = sdo->revision;
                sdo->saved_torque_table = sdo->torque_table;
                sdo->saved_stall_table = sdo->stall_table;
                for (unsigned i = 0; i < sdo->count; ++i) {
                    if (sdo_calibration_value(sdo->definitions[i].id))
                        continue;
                    sdo->saved[i] = sdo->values[i];
                    sdo->edited[i] = false;
                    sdo->reset_to_default[i] = false;
                }
            }
        } else if (was_startup_sound) {
            sdo->startup_sound_error_cause = 3u;
        }
        sdo->save_client = -1;
        event_log_record_fg((uint8_t)EVENT_KIND_STORAGE_RESULT,
                            result > 0 ? (uint8_t)EVENT_LEVEL_INFO : (uint8_t)EVENT_LEVEL_ERROR,
                            (uint8_t)EVENT_STORE_SDO,
                            sdo->diagnostics[1],
                            (uint32_t)(result > 0 ? 1u : 0u) | ((uint32_t)EVENT_STORE_SDO << 8) |
                                ((uint32_t)(was_startup_sound ? 2u : 1u) << 16),
                            sdo->store.written_bytes);
        sdo_respond(sdo, drive, mailbox, client, result > 0 ? SDO_OK : SDO_STORAGE_ERROR);
        return;
    }

    if (pending_reply) {
        if (applied_revision != sdo->revision)
            return;
        sdo_respond(sdo, drive, mailbox, client, SDO_OK);
        return;
    }
    const uint32_t head = mailbox->request[0];
    if (!head || (head == sdo->sequence[client] && mailbox->request[1] == sdo->requests[client][1]))
        return;
    uint32_t request_words[16];
    for (unsigned i = 0; i < 16; ++i)
        request_words[i] = mailbox->request[i];
    atomic_thread_fence(memory_order_acquire);
    if (!request_words[0] ||
        (request_words[0] == sdo->sequence[client] &&
         request_words[1] == sdo->requests[client][1]) ||
        request_words[0] != mailbox->request[0] ||
        checksum_crc32(request_words, 60) != request_words[15])
        return;
    if (request_words[8] == sdo->boot && authorized && request_words[1] == owner) {
        const uint32_t op = request_words[2];
        const bool needs_quiet =
            op == SDO_OP_SAVE || op == SDO_OP_DEFAULTS || op == SDO_OP_RESTORE ||
            op == SDO_OP_WRITE || op == SDO_OP_APPLY ||
            (op == SDO_OP_TABLE && request_words[3] != SDO_TABLE_OP_READ) ||
            (op == SDO_OP_STARTUP_SOUND && request_words[3] != STARTUP_SOUND_OP_INFO);
        if (needs_quiet) {
            if (drive->startup_sound.pending || drive->startup_sound.active ||
                drive->startup_sound.capturing_offset) {
                drive->startup_sound.pending = false;
                drive->startup_sound.active = false;
                drive->startup_sound.capturing_offset = false;
                drive->startup_sound.started = false;
                drive->startup_sound.settled = false;
                drive->startup_sound.done = true;
                if (!disabled) {
                    sdo->startup_sound_cancelling = true;
                    return;
                }
            }
            if (sdo->startup_sound_cancelling) {
                if (!disabled && !drive->command.enable && !drive->command.calibrate &&
                    !drive->calibrating && !drive->torque.zero.active)
                    return;
                sdo->startup_sound_cancelling = false;
            }
        }
    }
    memcpy(sdo->requests[client], request_words, sizeof(request_words));
#define candidate sdo_scratch_candidate
    COLD_RAM static DriveConfig runtime;
    uint32_t status = SDO_OK;
    if (request_words[8] != sdo->boot || !authorized || request_words[1] != owner)
        status = SDO_STALE;
    else if (request_words[2] == SDO_OP_DESCRIBE) {
        if (request_words[3] >= sdo->count)
            status = SDO_INVALID;
    } else if (request_words[2] == SDO_OP_INFO) {
    } else if (request_words[2] == SDO_OP_FRICTION) {
        const FrictionIdentificationState *result = &drive->friction_identification;
        const unsigned groups = drive->thermal.finished == FT_ALL ? FT_POINTS : 1u;
        if (!limits->friction_identification_enabled ||
            request_words[3] >= groups * ((FRICTION_VELOCITY_SAMPLES + 11u) / 12u))
            status = SDO_UNSUPPORTED;
        else if (!result->completed || result->error || result->active ||
                 result->plateau != result->sample_count || !result->sample_count ||
                 result->sample_count > FRICTION_VELOCITY_SAMPLES ||
                 (request_words[3] % 3u) * 12u >= result->sample_count)
            status = SDO_BUSY;
    } else if (request_words[2] == SDO_OP_DIAGNOSTICS) {
        const uint32_t page = request_words[3];
        if (page <= 1u) {
            if (sdo->diagnostics[0] != 0x31474444u)
                status = SDO_UNSUPPORTED;
        } else if (page >= SDO_DIAG_PAGE_PROF_BASE &&
                   page < SDO_DIAG_PAGE_PROF_BASE + SDO_DIAG_PAGE_PROF_COUNT) {
            if (!profiler_is_enabled())
                status = SDO_UNSUPPORTED;
        } else if (page == SDO_DIAG_PAGE_GW_CALIBRATION) {
        } else if ((page >= SDO_DIAG_PAGE_ISR_LOG_BASE &&
                    page < SDO_DIAG_PAGE_ISR_LOG_BASE + SDO_DIAG_PAGE_LOG_COUNT) ||
                   (page >= SDO_DIAG_PAGE_FG_LOG_BASE &&
                    page < SDO_DIAG_PAGE_FG_LOG_BASE + SDO_DIAG_PAGE_LOG_COUNT)) {
            if (!event_log_is_enabled())
                status = SDO_UNSUPPORTED;
        } else if (page == SDO_DIAG_PAGE_RESET) {
            const uint32_t mask = request_words[4];
            if (!(mask & 3u) || ((mask & 1u) && !profiler_is_enabled()) ||
                ((mask & 2u) && !event_log_is_enabled())) {
                status = SDO_UNSUPPORTED;
            } else {
                if (mask & 1u)
                    profiler_reset();
                if (mask & 2u)
                    event_log_clear();
            }
        } else {
            status = SDO_UNSUPPORTED;
        }
    } else if (request_words[2] == SDO_OP_HISTORY || request_words[2] == SDO_OP_HISTORY_READ) {
        if (sdo_saving(sdo))
            status = SDO_BUSY;
    } else if (request_words[2] == SDO_OP_STARTUP_SOUND) {
        const uint32_t subop = request_words[3];
        if (SDO_DATA_MAX < STARTUP_SOUND_MAX_BYTES + 256u) {
            status = SDO_UNSUPPORTED;
        } else if (subop == STARTUP_SOUND_OP_INFO) {
            if (sdo_saving(sdo))
                status = SDO_BUSY;
        } else if (subop == STARTUP_SOUND_OP_PREVIEW) {
            if (request_words[4] == 0u) {
                drive->startup_sound.pending = false;
                drive->startup_sound.active = false;
                drive->startup_sound.capturing_offset = false;
                drive->startup_sound.done = true;
            } else if (sdo_saving(sdo) || drive->calibrating || drive->torque.zero.active ||
                       !disabled) {
                status = SDO_BUSY;
            } else if (!drive->startup_sound.data.stored ||
                       drive->startup_sound.data.note_count == 0u) {
                status = SDO_INVALID;
            } else {
                drive->startup_sound.pending = true;
                drive->startup_sound.active = false;
                drive->startup_sound.capturing_offset = false;
                drive->startup_sound.done = false;
                drive->startup_sound.started = false;
                drive->startup_sound.settled = false;
                drive->startup_sound.wait_start_us = 0;
                drive->startup_sound.elapsed_us = 0;
                drive->startup_sound.release_elapsed_us = 0;
            }
        } else if (sdo_saving(sdo) || drive->calibrating || drive->torque.zero.active ||
                   !disabled) {
            status = SDO_BUSY;
        } else if (!sdo->store.available) {
            status = SDO_UNSUPPORTED;
        } else if (sdo->store.readonly) {
            status = SDO_READONLY;
        } else if (subop == STARTUP_SOUND_OP_STAGE) {
            const uint32_t offset = request_words[4];
            const uint32_t chunk_len = request_words[5];
            const uint32_t chunk_crc = request_words[6];
            uint32_t chunk_words[44];
            for (unsigned i = 0; i < 44; ++i)
                chunk_words[i] = mailbox->reserved[i];
            atomic_thread_fence(memory_order_acquire);
            if (chunk_len == 0u || chunk_len > sizeof(chunk_words) ||
                offset > STARTUP_SOUND_MAX_BYTES || chunk_len > STARTUP_SOUND_MAX_BYTES - offset ||
                checksum_crc32(chunk_words, chunk_len) != chunk_crc) {
                status = SDO_INVALID;
            } else {
                if (offset == 0u)
                    sdo->startup_sound_staged_len = 0u;
                memcpy(sdo->startup_sound_staging + offset, chunk_words, chunk_len);
                if (offset + chunk_len > sdo->startup_sound_staged_len)
                    sdo->startup_sound_staged_len = offset + chunk_len;
            }
        } else if (subop == STARTUP_SOUND_OP_COMMIT) {
            const uint32_t total_len = request_words[4];
            const uint32_t blob_crc = request_words[5];
            StartupSoundData check;
            if (total_len < STARTUP_SOUND_HEADER_BYTES || total_len > STARTUP_SOUND_MAX_BYTES ||
                total_len > sdo->startup_sound_staged_len ||
                checksum_crc32(sdo->startup_sound_staging, total_len) != blob_crc ||
                !startup_sound_parse(sdo->startup_sound_staging, total_len, blob_crc, &check)) {
                status = SDO_INVALID;
            } else if (!begin_startup_sound_save(sdo, sdo->startup_sound_staging, total_len)) {
                status = SDO_STORAGE_ERROR;
            } else {
                sdo->startup_sound_saving = true;
                sdo->save_client = (int)client;
                return;
            }
        } else if (subop == STARTUP_SOUND_OP_SET_ENABLED) {
            const uint8_t *record =
                sdo_record(sdo->store.data, sdo->store.length, STARTUP_SOUND_RECORD_ID, 0u);
            if (!record || byte_order_read_u32_le(record + 8) != STARTUP_SOUND_RECORD_TYPE) {
                status = SDO_INVALID;
            } else {
                const uint32_t bytes = byte_order_read_u32_le(record + 12);
                StartupSoundData check;
                if (bytes < STARTUP_SOUND_HEADER_BYTES || bytes > STARTUP_SOUND_MAX_BYTES) {
                    status = SDO_INVALID;
                } else {
                    memcpy(sdo->startup_sound_staging, record + SDO_RECORD_HEADER, bytes);
                    if (request_words[4] != 0u)
                        sdo->startup_sound_staging[5] |= STARTUP_SOUND_FLAG_ENABLED;
                    else
                        sdo->startup_sound_staging[5] &= (uint8_t)~STARTUP_SOUND_FLAG_ENABLED;
                    const uint32_t crc = checksum_crc32(sdo->startup_sound_staging, bytes);
                    if (!startup_sound_parse(sdo->startup_sound_staging, bytes, crc, &check)) {
                        status = SDO_INVALID;
                    } else if (!begin_startup_sound_save(sdo, sdo->startup_sound_staging, bytes)) {
                        status = SDO_STORAGE_ERROR;
                    } else {
                        sdo->startup_sound_saving = true;
                        sdo->save_client = (int)client;
                        return;
                    }
                }
            }
        } else if (subop == STARTUP_SOUND_OP_CLEAR) {
            sdo->startup_sound_staged_len = 0u;
            if (!begin_startup_sound_save(sdo, NULL, 0u)) {
                status = SDO_STORAGE_ERROR;
            } else {
                sdo->startup_sound_saving = true;
                sdo->save_client = (int)client;
                return;
            }
        } else {
            status = SDO_INVALID;
        }
    } else if (request_words[2] == SDO_OP_TABLE && request_words[3] == SDO_TABLE_OP_READ) {
        const uint32_t id = request_words[4];
        const uint32_t page = request_words[5];
        const uint32_t which = request_words[6];
        if (!sdo_curve_id(id) || page > 1u || which > 1u || sdo_find_entry(sdo, id) >= sdo->count)
            status = SDO_INVALID;
    } else if (sdo_saving(sdo) || drive->calibrating || drive->torque.zero.active)
        status = SDO_BUSY;
    else if (request_words[7] != sdo->revision || sdo->revision == UINT32_MAX)
        status = SDO_CONFLICT;
    else if (request_words[2] == SDO_OP_TABLE) {
        const uint32_t subop = request_words[3];
        const uint32_t id = request_words[4];
        const unsigned idx = sdo_find_entry(sdo, id);
        if (!sdo_curve_id(id) || idx >= sdo->count) {
            status = SDO_INVALID;
        } else if (!disabled) {
            status = SDO_BUSY;
        } else if (subop == SDO_TABLE_OP_STAGE) {
            const uint32_t offset = request_words[5] & 0xffffu;
            const uint32_t chunk_len = request_words[5] >> 16;
            const uint32_t chunk_crc = request_words[6];
            uint32_t chunk_words[44];
            for (unsigned i = 0; i < 44; ++i)
                chunk_words[i] = mailbox->reserved[i];
            atomic_thread_fence(memory_order_acquire);
            if (chunk_len == 0u || chunk_len > sizeof(chunk_words) ||
                offset > SDO_TABLE_MAX_BYTES || chunk_len > SDO_TABLE_MAX_BYTES - offset ||
                checksum_crc32(chunk_words, chunk_len) != chunk_crc) {
                status = SDO_INVALID;
            } else if (offset != 0u && sdo->table_staged_id != id) {
                status = SDO_INVALID;
            } else {
                if (offset == 0u) {
                    sdo->table_staged_id = id;
                    sdo->table_staged_len = 0u;
                }
                memcpy(sdo->table_staging + offset, chunk_words, chunk_len);
                if (offset + chunk_len > sdo->table_staged_len)
                    sdo->table_staged_len = offset + chunk_len;
            }
        } else if (subop == SDO_TABLE_OP_COMMIT) {
            const uint32_t total_len = request_words[5];
            const uint32_t blob_crc = request_words[6];
            if (sdo->table_staged_id != id || total_len < 4u || total_len > SDO_TABLE_MAX_BYTES ||
                total_len > sdo->table_staged_len ||
                checksum_crc32(sdo->table_staging, total_len) != blob_crc) {
                status = SDO_INVALID;
            } else {
                staged_config(&candidate, limits, sdo);
                runtime = drive->config;
                TorqueCalibration torque_next;
                StallCurve stall_next;
                bool decoded = false;
                if (id == SDO_TORQUE_TABLE_ID) {
                    decoded = sdo_torque_table_decode(sdo->table_staging, total_len, &torque_next);
                    if (decoded) {
                        candidate.torque_calibration = torque_next;
                        runtime.torque_calibration = torque_next;
                    }
                } else {
                    decoded = sdo_stall_table_decode(sdo->table_staging, total_len, &stall_next);
                    if (decoded) {
                        candidate.stall_curve = stall_next;
                        runtime.stall_curve = stall_next;
                    }
                }
                if (!decoded || !sdo_config_valid(&candidate) || !sdo_config_valid(&runtime)) {
                    status = SDO_INVALID;
                } else {
                    sdo_config_apply(drive, &runtime);
                    if (id == SDO_TORQUE_TABLE_ID) {
                        sdo->torque_table = torque_next;
                        sdo->values[idx] = (float)torque_next.count;
                        sdo->observed[idx] = (float)torque_next.count;
                        sdo->edited[idx] =
                            !sdo_torque_table_equal(&sdo->torque_table, &sdo->saved_torque_table);
                    } else {
                        sdo->stall_table = stall_next;
                        sdo->values[idx] = (float)stall_next.count;
                        sdo->observed[idx] = (float)stall_next.count;
                        sdo->edited[idx] =
                            !sdo_stall_table_equal(&sdo->stall_table, &sdo->saved_stall_table);
                    }
                    sdo->reset_to_default[idx] = false;
                    sdo->rejected[idx] = false;
                    config_digest(&drive->config,
                                  sizeof(drive->config),
                                  &sdo->observed_config_crc,
                                  &sdo->observed_config_fnv);
                    sdo->observed_config_valid = true;
                    sdo->revision++;
                    return;
                }
            }
        } else {
            status = SDO_UNSUPPORTED;
        }
    } else if (request_words[2] == SDO_OP_SAVE) {
        if (!disabled)
            status = SDO_BUSY;
        else if (!sdo->store.available)
            status = SDO_UNSUPPORTED;
        else if (sdo->store.readonly)
            status = SDO_READONLY;
        else if (!begin_save(sdo, limits))
            status = SDO_STORAGE_ERROR;
        else {
            sdo->save_client = (int)client;
            return;
        }
    } else if (request_words[2] == SDO_OP_APPLY || request_words[2] == SDO_OP_WRITE ||
               request_words[2] == SDO_OP_TUNE || request_words[2] == SDO_OP_DEFAULTS ||
               request_words[2] == SDO_OP_RESTORE) {
        const uint32_t op = request_words[2];
        const bool live = op == SDO_OP_TUNE;
        const bool reset = op == SDO_OP_DEFAULTS || op == SDO_OP_RESTORE;
        runtime = drive->config;
        bool apply_runtime = false;
        uint32_t batch[44];
        uint8_t selected[SDO_MAX_ENTRIES] = {0};
        if (reset) {
            candidate = *limits;
            if (!disabled)
                status = SDO_BUSY;
            if (status == SDO_OK) {
                candidate.torque_calibration =
                    op == SDO_OP_RESTORE ? sdo->saved_torque_table : limits->torque_calibration;
                candidate.stall_curve =
                    op == SDO_OP_RESTORE ? sdo->saved_stall_table : limits->stall_curve;
                runtime.torque_calibration = candidate.torque_calibration;
                runtime.stall_curve = candidate.stall_curve;
                apply_runtime = true;
            }
            for (unsigned i = 0; i < sdo->count && status == SDO_OK; ++i) {
                const SdoDefinition *def = &sdo->definitions[i];
                if (def->flags & SDO_FLAG_READ_ONLY)
                    continue;
                if (def->type == SDO_TYPE_CURVE) {
                    selected[i] = 1u;
                    continue;
                }
                const bool calibrated = (def->flags & SDO_FLAG_CALIBRATION) != 0;
                const float v = calibrated             ? sdo->values[i]
                                : op == SDO_OP_RESTORE ? sdo->saved[i]
                                                       : def->default_value;
                if (v != def->default_value || def->id == 0x2105u)
                    sdo_config_assign(&candidate, def->id, v);
                if (!calibrated && !(def->flags & SDO_FLAG_REBOOT)) {
                    sdo_config_assign(&runtime, def->id, v);
                    apply_runtime = true;
                }
                selected[i] = !calibrated;
            }
        } else {
            const uint32_t count = op == SDO_OP_APPLY ? request_words[3] : 1u;
            if (live)
                candidate = drive->config;
            else
                staged_config(&candidate, limits, sdo);
            if (op == SDO_OP_APPLY) {
                for (unsigned i = 0; i < 44; ++i)
                    batch[i] = mailbox->reserved[i];
                atomic_thread_fence(memory_order_acquire);
                if (!count || count > 11 || count > sdo->count ||
                    checksum_crc32(batch, count * 16) != request_words[4])
                    status = SDO_INVALID;
            } else {
                memcpy(batch, request_words + 3, 4 * sizeof(uint32_t));
            }
            for (unsigned n = 0; n < count && status == SDO_OK; ++n) {
                const uint32_t *item = batch + n * 4;
                const unsigned i = sdo_find_entry(sdo, item[0]);
                if (i == sdo->count || item[1] != 0 || selected[i]) {
                    status = SDO_INVALID;
                    break;
                }
                const SdoDefinition *def = &sdo->definitions[i];
                if (def->type == SDO_TYPE_CURVE) {
                    status = SDO_INVALID;
                    break;
                }
                const float v = sdo_decode(def, item[3]);
                if ((def->flags & (SDO_FLAG_CALIBRATION | SDO_FLAG_READ_ONLY)) ||
                    (live && (def->flags & SDO_FLAG_REBOOT)))
                    status = SDO_READONLY;
                else if (item[2] != def->type || !sdo_value_valid(def, v))
                    status = SDO_INVALID;
                else if ((def->flags & SDO_FLAG_DISABLED) && !disabled)
                    status = SDO_BUSY;
                else {
                    selected[i] = (uint8_t)(n + 1u);
                    sdo_config_assign(&candidate, def->id, v);
                    if (!(def->flags & SDO_FLAG_REBOOT)) {
                        sdo_config_assign(&runtime, def->id, v);
                        apply_runtime = true;
                    }
                }
            }
        }
        if (status == SDO_OK &&
            (!sdo_config_valid(&candidate) || (apply_runtime && !sdo_config_valid(&runtime))))
            status = SDO_INVALID;
        if (status == SDO_OK) {
            if (reset) {
                sdo->torque_table = candidate.torque_calibration;
                sdo->stall_table = candidate.stall_curve;
            }
            if (apply_runtime)
                sdo_config_apply(drive, &runtime);
            for (unsigned i = 0; i < sdo->count; ++i) {
                const SdoDefinition *def = &sdo->definitions[i];
                if (apply_runtime)
                    sdo->observed[i] = sdo_config_value(&drive->config, def->id);
                if (live)
                    continue;
                if (def->flags & SDO_FLAG_READ_ONLY) {
                    if (apply_runtime)
                        sdo->values[i] = sdo->observed[i];
                    continue;
                }
                if (def->type == SDO_TYPE_CURVE) {
                    if (reset) {
                        sdo->values[i] = def->id == SDO_TORQUE_TABLE_ID
                                             ? (float)sdo->torque_table.count
                                             : (float)sdo->stall_table.count;
                        sdo->edited[i] = def->id == SDO_TORQUE_TABLE_ID
                                             ? !sdo_torque_table_equal(&sdo->torque_table,
                                                                       &sdo->saved_torque_table)
                                             : !sdo_stall_table_equal(&sdo->stall_table,
                                                                      &sdo->saved_stall_table);
                        sdo->reset_to_default[i] = op == SDO_OP_DEFAULTS;
                        if (op != SDO_OP_RESTORE)
                            sdo->rejected[i] = false;
                    }
                    continue;
                }
                if (!(def->flags & SDO_FLAG_CALIBRATION)) {
                    float v = sdo_config_value(&candidate, def->id);
                    if (scaled_input(def->id)) {
                        if (!selected[i])
                            continue;
                        if (reset)
                            v = op == SDO_OP_RESTORE ? sdo->saved[i] : def->default_value;
                        else
                            v = sdo_decode(def, batch[4u * (selected[i] - 1u) + 3u]);
                    }
                    sdo->values[i] = v;
                    if (selected[i]) {
                        sdo->edited[i] = v != sdo->saved[i];
                        sdo->reset_to_default[i] = op == SDO_OP_DEFAULTS;
                        if (op != SDO_OP_RESTORE)
                            sdo->rejected[i] = false;
                    }
                }
            }
            if (apply_runtime) {
                config_digest(&drive->config,
                              sizeof(drive->config),
                              &sdo->observed_config_crc,
                              &sdo->observed_config_fnv);
                sdo->observed_config_valid = true;
            }
            sdo->revision++;
            return;
        }
    } else
        status = SDO_UNSUPPORTED;
    sdo_respond(sdo, drive, mailbox, client, status);
#undef candidate
}
