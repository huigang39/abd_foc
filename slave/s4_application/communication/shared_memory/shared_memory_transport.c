#include "checksum.h"
#include "shared_memory_transport.h"
#include "float16.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

enum {
    SHM_PROTOCOL_FSANEO = 0u,
    SHM_PROTOCOL_SIGNED = 1u
};

enum {
    SHM_OFF_TX_POSITION = 0x1000u,
    SHM_OFF_TX_VELOCITY = 0x1004u,
    SHM_OFF_TX_CURRENT = 0x1006u,
    SHM_OFF_TX_LOAD_TORQUE = 0x1008u,
    SHM_OFF_TX_EM_TORQUE = 0x100au,
    SHM_OFF_RX_TARGETS = 0x1010u,
    SHM_OFF_TX_INV_TEMP = 0x102au,
    SHM_OFF_TX_MOT_TEMP = 0x102cu,
    SHM_OFF_TX_BUS_VOLTAGE = 0x102eu,
    SHM_OFF_TX_ERR_BASE = 0x1030u,
    SHM_OFF_TX_ECHO = 0x1034u,
    SHM_OFF_TX_VALID_PROGRESS = 0x1038u,
    SHM_OFF_TX_CAPABILITIES = 0x103cu,
    SHM_OFF_TX_PROTOCOL = 0x1040u,
    SHM_OFF_TX_SEQUENCE = 0x1044u,
    SHM_OFF_TX_SAMPLE_US = 0x1048u,
    SHM_OFF_TX_EXT = 0x104cu,
    SHM_OFF_TX_FAULTS_EXT = 0x1050u,
    SHM_OFF_RX_SPECIAL = 0x1080u,
    SHM_OFF_TUNING_PD = 0x1400u,
    SHM_OFF_TUNING_LOOP = 0x1404u,
    SHM_OFF_OD_BASE = 0x3000u,
    SHM_OFF_UID_BASE = 0x4c00u,
    SHM_OFF_UID_SUM = 0x4c0cu,
    SHM_OFF_VERSION = 0x4d00u,
    SHM_OFF_DESCRIPTION = 0x4d04u,
    SHM_FSANEO_ERR_WORDS = 8u
};

enum {
    SHM_OD_BASE_INDEX = 0x6000u,
    SHM_OD_ERROR_CODE = 0x603fu,
    SHM_OD_CONTROLWORD = 0x6040u,
    SHM_OD_STATUSWORD = 0x6041u,
    SHM_OD_MODES_OF_OP = 0x6060u,
    SHM_OD_MODES_OF_OP_DISPLAY = 0x6061u,
    SHM_OD_POSITION_ACTUAL = 0x6064u,
    SHM_OD_VELOCITY_ACTUAL = 0x606cu,
    SHM_OD_CHECKSUM = 0x607au,
    SHM_OD_SEQUENCE = 0x60ffu
};

enum {
    FSANEO_CMD_NONE = 0u,
    FSANEO_CMD_DISABLE = 1u,
    FSANEO_CMD_ENABLE = 2u,
    FSANEO_CMD_ABS_ZERO = 5u,
    FSANEO_CMD_CLEAR_FAULT = 6u,
    FSANEO_CMD_TOR_ZERO = 7u,
    FSANEO_EXT_CMD_FRICTION = 10u,
    FSANEO_EXT_CMD_TORQUE_RIPPLE = 11u,
    FSANEO_EXT_CMD_REVIEW_COMMIT = 12u,
    FSANEO_EXT_CMD_REVIEW_DISCARD = 13u,
    FSANEO_EXT_CMD_REVIEW_HOLD = 14u,
    FSANEO_EXT_CMD_FRICTION_THERMAL_ALL = 15u,
    FSANEO_EXT_CMD_FRICTION_THERMAL_HIGH = 18u,
    FSANEO_EXT_CMD_COMBINED_CAL = 20u,
    FSANEO_EXT_CMD_ELECTRICAL_ZERO = 21u,
    FSANEO_EXT_CMD_ALL_ENCODER_CAL = 22u,
    FSANEO_EXT_CMD_MOTOR_ENCODER_CAL = 23u,
    FSANEO_EXT_CMD_OUTPUT_ENCODER_CAL = 24u
};

