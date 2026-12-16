#include "checksum.h"
#include "parameter_internal.h"
#include <stdatomic.h>

void parameters_mailbox_init(Parameters *parameters, volatile ParameterMailbox *mailbox) {
    memset((void *)mailbox, 0, sizeof(*mailbox));
    mailbox->version = 1;
    mailbox->boot = parameters->boot;
    mailbox->size = sizeof(*mailbox);
    atomic_thread_fence(memory_order_release);
    mailbox->magic = PARAMETER_MAGIC;
}

static bool dirty(const Parameters *parameters) {
    for (unsigned i = 0; i < parameters->count; ++i)
        if (!(parameters->definitions[i].flags & PARAMETER_READ_ONLY) &&
            (parameters->edited[i] || parameters->values[i] != parameters->saved[i]))
            return true;
    return false;
}

void parameters_respond(Parameters *parameters, const DriveState *drive,
                        volatile ParameterMailbox *mailbox,
                        unsigned client,
                        uint32_t status) {
    uint32_t response_words[64] = {0};
    const uint32_t *request = parameters->requests[client];
    response_words[0] = request[0];
    response_words[1] = status;
    response_words[2] = parameters->boot;
    response_words[3] = parameters->revision;
    response_words[4] = parameters->saved_revision;
    response_words[5] = parameters->count;
    bool rejected = false;
    for (unsigned i = 0; i < parameters->count; ++i) rejected |= parameters->rejected[i];
    response_words[6] = (parameters->store.available ? 1u : 0u) |
                        (parameters->store.readonly ? 2u : 0u) | (dirty(parameters) ? 4u : 0u) |
                        (rejected ? 8u : 0u);
    response_words[44] = request[1];
    response_words[45] = request[15];
    ParameterFlashUsage usage;
    if (parameter_store_usage(&parameters->store, &usage)) {
        response_words[46] = 0x31504b42u;
        response_words[47] = usage.written_bytes;
        response_words[48] = usage.capacity_bytes;
        response_words[49] = usage.occupied_bytes;
    }
    BackupFlashUsage backup;
    if (parameter_store_backup_usage(&parameters->store, &backup)) {
        response_words[48] = backup.regions[0].capacity_bytes;
        response_words[50] = 0x32504b42u;
        response_words[51] = backup.parameter_valid_bytes;
        response_words[52] = backup.regions[0].address;
        for (unsigned i = 1; i < 3; ++i) {
            response_words[50 + 3 * i] = backup.regions[i].address;
            response_words[51 + 3 * i] = backup.regions[i].capacity_bytes;
            response_words[52 + 3 * i] = backup.regions[i].written_bytes;
        }
    }
    if (request[2] == PARAMETER_DESCRIBE && request[3] < parameters->count) {
        const unsigned i = request[3];
        const ParameterDefinition *definition = &parameters->definitions[i];
        response_words[7] = definition->index;
        response_words[8] = 0;
        response_words[9] = definition->type;
        response_words[10] = definition->flags;
        /* Explicitly negotiated DESCRIBE extension. Plain SDO clients retain subindex 0. */
        if (request[4] == 0x3156494Cu) {
            response_words[10] |= 16u;
            response_words[8] = parameter_encode(definition, parameter_config_value(&drive->config, definition->id));
        }
        response_words[11] = parameter_encode(definition, parameters->values[i]);
        response_words[12] = parameter_encode(definition, parameters->saved[i]);
        response_words[13] = parameter_encode(definition, definition->default_value);
        response_words[14] = parameter_float_bits(definition->minimum);
        response_words[15] = parameter_float_bits(definition->maximum);
        memcpy((uint8_t *)response_words + 64, definition->group, strlen(definition->group));
        memcpy((uint8_t *)response_words + 96, definition->name, strlen(definition->name));
        memcpy((uint8_t *)response_words + 160, definition->unit, strlen(definition->unit));
    }
    if (request[2] == PARAMETER_FRICTION && status == PARAMETER_OK) {
        const FrictionIdentificationState *state = &drive->friction_identification;
        const FrictionIdentificationResult *fit = &state->result;
        const unsigned first = request[3] * 12u;
        _Static_assert(FRICTION_SPEED_SAMPLES == 24, "friction samples");
        response_words[7] = state->started_us;
        response_words[8] = parameter_float_bits(fit->coulomb_a);
        response_words[9] = parameter_float_bits(fit->viscous_a_s);
        response_words[10] = parameter_float_bits(fit->bias_a);
        response_words[11] = parameter_float_bits(fit->static_positive_a);
        response_words[12] = parameter_float_bits(fit->static_negative_a);
        response_words[13] = parameter_float_bits(fit->stribeck_rad_s);
        response_words[14] = parameter_float_bits(fit->residual_a);
        response_words[15] = first;
        for (unsigned i = 0; i < 12; ++i) {
            response_words[16 + i * 2] = parameter_float_bits(state->speed[first + i]);
            response_words[17 + i * 2] = parameter_float_bits(state->current[first + i]);
        }
    }
    if (request[2] == PARAMETER_DIAGNOSTICS && status == PARAMETER_OK)
        memcpy(response_words + 7, parameters->diagnostics, sizeof(parameters->diagnostics));
    parameters_backup_response(parameters, response_words, request);
    response_words[63] = checksum_crc32(response_words, 252);
    mailbox->response[0] = 0;
    atomic_thread_fence(memory_order_release);
    for (unsigned i = 1; i < 64; ++i)
        mailbox->response[i] = response_words[i];
    atomic_thread_fence(memory_order_release);
    mailbox->response[0] = response_words[0];
    parameters->sequence[client] = request[0];
}
