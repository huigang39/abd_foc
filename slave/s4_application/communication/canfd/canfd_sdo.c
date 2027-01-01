#include "canfd_internal.h"
#include "build_identity.h"
#include "byte_order.h"
#include "checksum.h"
#include "profiler.h"
#include "event_log.h"
#include <stdatomic.h>
#include <string.h>

#define CANFD_SDO_PENDING_TIMEOUT_US 500000u

static bool single_frame_sdo_op(uint32_t op_code) {
    return op_code == 2u || op_code == 3u || op_code == 4u || op_code == 5u || op_code == 6u ||
           op_code == 12u;
}

static void publish_request(CanFdTransport *state,
                            const SdoService *sdo,
                            const uint8_t *data,
                            unsigned words,
                            uint32_t now_us) {
    if (words > 15u)
        return;
    uint32_t request[16] = {0};
    for (unsigned i = 0; i < words; ++i)
        request[i] = byte_order_read_u32_le(data + 4u * i);
    if (!request[0])
        return;
    if (state->sdo_reply_pending &&
        (uint32_t)(now_us - state->sdo_req_us) < CANFD_SDO_PENDING_TIMEOUT_US)
        return;
    if (!single_frame_sdo_op(request[2])) {
        state->sdo_mailbox.response[0] = 0u;
        atomic_thread_fence(memory_order_release);
        state->sdo_mailbox.response[1] = 2u;
        state->sdo_mailbox.response[2] = sdo->boot;
        state->sdo_mailbox.response[3] = sdo->revision;
        state->sdo_mailbox.response[4] = sdo->saved_revision;
        state->sdo_mailbox.response[5] = sdo->count;
        for (unsigned i = 6u; i < 44u; ++i)
            state->sdo_mailbox.response[i] = 0u;
        atomic_thread_fence(memory_order_release);
        state->sdo_mailbox.response[0] = request[0];
        state->sdo_req_seq = request[0];
        state->sdo_req_us = now_us;
        state->sdo_reply_pending = true;
        return;
    }
    request[15] = checksum_crc32(request, sizeof(request) - sizeof(request[15]));
    state->sdo_mailbox.request[0] = 0;
    atomic_thread_fence(memory_order_release);
    for (unsigned i = 1; i < 16u; ++i)
        state->sdo_mailbox.request[i] = request[i];
    atomic_thread_fence(memory_order_release);
    state->sdo_mailbox.request[0] = request[0];
    state->sdo_req_seq = request[0];
    state->sdo_req_us = now_us;
    state->sdo_reply_pending = true;
}

static void storage_diagnostics(const SdoService *sdo, uint8_t *data) {
    const SdoStore *stores[] = {&sdo->store, &sdo->calibration_store, &sdo->log_store};
    byte_order_write_u32_le(data, 0x31555346u);
    byte_order_write_u32_le(data + 4, sdo->boot);
    for (unsigned i = 0; i < 3; ++i) {
        SdoFlashUsage usage;
        const BackupFlashRegion *region = &sdo->store.backup.regions[i];
        if (!sdo_store_usage(stores[i], &usage) || usage.capacity_bytes != region->capacity_bytes ||
            usage.written_bytes > usage.capacity_bytes || usage.capacity_bytes / 32u > UINT16_MAX ||
            (usage.capacity_bytes | usage.written_bytes) % 32u)
            continue;
        uint8_t *entry = data + 8 + 8 * i;
        byte_order_write_u32_le(entry, region->address);
        byte_order_write_u16_le(entry + 4, (uint16_t)(usage.capacity_bytes / 32u));
        byte_order_write_u16_le(entry + 6, (uint16_t)(usage.written_bytes / 32u));
    }
}

