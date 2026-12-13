#include "parameter_internal.h"
#include <stdatomic.h>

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
            parameters->edited[i] = true;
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
        parameter_crc(request_words, 60) != request_words[15])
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
        if (!limits->friction_identification_enabled || request_words[3] > 1u)
            status = PARAMETER_UNSUPPORTED;
        else if (!result->completed || result->error || result->active ||
                 result->plateau != FRICTION_SPEED_SAMPLES)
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
        else {
            uint32_t length = parameter_snapshot_copy(
                parameters, parameters->buffer, drive->config.position_output_axis);
            for (unsigned i = 0; i < parameters->count; ++i) {
                const ParameterDefinition *definition = &parameters->definitions[i];
                if ((definition->flags & PARAMETER_READ_ONLY) || parameter_calibration_value(definition->id)) continue;
                const float v = parameters->values[i];

                uint8_t bytes[4];
                parameter_write_u32(bytes, parameter_encode(definition, v));
                const uint8_t *old = parameter_record(parameters->buffer, length, definition->id, 0);
                if (old && parameter_read_u32(old + 8) == definition->type &&
                    parameter_read_u32(old + 12) == 4 && !memcmp(old + 24, bytes, 4))
                    continue;
                if (!parameter_record_set(
                        parameters->buffer,
                        &length,
                        definition->id,
                        0,
                        (uint16_t)definition->type,
                        bytes,
                        4,
                        parameters->store.generation + 1))
                    status = PARAMETER_STORAGE_ERROR;
            }
            if (status == PARAMETER_OK) {
                if (!parameter_store_begin(&parameters->store, parameters->buffer, length))
                    status = PARAMETER_STORAGE_ERROR;
                else {
                    parameters->save_client = (int)client;
                    return;
                }
            }
        }
    } else if (request_words[2] == PARAMETER_APPLY) {
        uint32_t batch[44];
        for (unsigned i = 0; i < 44; ++i)
            batch[i] = mailbox->reserved[i];
        atomic_thread_fence(memory_order_acquire);
        DriveConfig candidate = drive->config;
        float next_values[PARAMETER_MAX];
        memcpy(next_values, parameters->values, sizeof(next_values));
        bool selected[PARAMETER_MAX] = {0};
        if (!request_words[3] || request_words[3] > 11 || request_words[3] > parameters->count ||
            parameter_crc(batch, request_words[3] * 16) != request_words[4])
            status = PARAMETER_INVALID;
        for (unsigned n = 0; n < request_words[3] && status == PARAMETER_OK; ++n) {
            const uint32_t *item = batch + n * 4;
            unsigned i = 0;
            while (i < parameters->count && parameters->definitions[i].id != item[0])
                ++i;
            if (i == parameters->count || item[1] != 0 || selected[i]) {
                status = PARAMETER_INVALID;
                break;
            }
            const ParameterDefinition *definition = &parameters->definitions[i];
            const float v = parameter_decode(definition, item[3]);
            if (definition->flags & (PARAMETER_CALIBRATION | PARAMETER_READ_ONLY))
                status = PARAMETER_READONLY;
            else if (item[2] != definition->type || !parameter_value_valid(definition, v))
                status = PARAMETER_INVALID;
            else if ((definition->flags & PARAMETER_DISABLED) && !disabled)
                status = PARAMETER_BUSY;
            else {
                selected[i] = true;
                next_values[i] = v;
                parameter_config_assign(&candidate, definition->id, v);
            }
        }
        if (status == PARAMETER_OK && !parameter_config_valid(&candidate))
            status = PARAMETER_INVALID;
        if (status == PARAMETER_OK) {
            parameter_config_apply(drive, &candidate);
            parameters->revision++;
            memcpy(parameters->values, next_values, sizeof(parameters->values));
            for (unsigned i = 0; i < parameters->count; ++i) {
                parameters->values[i] = parameters->observed[i] =
                    parameter_config_value(&candidate, parameters->definitions[i].id);
                if (selected[i]) {
                    parameters->edited[i] = true;
                    parameters->reset_to_default[i] = false;
                    parameters->rejected[i] = false;
                }
            }
            return;
        }
    } else if (request_words[2] == PARAMETER_WRITE || request_words[2] == PARAMETER_RESTORE ||
               request_words[2] == PARAMETER_DEFAULTS) {
        DriveConfig candidate = request_words[2] == PARAMETER_WRITE ? drive->config : *limits;
        int selected = -1;
        float next_values[PARAMETER_MAX];
        memcpy(next_values, parameters->values, sizeof(next_values));
        if (request_words[2] != PARAMETER_WRITE && !disabled)
            status = PARAMETER_BUSY;
        for (unsigned i = 0; i < parameters->count && status == PARAMETER_OK; ++i) {
            const ParameterDefinition *definition = &parameters->definitions[i];
            if (request_words[2] == PARAMETER_WRITE &&
                (request_words[3] != definition->id || request_words[4] != 0))
                continue;
            if (definition->flags & (PARAMETER_CALIBRATION | PARAMETER_READ_ONLY)) {
                if (request_words[2] == PARAMETER_WRITE)
                    status = PARAMETER_READONLY;
                else if (!(definition->flags & PARAMETER_READ_ONLY))
                    parameter_config_assign(&candidate, definition->id, parameters->values[i]);
                continue;
            }
            const float v = request_words[2] == PARAMETER_WRITE
                                ? parameter_decode(definition, request_words[6])
                            : request_words[2] == PARAMETER_RESTORE ? parameters->saved[i]
                                                                    : definition->default_value;
            next_values[i] = v;
            selected = (int)i;
            if (request_words[2] == PARAMETER_WRITE && request_words[5] != definition->type)
                status = PARAMETER_INVALID;
            else if ((definition->flags & PARAMETER_DISABLED) && !disabled)
                status = PARAMETER_BUSY;
            else if (!parameter_value_valid(definition, v))
                status = PARAMETER_INVALID;
            else if (request_words[2] == PARAMETER_WRITE)
                parameter_config_assign(&candidate, definition->id, v);
            else if (request_words[2] == PARAMETER_RESTORE) {
                const uint8_t *record = parameter_record(
                    parameters->store.data, parameters->store.length, definition->id, 0);
                if (record && parameter_read_u32(record + 8) == definition->type &&
                    !parameters->rejected[i])
                    parameter_config_assign(&candidate, definition->id, v);
            }
        }
        if (status == PARAMETER_OK && (selected < 0 || !parameter_config_valid(&candidate)))
            status = PARAMETER_INVALID;
        if (status == PARAMETER_OK) {
            parameter_config_apply(drive, &candidate);
            parameters->revision++;
            memcpy(parameters->values, next_values, sizeof(parameters->values));
            for (unsigned i = 0; i < parameters->count; ++i)
                parameters->values[i] = parameters->observed[i] =
                    parameter_config_value(&candidate, parameters->definitions[i].id);
            if (request_words[2] == PARAMETER_WRITE) {
                parameters->edited[selected] = true;
                parameters->reset_to_default[selected] = false;
                parameters->rejected[selected] = false;
            } else
                for (unsigned i = 0; i < parameters->count; ++i) {
                    if (parameters->definitions[i].flags & (PARAMETER_CALIBRATION | PARAMETER_READ_ONLY))
                        continue;
                    parameters->edited[i] = (request_words[2] == PARAMETER_DEFAULTS);
                    parameters->reset_to_default[i] = (request_words[2] == PARAMETER_DEFAULTS);
                }
            if (request_words[2] == PARAMETER_DEFAULTS)
                memset(parameters->rejected, false, sizeof(parameters->rejected));
            return;
        }
    } else
        status = PARAMETER_UNSUPPORTED;
    parameters_respond(parameters, drive, mailbox, client, status);
}
