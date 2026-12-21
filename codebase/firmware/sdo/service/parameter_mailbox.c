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
        if (!(parameters->definitions[i].flags & (PARAMETER_READ_ONLY | PARAMETER_CALIBRATION)) &&
            parameters->values[i] != parameters->saved[i])
            return true;
    return false;
}

void parameters_respond(Parameters *parameters,
                        const DriveState *drive,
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
    for (unsigned i = 0; i < parameters->count; ++i)
        rejected |= parameters->rejected[i];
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
    if (request[2] == PARAMETER_INFO && status == PARAMETER_OK && drive->aligned) {
        response_words[7] = 0x314c4541u;
        response_words[8] = parameter_float_bits(drive->electrical_offset_rad);
    }
    if (request[2] == PARAMETER_INFO && status == PARAMETER_OK && drive->friction_table.mask) {
        response_words[9] = 0x31544600u | drive->friction_table.mask;
        for (unsigned i = 0; i < FT_POINTS; ++i)
            for (unsigned j = 0; j < FT_FIELDS; ++j)
                response_words[10 + i * FT_FIELDS + j] =
                    parameter_float_bits(drive->friction_table.point[i][j]);
    }
    if (request[2] == PARAMETER_DESCRIBE && request[3] < parameters->count) {
        const unsigned i = request[3];
        const ParameterDefinition *definition = &parameters->definitions[i];
        response_words[7] = definition->index;
        response_words[8] = 0;
        response_words[9] = definition->type;
        response_words[10] = definition->flags;
        if (request[4] == 0x3156494Cu) {
            response_words[10] |= 16u;
            response_words[8] = parameter_encode(
                definition, parameter_config_value(&drive->config, definition->id));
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
        const FrictionThermal *t = &drive->thermal;
        const bool all = t->finished == FT_ALL;
        const unsigned i = all ? request[3] / 3u : t->index;
        const FrictionIdentificationResult *fit = &state->result;
        const float *speed = state->speed, *current = state->current;
        const unsigned first = (request[3] % 3u) * 12u;
        if (t->finished && i < FT_POINTS && (t->finished & (1u << i))) {
            fit = &t->reports[i].fit;
            speed = t->reports[i].speed;
            current = t->reports[i].current;
            response_words[49] = 0x54000000u | (t->finished << 20) | (i << 16) |
                                 (uint32_t)(t->candidate.point[i][FT_MEAN_C] * 100 + .5f);
        }
        response_words[7] = state->started_us;
        response_words[8] = parameter_float_bits(fit->coulomb_a);
        response_words[9] = parameter_float_bits(fit->viscous_a_s);
        response_words[10] = parameter_float_bits(fit->bias_a);
        response_words[11] = parameter_float_bits(fit->static_positive_a);
        response_words[12] = parameter_float_bits(fit->static_negative_a);
        response_words[13] = parameter_float_bits(fit->stribeck_rad_s);
        response_words[14] = parameter_float_bits(fit->residual_a);
        response_words[15] = first;
        for (unsigned i = 0; i < 12 && first + i < state->sample_count; ++i) {
            response_words[16 + i * 2] = parameter_float_bits(speed[first + i]);
            response_words[17 + i * 2] = parameter_float_bits(current[first + i]);
        }
        response_words[40] = 0x0047554cu | (state->sample_count << 24);
        response_words[41] = parameter_float_bits(fit->sigma0_a_rad);
        response_words[42] = parameter_float_bits(fit->sigma1_a_s_rad);
        response_words[43] = parameter_float_bits(fit->dynamic_residual_a);
    }
    if (request[2] == PARAMETER_DIAGNOSTICS && status == PARAMETER_OK) {
        if (request[3] == 0u) {
            memcpy(response_words + 7, parameters->diagnostics, 37u * sizeof(uint32_t));
        } else {
            response_words[7] = 0x35544c46u;
            memcpy(response_words + 8, parameters->diagnostics + 37, 8u * sizeof(uint32_t));
            if (parameters->cpu_load.valid) {
                response_words[16] = PARAMETER_CPU_LOAD_MAGIC;
                response_words[17] = parameters->cpu_load.background_busy_bp;
                response_words[18] = parameters->cpu_load.background_peak_us;
                response_words[19] = parameters->cpu_load.background_skipped;
                response_words[20] = parameters->cpu_load.communication_skipped;
                response_words[21] = parameters->cpu_load.communication_hz;
            }
        }
    }
    if (request[2] == PARAMETER_STARTUP_SOUND &&
        (status == PARAMETER_OK || status == PARAMETER_STORAGE_ERROR)) {
        const StartupSoundData *sd = &drive->startup_sound.data;
        if (status == PARAMETER_OK) {
            if (sd->stored) {
                const uint32_t flags = (sd->enabled ? STARTUP_SOUND_FLAG_ENABLED : 0u) |
                                       (sd->harmonics ? STARTUP_SOUND_FLAG_HARMONICS : 0u);
                response_words[7] = STARTUP_SOUND_MAGIC;
                response_words[8] = flags | ((uint32_t)sd->note_count << 16);
                response_words[9] = (uint32_t)sd->duration_ms | ((uint32_t)sd->amplitude_ma << 16);
                response_words[10] = (uint32_t)sd->attack_ms | ((uint32_t)sd->decay_ms << 8) |
                                     ((uint32_t)sd->release_ms << 16) |
                                     ((uint32_t)sd->sustain_u8 << 24);
                response_words[11] = sd->total_bytes;
                response_words[12] = sd->crc32;
                memcpy(response_words + 13, sd->name, STARTUP_SOUND_NAME_BYTES);
            } else {
                response_words[7] = STARTUP_SOUND_EMPTY_MAGIC;
            }
        }
        response_words[19] =
            parameter_startup_sound_free_bytes(parameters, drive->config.position_output_axis);
        response_words[20] = 0x31434150u;
        response_words[21] = parameters->startup_sound_error_cause;
        response_words[22] = parameters->startup_sound_error_needed;
        if (drive->sound_pcm_addr != 0u) {
            response_words[23] = SOUND_PCM_MAGIC;
            response_words[24] = drive->sound_pcm_addr;
        }
    }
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