enum {
    SHM_LEASE_US = 100000u,
    SHM_IDLE_ACTIVE_US = 100000u,
    SHM_IDLE_STANDBY_US = 500000u,
    SHM_CIA402_SHUTDOWN = 0x06u,
    SHM_CIA402_SWITCH_ON = 0x07u,
    SHM_CIA402_ENABLE_OP = 0x0fu,
    SHM_CIA402_FAULT_RESET = 0x80u,
    SHM_STATUS_SWITCH_ON_DISABLED = 0x40u,
    SHM_STATUS_READY_TO_SWITCH_ON = 0x21u,
    SHM_STATUS_SWITCHED_ON = 0x23u,
    SHM_STATUS_OPERATION_ENABLED = 0x27u,
    SHM_FLAG_OUTPUT_ZERO = 16u,
    SHM_FLAG_TORQUE_ZERO = 32u
};

#define SHM_MODE_PD ((int8_t)-128)
#define SHM_MODE_CST ((int8_t)10)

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
        const unsigned off = SHM_OFF_TUNING_PD + 2u * i;
        if (force_all || half_word(state, off) != pd_raw[i])
            put_half_raw(state, off, pd_raw[i]);
    }
    for (unsigned i = 0u; i < 6u; ++i) {
        const unsigned off = SHM_OFF_TUNING_LOOP + 4u * i;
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
        raw_pd[i] = half_word(state, SHM_OFF_TUNING_PD + 2u * i);
    for (unsigned i = 0u; i < 6u; ++i)
        raw_loop[i] = word(state, SHM_OFF_TUNING_LOOP + 4u * i);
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
            const uint16_t cur = half_word(state, SHM_OFF_TUNING_PD + 2u * i);
            mem_all_zero &= cur == 0u;
            mem_differs |= cur != state->tuning_pd_raw[i];
        }
        for (unsigned i = 0u; i < 6u; ++i) {
            const uint32_t cur = word(state, SHM_OFF_TUNING_LOOP + 4u * i);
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
    return SHM_OFF_OD_BASE + 4u * (index - SHM_OD_BASE_INDEX);
}

static float target(const uint8_t data[16], unsigned offset) {
    return float16_decode((uint16_t)data[offset] | ((uint16_t)data[offset + 1] << 8));
}

static bool calibration_command(uint8_t command) {
    return command == FSANEO_CMD_TOR_ZERO || command == FSANEO_EXT_CMD_FRICTION ||
           command == FSANEO_EXT_CMD_TORQUE_RIPPLE ||
           (command >= FSANEO_EXT_CMD_FRICTION_THERMAL_ALL &&
            command <= FSANEO_EXT_CMD_FRICTION_THERMAL_HIGH) ||
           (command >= FSANEO_EXT_CMD_COMBINED_CAL && command <= FSANEO_EXT_CMD_OUTPUT_ENCODER_CAL);
}

static bool fsaneo_command_valid(uint8_t command) {
    return command == FSANEO_CMD_DISABLE || command == FSANEO_CMD_ENABLE ||
           command == FSANEO_CMD_ABS_ZERO || command == FSANEO_CMD_CLEAR_FAULT ||
           command == FSANEO_CMD_TOR_ZERO;
}

static int8_t fsaneo_resolve_mode(const SharedMemoryTransport *state,
                                  const DriveConfig *config,
                                  int8_t raw_mode) {
    if (raw_mode != 0)
        return raw_mode;
    if (config->pd_enabled && (config->supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_PD)))
        return SHM_MODE_PD;
    if (state->host.mode != 0)
        return state->host.mode;
    return SHM_MODE_CST;
}

