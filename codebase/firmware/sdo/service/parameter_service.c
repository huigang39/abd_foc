#include "byte_order.h"
#include "checksum.h"
#include "parameter_internal.h"
#include <stdatomic.h>

static void
staged_config(DriveConfig *candidate, const DriveConfig *limits, const Parameters *parameters) {
    *candidate = *limits;
    for (unsigned i = 0; i < parameters->count; ++i) {
        const ParameterDefinition *def = &parameters->definitions[i];
        if (!(def->flags & PARAMETER_READ_ONLY) &&
            (parameters->values[i] != def->default_value || def->id == 0x7105))
            parameter_config_assign(candidate, def->id, parameters->values[i]);
    }
}

static bool scaled_input(uint32_t id) {
    switch (id) {
    case 0x7002:
    case 0x5002:
    case 0x1001:
    case 0x6605:
        return true;
    default:
        return false;
    }
}

static bool pdo_tuned_index(uint16_t index) {
    switch (index) {
    case 0x4220:
    case 0x4230:
    case 0x4240:
    case 0x4250:
    case 0x42C0:
    case 0x4320:
    case 0x4330:
    case 0x4340:
    case 0x4350:
    case 0x4420:
    case 0x4430:
    case 0x4450:
    case 0x4460:
    case 0x4520:
        return true;
    default:
        return false;
    }
}

static bool begin_save(Parameters *parameters, bool output_axis) {
    const uint32_t length = parameter_snapshot_copy(parameters, parameters->buffer, output_axis);
    ParameterRecordWriter writer;
    if (!parameter_writer_open(&writer, parameters->buffer, length))
        return false;
    const uint64_t generation = parameters->store.generation + 1;
    for (unsigned i = 0; i < parameters->count; ++i) {
        const ParameterDefinition *def = &parameters->definitions[i];
        if ((def->flags & PARAMETER_READ_ONLY) || parameter_calibration_value(def->id))
            continue;
        const uint32_t encoded = parameter_encode(def, parameters->values[i]);
        if (!parameter_writer_update(&writer, def->id, (uint16_t)def->type, encoded, generation))
            return false;
    }
    return parameter_store_begin(&parameters->store, writer.data, writer.size);
}

static uint32_t
snapshot_copy_without_startup_sound(const Parameters *parameters, uint8_t *data, bool output_axis) {
    const ParameterStore *store = &parameters->store;
    uint32_t length = 0;
    for (uint32_t offset = 0; offset < store->length;) {
        const uint8_t *record = store->data + offset;
        const uint32_t id = byte_order_read_u32_le(record);
        const uint32_t instance = byte_order_read_u32_le(record + 4);
        const uint32_t bytes = PARAMETER_RECORD_HEADER + byte_order_read_u32_le(record + 12);
        const bool skip_output_pos = instance == 0u && output_axis && id == 0x5101u;
        const bool skip_startup = instance == 0u && id == STARTUP_SOUND_RECORD_ID;
        if (!skip_output_pos && !skip_startup) {
            if (data)
                memcpy(data + length, record, bytes);
            length += bytes;
        }
        offset += bytes;
    }
    return length;
}

uint32_t parameter_startup_sound_free_bytes(const Parameters *parameters, bool output_axis) {
    if (!parameters)
        return 0u;
    const uint32_t used = snapshot_copy_without_startup_sound(parameters, NULL, output_axis);
    if (PARAMETER_DATA_MAX <= used + PARAMETER_RECORD_HEADER)
        return 0u;
    const uint32_t avail = PARAMETER_DATA_MAX - used - PARAMETER_RECORD_HEADER;
    return avail > STARTUP_SOUND_MAX_BYTES ? STARTUP_SOUND_MAX_BYTES : avail;
}

