#include "shared_memory_transport.h"
#include "byte_order.h"
#include "checksum.h"
#include <assert.h>
#include <string.h>

void host_init(HostState *state, volatile HostMailbox *mailbox) {
    *state = (HostState){0};
    *mailbox = (HostMailbox){0};
}

void host_feedback(HostState *state, volatile HostMailbox *mailbox, const DriveFrame *frame,
                   const DriveConfig *config, const DriveOutput *output) {
    (void)state;
    (void)config;
    (void)output;
    mailbox->feedback.sequence = 5;
    mailbox->feedback.sample_us = frame->now_us;
    mailbox->feedback.position = 1.5f;
    mailbox->feedback.error_code = 0xc05d;
    mailbox->feedback.calibration_progress = (95u << 16) | 125u;
}

int main(void) {
    static _Alignas(4) uint8_t memory[SHARED_MEMORY_BYTES];
    const SharedMemoryPort port = {
        .memory = memory, .uid = {5, 7, 3}, .version = 17, .description = "test"};
    SharedMemoryTransport state;
    shared_memory_transport_init(&state, port);
    assert(byte_order_read_u32_le(memory + 0x1040) == SHARED_MEMORY_PROTOCOL);
    assert(byte_order_read_u32_le(memory + 0x2c) == 15);
    assert(byte_order_read_u32_le(memory + 0x4c0c) == 15);
    assert(byte_order_read_u32_le(memory + 0x4d00) == 17);
    assert(!memcmp(memory + 0x84, "test", 5) && !memcmp(memory + 0x4d04, "test", 5));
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
    state.host.owner = 1;
    state.host.enable_requested = true;
    state.host.calibration_requested = true;
    shared_memory_transport_receive(&state, &config, 100001);
    assert(state.host.timed_out && !state.host.owner);
    assert(!state.host.enable_requested && !state.host.calibration_requested);
    const DriveFrame frame = {.now_us = 77};
    const DriveOutput output = {0};
    shared_memory_transport_feedback(&state, &frame, &config, &output);
    assert(byte_order_read_u32_le(memory + 0x1044) == 5);
    assert(byte_order_read_u32_le(memory + 0x1048) == 77);
    assert(byte_order_read_u32_le(memory + 0x30fc) == 0xc05du);
    assert(byte_order_read_u32_le(memory + 0x1038) == (125u << 8));
    assert(byte_order_read_u32_le(memory + 0x3190) == 1500000);
    return 0;
}
