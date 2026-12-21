#include "build_identity.h"
#include "byte_order.h"
#include "canfd_port.h"
#include "canfd_transport.h"
#include "checksum.h"
#include <assert.h>
#include <string.h>

static CanFdRawFrame incoming, outgoing;
static bool accept_reply;

bool canfd_port_init(uint32_t nominal, uint32_t data) {
    return nominal == 1000000u && data == 5000000u;
}

void canfd_port_service_busoff(uint32_t now_us) {
    (void)now_us;
}

void canfd_port_software_reboot(void) {
    assert(false);
}

bool canfd_port_poll_rx(CanFdRawFrame *frame) {
    if (!incoming.length)
        return false;
    *frame = incoming;
    incoming.length = 0;
    return true;
}

bool canfd_port_send(uint16_t id, const uint8_t *bytes, uint8_t length, bool brs) {
    assert(length <= sizeof(outgoing.data));
    outgoing = (CanFdRawFrame){.id = id, .length = length, .brs = brs};
    memcpy(outgoing.data, bytes, length);
    return accept_reply;
}

void firmware_build_identity(uint8_t output[32]) {
    memset(output, 0xa5, 32);
}

void parameters_mailbox_init(Parameters *parameters, volatile ParameterMailbox *mailbox) {
    mailbox->boot = parameters->boot;
}

void host_feedback(HostState *state,
                   volatile HostMailbox *mailbox,
                   const DriveFrame *frame,
                   const DriveConfig *config,
                   const DriveOutput *output) {
    (void)state;
    (void)mailbox;
    (void)frame;
    (void)config;
    (void)output;
}

static void release_after_motion(CanFdTransport *state) {
    const DriveConfig config = {0};
    const DriveOutput previous = {0};
    incoming = (CanFdRawFrame){.id = 0x202, .length = 24, .data = {9, 0, 0, 0, 6, 0, 9}};
    byte_order_write_u32_le(incoming.data + 8, 0x3f800000u);
    canfd_transport_poll(state, NULL, &config, 1);
    assert(state->mailbox.request && state->mailbox.values[0] == 1.0f);
    assert(host_request_checksum(&state->mailbox) == state->mailbox.reserved);
    incoming = (CanFdRawFrame){.id = 0x222, .length = 20};
    byte_order_write_u32_le(incoming.data + 16, 0x40000000u);
    canfd_transport_poll(state, NULL, &config, 2);
    assert(state->mailbox.values[0] == 1.0f && state->mailbox.values[14] == 2.0f);
    assert(host_request_checksum(&state->mailbox) == state->mailbox.reserved);
    incoming = (CanFdRawFrame){.id = 0x202, .length = 64, .data = {10, 0, 0, 0, 15, 0, 9}};
    byte_order_write_u32_le(incoming.data + 8, 0x40400000u);
    canfd_transport_poll(state, NULL, &config, 3);
    assert(state->mailbox.request && state->mailbox.values[0] == 3.0f);
    assert(state->mailbox.values[14] == 2.0f);
    assert(host_request_checksum(&state->mailbox) == state->mailbox.reserved);
    state->host.owner = CANFD_SESSION_MAGIC;
    state->host.enable_requested = true;
    state->host.last_commit = state->mailbox.commit;
    state->host.lease_us = 500000;
    incoming = (CanFdRawFrame){.id = 0x202, .length = 24, .data = {[7] = 0xff}};
    canfd_transport_poll(state, NULL, &config, 4);
    assert(!state->mailbox.request && !state->mailbox.mode && !state->mailbox.controlword);
    assert(!state->mailbox.values[0] && !state->mailbox.values[14]);
    assert(host_request_checksum(&state->mailbox) == state->mailbox.reserved);
    const DriveCommand command = host_command(&state->host, &state->mailbox, 5, &config, &previous);
    assert(!state->host.owner && !state->host.enable_requested && !command.enable);
}

static void parameter_bridge(CanFdTransport *state, Parameters *parameters) {
    incoming = (CanFdRawFrame){.id = 0x600, .length = 8, .data = {1}};
    canfd_transport_poll(state, parameters, NULL, 10);
    assert(outgoing.id == 0x582 && outgoing.data[0] == 0x81 && outgoing.data[16] == 0xa5);
    incoming = (CanFdRawFrame){.id = 0x600, .length = 64, .data = {0x20, [4] = 7}};
    canfd_transport_poll(state, parameters, NULL, 11);
    assert(!state->param_reply_pending);
    incoming = (CanFdRawFrame){
        .id = 0x602, .length = 64, .data = {0x20, [4] = 7, [12] = 6, [36] = 3, [60] = 13}};
    canfd_transport_poll(state, parameters, NULL, 12);
    assert(state->param_reply_pending);
    const volatile uint32_t *request = state->param_mailbox.request;
    assert(request[0] == 7 && request[8] == 3 && request[14] == 13);
    assert(request[15] == checksum_crc32(request, 60));
    state->param_mailbox.response[1] = 5;
    state->param_mailbox.response[0] = 7;
    canfd_transport_poll(state, parameters, NULL, 13);
    assert(state->param_reply_pending);
    accept_reply = true;
    canfd_transport_poll(state, parameters, NULL, 14);
    assert(!state->param_reply_pending);
    assert(outgoing.id == 0x582 && outgoing.length == 64);
    assert(outgoing.data[0] == 0xa0 && outgoing.data[4] == 7 && outgoing.data[8] == 5);
}