void canfd_sdo_receive(CanFdTransport *state,
                       SdoService *sdo,
                       const CanFdRawFrame *rx,
                       uint32_t now_us) {
    const uint8_t *data = rx->data;
    const uint8_t len = rx->length;
    if (len < 4u || len > sizeof(rx->data) || (rx->id == 0x600u && data[0] != 0x01u))
        return;
    state->last_master_rx_us = now_us;
    const uint8_t op = data[0];

    if (op == 0x01u) {
        if (data[1] != 0u)
            state->streaming_active = true;
        uint8_t resp[48] = {0};
        resp[0] = 0x81u;
        resp[1] = state->node_id;
        byte_order_write_u16_le(resp + 2, 0x0001u);
        byte_order_write_u32_le(resp + 4, sdo ? sdo->boot : 1u);
        byte_order_write_u32_le(resp + 8, state->mailbox.feedback.faults);
        byte_order_write_u16_le(resp + 12, state->mailbox.feedback.statusword);
        resp[14] = (uint8_t)state->mailbox.feedback.mode;
        uint8_t uid[16] = {0};
        uint32_t uid_len = canfd_port_uid(uid);
        if (uid_len > 16u)
            uid_len = 16u;
        resp[15] = (uint8_t)uid_len;
        uint8_t build[32] = {0};
        firmware_build_identity(build);
        memcpy(resp + 16, build, 16u);
        if (uid_len > 0u)
            memcpy(resp + 32, uid, uid_len);
        (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 48u, state->use_brs);
        return;
    }

    if (op == 0x10u && sdo) {
        const unsigned slice = data[1];
        uint8_t resp[64] = {0};
        resp[0] = 0x90u;
        resp[1] = (uint8_t)slice;
        if (slice == 4u) {
            for (unsigned i = 0u; i < 10u; ++i)
                byte_order_write_u32_le(resp + 4u + i * 4u, sdo->diagnostics[37u + i]);
            byte_order_write_u32_le(resp + 44u, SDO_EXT_FAULTS_MAGIC);
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 48u, state->use_brs);
            return;
        }
        if (slice == 5u) {
            if (sdo->cpu_load.valid) {
                byte_order_write_u32_le(resp + 4u, SDO_CPU_LOAD_MAGIC);
                byte_order_write_u32_le(resp + 8u, sdo->cpu_load.background_busy_bp);
                byte_order_write_u32_le(resp + 12u, sdo->cpu_load.background_peak_us);
                byte_order_write_u32_le(resp + 16u, sdo->cpu_load.background_skipped);
                byte_order_write_u32_le(resp + 20u, sdo->cpu_load.communication_skipped);
                byte_order_write_u32_le(resp + 24u, sdo->cpu_load.communication_hz);
            }
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 32u, state->use_brs);
            return;
        }
        if (slice == 6u) {
            const EncoderCalibrationReport *rep = &sdo->gw_calibration_report;
            if (rep->sequence != 0u) {
                byte_order_write_u32_le(resp + 4u, SDO_GW_CAL_MAGIC);
                byte_order_write_u32_le(resp + 8u, rep->sequence);
                byte_order_write_u32_le(resp + 12u,
                                        (uint32_t)rep->target | ((uint32_t)rep->stage << 8) |
                                            ((uint32_t)rep->error << 16) |
                                            ((uint32_t)rep->flags << 24));
                byte_order_write_u32_le(resp + 16u,
                                        (uint32_t)rep->motor_fault_sts |
                                            ((uint32_t)rep->motor_fault_val << 16));
                byte_order_write_u32_le(resp + 20u,
                                        (uint32_t)rep->output_fault_sts |
                                            ((uint32_t)rep->output_fault_val << 16));
                byte_order_write_u32_le(resp + 24u, rep->motor_counts_per_rev);
                byte_order_write_u32_le(resp + 28u, rep->output_counts_per_rev);
                byte_order_write_u32_le(resp + 32u,
                                        (uint32_t)(uint16_t)rep->motor.nsin_vpp |
                                            ((uint32_t)(uint16_t)rep->motor.nsin_offset << 16));
                byte_order_write_u32_le(resp + 36u,
                                        (uint32_t)(uint16_t)rep->motor.ncos_vpp |
                                            ((uint32_t)(uint16_t)rep->motor.ncos_offset << 16));
                byte_order_write_u32_le(resp + 40u,
                                        (uint32_t)(uint16_t)rep->motor.msin_vpp |
                                            ((uint32_t)(uint16_t)rep->motor.msin_offset << 16));
                byte_order_write_u32_le(resp + 44u,
                                        (uint32_t)(uint16_t)rep->motor.mcos_vpp |
                                            ((uint32_t)(uint16_t)rep->motor.mcos_offset << 16));
                byte_order_write_u32_le(resp + 48u, (uint32_t)(uint16_t)rep->motor.err);
            }
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 64u, state->use_brs);
            return;
        }
        if (slice == 7u) {
            const EncoderCalibrationReport *rep = &sdo->gw_calibration_report;
            if (rep->sequence != 0u) {
                byte_order_write_u32_le(resp + 4u, SDO_GW_CAL_MAGIC);
                byte_order_write_u32_le(resp + 8u, rep->sequence);
                byte_order_write_u32_le(resp + 12u,
                                        (uint32_t)(uint16_t)rep->output.nsin_vpp |
                                            ((uint32_t)(uint16_t)rep->output.nsin_offset << 16));
                byte_order_write_u32_le(resp + 16u,
                                        (uint32_t)(uint16_t)rep->output.ncos_vpp |
                                            ((uint32_t)(uint16_t)rep->output.ncos_offset << 16));
                byte_order_write_u32_le(resp + 20u,
                                        (uint32_t)(uint16_t)rep->output.msin_vpp |
                                            ((uint32_t)(uint16_t)rep->output.msin_offset << 16));
                byte_order_write_u32_le(resp + 24u,
                                        (uint32_t)(uint16_t)rep->output.mcos_vpp |
                                            ((uint32_t)(uint16_t)rep->output.mcos_offset << 16));
                byte_order_write_u32_le(resp + 28u, (uint32_t)(uint16_t)rep->output.err);
            }
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 32u, state->use_brs);
            return;
        }
        const unsigned start_word = slice * 10u;
        for (unsigned i = 0u; i < 10u; ++i) {
            const unsigned idx = start_word + i;
            const uint32_t w = idx < 37u ? sdo->diagnostics[idx] : 0u;
            byte_order_write_u32_le(resp + 4u + i * 4u, w);
        }
        const bool storage = slice == 3u && sdo->store.backup_available;
        if (storage)
            storage_diagnostics(sdo, resp + 32);
        (void)canfd_port_send(
            (uint16_t)(0x580u + state->node_id), resp, storage ? 64u : 48u, state->use_brs);
        return;
    }

    if (op == 0x11u && sdo) {
        const uint8_t sub = data[1];
        uint8_t resp[64] = {0};
        resp[0] = 0x91u;
        resp[1] = sub;
        resp[2] = data[2];
        resp[3] = data[3];
        if (sub == 0u) {
            const uint32_t flags =
                (profiler_is_enabled() ? 1u : 0u) | (event_log_is_enabled() ? 2u : 0u);
            const EventLogSummary isr_sum = event_log_summary(EVENT_DOMAIN_ISR);
            const EventLogSummary fg_sum = event_log_summary(EVENT_DOMAIN_FOREGROUND);
            const uint32_t prof_count =
                profiler_is_enabled() ? (uint32_t)PROFILER_MODULE_COUNT : 0u;
            byte_order_write_u32_le(resp + 4u, flags ? SDO_TELEMETRY_MAGIC : 0u);
            byte_order_write_u32_le(resp + 8u,
                                    flags | ((prof_count & 0xffu) << 8) |
                                        ((isr_sum.count & 0xffu) << 16) |
                                        ((fg_sum.count & 0xffu) << 24));
            byte_order_write_u32_le(resp + 12u, profiler_counter_hz());
            byte_order_write_u32_le(resp + 16u, isr_sum.latest_sequence);
            byte_order_write_u32_le(resp + 20u, fg_sum.latest_sequence);
            byte_order_write_u32_le(resp + 24u, isr_sum.dropped);
            byte_order_write_u32_le(resp + 28u, fg_sum.dropped);
            byte_order_write_u32_le(resp + 32u, profiler_generation());
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 48u, state->use_brs);
            return;
        }
        if (sub == 1u && profiler_is_enabled()) {
            ProfilerRecord rec;
            if (profiler_read(data[2], &rec)) {
                byte_order_write_u32_le(resp + 4u, SDO_PROFILER_MAGIC);
                byte_order_write_u32_le(resp + 8u,
                                        (uint32_t)rec.module_id | ((uint32_t)rec.domain << 8) |
                                            ((uint32_t)rec.budget_us << 16));
                byte_order_write_u32_le(resp + 12u, profiler_counter_hz());
                byte_order_write_u32_le(resp + 16u, rec.calls);
                byte_order_write_u32_le(resp + 20u, rec.latest_ticks);
                byte_order_write_u32_le(resp + 24u, rec.min_ticks);
                byte_order_write_u32_le(resp + 28u, rec.max_ticks);
                byte_order_write_u32_le(resp + 32u, (uint32_t)(rec.total_ticks & 0xffffffffu));
                byte_order_write_u32_le(resp + 36u, (uint32_t)(rec.total_ticks >> 32));
                byte_order_write_u32_le(resp + 40u, rec.overruns);
                byte_order_write_u32_le(resp + 44u, PROFILER_MODULE_COUNT);
            }
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 48u, state->use_brs);
            return;
        }
        if (sub == 2u && event_log_is_enabled()) {
            const EventLogDomain domain = data[2] ? EVENT_DOMAIN_FOREGROUND : EVENT_DOMAIN_ISR;
            EventLogEntry entries[2];
            EventLogSummary summary = {0};
            const unsigned count = event_log_read(domain, data[3], entries, 2u, &summary);
            byte_order_write_u32_le(resp + 4u, SDO_EVENT_LOG_MAGIC);
            byte_order_write_u32_le(resp + 8u,
                                    (uint32_t)domain | ((uint32_t)count << 8) |
                                        ((summary.count & 0xffu) << 16) |
                                        ((uint32_t)EVENT_LOG_CAPACITY << 24));
            byte_order_write_u32_le(resp + 12u, summary.dropped);
            byte_order_write_u32_le(resp + 16u, summary.latest_sequence);
            for (unsigned i = 0u; i < count; ++i) {
                const unsigned off = 20u + i * 20u;
                byte_order_write_u32_le(resp + off, entries[i].sequence);
                byte_order_write_u32_le(resp + off + 4u, entries[i].timestamp_us);
                byte_order_write_u32_le(resp + off + 8u, entries[i].meta);
                byte_order_write_u32_le(resp + off + 12u, entries[i].code);
                byte_order_write_u32_le(resp + off + 16u, entries[i].detail);
            }
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 64u, state->use_brs);
            return;
        }
        if (sub == 3u) {
            const uint8_t mask = data[2];
            if ((mask & 1u) && profiler_is_enabled())
                profiler_reset();
            if ((mask & 2u) && event_log_is_enabled())
                event_log_clear();
            byte_order_write_u32_le(resp + 4u, SDO_TELEMETRY_MAGIC);
            byte_order_write_u32_le(resp + 8u, profiler_generation());
            (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 16u, state->use_brs);
            return;
        }
        (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 16u, state->use_brs);
        return;
    }

    if (op == 0x20u && sdo && len >= 40u) {
        publish_request(state, sdo, data + 4, (len - 4u) / 4u, now_us);
        return;
    }

    if (op == 0x7Fu && len >= 8u && byte_order_read_u32_le(data + 4) == 0x52535431u) {
        const uint16_t sw = state->mailbox.feedback.statusword & 0x6Fu;
        const bool safe_idle = (sw == 0x40u || sw == 0x21u || sw == 0x23u || sw == 0x08u);
        uint8_t resp[8] = {0};
        resp[0] = 0xFFu;
        resp[1] = safe_idle ? 0u : 1u;
        (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 8u, state->use_brs);
        if (safe_idle) {
            state->reboot_pending = true;
            state->reboot_at_us = now_us;
        }
    }
}

