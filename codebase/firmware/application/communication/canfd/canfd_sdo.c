#include "canfd_internal.h"
#include "build_identity.h"
#include "byte_order.h"
#include "checksum.h"
#include <stdatomic.h>
#include <string.h>

static void publish_request(CanFdTransport *state, const uint8_t *data, unsigned words) {
    uint32_t request[16] = {0};
    for (unsigned i = 0; i < words; ++i)
        request[i] = byte_order_read_u32_le(data + 4u * i);
    if (!request[0] || state->param_reply_pending)
        return;
    request[15] = checksum_crc32(request, sizeof(request) - sizeof(request[15]));
    state->param_mailbox.request[0] = 0;
    atomic_thread_fence(memory_order_release);
    for (unsigned i = 1; i < 16u; ++i)
        state->param_mailbox.request[i] = request[i];
    atomic_thread_fence(memory_order_release);
    state->param_mailbox.request[0] = request[0];
    state->param_req_seq = request[0];
    state->param_reply_pending = true;
}

static void storage_diagnostics(const Parameters *parameters, uint8_t *data) {
    const ParameterStore *stores[] = {
        &parameters->store, &parameters->calibration_store, &parameters->fault_store};
    byte_order_write_u32_le(data, 0x31555346u);
    byte_order_write_u32_le(data + 4, parameters->boot);
    for (unsigned i = 0; i < 3; ++i) {
        ParameterFlashUsage usage;
        const BackupFlashRegion *region = &parameters->store.backup.regions[i];
        if (!parameter_store_usage(stores[i], &usage) ||
            usage.capacity_bytes != region->capacity_bytes ||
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
                       Parameters *parameters,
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
        uint8_t resp[32] = {0};
        resp[0] = 0x81u;
        resp[1] = state->node_id;
        byte_order_write_u16_le(resp + 2, 0x0001u);
        byte_order_write_u32_le(resp + 4, parameters ? parameters->boot : 1u);
        byte_order_write_u32_le(resp + 8, state->mailbox.feedback.faults);
        byte_order_write_u16_le(resp + 12, state->mailbox.feedback.statusword);
        resp[14] = (uint8_t)state->mailbox.feedback.mode;
        uint8_t build[32] = {0};
        firmware_build_identity(build);
        memcpy(resp + 16, build, 16u);
        (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 32u, state->use_brs);
        return;
    }

    if (op == 0x10u && parameters) {
        const unsigned slice = data[1];
        uint8_t resp[64] = {0};
        resp[0] = 0x90u;
        resp[1] = (uint8_t)slice;
        if (slice == 4u) {
            for (unsigned i = 0u; i < 8u; ++i)
                byte_order_write_u32_le(resp + 4u + i * 4u, parameters->diagnostics[37u + i]);
            byte_order_write_u32_le(resp + 36u, 0x35544c46u);
            const bool has_cpu = parameters->cpu_load.valid;
            if (has_cpu) {
                byte_order_write_u32_le(resp + 40u, PARAMETER_CPU_LOAD_MAGIC);
                byte_order_write_u32_le(resp + 44u, parameters->cpu_load.background_busy_bp);
                byte_order_write_u32_le(resp + 48u, parameters->cpu_load.background_peak_us);
                byte_order_write_u32_le(resp + 52u, parameters->cpu_load.background_skipped);
                byte_order_write_u32_le(resp + 56u, parameters->cpu_load.communication_skipped);
                byte_order_write_u32_le(resp + 60u, parameters->cpu_load.communication_hz);
            }
            (void)canfd_port_send(
                (uint16_t)(0x580u + state->node_id), resp, has_cpu ? 64u : 48u, state->use_brs);
            return;
        }
        const unsigned start_word = slice * 10u;
        for (unsigned i = 0u; i < 10u; ++i) {
            const unsigned idx = start_word + i;
            const uint32_t w = idx < 37u ? parameters->diagnostics[idx] : 0u;
            byte_order_write_u32_le(resp + 4u + i * 4u, w);
        }
        const bool storage = slice == 3u && parameters->store.backup_available;
        if (storage)
            storage_diagnostics(parameters, resp + 32);
        (void)canfd_port_send(
            (uint16_t)(0x580u + state->node_id), resp, storage ? 64u : 48u, state->use_brs);
        return;
    }

    if (op == 0x20u && parameters && len >= 40u) {
        publish_request(state, data + 4, (len - 4u) / 4u);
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

void canfd_sdo_respond(CanFdTransport *state) {
    if (!state->param_reply_pending || state->param_mailbox.response[0] != state->param_req_seq)
        return;
    atomic_thread_fence(memory_order_acquire);
    uint8_t resp[64] = {0xa0u, state->node_id};
    for (unsigned i = 0; i < 15u; ++i)
        byte_order_write_u32_le(resp + 4u + i * 4u, state->param_mailbox.response[i]);
    if (canfd_port_send((uint16_t)(0x580u + state->node_id), resp, sizeof(resp), state->use_brs))
        state->param_reply_pending = false;
}