static bool begin_startup_sound_save(Parameters *parameters,
                                     bool output_axis,
                                     const uint8_t *blob,
                                     uint32_t blob_len) {
    parameters->startup_sound_error_cause = 0u;
    parameters->startup_sound_error_needed = blob_len;
    if (PARAMETER_DATA_MAX < STARTUP_SOUND_MAX_BYTES + 256u) {
        parameters->startup_sound_error_cause = 1u;
        return false;
    }
    uint32_t length =
        snapshot_copy_without_startup_sound(parameters, parameters->buffer, output_axis);
    const uint64_t generation = parameters->store.generation + 1u;
    if (blob && blob_len > 0u) {
        if (blob_len > PARAMETER_DATA_MAX - PARAMETER_RECORD_HEADER ||
            length + PARAMETER_RECORD_HEADER + blob_len > PARAMETER_DATA_MAX ||
            !parameter_record_set(parameters->buffer,
                                  &length,
                                  STARTUP_SOUND_RECORD_ID,
                                  0u,
                                  STARTUP_SOUND_RECORD_TYPE,
                                  blob,
                                  blob_len,
                                  generation)) {
            parameters->startup_sound_error_cause = 1u;
            return false;
        }
    }
    if (!parameter_store_begin(&parameters->store, parameters->buffer, length)) {
        parameters->startup_sound_error_cause = 2u;
        return false;
    }
    return true;
}