static void receive_fsaneo(SharedMemoryTransport *state, const DriveConfig *config) {
    const volatile uint8_t *mem = state->memory;
    const uint8_t special = mem[SHM_OFF_RX_SPECIAL];
    const int8_t raw_mode = (int8_t)word(state, od(SHM_OD_MODES_OF_OP));
    if (!state->fsaneo_active) {
        if (!fsaneo_command_valid(special) && raw_mode != SHM_MODE_PD)
            return;
        state->protocol_mode = SHM_PROTOCOL_FSANEO;
        state->fsaneo_active = true;
        state->fsaneo_special_acked = FSANEO_CMD_NONE;
    }
    uint8_t values[16];
    for (unsigned i = 0u; i < 16u; ++i)
        values[i] = mem[SHM_OFF_RX_TARGETS + i];
    uint16_t controlword = SHM_CIA402_SHUTDOWN;
    uint8_t flags = 0u;
    const bool gate_busy = state->host.enable_requested ||
                           state->host.statusword == SHM_STATUS_OPERATION_ENABLED ||
                           state->host.operation_started;
    if (!state->host.owner) {
        controlword = 0u;
        flags = 0u;
    } else if (special == FSANEO_CMD_ENABLE) {
        state->fsaneo_special_acked = FSANEO_CMD_ENABLE;
        if (state->host.statusword == SHM_STATUS_SWITCHED_ON ||
            state->host.statusword == SHM_STATUS_OPERATION_ENABLED)
            controlword = SHM_CIA402_ENABLE_OP;
        else if (state->host.statusword == SHM_STATUS_READY_TO_SWITCH_ON)
            controlword = SHM_CIA402_SWITCH_ON;
        else
            controlword = SHM_CIA402_SHUTDOWN;
    } else if (special == FSANEO_CMD_DISABLE || special == FSANEO_CMD_NONE) {
        state->fsaneo_special_acked = special;
        controlword = SHM_CIA402_SHUTDOWN;
    } else if (special == FSANEO_CMD_CLEAR_FAULT) {
        if (state->fsaneo_special_acked != FSANEO_CMD_CLEAR_FAULT) {
            controlword = SHM_CIA402_FAULT_RESET;
            state->fsaneo_special_acked = FSANEO_CMD_CLEAR_FAULT;
        }
    } else if (special == FSANEO_CMD_ABS_ZERO) {
        if (!gate_busy && state->fsaneo_special_acked != FSANEO_CMD_ABS_ZERO) {
            flags = SHM_FLAG_OUTPUT_ZERO;
            state->fsaneo_special_acked = FSANEO_CMD_ABS_ZERO;
        }
    } else if (special == FSANEO_CMD_TOR_ZERO) {
        if (!gate_busy && state->fsaneo_special_acked != FSANEO_CMD_TOR_ZERO) {
            flags = SHM_FLAG_TORQUE_ZERO;
            state->fsaneo_special_acked = FSANEO_CMD_TOR_ZERO;
        }
    }
    const uint32_t next_seq = state->fsaneo_sequence + 1u;
    state->fsaneo_sequence = next_seq ? next_seq : 1u;
    HostMailbox staged = {0};
    staged.session = SHARED_MEMORY_PROTOCOL;
    staged.request = 1u;
    staged.lease_us = SHM_LEASE_US;
    staged.sequence = state->fsaneo_sequence;
    staged.controlword = controlword;
    staged.mode = fsaneo_resolve_mode(state, config, raw_mode);
    staged.flags = flags;
    memcpy(&staged.values[0], values, 4u);
    staged.values[1] = target(values, 4u);
    staged.values[2] = target(values, 6u);
    host_mailbox_publish_command(&state->mailbox, &staged);
}

