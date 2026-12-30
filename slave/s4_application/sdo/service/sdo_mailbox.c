#include "checksum.h"
#include "sdo_internal.h"
#include "profiler.h"
#include "event_log.h"
#include <math.h>
#include <stdatomic.h>

static void copy_bounded_text(uint8_t *dst, const char *src, size_t max_bytes) {
    if (!dst || !src || !max_bytes)
        return;
    size_t len = 0u;
    while (len < max_bytes && src[len] != '\0')
        ++len;
    if (len)
        memcpy(dst, src, len);
}

void sdo_mailbox_init(SdoService *sdo, volatile SdoMailbox *mailbox) {
    memset((void *)mailbox, 0, sizeof(*mailbox));
    mailbox->version = 1;
    mailbox->boot = sdo->boot;
    mailbox->size = sizeof(*mailbox);
    atomic_thread_fence(memory_order_release);
    mailbox->magic = SDO_MAILBOX_MAGIC;
}

static bool dirty(const SdoService *sdo) {
    if (!sdo_torque_table_equal(&sdo->torque_table, &sdo->saved_torque_table) ||
        !sdo_stall_table_equal(&sdo->stall_table, &sdo->saved_stall_table))
        return true;
    for (unsigned i = 0; i < sdo->count; ++i)
        if (!(sdo->definitions[i].flags & (SDO_FLAG_READ_ONLY | SDO_FLAG_CALIBRATION)) &&
            sdo->definitions[i].type != SDO_TYPE_CURVE && sdo->values[i] != sdo->saved[i])
            return true;
    return false;
}

