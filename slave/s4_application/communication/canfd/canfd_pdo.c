#include "canfd_internal.h"
#include "byte_order.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

static void put_f32_le(uint8_t *dst, float v) {
    uint32_t bits = 0u;
    if (isfinite(v))
        memcpy(&bits, &v, sizeof(bits));
    byte_order_write_u32_le(dst, bits);
}

static float get_f32_le(const uint8_t *src) {
    float value;
    return byte_order_read_f32_le(src, &value) ? value : 0.0f;
}

static void publish(CanFdTransport *state, HostMailbox *command) {
    volatile HostMailbox *mailbox = &state->mailbox;
    command->session = CANFD_SESSION_MAGIC;
    command->lease_us = 500000u;
    host_mailbox_publish_command(mailbox, command);
}

void canfd_pdo_receive(CanFdTransport *state, const CanFdRawFrame *rx, uint32_t now_us) {
    if (rx->length < 24u || rx->length > sizeof(rx->data))
        return;
    state->last_master_rx_us = now_us;
    state->streaming_active = true;
    const uint32_t sequence = byte_order_read_u32_le(rx->data);
    const uint16_t controlword = byte_order_read_u16_le(rx->data + 4);
    const uint8_t flags = rx->data[7];
    HostMailbox command = {0};
    if (sequence || controlword || flags != 0xffu) {
        command.request = 1u;
        command.sequence = sequence;
        command.controlword = controlword;
        command.mode = (int8_t)rx->data[6];
        command.flags = flags;
        const unsigned count = (rx->length - 8u) / 4u;
        const unsigned limit = (flags == 0u && count > 10u) ? 10u : count;
        for (unsigned i = 0; i < limit; ++i)
            command.values[i] = get_f32_le(rx->data + 8u + i * 4u);
        if (flags == 0u && (controlword & HOST_CONTROLWORD_TUNING_WRITE) == 0u) {
            const float prev_magic = state->mailbox.values[11];
            const bool prev_pcm = isfinite(prev_magic) && prev_magic >= SOUND_PCM_PDO_MAGIC_BASE &&
                                  prev_magic <= SOUND_PCM_PDO_MAGIC_BASE + 7.0f;
            if (!prev_pcm) {
                memcpy((void *)&command.values[10],
                       (const void *)&state->mailbox.values[10],
                       5u * sizeof(float));
            }
        }
    }
    publish(state, &command);
}

void canfd_sound_receive(CanFdTransport *state, const CanFdRawFrame *rx, uint32_t now_us) {
    if (rx->length < 20u || !state->mailbox.request)
        return;
    state->last_master_rx_us = now_us;
    HostMailbox command = {.request = 1u,
                           .controlword =
                               state->mailbox.controlword ? state->mailbox.controlword : 6u,
                           .mode = state->mailbox.mode ? state->mailbox.mode : 10,
                           .sequence = state->mailbox.sequence + 1u};
    for (unsigned i = 0; i < 6u; ++i)
        command.values[i] = state->mailbox.values[i];
    if (rx->length >= 36u) {
        float magic = 0.0f;
        if (byte_order_read_f32_le(rx->data + 20u, &magic) && magic >= SOUND_PCM_PDO_MAGIC_BASE &&
            magic <= SOUND_PCM_PDO_MAGIC_BASE + 7.0f) {
            memcpy(&command.values[6], rx->data, 36u);
            publish(state, &command);
            return;
        }
    }
    for (unsigned i = 0; i < 5u; ++i)
        command.values[10u + i] = get_f32_le(rx->data + i * 4u);
    publish(state, &command);
}

void canfd_tuning_receive(CanFdTransport *state, const CanFdRawFrame *rx, uint32_t now_us) {
    if (!state || !rx || rx->length < 36u)
        return;
    const uint32_t mask = byte_order_read_u32_le(rx->data);
    if (!mask || (mask & ~HOST_TUNING_MASK_ALL) != 0u)
        return;
    if ((mask & HOST_TUNING_TORQUE_LIMIT) != 0u && rx->length < 40u)
        return;
    float values[HOST_TUNING_SLOT_COUNT] = {0};
    for (unsigned i = 0u; i < HOST_TUNING_SLOT_COUNT; ++i) {
        if ((mask & host_tuning_slot_bit(i)) != 0u &&
            !byte_order_read_f32_le(rx->data + 4u + i * 4u, &values[i]))
            return;
    }
    state->last_master_rx_us = now_us;
    (void)host_stage_pdo_tuning(&state->host, mask, values);
}