void shared_memory_transport_init(SharedMemoryTransport *state, SharedMemoryPort port) {
    *state = (SharedMemoryTransport){.memory = port.memory};
    host_init(&state->host, &state->mailbox);
    volatile uint8_t *mem = state->memory;
    put(state, od(SHM_OD_CONTROLWORD), 0u);
    put(state, od(SHM_OD_STATUSWORD), SHM_STATUS_SWITCH_ON_DISABLED);
    put(state, od(SHM_OD_MODES_OF_OP), 0u);
    put(state, od(SHM_OD_CHECKSUM), 0u);
    put(state, od(SHM_OD_SEQUENCE), 0u);
    mem[SHM_OFF_RX_SPECIAL] = 0u;
    for (unsigned i = 0u; i < SHM_FSANEO_ERR_WORDS; ++i)
        put(state, SHM_OFF_TX_ERR_BASE + 4u * i, 0u);
    for (unsigned i = 0u; i < 3u; ++i)
        put(state, SHM_OFF_UID_BASE + 4u * i, port.uid[i]);
    const uint32_t uid_sum = port.uid[0] + port.uid[1] + port.uid[2];
    put(state, SHM_OFF_UID_SUM, uid_sum);
    put(state, SHM_OFF_VERSION, port.version);
    for (unsigned i = 0u; i < sizeof(port.description); ++i) {
        mem[SHM_OFF_DESCRIPTION + i] = (uint8_t)port.description[i];
        if (!port.description[i])
            break;
    }
}