void parameters_service(Parameters *parameters,
                        DriveState *drive,
                        const DriveConfig *limits,
                        volatile ParameterMailbox *mailbox,
                        unsigned client,
                        uint32_t owner,
                        uint32_t applied_revision,
                        bool authorized,
                        bool disabled) {
    if (client > 1)
        return;
    if (client == 0)
        parameters_backup_service(parameters, drive, disabled);
    bool changed = false;
    for (unsigned i = 0; i < parameters->count; ++i) {
        const ParameterDefinition *def = &parameters->definitions[i];
        const float current = parameter_config_value(&drive->config, def->id);
        if (current != parameters->observed[i]) {
            parameters->observed[i] = current;
            if (!pdo_tuned_index(def->index)) {
                parameters->values[i] = current;
                parameters->edited[i] = current != parameters->saved[i];
                parameters->reset_to_default[i] = false;
            }
            changed = true;
        }
    }
    if (changed && parameters->revision < UINT32_MAX)
        parameters->revision++;
    if (parameters->save_client == (int)client) {
        const int result = parameter_store_poll(&parameters->store);
        if (!result)
            return;
        const bool was_startup_sound = parameters->startup_sound_saving;
        parameters->startup_sound_saving = false;
        if (result > 0) {
            if (was_startup_sound) {
                parameters->startup_sound_error_cause = 0u;
                parameters->startup_sound_error_needed = 0u;
                parameter_startup_sound_load(&parameters->store, drive, false);
            } else {
                parameters->saved_revision = parameters->revision;
                for (unsigned i = 0; i < parameters->count; ++i) {
                    if (parameter_calibration_value(parameters->definitions[i].id))
                        continue;
                    parameters->saved[i] = parameters->values[i];
                    parameters->edited[i] = false;
                    parameters->reset_to_default[i] = false;
                }
            }
        } else if (was_startup_sound) {
            parameters->startup_sound_error_cause = 3u;
        }
        parameters->save_client = -1;
        parameters_respond(parameters,
                           drive,
                           mailbox,
                           client,
                           result > 0 ? PARAMETER_OK : PARAMETER_STORAGE_ERROR);
        return;
    }

    if (parameters->requests[client][0] &&
        parameters->requests[client][0] != parameters->sequence[client]) {
        if (applied_revision != parameters->revision)
            return;
        parameters_respond(parameters, drive, mailbox, client, PARAMETER_OK);
        return;
    }
    uint32_t request_words[16];
    for (unsigned i = 0; i < 16; ++i)
        request_words[i] = mailbox->request[i];
    atomic_thread_fence(memory_order_acquire);
    if (!request_words[0] ||
        (request_words[0] == parameters->sequence[client] &&
         request_words[1] == parameters->requests[client][1]) ||
        request_words[0] != mailbox->request[0] ||
        checksum_crc32(request_words, 60) != request_words[15])
        return;
    if (request_words[8] == parameters->boot && authorized && request_words[1] == owner) {
        const uint32_t op = request_words[2];
        const bool needs_quiet =
            op == PARAMETER_SAVE || op == PARAMETER_DEFAULTS || op == PARAMETER_RESTORE ||
            op == PARAMETER_WRITE || op == PARAMETER_APPLY ||
            (op == PARAMETER_STARTUP_SOUND && request_words[3] != STARTUP_SOUND_OP_INFO);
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
                    parameters->startup_sound_cancelling = true;
                    return;
                }
            }
            if (parameters->startup_sound_cancelling) {
                if (!disabled && !drive->command.enable && !drive->command.calibrate &&
                    !drive->calibrating && !drive->torque.zero.active)
                    return;
                parameters->startup_sound_cancelling = false;
            }
        }
    }
    memcpy(parameters->requests[client], request_words, sizeof(request_words));
    uint32_t status = PARAMETER_OK;
    if (request_words[8] != parameters->boot || !authorized || request_words[1] != owner)
        status = PARAMETER_STALE;
    else if (request_words[2] == PARAMETER_DESCRIBE) {
        if (request_words[3] >= parameters->count)
            status = PARAMETER_INVALID;
    } else if (request_words[2] == PARAMETER_INFO) {
    } else if (request_words[2] == PARAMETER_FRICTION) {
        const FrictionIdentificationState *result = &drive->friction_identification;
        const unsigned groups = drive->thermal.finished == FT_ALL ? FT_POINTS : 1u;
        if (!limits->friction_identification_enabled ||
            request_words[3] >= groups * ((FRICTION_SPEED_SAMPLES + 11u) / 12u))
            status = PARAMETER_UNSUPPORTED;
        else if (!result->completed || result->error || result->active ||
                 result->plateau != result->sample_count || !result->sample_count ||
                 result->sample_count > FRICTION_SPEED_SAMPLES ||
                 (request_words[3] % 3u) * 12u >= result->sample_count)
            status = PARAMETER_BUSY;
    } else if (request_words[2] == PARAMETER_DIAGNOSTICS) {
        if (parameters->diagnostics[0] != 0x31474444u || request_words[3] > 1u)
            status = PARAMETER_UNSUPPORTED;
    } else if (request_words[2] == PARAMETER_HISTORY ||
               request_words[2] == PARAMETER_HISTORY_READ) {
        if (parameters_saving(parameters))
            status = PARAMETER_BUSY;
    } else if (request_words[2] == PARAMETER_STARTUP_SOUND) {
        const uint32_t subop = request_words[3];
        if (PARAMETER_DATA_MAX < STARTUP_SOUND_MAX_BYTES + 256u) {
            status = PARAMETER_UNSUPPORTED;
        } else if (subop == STARTUP_SOUND_OP_INFO) {
            if (parameters_saving(parameters))
                status = PARAMETER_BUSY;
        } else if (subop == STARTUP_SOUND_OP_PREVIEW) {
            if (request_words[4] == 0u) {
                drive->startup_sound.pending = false;
                drive->startup_sound.active = false;
                drive->startup_sound.capturing_offset = false;
                drive->startup_sound.done = true;
            } else if (parameters_saving(parameters) || drive->calibrating ||
                       drive->torque.zero.active || !disabled) {
                status = PARAMETER_BUSY;
            } else if (!drive->startup_sound.data.stored ||
                       drive->startup_sound.data.note_count == 0u) {
                status = PARAMETER_INVALID;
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
        } else if (parameters_saving(parameters) || drive->calibrating ||
                   drive->torque.zero.active || !disabled) {
            status = PARAMETER_BUSY;
        } else if (!parameters->store.available) {
            status = PARAMETER_UNSUPPORTED;
        } else if (parameters->store.readonly) {
            status = PARAMETER_READONLY;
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
                status = PARAMETER_INVALID;
            } else {
                if (offset == 0u)
                    parameters->startup_sound_staged_len = 0u;
                memcpy(parameters->startup_sound_staging + offset, chunk_words, chunk_len);
                if (offset + chunk_len > parameters->startup_sound_staged_len)
                    parameters->startup_sound_staged_len = offset + chunk_len;
            }
        } else if (subop == STARTUP_SOUND_OP_COMMIT) {
            const uint32_t total_len = request_words[4];
            const uint32_t blob_crc = request_words[5];
            StartupSoundData check;
            if (total_len < STARTUP_SOUND_HEADER_BYTES || total_len > STARTUP_SOUND_MAX_BYTES ||
                total_len > parameters->startup_sound_staged_len ||
                checksum_crc32(parameters->startup_sound_staging, total_len) != blob_crc ||
                !startup_sound_parse(
                    parameters->startup_sound_staging, total_len, blob_crc, &check)) {
                status = PARAMETER_INVALID;
            } else if (!begin_startup_sound_save(parameters,
                                                 drive->config.position_output_axis,
                                                 parameters->startup_sound_staging,
                                                 total_len)) {
                status = PARAMETER_STORAGE_ERROR;
            } else {
                parameters->startup_sound_saving = true;
                parameters->save_client = (int)client;
                return;
            }
        } else if (subop == STARTUP_SOUND_OP_SET_ENABLED) {
            const uint8_t *record = parameter_record(
                parameters->store.data, parameters->store.length, STARTUP_SOUND_RECORD_ID, 0u);
            if (!record || byte_order_read_u32_le(record + 8) != STARTUP_SOUND_RECORD_TYPE) {
                status = PARAMETER_INVALID;
            } else {
                const uint32_t bytes = byte_order_read_u32_le(record + 12);
                StartupSoundData check;
                if (bytes < STARTUP_SOUND_HEADER_BYTES || bytes > STARTUP_SOUND_MAX_BYTES) {
                    status = PARAMETER_INVALID;
                } else {
                    memcpy(
                        parameters->startup_sound_staging, record + PARAMETER_RECORD_HEADER, bytes);
                    if (request_words[4] != 0u)
                        parameters->startup_sound_staging[5] |= STARTUP_SOUND_FLAG_ENABLED;
                    else
                        parameters->startup_sound_staging[5] &=
                            (uint8_t)~STARTUP_SOUND_FLAG_ENABLED;
                    const uint32_t crc = checksum_crc32(parameters->startup_sound_staging, bytes);
                    if (!startup_sound_parse(
                            parameters->startup_sound_staging, bytes, crc, &check)) {
                        status = PARAMETER_INVALID;
                    } else if (!begin_startup_sound_save(parameters,
                                                         drive->config.position_output_axis,
                                                         parameters->startup_sound_staging,
                                                         bytes)) {
                        status = PARAMETER_STORAGE_ERROR;
                    } else {
                        parameters->startup_sound_saving = true;
                        parameters->save_client = (int)client;
                        return;
                    }
                }
            }
        } else if (subop == STARTUP_SOUND_OP_CLEAR) {
            parameters->startup_sound_staged_len = 0u;
            if (!begin_startup_sound_save(
                    parameters, drive->config.position_output_axis, NULL, 0u)) {
                status = PARAMETER_STORAGE_ERROR;
            } else {
                parameters->startup_sound_saving = true;
                parameters->save_client = (int)client;
                return;
            }
        } else {
            status = PARAMETER_INVALID;
        }
    } else if (parameters_saving(parameters) || drive->calibrating || drive->torque.zero.active)
        status = PARAMETER_BUSY;
    else if (request_words[7] != parameters->revision || parameters->revision == UINT32_MAX)
        status = PARAMETER_CONFLICT;
    else if (request_words[2] == PARAMETER_SAVE) {
        if (!disabled)
            status = PARAMETER_BUSY;
        else if (!parameters->store.available)
            status = PARAMETER_UNSUPPORTED;
        else if (parameters->store.readonly)
            status = PARAMETER_READONLY;
        else if (!begin_save(parameters, drive->config.position_output_axis))
            status = PARAMETER_STORAGE_ERROR;
        else {
            parameters->save_client = (int)client;
            return;
        }
    } else if (request_words[2] == PARAMETER_APPLY || request_words[2] == PARAMETER_WRITE ||
               request_words[2] == PARAMETER_TUNE || request_words[2] == PARAMETER_DEFAULTS ||
               request_words[2] == PARAMETER_RESTORE) {
        const uint32_t op = request_words[2];
        const bool live = op == PARAMETER_TUNE;
        const bool reset = op == PARAMETER_DEFAULTS || op == PARAMETER_RESTORE;
        static DriveConfig candidate;
        static DriveConfig runtime;
        runtime = drive->config;
        bool apply_runtime = false;
        uint32_t batch[44];
        uint8_t selected[PARAMETER_MAX] = {0};
        if (reset) {
            candidate = *limits;
            if (!disabled)
                status = PARAMETER_BUSY;
            for (unsigned i = 0; i < parameters->count && status == PARAMETER_OK; ++i) {
                const ParameterDefinition *def = &parameters->definitions[i];
                if (def->flags & PARAMETER_READ_ONLY)
                    continue;
                const bool calibrated = (def->flags & PARAMETER_CALIBRATION) != 0;
                const float v = calibrated                ? parameters->values[i]
                                : op == PARAMETER_RESTORE ? parameters->saved[i]
                                                          : def->default_value;
                if (v != def->default_value || def->id == 0x7105)
                    parameter_config_assign(&candidate, def->id, v);
                if (!calibrated && !(def->flags & PARAMETER_REBOOT)) {
                    parameter_config_assign(&runtime, def->id, v);
                    apply_runtime = true;
                }
                selected[i] = !calibrated;
            }
        } else {
            const uint32_t count = op == PARAMETER_APPLY ? request_words[3] : 1u;
            if (live)
                candidate = drive->config;
            else
                staged_config(&candidate, limits, parameters);
            if (op == PARAMETER_APPLY) {
                for (unsigned i = 0; i < 44; ++i)
                    batch[i] = mailbox->reserved[i];
                atomic_thread_fence(memory_order_acquire);
                if (!count || count > 11 || count > parameters->count ||
                    checksum_crc32(batch, count * 16) != request_words[4])
                    status = PARAMETER_INVALID;
            } else {
                memcpy(batch, request_words + 3, 4 * sizeof(uint32_t));
            }
            for (unsigned n = 0; n < count && status == PARAMETER_OK; ++n) {
                const uint32_t *item = batch + n * 4;
                unsigned i = 0;
                while (i < parameters->count && parameters->definitions[i].index != item[0])
                    ++i;
                if (i == parameters->count || item[1] != 0 || selected[i]) {
                    status = PARAMETER_INVALID;
                    break;
                }
                const ParameterDefinition *def = &parameters->definitions[i];
                const float v = parameter_decode(def, item[3]);
                if ((def->flags & (PARAMETER_CALIBRATION | PARAMETER_READ_ONLY)) ||
                    (live && (def->flags & PARAMETER_REBOOT)))
                    status = PARAMETER_READONLY;
                else if (item[2] != def->type || !parameter_value_valid(def, v))
                    status = PARAMETER_INVALID;
                else if ((def->flags & PARAMETER_DISABLED) && !disabled)
                    status = PARAMETER_BUSY;
                else {
                    selected[i] = (uint8_t)(n + 1u);
                    parameter_config_assign(&candidate, def->id, v);
                    if (!(def->flags & PARAMETER_REBOOT)) {
                        parameter_config_assign(&runtime, def->id, v);
                        apply_runtime = true;
                    }
                }
            }
        }
        if (status == PARAMETER_OK && (!parameter_config_valid(&candidate) ||
                                       (apply_runtime && !parameter_config_valid(&runtime))))
            status = PARAMETER_INVALID;
        if (status == PARAMETER_OK) {
            if (apply_runtime)
                parameter_config_apply(drive, &runtime);
            for (unsigned i = 0; i < parameters->count; ++i) {
                const ParameterDefinition *def = &parameters->definitions[i];
                if (apply_runtime)
                    parameters->observed[i] = parameter_config_value(&drive->config, def->id);
                if (live)
                    continue;
                if (def->flags & PARAMETER_READ_ONLY) {
                    if (apply_runtime)
                        parameters->values[i] = parameters->observed[i];
                    continue;
                }
                if (!(def->flags & PARAMETER_CALIBRATION)) {
                    float v = parameter_config_value(&candidate, def->id);
                    if (scaled_input(def->id)) {
                        if (!selected[i])
                            continue;
                        if (reset)
                            v = op == PARAMETER_RESTORE ? parameters->saved[i] : def->default_value;
                        else
                            v = parameter_decode(def, batch[4u * (selected[i] - 1u) + 3u]);
                    }
                    parameters->values[i] = v;
                    if (selected[i]) {
                        parameters->edited[i] = v != parameters->saved[i];
                        parameters->reset_to_default[i] = op == PARAMETER_DEFAULTS;
                        if (op != PARAMETER_RESTORE)
                            parameters->rejected[i] = false;
                    }
                }
            }
            parameters->revision++;
            return;
        }
    } else
        status = PARAMETER_UNSUPPORTED;
    parameters_respond(parameters, drive, mailbox, client, status);
}
