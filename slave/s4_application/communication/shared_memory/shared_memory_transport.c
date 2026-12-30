#include "checksum.h"
#include "shared_memory_transport.h"
#include "float16.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

static uint32_t word(const SharedMemoryTransport *state, unsigned offset) {
    return *(volatile uint32_t *)(state->memory + offset);
}

static void put(SharedMemoryTransport *state, unsigned offset, uint32_t value) {
    *(volatile uint32_t *)(state->memory + offset) = value;
}

static void put_half(SharedMemoryTransport *state, unsigned offset, float value) {
    *(volatile uint16_t *)(state->memory + offset) = float16_encode(value);
}

static uint16_t half_word(const SharedMemoryTransport *state, unsigned offset) {
    return *(const volatile uint16_t *)(state->memory + offset);
}

static void put_half_raw(SharedMemoryTransport *state, unsigned offset, uint16_t value) {
    *(volatile uint16_t *)(state->memory + offset) = value;
}

static void
encode_config_tuning(const DriveConfig *config, uint16_t pd_out[2], uint32_t loop_out[6]) {
    pd_out[0] = float16_encode(config->pd_kp);
    pd_out[1] = float16_encode(config->pd_kd);
    for (unsigned i = 0u; i < 6u; ++i)
        loop_out[i] = 0u;
    float vel_kp = 0.0f, vel_ki = 0.0f;
#ifdef VELOCITY_CONTROLLER_H
    vel_kp = config->velocity.kp;
    vel_ki = config->velocity.ki;
#endif
    const unsigned base = config->torque_calibration.count ? 0u : 3u;
    memcpy(&loop_out[base + 0u], &config->position.kp, sizeof(uint32_t));
    memcpy(&loop_out[base + 1u], &vel_kp, sizeof(uint32_t));
    memcpy(&loop_out[base + 2u], &vel_ki, sizeof(uint32_t));
}

static void write_tuning_memory(SharedMemoryTransport *state,
                                const uint16_t pd_raw[2],
                                const uint32_t loop_raw[6],
                                bool force_all) {
    for (unsigned i = 0u; i < 2u; ++i) {
        const unsigned off = 0x1400u + 2u * i;
        if (force_all || half_word(state, off) != pd_raw[i])
            put_half_raw(state, off, pd_raw[i]);
    }
    for (unsigned i = 0u; i < 6u; ++i) {
        const unsigned off = 0x1404u + 4u * i;
        if (force_all || word(state, off) != loop_raw[i])
            put(state, off, loop_raw[i]);
    }
}

static void seed_tuning(SharedMemoryTransport *state, const DriveConfig *config) {
    uint16_t cfg_pd[2];
    uint32_t cfg_loop[6];
    encode_config_tuning(config, cfg_pd, cfg_loop);
    write_tuning_memory(state, cfg_pd, cfg_loop, true);
    memcpy(state->tuning_pd_raw, cfg_pd, sizeof(cfg_pd));
    memcpy(state->config_pd_raw, cfg_pd, sizeof(cfg_pd));
    memcpy(state->tuning_loop_raw, cfg_loop, sizeof(cfg_loop));
    memcpy(state->config_loop_raw, cfg_loop, sizeof(cfg_loop));
    state->tuning_seeded = true;
    state->tuning_preop_dirty = false;
    state->tuning_writeback_pending = false;
}

static void poll_tuning(SharedMemoryTransport *state, const DriveConfig *config) {
    if (!state->tuning_seeded)
        seed_tuning(state, config);
    if (!state->host.owner || state->host.timed_out || state->host.command_bad)
        return;
    state->tuning_preop_dirty = false;
    uint16_t raw_pd[2];
    uint32_t raw_loop[6];
    for (unsigned i = 0u; i < 2u; ++i)
        raw_pd[i] = half_word(state, 0x1400u + 2u * i);
    for (unsigned i = 0u; i < 6u; ++i)
        raw_loop[i] = word(state, 0x1404u + 4u * i);
    uint32_t mask = 0u;
    float values[HOST_TUNING_SLOT_COUNT] = {0};
    bool any_changed = false;
    for (unsigned i = 0u; i < 2u; ++i) {
        if (raw_pd[i] != state->tuning_pd_raw[i]) {
            state->tuning_pd_raw[i] = raw_pd[i];
            any_changed = true;
            const float val = float16_decode(raw_pd[i]);
            if (isfinite(val)) {
                mask |= host_tuning_slot_bit(i);
                values[i] = val;
            }
        }
    }
    const unsigned active_base = config->torque_calibration.count ? 0u : 3u;
    for (unsigned i = 0u; i < 6u; ++i) {
        if (raw_loop[i] != state->tuning_loop_raw[i]) {
            state->tuning_loop_raw[i] = raw_loop[i];
            any_changed = true;
            if (i >= active_base && i < active_base + 3u) {
                float val = 0.0f;
                memcpy(&val, &raw_loop[i], sizeof(val));
                if (isfinite(val)) {
                    const unsigned rel = i - active_base;
                    const unsigned slot = rel == 0u ? 4u : (rel == 1u ? 2u : 3u);
                    mask |= host_tuning_slot_bit(slot);
                    values[slot] = val;
                }
            }
        }
    }
    if (mask != 0u)
        (void)host_stage_pdo_tuning(&state->host, mask, values);
    if (any_changed) {
        state->tuning_writeback_pending = true;
        state->tuning_preop_dirty = false;
    }
}