void shared_memory_transport_receive(SharedMemoryTransport *state,
                                     const DriveConfig *config,
                                     uint32_t now_us) {
    const uint32_t idle_limit_us = state->host.enable_requested || state->host.calibration_requested
                                       ? SHM_IDLE_ACTIVE_US
                                       : SHM_IDLE_STANDBY_US;
    if (state->host.owner && !config->command_timeout_us &&
        now_us - state->host.last_command_us > idle_limit_us) {
        state->host.owner = 0u;
        state->host.timed_out = true;
        state->host.enable_requested = false;
        state->host.calibration_requested = false;
        state->protocol_mode = SHM_PROTOCOL_FSANEO;
        state->fsaneo_active = false;
        state->fsaneo_special_acked = FSANEO_CMD_NONE;
    }
    poll_tuning(state, config);
    const uint32_t sequence = word(state, od(SHM_OD_SEQUENCE));
    const uint32_t expected = word(state, od(SHM_OD_CHECKSUM));
    if (sequence == 0u && expected == 0u) {
        if (!state->host.owner)
            state->protocol_mode = SHM_PROTOCOL_FSANEO;
        receive_fsaneo(state, config);
        return;
    }
    if (sequence == state->sequence && expected == state->checksum) {
        if (!state->host.owner) {
            const uint8_t special = state->memory[SHM_OFF_RX_SPECIAL];
            const int8_t raw_mode = (int8_t)word(state, od(SHM_OD_MODES_OF_OP));
            if (fsaneo_command_valid(special) || raw_mode == SHM_MODE_PD)
                receive_fsaneo(state, config);
        }
        return;
    }
    if (!sequence)
        return;
    const uint16_t controlword = (uint16_t)word(state, od(SHM_OD_CONTROLWORD));
    const int8_t mode = (int8_t)word(state, od(SHM_OD_MODES_OF_OP));
    uint8_t payload[24];
    memcpy(payload, &sequence, 4u);
    memcpy(payload + 4u, &controlword, 2u);
    payload[6] = (uint8_t)mode;
    const volatile uint8_t *mem = state->memory;
    for (unsigned i = 0u; i < 16u; ++i)
        payload[7u + i] = mem[SHM_OFF_RX_TARGETS + i];
    const uint8_t special = mem[SHM_OFF_RX_SPECIAL];
    payload[23] = special;
    atomic_thread_fence(memory_order_seq_cst);
    if (expected != checksum_crc32(payload, sizeof(payload)) ||
        sequence != word(state, od(SHM_OD_SEQUENCE)) ||
        expected != word(state, od(SHM_OD_CHECKSUM)) || special != mem[SHM_OFF_RX_SPECIAL])
        return;
    state->protocol_mode = SHM_PROTOCOL_SIGNED;
    state->fsaneo_active = false;
    state->fsaneo_special_acked = FSANEO_CMD_NONE;
    state->sequence = sequence;
    state->checksum = expected;
    HostMailbox staged = {0};
    staged.session = SHARED_MEMORY_PROTOCOL;
    staged.request = 1u;
    staged.lease_us = SHM_LEASE_US;
    staged.sequence = sequence;
    staged.controlword = controlword;
    staged.mode = mode;
    staged.flags = special == FSANEO_CMD_ABS_ZERO                       ? SHM_FLAG_OUTPUT_ZERO
                   : special == FSANEO_CMD_TOR_ZERO                     ? SHM_FLAG_TORQUE_ZERO
                   : special == FSANEO_EXT_CMD_FRICTION                 ? 128u
                   : special == FSANEO_EXT_CMD_TORQUE_RIPPLE            ? 129u
                   : special == FSANEO_EXT_CMD_REVIEW_COMMIT            ? 130u
                   : special == FSANEO_EXT_CMD_REVIEW_DISCARD           ? 131u
                   : special == FSANEO_EXT_CMD_REVIEW_HOLD              ? 132u
                   : special == FSANEO_EXT_CMD_FRICTION_THERMAL_ALL     ? 0x90u
                   : special == FSANEO_EXT_CMD_FRICTION_THERMAL_ALL + 1 ? 0x91u
                   : special == FSANEO_EXT_CMD_FRICTION_THERMAL_ALL + 2 ? 0x92u
                   : special == FSANEO_EXT_CMD_FRICTION_THERMAL_HIGH    ? 0x93u
                   : special == FSANEO_EXT_CMD_ELECTRICAL_ZERO          ? 1u
                   : special == FSANEO_EXT_CMD_ALL_ENCODER_CAL          ? 8u
                   : special == FSANEO_EXT_CMD_MOTOR_ENCODER_CAL        ? 136u
                   : special == FSANEO_EXT_CMD_OUTPUT_ENCODER_CAL       ? 24u
                                                                        : 0u;
    if (special == FSANEO_CMD_CLEAR_FAULT)
        staged.controlword |= SHM_CIA402_FAULT_RESET;
    if (special == FSANEO_CMD_NONE && calibration_command(state->special))
        staged.flags = 2u;
    if (special != FSANEO_EXT_CMD_COMBINED_CAL || (controlword & 0x88u))
        state->combined_stage = 0u;
    else if (state->special != FSANEO_EXT_CMD_COMBINED_CAL) {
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
    const uint8_t *values = payload + 7u;
    memcpy(&staged.values[0], values, 4u);
    staged.values[1] = target(values, mode == 1 || mode == 8 ? 12u : 4u);
    const bool feedforward =
        mode == 1 || mode == 3 || mode == 8 || mode == 9 || mode == SHM_MODE_PD;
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
        state->combined_stage = 0u;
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
            state->combined_stage = 0u;
        } else if (state->combined_started && !output->calibrating) {
            state->combined_stage =
                state->combined_stage == 1u && (feedback->calibration_progress & 0xffffu) == 1000u
                    ? 2u
                    : 0u;
            state->combined_started = false;
        }
    }
    put_float(state, SHM_OFF_TX_POSITION, feedback->position);
    put_half(state, SHM_OFF_TX_VELOCITY, feedback->velocity);
    put_half(state, SHM_OFF_TX_CURRENT, feedback->iq);
    put_half(state, SHM_OFF_TX_LOAD_TORQUE, feedback->load_torque);
    put_half(state, SHM_OFF_TX_EM_TORQUE, feedback->electromagnetic_torque);
    put_half(state, SHM_OFF_TX_INV_TEMP, feedback->inverter_temperature);
    put_half(state, SHM_OFF_TX_MOT_TEMP, feedback->motor_temperature);
    put_half(state, SHM_OFF_TX_BUS_VOLTAGE, feedback->bus_voltage);
    ControlMode mode = CONTROL_MODE_CST;
    (void)control_mode_decode(state->host.mode, &mode);
    const bool bypass_offset = state->combined_stage != 0u || output->calibrating ||
                               output->sensorless || control_mode_is_open_loop(mode) ||
                               mode == CONTROL_MODE_HM;
    uint32_t reported_faults[FAULT_WORD_COUNT];
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        reported_faults[i] = bypass_offset ? non_electrical[i] : wire_faults[i];
    const bool any_fault = fault_words_any(reported_faults);
    put(state, od(SHM_OD_ERROR_CODE), feedback->error_code);
    put(state,
        od(SHM_OD_STATUSWORD),
        state->combined_stage && !any_fault ? SHM_STATUS_SWITCH_ON_DISABLED : feedback->statusword);
    put(state, od(SHM_OD_MODES_OF_OP_DISPLAY), (uint8_t)feedback->mode);
    const float pos_scaled = isfinite(feedback->position) ? feedback->position * 1000000.0f : 0.0f;
    const float vel_scaled = isfinite(feedback->velocity) ? feedback->velocity * 1000.0f : 0.0f;
    put(state,
        od(SHM_OD_POSITION_ACTUAL),
        (uint32_t)(int32_t)fmaxf(-2147483520.0f, fminf(2147483520.0f, pos_scaled)));
    put(state,
        od(SHM_OD_VELOCITY_ACTUAL),
        (uint32_t)(int32_t)fmaxf(-2147483520.0f, fminf(2147483520.0f, vel_scaled)));
    if (state->protocol_mode == SHM_PROTOCOL_SIGNED) {
        put(state, SHM_OFF_TX_ERR_BASE, reported_faults[0]);
        for (unsigned i = 1u; i < FAULT_WORD_COUNT; ++i)
            put(state, SHM_OFF_TX_FAULTS_EXT + 4u * (i - 1u), reported_faults[i]);
        put(state,
            SHM_OFF_TX_ECHO,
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
        put(state,
            SHM_OFF_TX_VALID_PROGRESS,
            feedback->valid | (state->combined_stage ? 16u : 0u) | (progress << 8));
        put(state, SHM_OFF_TX_CAPABILITIES, state->mailbox.command_echo.reserved_word);
        put(state, SHM_OFF_TX_PROTOCOL, SHARED_MEMORY_PROTOCOL);
        put(state, SHM_OFF_TX_SAMPLE_US, feedback->sample_us);
        const uint32_t stage = (feedback->calibration_progress >> 16) & 0xffu;
        const uint32_t has_error = feedback->error_code != 0u ? 1u : 0u;
        const uint32_t payload16 = has_error ? (uint32_t)feedback->error_code
                                             : (state->host.completed_calibrations & 0xffffu);
        const uint32_t features =
            (uint32_t)(state->mailbox.command_echo.features & (0x3fu & ~HOST_FEATURE_INPUT_POWER));
        put(state,
            SHM_OFF_TX_EXT,
            0x80000000u | (features << 25) | (has_error << 24) | (payload16 << 8) | stage);
        atomic_thread_fence(memory_order_seq_cst);
        put(state, SHM_OFF_TX_SEQUENCE, feedback->sequence);
    } else {
        for (unsigned i = 0u; i < SHM_FSANEO_ERR_WORDS; ++i) {
            const uint32_t err_word = i < FAULT_WORD_COUNT ? reported_faults[i] : 0u;
            put(state, SHM_OFF_TX_ERR_BASE + 4u * i, err_word);
        }
    }
}
