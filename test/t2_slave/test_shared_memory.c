#include "byte_order.h"
#include "checksum.h"
#include "float16.h"
#include "shared_memory_transport.h"
#include <assert.h>
#include <math.h>
#include <string.h>

void host_init(HostState *state, volatile HostMailbox *mailbox) {
    *state = (HostState){0};
    *mailbox = (HostMailbox){0};
}

bool host_stage_pdo_tuning(HostState *state,
                           uint32_t mask,
                           const float values[HOST_TUNING_SLOT_COUNT]) {
    if (!state || !values || !mask || (mask & ~HOST_TUNING_MASK_ALL) != 0u)
        return false;
    for (unsigned i = 0u; i < HOST_TUNING_SLOT_COUNT; ++i) {
        if ((mask & host_tuning_slot_bit(i)) != 0u) {
            state->pdo_tuning_values[i] = values[i];
            state->pdo_tuning_mask |= host_tuning_slot_bit(i);
        }
    }
    return true;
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
    for (unsigned i = 0u; i < 8u; ++i)
        assert(byte_order_read_u32_le(memory + 0x1030u + 4u * i) == 0u);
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
    send_special(memory, &state, &config, 4u, 21u, 30u);
    assert(state.mailbox.flags == 1u);
    send_special(memory, &state, &config, 5u, 12u, 40u);
    assert(state.mailbox.flags == 130u);
    send_special(memory, &state, &config, 6u, 0u, 50u);
    assert(state.mailbox.flags == 0u);
    send_special(memory, &state, &config, 7u, 21u, 60u);
    assert(state.mailbox.flags == 1u);
    send_special(memory, &state, &config, 8u, 0u, 70u);
    assert(state.mailbox.flags == 2u);
    send_special(memory, &state, &config, 9u, 5u, 75u);
    assert(state.mailbox.flags == 16u);
    send_special(memory, &state, &config, 90u, 7u, 76u);
    assert(state.mailbox.flags == 32u);
    send_special(memory, &state, &config, 91u, 0u, 77u);
    assert(state.mailbox.flags == 2u);
    for (uint8_t i = 0u; i < 4u; ++i) {
        send_special(memory, &state, &config, 10u + i, (uint8_t)(15u + i), 80u + i);
        assert(state.mailbox.flags == (uint8_t)(0x90u + i));
    }
    send_special(memory, &state, &config, 20u, 0u, 90u);
    assert(state.mailbox.flags == 2u);
    send_special(memory, &state, &config, 21u, 19u, 95u);
    assert(state.mailbox.flags == 0u);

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
    shared_memory_transport_feedback(&state, &frame, &config, &output);
    for (unsigned i = 0u; i < 8u; ++i)
        assert(byte_order_read_u32_le(memory + 0x1030u + 4u * i) == 0u);
    send_special(memory, &state, &config, 22u, 0u, 100002u);
    state.host.completed_calibrations = 0x0007u;
    stub_error_code = 0x060eu;
    shared_memory_transport_feedback(&state, &frame, &config, &output);
    assert(byte_order_read_u32_le(memory + 0x1040) == SHARED_MEMORY_PROTOCOL);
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

    memset(memory, 0, sizeof(memory));
    shared_memory_transport_init(&state, port);
    DriveConfig tune_cfg = {
        .pd_enabled = true,
        .pd_kp = 25.0f,
        .pd_kd = 1.25f,
        .position = {.kp = 40.0f},
        .velocity = {.kp = 6.5f, .ki = 12.0f},
    };
    shared_memory_transport_feedback(&state, &frame, &tune_cfg, &output);
    assert(byte_order_read_u16_le(memory + 0x1400) == float16_encode(25.0f));
    assert(byte_order_read_u16_le(memory + 0x1402) == float16_encode(1.25f));
    assert(byte_order_read_u32_le(memory + 0x1404) == 0u);
    float seeded_pos = 0.0f, seeded_vkp = 0.0f, seeded_vki = 0.0f;
    uint32_t raw_pos = byte_order_read_u32_le(memory + 0x1410);
    uint32_t raw_vkp = byte_order_read_u32_le(memory + 0x1414);
    uint32_t raw_vki = byte_order_read_u32_le(memory + 0x1418);
    memcpy(&seeded_pos, &raw_pos, 4u);
    memcpy(&seeded_vkp, &raw_vkp, 4u);
    memcpy(&seeded_vki, &raw_vki, 4u);
    assert(seeded_pos == 40.0f && seeded_vkp == 6.5f && seeded_vki == 12.0f);

    memset(memory + 0x1400, 0, 28u);
    shared_memory_transport_feedback(&state, &frame, &tune_cfg, &output);
    assert(byte_order_read_u16_le(memory + 0x1400) == float16_encode(25.0f));
    assert(byte_order_read_u32_le(memory + 0x1414) == raw_vkp);

    const float preop_vkp = 9.75f;
    uint32_t preop_bits = 0u;
    memcpy(&preop_bits, &preop_vkp, 4u);
    byte_order_write_u32_le(memory + 0x1414, preop_bits);
    shared_memory_transport_feedback(&state, &frame, &tune_cfg, &output);
    assert(byte_order_read_u32_le(memory + 0x1414) == preop_bits);
    assert(state.host.pdo_tuning_mask == 0u);

    state.host.owner = SHARED_MEMORY_PROTOCOL;
    state.host.timed_out = false;
    state.host.command_bad = false;
    state.host.last_command_us = 100u;
    shared_memory_transport_receive(&state, &tune_cfg, 150u);
    assert(state.host.pdo_tuning_mask == HOST_TUNING_VELOCITY_KP);
    assert(fabsf(state.host.pdo_tuning_values[2] - 9.75f) < 1e-6f);

    state.sequence = 42u;
    state.host.owner = 0u;
    state.host.pdo_tuning_mask = 0u;
    memset(memory + 0x1400, 0, 28u);
    shared_memory_transport_feedback(&state, &frame, &tune_cfg, &output);
    assert(byte_order_read_u16_le(memory + 0x1400) == float16_encode(25.0f));
    assert(byte_order_read_u32_le(memory + 0x1414) == raw_vkp);

    memset(memory, 0, sizeof(memory));
    shared_memory_transport_init(&state, port);
    DriveConfig fsaneo_cfg = {
        .pd_enabled = true,
        .pd_kp = 30.0f,
        .pd_kd = 1.5f,
        .supported_modes = CONTROL_MODE_BIT(CONTROL_MODE_PD) | CONTROL_MODE_BIT(CONTROL_MODE_CST),
    };
    shared_memory_transport_feedback(&state, &frame, &fsaneo_cfg, &output);
    for (unsigned i = 0u; i < 8u; ++i)
        assert(byte_order_read_u32_le(memory + 0x1030u + 4u * i) == 0u);
    DriveOutput fsaneo_fault = {0};
    fault_words_from_core(FAULT_CURRENT, NULL, fsaneo_fault.fault_words);
    shared_memory_transport_feedback(&state, &frame, &fsaneo_cfg, &fsaneo_fault);
    assert(byte_order_read_u32_le(memory + 0x1034u) == (1u << 1));
    assert(byte_order_read_u32_le(memory + 0x1048u) == 0u);
    assert(byte_order_read_u32_le(memory + 0x104cu) == 0u);

    const float pd_pos = 1.25f;
    uint32_t pd_pos_bits = 0u;
    memcpy(&pd_pos_bits, &pd_pos, 4u);
    byte_order_write_u32_le(memory + 0x1010u, pd_pos_bits);
    byte_order_write_u16_le(memory + 0x1014u, float16_encode(2.5f));
    byte_order_write_u16_le(memory + 0x1016u, float16_encode(-0.75f));
    byte_order_write_u32_le(memory + 0x3180u, (uint32_t)(uint8_t)-128);
    memory[0x1080u] = 2u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 1000u);
    assert(state.mailbox.controlword == 0u && state.mailbox.mode == -128);
    assert(fabsf(state.mailbox.values[0] - 1.25f) < 1e-6f);
    assert(fabsf(state.mailbox.values[1] - 2.5f) < 1e-2f);
    assert(fabsf(state.mailbox.values[2] + 0.75f) < 1e-2f);

    state.host.owner = SHARED_MEMORY_PROTOCOL;
    state.host.statusword = 0x40u;
    state.host.last_command_us = 1000u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 2000u);
    assert(state.mailbox.controlword == 0x06u);
    state.host.statusword = 0x21u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 3000u);
    assert(state.mailbox.controlword == 0x07u);
    state.host.statusword = 0x23u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 4000u);
    assert(state.mailbox.controlword == 0x0fu);

    memory[0x1080u] = 1u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 5000u);
    assert(state.mailbox.controlword == 0x06u && state.mailbox.flags == 0u);

    state.host.statusword = 0x21u;
    state.host.enable_requested = false;
    state.host.operation_started = false;
    memory[0x1080u] = 5u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 6000u);
    assert(state.mailbox.controlword == 0x06u && state.mailbox.flags == 16u);
    shared_memory_transport_receive(&state, &fsaneo_cfg, 7000u);
    assert(state.mailbox.controlword == 0x06u && state.mailbox.flags == 0u);

    memory[0x1080u] = 7u;
    shared_memory_transport_receive(&state, &fsaneo_cfg, 8000u);
    assert(state.mailbox.controlword == 0x06u && state.mailbox.flags == 32u);
    shared_memory_transport_receive(&state, &fsaneo_cfg, 9000u);
    assert(state.mailbox.controlword == 0x06u && state.mailbox.flags == 0u);
    return 0;
}