static void sync_tuning_feedback(SharedMemoryTransport *state, const DriveConfig *config) {
    if (!state->tuning_seeded) {
        seed_tuning(state, config);
        return;
    }
    uint16_t cfg_pd[2];
    uint32_t cfg_loop[6];
    encode_config_tuning(config, cfg_pd, cfg_loop);
    const bool config_changed = memcmp(cfg_pd, state->config_pd_raw, sizeof(cfg_pd)) != 0 ||
                                memcmp(cfg_loop, state->config_loop_raw, sizeof(cfg_loop)) != 0;
    if (config_changed || (state->tuning_writeback_pending && !state->host.pdo_tuning_mask)) {
        write_tuning_memory(state, cfg_pd, cfg_loop, false);
        memcpy(state->config_pd_raw, cfg_pd, sizeof(cfg_pd));
        memcpy(state->tuning_pd_raw, cfg_pd, sizeof(cfg_pd));
        memcpy(state->config_loop_raw, cfg_loop, sizeof(cfg_loop));
        memcpy(state->tuning_loop_raw, cfg_loop, sizeof(cfg_loop));
        state->tuning_writeback_pending = false;
        return;
    }
    if (!state->host.owner) {
        bool mem_all_zero = true;
        bool mem_differs = false;
        for (unsigned i = 0u; i < 2u; ++i) {
            const uint16_t cur = half_word(state, 0x1400u + 2u * i);
            mem_all_zero &= cur == 0u;
            mem_differs |= cur != state->tuning_pd_raw[i];
        }
        for (unsigned i = 0u; i < 6u; ++i) {
            const uint32_t cur = word(state, 0x1404u + 4u * i);
            mem_all_zero &= cur == 0u;
            mem_differs |= cur != state->tuning_loop_raw[i];
        }
        bool cfg_any_nonzero = (cfg_pd[0] | cfg_pd[1]) != 0u;
        for (unsigned i = 0u; i < 6u; ++i)
            cfg_any_nonzero |= cfg_loop[i] != 0u;
        if (mem_all_zero && cfg_any_nonzero && !state->tuning_preop_dirty)
            write_tuning_memory(state, cfg_pd, cfg_loop, true);
        else if (mem_differs && !mem_all_zero)
            state->tuning_preop_dirty = true;
    }
}

static void put_float(SharedMemoryTransport *state, unsigned offset, float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof(bits));
    put(state, offset, bits);
}

static unsigned od(unsigned index) {
    return 0x3000u + 4u * (index - 0x6000u);
}

static float target(const uint8_t data[16], unsigned offset) {
    return float16_decode((uint16_t)data[offset] | ((uint16_t)data[offset + 1] << 8));
}

static bool calibration_command(uint8_t command) {
    return command == 1u || (command >= 5u && command <= 11u) || (command >= 15u && command <= 18u);
}

void shared_memory_transport_init(SharedMemoryTransport *state, SharedMemoryPort port) {
    *state = (SharedMemoryTransport){.memory = port.memory};
    host_init(&state->host, &state->mailbox);
    volatile uint8_t *mem = state->memory;
    put(state, od(0x6040), 0);
    put(state, od(0x6041), 0x40);
    put(state, od(0x607a), 0);
    put(state, od(0x60ff), 0);
    mem[0x1080] = 0;
    put(state, 0x1040, SHARED_MEMORY_PROTOCOL);
    for (unsigned i = 0; i < 3; ++i)
        put(state, 0x4c00u + 4u * i, port.uid[i]);
    const uint32_t uid_sum = port.uid[0] + port.uid[1] + port.uid[2];
    put(state, 0x4c0cu, uid_sum);
    put(state, 0x4d00u, port.version);
    for (unsigned i = 0; i < sizeof(port.description); ++i) {
        mem[0x4d04u + i] = (uint8_t)port.description[i];
        if (!port.description[i])
            break;
    }
}