void canfd_transport_feedback(CanFdTransport *state,
                              const DriveFrame *frame,
                              const DriveConfig *config,
                              const DriveOutput *output,
                              uint32_t now_us) {
    host_feedback(&state->host, &state->mailbox, frame, config, output);
    if (!state->ready || !state->streaming_active)
        return;

    ControlMode mode = CONTROL_MODE_CST;
    (void)control_mode_decode(state->host.mode, &mode);
    uint32_t canonical_faults[FAULT_WORD_COUNT] = {0};
    uint32_t canonical_warnings[FAULT_WORD_COUNT] = {0};
    if (output) {
        for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
            canonical_faults[i] = output->fault_words[i];
            canonical_warnings[i] = output->warning_words[i];
        }
        if (output->calibrating || output->sensorless || control_mode_is_open_loop(mode) ||
            mode == CONTROL_MODE_HM)
            fault_words_clear_slot(canonical_faults, FAULT_SLOT_ELECTRICAL_OFFSET);
    }
    uint32_t wire_faults[FAULT_WORD_COUNT];
    uint32_t wire_warnings[FAULT_WORD_COUNT];
    fault_words_encode(canonical_faults, config ? config->fault_word_bits : NULL, wire_faults);
    fault_words_encode(canonical_warnings, config ? config->fault_word_bits : NULL, wire_warnings);
    const bool faults_changed = !state->have_fault_tx ||
                                !fault_words_equal(wire_faults, state->last_fault_words) ||
                                !fault_words_equal(wire_warnings, state->last_warning_words);
    const bool faults_active = fault_words_any(wire_faults) || fault_words_any(wire_warnings);
    if (faults_changed ||
        (faults_active && (uint32_t)(now_us - state->last_fault_tx_us) >= 100000u)) {
        uint8_t aux[FAULT_WORD_COUNT * 8u] = {0};
        for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
            byte_order_write_u32_le(aux + i * 4u, wire_faults[i]);
            byte_order_write_u32_le(aux + FAULT_WORD_COUNT * 4u + i * 4u, wire_warnings[i]);
        }
        if (canfd_port_send(
                (uint16_t)(0x1A0u + state->node_id), aux, sizeof(aux), state->use_brs)) {
            for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
                state->last_fault_words[i] = wire_faults[i];
                state->last_warning_words[i] = wire_warnings[i];
            }
            state->last_fault_tx_us = now_us;
            state->have_fault_tx = true;
        }
    }

    if ((uint32_t)(now_us - state->last_tx_us) < state->tx_period_us)
        return;
    state->last_tx_us = now_us;

    const HostFeedback fb = state->mailbox.feedback;
    const HostCommandEcho echo = state->mailbox.command_echo;
    float rx_target_echo = 0.0f;
    if (echo.mode == 1 || echo.mode == 8 || echo.mode == -128) {
        rx_target_echo = state->host.position_rad;
    } else if (echo.mode == 3 || echo.mode == 9) {
        rx_target_echo = echo.velocity_rad_s;
    } else {
        rx_target_echo = echo.iq_a;
    }

    const float inv_c = isfinite(fb.inverter_temperature) ? fb.inverter_temperature : 0.0f;
    const float mot_c = isfinite(fb.motor_temperature) ? fb.motor_temperature : 0.0f;
    const int16_t inv_centi =
        (int16_t)(inv_c > 327.0f ? 32700 : (inv_c < -327.0f ? -32700 : (int)(inv_c * 100.0f)));
    const int16_t mot_centi =
        (int16_t)(mot_c > 327.0f ? 32700 : (mot_c < -327.0f ? -32700 : (int)(mot_c * 100.0f)));
    const float id_a = (output && isfinite(output->id_a)) ? output->id_a : 0.0f;

    uint8_t tx[64] = {0};
    byte_order_write_u16_le(tx + 0, fb.statusword);
    tx[2] = (uint8_t)fb.mode;
    tx[3] = fb.valid;
    byte_order_write_u32_le(tx + 4, fb.faults);
    byte_order_write_u32_le(tx + 8, fb.sample_us);
    put_f32_le(tx + 12, fb.motor_position);
    put_f32_le(tx + 16, fb.motor_velocity);
    put_f32_le(tx + 20, fb.position);
    put_f32_le(tx + 24, fb.velocity);
    put_f32_le(tx + 28, fb.iq);
    put_f32_le(tx + 32, fb.electromagnetic_torque);
    put_f32_le(tx + 36, fb.load_torque);
    put_f32_le(tx + 40, fb.bus_voltage);
    byte_order_write_u16_le(tx + 44, (uint16_t)inv_centi);
    byte_order_write_u16_le(tx + 46, (uint16_t)mot_centi);
    put_f32_le(tx + 48, id_a);
    const uint16_t high_cal =
        (uint16_t)((((state->host.completed_calibrations >> 8) & 0x0fu) << 10) |
                   ((state->host.completed_calibrations & 0x1000u) ? 0x8000u : 0u));
    const uint16_t progress = (uint16_t)(0x4000u | high_cal | (fb.calibration_progress & 0x3ffu));
    byte_order_write_u16_le(tx + 52, fb.error_code ? fb.error_code : progress);
    tx[54] = (uint8_t)(((fb.calibration_progress >> 16) & 0x7fu) | (fb.error_code ? 0x80u : 0u));
    tx[55] = state->tx_seq++;
    put_f32_le(tx + 56, rx_target_echo);
    byte_order_write_u16_le(tx + 60, echo.controlword);
    tx[62] = (uint8_t)echo.mode;
    tx[63] = (uint8_t)((state->host.completed_calibrations & 0x7fu) |
                       ((echo.features & HOST_FEATURE_FRICTION_TEMPERATURE) ? 0x80u : 0u));

    (void)canfd_port_send((uint16_t)(0x180u + state->node_id), tx, 64u, state->use_brs);
}