void canfd_sdo_respond(CanFdTransport *state, uint32_t now_us) {
    if (!state->sdo_reply_pending)
        return;
    if (state->sdo_mailbox.response[0] != state->sdo_req_seq) {
        if ((uint32_t)(now_us - state->sdo_req_us) >= CANFD_SDO_PENDING_TIMEOUT_US)
            state->sdo_reply_pending = false;
        return;
    }
    atomic_thread_fence(memory_order_acquire);
    uint32_t words[15];
    for (unsigned i = 0; i < 15u; ++i)
        words[i] = state->sdo_mailbox.response[i];
    if (words[1] == 1u) {
        if ((words[9] & 0xffffff00u) == 0x31544600u) {
            for (unsigned i = 9u; i < 15u; ++i)
                words[i] = 0u;
        } else {
            bool overflow = false;
            for (unsigned i = 15u; i < 44u; ++i) {
                if (state->sdo_mailbox.response[i] != 0u) {
                    overflow = true;
                    break;
                }
            }
            if (overflow) {
                words[1] = 2u;
                for (unsigned i = 7u; i < 15u; ++i)
                    words[i] = 0u;
            }
        }
    }
    uint8_t resp[64] = {0xa0u, state->node_id};
    for (unsigned i = 0; i < 15u; ++i)
        byte_order_write_u32_le(resp + 4u + i * 4u, words[i]);
    if (canfd_port_send((uint16_t)(0x580u + state->node_id), resp, sizeof(resp), state->use_brs))
        state->sdo_reply_pending = false;
}