void shared_memory_transport_receive(SharedMemoryTransport *state,
                                     const DriveConfig *config,
                                     uint32_t now_us) {
    const uint32_t idle_limit_us =
        state->host.enable_requested || state->host.calibration_requested ? 100000u : 500000u;
    if (state->host.owner && !config->command_timeout_us &&
        now_us - state->host.last_command_us > idle_limit_us) {
        state->host.owner = 0;
        state->host.timed_out = true;
        state->host.enable_requested = false;
        state->host.calibration_requested = false;
    }
    poll_tuning(state, config);
    const uint32_t sequence = word(state, od(0x60ff));
    const uint32_t expected = word(state, od(0x607a));
    if (!sequence || (sequence == state->sequence && expected == state->checksum))
        return;
    const uint16_t controlword = (uint16_t)word(state, od(0x6040));
    const int8_t mode = (int8_t)word(state, od(0x6060));
    uint8_t payload[24];
    memcpy(payload, &sequence, 4);
    memcpy(payload + 4, &controlword, 2);
    payload[6] = (uint8_t)mode;
    const volatile uint8_t *mem = state->memory;
    for (unsigned i = 0; i < 16; ++i)
        payload[7 + i] = mem[0x1010 + i];
    const uint8_t special = mem[0x1080];
    payload[23] = special;
    atomic_thread_fence(memory_order_seq_cst);
    if (expected != checksum_crc32(payload, sizeof(payload)) ||
        sequence != word(state, od(0x60ff)) || expected != word(state, od(0x607a)) ||
        special != mem[0x1080])
        return;
    state->sequence = sequence;
    state->checksum = expected;
    HostMailbox staged = {0};
    staged.session = SHARED_MEMORY_PROTOCOL;
    staged.request = 1;
    staged.lease_us = 100000u;
    staged.sequence = sequence;
    staged.controlword = controlword;
    staged.mode = mode;
    staged.flags = special == 2u    ? 16u
                   : special == 5u  ? 32u
                   : special == 6u  ? 136u
                   : special == 7u  ? 24u
                   : special == 8u  ? 8u
                   : special == 9u  ? 1u
                   : special == 10u ? 128u
                   : special == 11u ? 129u
                   : special == 12u ? 130u
                   : special == 13u ? 131u
                   : special == 14u ? 132u
                   : special == 15u ? 0x90u
                   : special == 16u ? 0x91u
                   : special == 17u ? 0x92u
                   : special == 18u ? 0x93u
                                    : 0u;
    if (special == 0u && calibration_command(state->special))
        staged.flags = 2u;
    if (special != 1u || (controlword & 0x88u))
        state->combined_stage = 0;
    else if (state->special != 1u) {
        state->combined_stage = config->encoder_calibration_enabled ? 1u : 4u;
        state->combined_started = false;
    }
    if (state->combined_stage == 1u)
        staged.flags = 8u;
    else if (state->combined_stage == 2u)
        state->combined_stage = 3u;
    else if (state->combined_stage == 3u || state->combined_stage == 4u) {
        staged.flags = 1u;
        state->combined_stage = 4u;
    }
    state->special = special;
    const uint8_t *values = payload + 7;
    memcpy(&staged.values[0], values, 4);
    staged.values[1] = target(values, mode == 1 || mode == 8 || mode == -128 ? 12u : 4u);
    const bool feedforward = mode == 1 || mode == 3 || mode == 8 || mode == 9 || mode == -128;
    staged.values[2] = target(values,
                              config->torque_calibration.count ? (feedforward ? 6u : 10u)
                                                               : (feedforward ? 14u : 8u));
    host_mailbox_publish_command(&state->mailbox, &staged);
}

