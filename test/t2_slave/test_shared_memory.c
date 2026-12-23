#include "byte_order.h"
#include "checksum.h"
#include "shared_memory_transport.h"
#include <assert.h>
#include <string.h>

void host_init(HostState *state, volatile HostMailbox *mailbox) {
    *state = (HostState){0};
    *mailbox = (HostMailbox){0};
}

static uint16_t stub_error_code = 0x060eu;
static uint8_t stub_features = 0x0au;

void host_feedback(HostState *state,
                   volatile HostMailbox *mailbox,
                   const DriveFrame *frame,
                   const DriveConfig *config,
                   const DriveOutput *output) {
    (void)state;
    (void)config;
    (void)output;
    mailbox->feedback.sequence = 5;
    mailbox->feedback.sample_us = frame->now_us;
    mailbox->feedback.position = 1.5f;
    mailbox->feedback.error_code = stub_error_code;
    mailbox->feedback.calibration_progress = (95u << 16) | 125u;
    mailbox->command_echo.features = stub_features;
}

static void send_special(uint8_t *memory,
                         SharedMemoryTransport *state,
                         const DriveConfig *config,
                         uint32_t seq,
                         uint8_t special,
                         uint32_t now_us) {
    uint8_t payload[24] = {0};
    byte_order_write_u32_le(payload, seq);
    byte_order_write_u16_le(payload + 4, 6u);
    payload[6] = 9u;
    payload[23] = special;
    byte_order_write_u32_le(memory + 0x33fc, seq);
    byte_order_write_u32_le(memory + 0x3100, 6u);
    byte_order_write_u32_le(memory + 0x3180, 9u);
    memory[0x1080] = special;
    byte_order_write_u32_le(memory + 0x31e8, checksum_crc32(payload, sizeof(payload)));
    shared_memory_transport_receive(state, config, now_us);
}

int main(void) {
    static _Alignas(4) uint8_t memory[SHARED_MEMORY_BYTES];
    const SharedMemoryPort port = {
        .memory = memory, .uid = {5, 7, 3}, .version = 17, .description = "test"};
    SharedMemoryTransport state;
    shared_memory_transport_init(&state, port);
    assert(byte_order_read_u32_le(memory + 0x1040) == SHARED_MEMORY_PROTOCOL);
    assert(byte_order_read_u32_le(memory + 0x4c0c) == 15);
    assert(byte_order_read_u32_le(memory + 0x4d00) == 17);
    assert(!memcmp(memory + 0x4d04, "test", 5));
    const DriveConfig config = {0};
    uint8_t payload[24] = {1, 0, 0, 0, 0, 0, 9};
    byte_order_write_u32_le(memory + 0x33fc, 1);
    byte_order_write_u32_le(memory + 0x3180, 9);
    shared_memory_transport_receive(&state, &config, 1);
    assert(!state.mailbox.commit);
    byte_order_write_u32_le(memory + 0x31e8, checksum_crc32(payload, sizeof(payload)));
    shared_memory_transport_receive(&state, &config, 2);
    assert(state.mailbox.commit == 2 && state.mailbox.mode == 9);
    shared_memory_transport_receive(&state, &config, 3);
    assert(state.mailbox.commit == 2);

    send_special(memory, &state, &config, 2u, 14u, 10u);
    assert(state.mailbox.flags == 132u);
    send_special(memory, &state, &config, 3u, 0u, 20u);
    assert(state.mailbox.flags == 0u);
    send_special(memory, &state, &config, 4u, 9u, 30u);
    assert(state.mailbox.flags == 1u);
    send_special(memory, &state, &config, 5u, 12u, 40u);
    assert(state.mailbox.flags == 130u);
    send_special(memory, &state, &config, 6u, 0u, 50u);
    assert(state.mailbox.flags == 0u);
    send_special(memory, &state, &config, 7u, 9u, 60u);
    assert(state.mailbox.flags == 1u);
    send_special(memory, &state, &config, 8u, 0u, 70u);
    assert(state.mailbox.flags == 2u);
    for (uint8_t i = 0u; i < 5u; ++i) {
        send_special(memory, &state, &config, 10u + i, (uint8_t)(15u + i), 80u + i);
        assert(state.mailbox.flags == (uint8_t)(0x90u + i));
    }
    send_special(memory, &state, &config, 20u, 0u, 90u);
    assert(state.mailbox.flags == 2u);

    state.host.owner = 1;
    state.host.enable_requested = false;
    state.host.calibration_requested = false;
    state.host.last_command_us = 0;
    shared_memory_transport_receive(&state, &config, 200000);
    assert(!state.host.timed_out && state.host.owner == 1);
    shared_memory_transport_receive(&state, &config, 500001);
    assert(state.host.timed_out && !state.host.owner);

    state.host.timed_out = false;
    state.host.owner = 1;
    state.host.enable_requested = true;
    state.host.calibration_requested = true;
    state.host.last_command_us = 0;
    shared_memory_transport_receive(&state, &config, 100001);
    assert(state.host.timed_out && !state.host.owner);
    assert(!state.host.enable_requested && !state.host.calibration_requested);
    const DriveFrame frame = {.now_us = 77};
    const DriveOutput output = {0};
    state.host.completed_calibrations = 0x0007u;
    stub_error_code = 0x060eu;
    shared_memory_transport_feedback(&state, &frame, &config, &output);
    assert(byte_order_read_u32_le(memory + 0x1044) == 5);
    assert(byte_order_read_u32_le(memory + 0x1048) == 77);
    assert(byte_order_read_u32_le(memory + 0x30fc) == 0x060eu);
    assert(byte_order_read_u32_le(memory + 0x1038) == (125u << 8));
    assert(byte_order_read_u32_le(memory + 0x104c) ==
           (0x80000000u | (0x0au << 25) | (1u << 24) | (0x060eu << 8) | 95u));
    assert(byte_order_read_u32_le(memory + 0x3190) == 1500000);
    stub_error_code = 0u;
    shared_memory_transport_feedback(&state, &frame, &config, &output);
    assert(byte_order_read_u32_le(memory + 0x104c) ==
           (0x80000000u | (0x0au << 25) | (0x0007u << 8) | 95u));

    DriveOutput cal_output = {0};
    fault_words_from_core(FAULT_ELECTRICAL_OFFSET, NULL, cal_output.fault_words);
    shared_memory_transport_feedback(&state, &frame, &config, &cal_output);
    assert(byte_order_read_u32_le(memory + 0x1054) == (1u << 2));
    cal_output.calibrating = true;
    shared_memory_transport_feedback(&state, &frame, &config, &cal_output);
    assert(byte_order_read_u32_le(memory + 0x1054) == 0u);
    fault_words_from_core(FAULT_ELECTRICAL_OFFSET | FAULT_CURRENT, NULL, cal_output.fault_words);
    shared_memory_transport_feedback(&state, &frame, &config, &cal_output);
    assert(byte_order_read_u32_le(memory + 0x1054) == 0u);
    assert(byte_order_read_u32_le(memory + 0x1050) == (1u << 1));
    return 0;
}
