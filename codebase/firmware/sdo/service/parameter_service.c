#include "checksum.h"
#include "parameter_internal.h"
#include <stdatomic.h>

/* Rebuild from SDO values, never from the live tuning session. */
static void staged_config(DriveConfig *candidate, const DriveConfig *limits, const Parameters *parameters) {
    *candidate = *limits;
    for (unsigned i = 0; i < parameters->count; ++i) {
        const ParameterDefinition *def = &parameters->definitions[i];
        if (!(def->flags & PARAMETER_READ_ONLY) && (parameters->values[i] != def->default_value || def->id == 0x7105))
            parameter_config_assign(candidate, def->id, parameters->values[i]);
    }
}

/* These independent SDO inputs are stored in different units in DriveConfig.
 * Reconstructing them from a new gear ratio, pole count or inductance can
 * introduce float roundoff even when the input was never edited. Keep the
 * exact wire value. Quantized settings and linked fields still use readback. */
static bool scaled_input(uint32_t id) {
    switch (id) {
    case 0x7002: /* motor inertia */
    case 0x5002: /* electrical zero sweep speed */
    case 0x1001: /* current-loop bandwidth */
    case 0x6605: /* sensorless acceleration */
        return true;
    default:
        return false;
    }
}

static bool tuning_index(uint16_t index) {
    switch (index) {
    case 0x4220: case 0x4230: case 0x4240: case 0x42C0:
    case 0x4320: case 0x4330: case 0x4340: case 0x4350:
    case 0x4420: case 0x4430: case 0x4440: case 0x4450: case 0x4460: case 0x4470:
    case 0x4520: case 0x4530: case 0x4540:
    case 0x9320: /* Identification ceiling, PARAMETER_DISABLED still applies. */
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
        const float current = parameter_config_value(&drive->config, parameters->definitions[i].id);
        if (current != parameters->observed[i]) {
            parameters->values[i] = parameters->observed[i] = current;
            parameters->edited[i] = current != parameters->saved[i];
            parameters->reset_to_default[i] = false;
            changed = true;
        }
    }
    if (changed && parameters->revision < UINT32_MAX)
        parameters->revision++;
    if (parameters->save_client == (int)client) {
        const int result = parameter_store_poll(&parameters->store);
        if (!result)
            return;
        if (result > 0) {
            parameters->saved_revision = parameters->revision;
            for (unsigned i = 0; i < parameters->count; ++i) {
                if (parameter_calibration_value(parameters->definitions[i].id)) continue;
                parameters->saved[i] = parameters->values[i];
                parameters->edited[i] = false;
                parameters->reset_to_default[i] = false;
            }
        }
        parameters->save_client = -1;
        parameters_respond(
            parameters, drive, mailbox, client, result > 0 ? PARAMETER_OK : PARAMETER_STORAGE_ERROR);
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
                 result->sample_count > FRICTION_SPEED_SAMPLES || (request_words[3] % 3u) * 12u >= result->sample_count)
            status = PARAMETER_BUSY;
    } else if (request_words[2] == PARAMETER_DIAGNOSTICS) {
        if (parameters->diagnostics[0] != 0x31474444u) status = PARAMETER_UNSUPPORTED;
    } else if (request_words[2] == PARAMETER_HISTORY || request_words[2] == PARAMETER_HISTORY_READ) {
        if (parameters_saving(parameters)) status = PARAMETER_BUSY;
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
        DriveConfig candidate;
        uint32_t batch[44];
        uint8_t selected[PARAMETER_MAX] = {0}; /* one-based batch offset */
        if (reset) {
            candidate = *limits;
            if (!disabled) status = PARAMETER_BUSY;
            for (unsigned i = 0; i < parameters->count && status == PARAMETER_OK; ++i) {
                const ParameterDefinition *def = &parameters->definitions[i];
                if (def->flags & PARAMETER_READ_ONLY) continue;
                const bool calibrated = (def->flags & PARAMETER_CALIBRATION) != 0;
                const float v = calibrated ? parameters->values[i] :
                                op == PARAMETER_RESTORE ? parameters->saved[i] : def->default_value;
                if (v != def->default_value || def->id == 0x7105) parameter_config_assign(&candidate, def->id, v);
                selected[i] = !calibrated;
            }
        } else {
            const uint32_t count = op == PARAMETER_APPLY ? request_words[3] : 1u;
            if (live) candidate = drive->config;
            else staged_config(&candidate, limits, parameters);
            if (op == PARAMETER_APPLY) {
                for (unsigned i = 0; i < 44; ++i) batch[i] = mailbox->reserved[i];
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
                while (i < parameters->count && parameters->definitions[i].index != item[0]) ++i;
                if (i == parameters->count || item[1] != 0 || selected[i]) {
                    status = PARAMETER_INVALID;
                    break;
                }
                const ParameterDefinition *def = &parameters->definitions[i];
                const float v = parameter_decode(def, item[3]);
                if ((def->flags & (PARAMETER_CALIBRATION | PARAMETER_READ_ONLY)) ||
                    (live && !tuning_index(def->index)))
                    status = PARAMETER_READONLY;
                else if (item[2] != def->type || !parameter_value_valid(def, v))
                    status = PARAMETER_INVALID;
                else if ((def->flags & PARAMETER_DISABLED) && !disabled)
                    status = PARAMETER_BUSY;
                else {
                    selected[i] = (uint8_t)(n + 1u);
                    parameter_config_assign(&candidate, def->id, v);
                }
            }
        }
        if (status == PARAMETER_OK && !parameter_config_valid(&candidate)) status = PARAMETER_INVALID;
        if (status == PARAMETER_OK) {
            if (live) parameter_config_apply(drive, &candidate);
            for (unsigned i = 0; i < parameters->count; ++i) {
                const ParameterDefinition *def = &parameters->definitions[i];
                float v = parameter_config_value(&candidate, def->id);
                if (live) {
                    /* The regular change detector must not import temporary gains into Flash. */
                    parameters->observed[i] = v;
                } else if (!(def->flags & (PARAMETER_READ_ONLY | PARAMETER_CALIBRATION))) {
                    if (scaled_input(def->id)) {
                        if (!selected[i]) continue;
                        if (reset)
                            v = op == PARAMETER_RESTORE ? parameters->saved[i] : def->default_value;
                        else
                            v = parameter_decode(def, batch[4u * (selected[i] - 1u) + 3u]);
                    }
                    parameters->values[i] = v;
                    if (selected[i]) {
                        parameters->edited[i] = v != parameters->saved[i];
                        parameters->reset_to_default[i] = op == PARAMETER_DEFAULTS;
                        if (op != PARAMETER_RESTORE) parameters->rejected[i] = false;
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