void shared_memory_transport_feedback(SharedMemoryTransport *state,
                                      const DriveFrame *frame,
                                      const DriveConfig *config,
                                      const DriveOutput *output) {
    host_feedback(&state->host, &state->mailbox, frame, config, output);
    sync_tuning_feedback(state, config);
    const HostFeedback *feedback = &state->mailbox.feedback;
    if (!state->host.owner || state->host.timed_out || state->host.command_bad)
        state->combined_stage = 0;
    uint32_t wire_faults[FAULT_WORD_COUNT];
    fault_words_encode(output->fault_words, config->fault_word_bits, wire_faults);
    const unsigned electrical_slot =
        fault_slot_encode(FAULT_CANONICAL_ELECTRICAL_OFFSET, config->fault_word_bits);
    uint32_t non_electrical[FAULT_WORD_COUNT];
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        non_electrical[i] = wire_faults[i];
    fault_words_clear_slot(non_electrical, electrical_slot);
    if (state->combined_stage == 1u || state->combined_stage == 4u) {
        state->combined_started |= output->calibrating;
        if (fault_words_any(non_electrical) ||
            (feedback->error_code && !fault_words_has_slot(wire_faults, electrical_slot))) {
            state->combined_stage = 0;
        } else if (state->combined_started && !output->calibrating) {
            state->combined_stage =
                state->combined_stage == 1u && (feedback->calibration_progress & 0xffffu) == 1000u
                    ? 2u
                    : 0u;
            state->combined_started = false;
        }
    }
    put_float(state, 0x1000, feedback->position);
    put_half(state, 0x1004, feedback->velocity);
    put_half(state, 0x1006, feedback->iq);
    put_half(state, 0x1008, feedback->load_torque);
    put_half(state, 0x100a, feedback->electromagnetic_torque);
    put_half(state, 0x102a, feedback->inverter_temperature);
    put_half(state, 0x102c, feedback->motor_temperature);
    put_half(state, 0x102e, feedback->bus_voltage);
    ControlMode mode = CONTROL_MODE_CST;
    (void)control_mode_decode(state->host.mode, &mode);
    const bool bypass_offset = state->combined_stage != 0u || output->calibrating ||
                               output->sensorless || control_mode_is_open_loop(mode) ||
                               mode == CONTROL_MODE_HM;
    uint32_t reported_faults[FAULT_WORD_COUNT];
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        reported_faults[i] = bypass_offset ? non_electrical[i] : wire_faults[i];
    const bool any_fault = fault_words_any(reported_faults);
    put(state, 0x1030, reported_faults[0]);
    for (unsigned i = 1u; i < FAULT_WORD_COUNT; ++i)
        put(state, 0x1050u + 4u * (i - 1u), reported_faults[i]);
    put(state,
        0x1034,
        state->mailbox.command_echo.controlword |
            ((uint32_t)(uint8_t)state->mailbox.command_echo.mode << 16) |
            ((state->mailbox.command_echo.flags & 0xffu) << 24));
    uint32_t progress = feedback->calibration_progress & 0xffffu;
    if (state->combined_stage == 1u)
        progress /= 2u;
    else if (state->combined_stage == 2u || state->combined_stage == 3u)
        progress = 500u;
    else if (state->combined_stage == 4u)
        progress = 500u + progress / 2u;
    put(state, 0x1038, feedback->valid | (state->combined_stage ? 16u : 0u) | (progress << 8));
    put(state, od(0x603f), feedback->error_code);
    put(state, 0x103c, state->mailbox.command_echo.reserved_word);
    put(state, 0x1040, SHARED_MEMORY_PROTOCOL);
    put(state, 0x1048, feedback->sample_us);
    const uint32_t stage = (feedback->calibration_progress >> 16) & 0xffu;
    const uint32_t has_error = feedback->error_code != 0u ? 1u : 0u;
    const uint32_t payload16 =
        has_error ? (uint32_t)feedback->error_code : (state->host.completed_calibrations & 0xffffu);
    const uint32_t features =
        (uint32_t)(state->mailbox.command_echo.features & (0x3fu & ~HOST_FEATURE_INPUT_POWER));
    put(state,
        0x104c,
        0x80000000u | (features << 25) | (has_error << 24) | (payload16 << 8) | stage);
    put(state, od(0x6041), state->combined_stage && !any_fault ? 0x40u : feedback->statusword);
    put(state, od(0x6061), (uint8_t)feedback->mode);
    const float pos_scaled = isfinite(feedback->position) ? feedback->position * 1000000.0f : 0.0f;
    const float vel_scaled = isfinite(feedback->velocity) ? feedback->velocity * 1000.0f : 0.0f;
    put(state,
        od(0x6064),
        (uint32_t)(int32_t)fmaxf(-2147483520.0f, fminf(2147483520.0f, pos_scaled)));
    put(state,
        od(0x606c),
        (uint32_t)(int32_t)fmaxf(-2147483520.0f, fminf(2147483520.0f, vel_scaled)));
    atomic_thread_fence(memory_order_seq_cst);
    put(state, 0x1044, feedback->sequence);
}