static void storage_diagnostics(CanFdTransport *state, Parameters *parameters) {
    ParameterStore *stores[] = {
        &parameters->store, &parameters->calibration_store, &parameters->fault_store};
    for (unsigned i = 0; i < 3; ++i) {
        ParameterStore *store = stores[i];
        store->available = true;
        store->usage_valid = true;
        store->capacity_bytes = 4096;
        store->written_bytes = i * 2048;
        parameters->store.backup.regions[i] =
            (BackupFlashRegion){.address = 0x800fd000u + i * 4096u, .capacity_bytes = 4096};
    }
    parameters->diagnostics[36] = 400000000;
    const CanFdRawFrame request = {.id = 0x602, .length = 8, .data = {0x10, 3}};
    incoming = request;
    canfd_transport_poll(state, parameters, NULL, 15);
    assert(outgoing.length == 48);
    parameters->store.backup_available = true;
    incoming = request;
    canfd_transport_poll(state, parameters, NULL, 16);
    assert(outgoing.id == 0x582 && outgoing.length == 64 && outgoing.data[1] == 3);
    assert(byte_order_read_u32_le(outgoing.data + 28) == 400000000);
    assert(byte_order_read_u32_le(outgoing.data + 32) == 0x31555346u);
    assert(byte_order_read_u32_le(outgoing.data + 36) == parameters->boot);
    for (unsigned i = 0; i < 3; ++i) {
        const uint8_t *entry = outgoing.data + 40 + i * 8;
        assert(byte_order_read_u32_le(entry) == 0x800fd000u + i * 4096u);
        assert(byte_order_read_u16_le(entry + 4) == 128);
        assert(byte_order_read_u16_le(entry + 6) == i * 64);
    }
    parameters->calibration_store.phase = 1;
    incoming = request;
    canfd_transport_poll(state, parameters, NULL, 17);
    assert(byte_order_read_u32_le(outgoing.data + 52) == 0);
    assert(byte_order_read_u32_le(outgoing.data + 56) == 0x800ff000u);

    const CanFdRawFrame ext_request = {.id = 0x602, .length = 8, .data = {0x10, 4}};
    incoming = ext_request;
    canfd_transport_poll(state, parameters, NULL, 18);
    assert(outgoing.id == 0x582 && outgoing.length == 48 && outgoing.data[1] == 4);
    assert(byte_order_read_u32_le(outgoing.data + 36) == 0x35544c46u);

    parameters->cpu_load = (ParameterCpuLoad){.background_busy_bp = 4200u,
                                              .background_peak_us = 73u,
                                              .background_skipped = 5u,
                                              .communication_skipped = 2u,
                                              .communication_hz = 10000u,
                                              .valid = true};
    incoming = ext_request;
    canfd_transport_poll(state, parameters, NULL, 19);
    assert(outgoing.id == 0x582 && outgoing.length == 64 && outgoing.data[1] == 4);
    assert(byte_order_read_u32_le(outgoing.data + 40) == PARAMETER_CPU_LOAD_MAGIC);
    assert(byte_order_read_u32_le(outgoing.data + 44) == 4200u);
    assert(byte_order_read_u32_le(outgoing.data + 48) == 73u);
    assert(byte_order_read_u32_le(outgoing.data + 52) == 5u);
    assert(byte_order_read_u32_le(outgoing.data + 56) == 2u);
    assert(byte_order_read_u32_le(outgoing.data + 60) == 10000u);
}

int main(void) {
    static Parameters parameters = {.boot = 3};
    CanFdTransport state;
    canfd_transport_init(&state, &parameters, 2, 1000000u, 5000000u);
    assert(state.ready && state.use_brs);
    release_after_motion(&state);
    parameter_bridge(&state, &parameters);
    storage_diagnostics(&state, &parameters);
    state.streaming_active = true;
    state.mailbox.feedback.calibration_progress = (95u << 16);
    state.mailbox.feedback.error_code = 0xff4e;
    state.mailbox.feedback.faults = 0x80000080u;
    canfd_transport_feedback(&state, NULL, NULL, NULL, 1000001);
    assert(outgoing.length == 64 && outgoing.data[54] == 0xdf);
    assert(byte_order_read_u16_le(outgoing.data + 52) == 0xff4eu);
    assert(byte_order_read_u32_le(outgoing.data + 4) == 0x80000080u);
    state.mailbox.feedback.error_code = 0;
    state.mailbox.feedback.calibration_progress = (94u << 16) | 1000;
    canfd_transport_feedback(&state, NULL, NULL, NULL, 2000001);
    assert(outgoing.data[54] == 94 && byte_order_read_u16_le(outgoing.data + 52) == 0x43e8u);
    return 0;
}