void sdo_respond(SdoService *sdo,
                 const DriveState *drive,
                 volatile SdoMailbox *mailbox,
                 unsigned client,
                 uint32_t status) {
    uint32_t response_words[64] = {0};
    const uint32_t *request = sdo->requests[client];
    response_words[0] = request[0];
    response_words[1] = status;
    response_words[2] = sdo->boot;
    response_words[3] = sdo->revision;
    response_words[4] = sdo->saved_revision;
    response_words[5] = sdo->count;
    bool rejected = false;
    for (unsigned i = 0; i < sdo->count; ++i)
        rejected |= sdo->rejected[i];
    response_words[6] = (sdo->store.available ? 1u : 0u) | (sdo->store.readonly ? 2u : 0u) |
                        (dirty(sdo) ? 4u : 0u) | (rejected ? 8u : 0u);
    response_words[44] = request[1];
    response_words[45] = request[15];
    SdoFlashUsage usage;
    if (sdo_store_usage(&sdo->store, &usage)) {
        response_words[46] = SDO_BACKUP_MAGIC;
        response_words[47] = usage.written_bytes;
        response_words[48] = usage.capacity_bytes;
        response_words[49] = usage.occupied_bytes;
    }
    BackupFlashUsage backup;
    if (sdo_store_backup_usage(&sdo->store, &backup)) {
        response_words[48] = backup.regions[0].capacity_bytes;
        response_words[50] = SDO_BACKUP_MAGIC;
        response_words[51] = backup.sdo_valid_bytes;
        response_words[52] = backup.regions[0].address;
        for (unsigned i = 1; i < 3; ++i) {
            response_words[50 + 3 * i] = backup.regions[i].address;
            response_words[51 + 3 * i] = backup.regions[i].capacity_bytes;
            response_words[52 + 3 * i] = backup.regions[i].written_bytes;
        }
    }
    if (request[2] == SDO_OP_INFO && status == SDO_OK && drive->aligned) {
        response_words[7] = 0x314c4541u;
        response_words[8] = sdo_float_bits(drive->electrical_offset_rad);
    }
    if (request[2] == SDO_OP_INFO && status == SDO_OK && drive->friction_table.mask) {
        response_words[9] = 0x31544600u | drive->friction_table.mask;
        for (unsigned i = 0; i < FT_POINTS; ++i)
            for (unsigned j = 0; j < FT_FIELDS; ++j)
                response_words[10 + i * FT_FIELDS + j] =
                    sdo_float_bits(drive->friction_table.point[i][j]);
    }
    if (request[2] == SDO_OP_DESCRIBE && request[3] < sdo->count) {
        const unsigned i = request[3];
        const SdoDefinition *definition = &sdo->definitions[i];
        response_words[7] = definition->id;
        response_words[8] = 0;
        response_words[9] = definition->type;
        response_words[10] = definition->flags;
        if (definition->type == SDO_TYPE_CURVE && sdo->edited[i])
            response_words[10] |= SDO_FLAG_MODIFIED;
        if (request[4] == 0x3156494Cu) {
            response_words[10] |= SDO_FLAG_LIVE;
            response_words[8] =
                sdo_encode(definition, sdo_config_value(&drive->config, definition->id));
        }
        response_words[11] = sdo_encode(definition, sdo->values[i]);
        response_words[12] = sdo_encode(definition, sdo->saved[i]);
        response_words[13] = sdo_encode(definition, definition->default_value);
        response_words[14] = sdo_float_bits(definition->minimum);
        response_words[15] = sdo_float_bits(definition->maximum);
        copy_bounded_text((uint8_t *)response_words + 64, definition->group, 47u);
        copy_bounded_text((uint8_t *)response_words + 112, definition->name, 47u);
        copy_bounded_text((uint8_t *)response_words + 160, definition->unit, 15u);
    }
    if (request[2] == SDO_OP_FRICTION && status == SDO_OK) {
        const FrictionIdentificationState *state = &drive->friction_identification;
        const FrictionThermal *t = &drive->thermal;
        const bool all = t->finished == FT_ALL;
        const unsigned i = all ? request[3] / 3u : t->index;
        const FrictionIdentificationResult *fit = &state->result;
        const float *velocity = state->velocity, *current = state->current;
        const unsigned first = (request[3] % 3u) * 12u;
        if (t->finished && i < FT_POINTS && (t->finished & (1u << i))) {
            fit = &t->reports[i].fit;
            velocity = t->reports[i].velocity;
            current = t->reports[i].current;
            const float mean_c = t->candidate.point[i][FT_MEAN_C];
            const float clamped_c = isfinite(mean_c) ? fmaxf(-327.0f, fminf(327.0f, mean_c)) : 0.0f;
            const int16_t centi_c = (int16_t)(clamped_c >= 0.0f ? clamped_c * 100.0f + 0.5f
                                                                : clamped_c * 100.0f - 0.5f);
            response_words[49] =
                0x54000000u | (t->finished << 20) | (i << 16) | (uint32_t)(uint16_t)centi_c;
        }
        response_words[7] = state->started_us;
        response_words[8] = sdo_float_bits(fit->coulomb_a);
        response_words[9] = sdo_float_bits(fit->viscous_a_s);
        response_words[10] = sdo_float_bits(fit->bias_a);
        response_words[11] = sdo_float_bits(fit->static_positive_a);
        response_words[12] = sdo_float_bits(fit->static_negative_a);
        response_words[13] = sdo_float_bits(fit->stribeck_rad_s);
        response_words[14] = sdo_float_bits(fit->residual_a);
        response_words[15] = first;
        for (unsigned i = 0; i < 12 && first + i < state->sample_count; ++i) {
            response_words[16 + i * 2] = sdo_float_bits(velocity[first + i]);
            response_words[17 + i * 2] = sdo_float_bits(current[first + i]);
        }
        response_words[40] = 0x0047554cu | (state->sample_count << 24);
        response_words[41] = sdo_float_bits(fit->sigma0_a_rad);
        response_words[42] = sdo_float_bits(fit->sigma1_a_s_rad);
        response_words[43] = sdo_float_bits(fit->dynamic_residual_a);
    }
    if (request[2] == SDO_OP_DIAGNOSTICS && status == SDO_OK) {
        const uint32_t page = request[3];
        if (page == 0u) {
            memcpy(response_words + 7, sdo->diagnostics, 37u * sizeof(uint32_t));
        } else if (page == 1u) {
            response_words[7] = SDO_EXT_FAULTS_MAGIC;
            memcpy(response_words + 8, sdo->diagnostics + 37, 10u * sizeof(uint32_t));
            if (sdo->cpu_load.valid) {
                response_words[18] = SDO_CPU_LOAD_MAGIC;
                response_words[19] = sdo->cpu_load.background_busy_bp;
                response_words[20] = sdo->cpu_load.background_peak_us;
                response_words[21] = sdo->cpu_load.background_skipped;
                response_words[22] = sdo->cpu_load.communication_skipped;
                response_words[23] = sdo->cpu_load.communication_hz;
            }
            if (profiler_is_enabled() || event_log_is_enabled()) {
                const uint32_t flags =
                    (profiler_is_enabled() ? 1u : 0u) | (event_log_is_enabled() ? 2u : 0u);
                const EventLogSummary isr_sum = event_log_summary(EVENT_DOMAIN_ISR);
                const EventLogSummary fg_sum = event_log_summary(EVENT_DOMAIN_FOREGROUND);
                const uint32_t prof_count =
                    profiler_is_enabled() ? (uint32_t)PROFILER_MODULE_COUNT : 0u;
                response_words[24] = SDO_TELEMETRY_MAGIC;
                response_words[25] = flags | ((prof_count & 0xffu) << 8) |
                                     ((isr_sum.count & 0xffu) << 16) |
                                     ((fg_sum.count & 0xffu) << 24);
                response_words[26] = profiler_counter_hz();
                response_words[27] = isr_sum.latest_sequence;
                response_words[28] = fg_sum.latest_sequence;
                response_words[29] = isr_sum.dropped;
                response_words[30] = fg_sum.dropped;
                response_words[31] = profiler_generation();
            }
            if (sdo->gw_calibration_report.sequence != 0u) {
                response_words[32] = SDO_GW_CAL_MAGIC;
                response_words[33] = sdo->gw_calibration_report.sequence;
            }
        } else if (page == SDO_DIAG_PAGE_GW_CALIBRATION) {
            const EncoderCalibrationReport *rep = &sdo->gw_calibration_report;
            response_words[7] = SDO_GW_CAL_MAGIC;
            response_words[8] = rep->sequence;
            response_words[9] = (uint32_t)rep->target | ((uint32_t)rep->stage << 8) |
                                ((uint32_t)rep->error << 16) | ((uint32_t)rep->flags << 24);
            response_words[10] =
                (uint32_t)rep->motor_fault_sts | ((uint32_t)rep->motor_fault_val << 16);
            response_words[11] =
                (uint32_t)rep->output_fault_sts | ((uint32_t)rep->output_fault_val << 16);
            response_words[12] = rep->motor_counts_per_rev;
            response_words[13] = rep->output_counts_per_rev;
            response_words[14] = (uint32_t)(uint16_t)rep->motor.nsin_vpp |
                                 ((uint32_t)(uint16_t)rep->motor.nsin_offset << 16);
            response_words[15] = (uint32_t)(uint16_t)rep->motor.ncos_vpp |
                                 ((uint32_t)(uint16_t)rep->motor.ncos_offset << 16);
            response_words[16] = (uint32_t)(uint16_t)rep->motor.msin_vpp |
                                 ((uint32_t)(uint16_t)rep->motor.msin_offset << 16);
            response_words[17] = (uint32_t)(uint16_t)rep->motor.mcos_vpp |
                                 ((uint32_t)(uint16_t)rep->motor.mcos_offset << 16);
            response_words[18] = (uint32_t)(uint16_t)rep->motor.err;
            response_words[19] = (uint32_t)(uint16_t)rep->output.nsin_vpp |
                                 ((uint32_t)(uint16_t)rep->output.nsin_offset << 16);
            response_words[20] = (uint32_t)(uint16_t)rep->output.ncos_vpp |
                                 ((uint32_t)(uint16_t)rep->output.ncos_offset << 16);
            response_words[21] = (uint32_t)(uint16_t)rep->output.msin_vpp |
                                 ((uint32_t)(uint16_t)rep->output.msin_offset << 16);
            response_words[22] = (uint32_t)(uint16_t)rep->output.mcos_vpp |
                                 ((uint32_t)(uint16_t)rep->output.mcos_offset << 16);
            response_words[23] = (uint32_t)(uint16_t)rep->output.err;
        } else if (page >= SDO_DIAG_PAGE_PROF_BASE &&
                   page < SDO_DIAG_PAGE_PROF_BASE + SDO_DIAG_PAGE_PROF_COUNT) {
            const unsigned start = (page - SDO_DIAG_PAGE_PROF_BASE) * 4u;
            unsigned count = 0u;
            for (unsigned i = 0u; i < 4u && start + i < PROFILER_MODULE_COUNT; ++i) {
                ProfilerRecord rec;
                if (!profiler_read(start + i, &rec))
                    break;
                const unsigned base = 10u + count * 8u;
                response_words[base] = (uint32_t)rec.module_id | ((uint32_t)rec.domain << 8) |
                                       ((uint32_t)rec.budget_us << 16);
                response_words[base + 1u] = rec.calls;
                response_words[base + 2u] = rec.latest_ticks;
                response_words[base + 3u] = rec.min_ticks;
                response_words[base + 4u] = rec.max_ticks;
                response_words[base + 5u] = (uint32_t)(rec.total_ticks & 0xffffffffu);
                response_words[base + 6u] = (uint32_t)(rec.total_ticks >> 32);
                response_words[base + 7u] = rec.overruns;
                ++count;
            }
            response_words[7] = SDO_PROFILER_MAGIC;
            response_words[8] =
                (uint32_t)start | ((uint32_t)count << 8) | ((uint32_t)PROFILER_MODULE_COUNT << 16);
            response_words[9] = profiler_counter_hz();
        } else if ((page >= SDO_DIAG_PAGE_ISR_LOG_BASE &&
                    page < SDO_DIAG_PAGE_ISR_LOG_BASE + SDO_DIAG_PAGE_LOG_COUNT) ||
                   (page >= SDO_DIAG_PAGE_FG_LOG_BASE &&
                    page < SDO_DIAG_PAGE_FG_LOG_BASE + SDO_DIAG_PAGE_LOG_COUNT)) {
            const bool is_fg = page >= SDO_DIAG_PAGE_FG_LOG_BASE;
            const EventLogDomain domain = is_fg ? EVENT_DOMAIN_FOREGROUND : EVENT_DOMAIN_ISR;
            const unsigned chunk =
                page - (is_fg ? SDO_DIAG_PAGE_FG_LOG_BASE : SDO_DIAG_PAGE_ISR_LOG_BASE);
            EventLogEntry entries[6];
            EventLogSummary summary = {0};
            const unsigned count = event_log_read(domain, chunk * 6u, entries, 6u, &summary);
            response_words[7] = SDO_EVENT_LOG_MAGIC;
            response_words[8] = (uint32_t)domain | ((uint32_t)count << 8) |
                                ((summary.count & 0xffu) << 16) |
                                ((uint32_t)EVENT_LOG_CAPACITY << 24);
            response_words[9] = summary.dropped;
            response_words[10] = summary.latest_sequence;
            for (unsigned i = 0u; i < count; ++i) {
                const unsigned base = 11u + i * 5u;
                response_words[base] = entries[i].sequence;
                response_words[base + 1u] = entries[i].timestamp_us;
                response_words[base + 2u] = entries[i].meta;
                response_words[base + 3u] = entries[i].code;
                response_words[base + 4u] = entries[i].detail;
            }
        } else if (page == SDO_DIAG_PAGE_RESET) {
            const uint32_t flags =
                (profiler_is_enabled() ? 1u : 0u) | (event_log_is_enabled() ? 2u : 0u);
            const EventLogSummary isr_sum = event_log_summary(EVENT_DOMAIN_ISR);
            const EventLogSummary fg_sum = event_log_summary(EVENT_DOMAIN_FOREGROUND);
            response_words[7] = SDO_TELEMETRY_MAGIC;
            response_words[8] =
                flags | ((isr_sum.count & 0xffu) << 16) | ((fg_sum.count & 0xffu) << 24);
            response_words[9] = profiler_generation();
        }
    }
    if (request[2] == SDO_OP_STARTUP_SOUND && (status == SDO_OK || status == SDO_STORAGE_ERROR)) {
        const StartupSoundData *sd = &drive->startup_sound.data;
        if (status == SDO_OK) {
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
        response_words[19] = sdo_startup_sound_free_bytes(sdo);
        response_words[20] = 0x31434150u;
        response_words[21] = sdo->startup_sound_error_cause;
        response_words[22] = sdo->startup_sound_error_needed;
        if (drive->sound_pcm_addr != 0u) {
            response_words[23] = SOUND_PCM_MAGIC;
            response_words[24] = drive->sound_pcm_addr;
        }
    }
    if (request[2] == SDO_OP_TABLE && request[3] == SDO_TABLE_OP_READ && status == SDO_OK) {
        const uint32_t id = request[4];
        const uint32_t page = request[5];
        const uint32_t which = request[6];
        const float *xs = NULL;
        const float *ys = NULL;
        uint32_t total = 0u;
        if (id == SDO_TORQUE_TABLE_ID) {
            const TorqueCalibration *t = which ? &sdo->saved_torque_table : &sdo->torque_table;
            total = t->count <= ACTUATOR_TORQUE_POINTS ? t->count : ACTUATOR_TORQUE_POINTS;
            xs = t->current_a;
            ys = t->torque_nm;
        } else {
            const StallCurve *t = which ? &sdo->saved_stall_table : &sdo->stall_table;
            total = t->count <= ACTUATOR_STALL_POINTS ? t->count : ACTUATOR_STALL_POINTS;
            xs = t->current_a;
            ys = t->duration_s;
        }
        const uint32_t first = page * 16u;
        const uint32_t chunk = first < total ? (total - first < 16u ? total - first : 16u) : 0u;
        response_words[7] = id;
        response_words[8] = page;
        response_words[9] = total;
        response_words[10] = first;
        response_words[11] = chunk;
        for (uint32_t i = 0u; i < chunk; ++i) {
            response_words[12u + i * 2u] = sdo_float_bits(xs[first + i]);
            response_words[13u + i * 2u] = sdo_float_bits(ys[first + i]);
        }
    }
    sdo_backup_response(sdo, response_words, request);
    response_words[63] = checksum_crc32(response_words, 252);
    mailbox->response[0] = 0;
    atomic_thread_fence(memory_order_release);
    for (unsigned i = 1; i < 64; ++i)
        mailbox->response[i] = response_words[i];
    atomic_thread_fence(memory_order_release);
    mailbox->response[0] = response_words[0];
    sdo->sequence[client] = request[0];
}
