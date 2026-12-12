#include "canfd_transport.h"
#include "build_identity.h"
#include "canfd_port.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

static void put_u16_le(uint8_t *dst, uint16_t v) {
    dst[0] = (uint8_t)(v & 0xFFu);
    dst[1] = (uint8_t)((v >> 8) & 0xFFu);
}

static void put_u32_le(uint8_t *dst, uint32_t v) {
    dst[0] = (uint8_t)(v & 0xFFu);
    dst[1] = (uint8_t)((v >> 8) & 0xFFu);
    dst[2] = (uint8_t)((v >> 16) & 0xFFu);
    dst[3] = (uint8_t)((v >> 24) & 0xFFu);
}

static void put_f32_le(uint8_t *dst, float v) {
    uint32_t bits = 0u;
    if (isfinite(v))
        memcpy(&bits, &v, sizeof(bits));
    put_u32_le(dst, bits);
}

static uint16_t get_u16_le(const uint8_t *src) {
    return (uint16_t)src[0] | ((uint16_t)src[1] << 8);
}

static uint32_t get_u32_le(const uint8_t *src) {
    return (uint32_t)src[0] | ((uint32_t)src[1] << 8) | ((uint32_t)src[2] << 16) |
           ((uint32_t)src[3] << 24);
}

static float get_f32_le(const uint8_t *src) {
    const uint32_t bits = get_u32_le(src);
    float v = 0.0f;
    memcpy(&v, &bits, sizeof(v));
    return isfinite(v) ? v : 0.0f;
}

void canfd_transport_init(CanFdTransport *state,
                          Parameters *parameters,
                          uint8_t node_id,
                          uint32_t nominal_bps,
                          uint32_t data_bps) {
    memset(state, 0, sizeof(*state));
    state->node_id = (node_id >= 1u && node_id <= 31u) ? node_id : 1u;
    state->use_brs = data_bps > nominal_bps;
    state->tx_period_us = 1000u; /* Default 1000 Hz telemetry stream */
    host_init_checked(&state->host, &state->mailbox);
    if (parameters)
        parameters_mailbox_init(parameters, &state->param_mailbox);
    state->ready = canfd_port_init(nominal_bps, data_bps);
}

static void handle_rxpdo_frame(CanFdTransport *state, const uint8_t *data, uint8_t len, uint32_t now_us) {
    if (len < 24u)
        return;
    state->last_master_rx_us = now_us;
    state->streaming_active = true;

    const uint32_t seq = get_u32_le(data + 0);
    const uint16_t controlword = get_u16_le(data + 4);
    const int8_t mode = (int8_t)data[6];
    const uint8_t flags = data[7];

    /* Special release request (`seq == 0 && controlword == 0 && flags == 0xFF`) */
    if (seq == 0u && controlword == 0u && flags == 0xFFu) {
        uint32_t next_c = (state->mailbox.commit + 2u) & ~1u;
        if (next_c == 0u)
            next_c = 2u;
        HostMailbox snap = {0};
        snap.version = 4u;
        snap.commit = next_c;
        snap.session = CANFD_SESSION_MAGIC;
        snap.lease_us = 500000u;
        snap.request = 0u;
        state->mailbox.session = snap.session;
        state->mailbox.lease_us = snap.lease_us;
        state->mailbox.request = 0u;
        state->mailbox.controlword = 0u;
        state->mailbox.flags = 0u;
        state->mailbox.sequence = 0u;
        state->mailbox.reserved = host_request_checksum(&snap);
        atomic_thread_fence(memory_order_seq_cst);
        state->mailbox.commit = next_c;
        atomic_thread_fence(memory_order_seq_cst);
        return;
    }

    HostMailbox snap = {0};
    uint32_t next_c = (state->mailbox.commit + 2u) & ~1u;
    if (next_c == 0u)
        next_c = 2u;
    snap.version = 4u;
    snap.commit = next_c;
    snap.session = CANFD_SESSION_MAGIC;
    snap.lease_us = 500000u;
    snap.request = 1u;
    snap.controlword = controlword;
    snap.mode = mode;
    snap.flags = flags;
    snap.sequence = seq;

    const unsigned max_floats = (len >= 8u) ? ((unsigned)(len - 8u) / 4u) : 0u;
    const unsigned count = max_floats < 14u ? max_floats : 14u;
    for (unsigned i = 0u; i < count; ++i) {
        snap.values[i] = get_f32_le(data + 8u + i * 4u);
    }

    state->mailbox.session = snap.session;
    state->mailbox.lease_us = snap.lease_us;
    state->mailbox.request = snap.request;
    state->mailbox.controlword = snap.controlword;
    state->mailbox.mode = snap.mode;
    state->mailbox.flags = snap.flags;
    state->mailbox.sequence = snap.sequence;
    for (unsigned i = 0u; i < 15u; ++i) {
        state->mailbox.values[i] = snap.values[i];
    }
    state->mailbox.reserved = host_request_checksum(&snap);
    atomic_thread_fence(memory_order_seq_cst);
    state->mailbox.commit = next_c;
    atomic_thread_fence(memory_order_seq_cst);
}

static void handle_midi_sound_frame(CanFdTransport *state,
                                    const uint8_t *data,
                                    uint8_t len,
                                    uint32_t now_us) {
    if (len < 20u)
        return;
    state->last_master_rx_us = now_us;
    HostMailbox snap = {0};
    uint32_t next_c = (state->mailbox.commit + 2u) & ~1u;
    if (next_c == 0u)
        next_c = 2u;
    snap.version = 4u;
    snap.commit = next_c;
    snap.session = CANFD_SESSION_MAGIC;
    snap.lease_us = 500000u;
    snap.request = 1u;
    snap.controlword = state->mailbox.controlword ? state->mailbox.controlword : 6u;
    snap.mode = state->mailbox.mode ? state->mailbox.mode : 10;
    snap.flags = 0u;
    snap.sequence = state->mailbox.sequence + 1u;
    for (unsigned i = 0u; i < 10u; ++i)
        snap.values[i] = state->mailbox.values[i];
    for (unsigned i = 0u; i < 5u; ++i)
        snap.values[10u + i] = get_f32_le(data + i * 4u);

    state->mailbox.session = snap.session;
    state->mailbox.lease_us = snap.lease_us;
    state->mailbox.request = snap.request;
    state->mailbox.controlword = snap.controlword;
    state->mailbox.mode = snap.mode;
    state->mailbox.flags = snap.flags;
    state->mailbox.sequence = snap.sequence;
    for (unsigned i = 10u; i < 15u; ++i)
        state->mailbox.values[i] = snap.values[i];
    state->mailbox.reserved = host_request_checksum(&snap);
    atomic_thread_fence(memory_order_seq_cst);
    state->mailbox.commit = next_c;
    atomic_thread_fence(memory_order_seq_cst);
}

static void handle_stream_cfg_frame(CanFdTransport *state,
                                    const uint8_t *data,
                                    uint8_t len,
                                    uint32_t now_us) {
    if (len < 4u)
        return;
    state->last_master_rx_us = now_us;
    state->streaming_active = data[0] != 0u;
    const uint16_t period_us = get_u16_le(data + 2);
    if (period_us >= 500u)
        state->tx_period_us = (uint32_t)period_us;

    uint8_t ack[8] = {0};
    ack[0] = state->streaming_active ? 1u : 0u;
    put_u16_le(ack + 2, (uint16_t)state->tx_period_us);
    (void)canfd_port_send((uint16_t)(0x2B0u + state->node_id), ack, 8u, state->use_brs);
}

static void handle_sdo_frame(CanFdTransport *state,
                             Parameters *parameters,
                             const uint8_t *data,
                             uint8_t len,
                             uint32_t now_us) {
    if (len < 4u)
        return;
    state->last_master_rx_us = now_us;
    const uint8_t op = data[0];

    /* 0x01: Discovery / Ping (unicast `0x600 + node_id` or broadcast `0x600`) */
    if (op == 0x01u) {
        if (data[1] != 0u)
            state->streaming_active = true;
        uint8_t resp[32] = {0};
        resp[0] = 0x81u;
        resp[1] = state->node_id;
        put_u16_le(resp + 2, 0x0001u);
        put_u32_le(resp + 4, parameters ? parameters->boot : 1u);
        put_u32_le(resp + 8, state->mailbox.feedback.faults);
        put_u16_le(resp + 12, state->mailbox.feedback.statusword);
        resp[14] = (uint8_t)state->mailbox.feedback.mode;
        uint8_t build[32] = {0};
        firmware_build_identity(build);
        memcpy(resp + 16, build, 16u);
        (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 32u, state->use_brs);
        return;
    }

    /* 0x10: Read `parameters->diagnostics` slice (slice 0..=3, 10 words = 40 bytes per slice) */
    if (op == 0x10u && parameters) {
        const unsigned slice = data[1];
        uint8_t resp[48] = {0};
        resp[0] = 0x90u;
        resp[1] = (uint8_t)slice;
        const unsigned start_word = slice * 10u;
        for (unsigned i = 0u; i < 10u; ++i) {
            const unsigned idx = start_word + i;
            const uint32_t w = idx < 37u ? parameters->diagnostics[idx] : 0u;
            put_u32_le(resp + 4u + i * 4u, w);
        }
        (void)canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 48u, state->use_brs);
        return;
    }

    /* 0x20: ParameterMailbox RPC (forwards up to 14 request words, replies on completion) */
    if (op == 0x20u && len >= 20u) {
        const uint32_t req_seq = get_u32_le(data + 4);
        const unsigned words = ((unsigned)(len - 4u) / 4u) < 15u ? ((unsigned)(len - 4u) / 4u) : 15u;
        for (unsigned i = 1u; i < 16u; ++i) {
            state->param_mailbox.request[i] =
                (i < words) ? get_u32_le(data + 4u + i * 4u) : 0u;
        }
        atomic_thread_fence(memory_order_seq_cst);
        state->param_mailbox.request[0] = req_seq;
        atomic_thread_fence(memory_order_seq_cst);
        state->param_req_seq = req_seq;
        state->param_reply_pending = true;
        return;
    }

    /* 0x7F: Software Reboot (`magic == 0x52535431`) */
    if (op == 0x7Fu && len >= 8u && get_u32_le(data + 4) == 0x52535431u) {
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

void canfd_transport_poll(CanFdTransport *state,
                          Parameters *parameters,
                          const DriveConfig *config,
                          uint32_t now_us) {
    (void)config;
    if (!state->ready)
        return;

    canfd_port_service_busoff(now_us);

    if (state->reboot_pending && (uint32_t)(now_us - state->reboot_at_us) >= 15000u) {
        canfd_port_software_reboot();
    }

    CanFdRawFrame rx;
    for (unsigned budget = 0u; budget < 12u; ++budget) {
        if (!canfd_port_poll_rx(&rx))
            break;
        if (rx.id == (uint16_t)(0x200u + state->node_id)) {
            handle_rxpdo_frame(state, rx.data, rx.length, now_us);
        } else if (rx.id == (uint16_t)(0x220u + state->node_id)) {
            handle_midi_sound_frame(state, rx.data, rx.length, now_us);
        } else if (rx.id == (uint16_t)(0x2A0u + state->node_id)) {
            handle_stream_cfg_frame(state, rx.data, rx.length, now_us);
        } else if (rx.id == (uint16_t)(0x600u + state->node_id) || rx.id == 0x600u) {
            handle_sdo_frame(state, parameters, rx.data, rx.length, now_us);
        }
    }

    /* Check if pending ParameterMailbox request finished (`response[0] == param_req_seq` & status != busy) */
    if (state->param_reply_pending && state->param_mailbox.response[0] == state->param_req_seq) {
        const uint32_t status = state->param_mailbox.response[1];
        /* Status 5 == HOST_STATUS_STORAGE_BUSY while Flash erase/write is in flight */
        if (status != HOST_STATUS_STORAGE_BUSY) {
            uint8_t resp[64] = {0};
            resp[0] = 0xA0u;
            resp[1] = state->node_id;
            for (unsigned i = 0u; i < 15u; ++i) {
                put_u32_le(resp + 4u + i * 4u, state->param_mailbox.response[i]);
            }
            if (canfd_port_send((uint16_t)(0x580u + state->node_id), resp, 64u, state->use_brs)) {
                state->param_reply_pending = false;
            }
        }
    }

    /* Auto-pause cyclic TxPDO stream if master disconnects for > 2.5 seconds */
    if (state->streaming_active && (uint32_t)(now_us - state->last_master_rx_us) > 2500000u) {
        state->streaming_active = false;
    }
}

void canfd_transport_feedback(CanFdTransport *state,
                              const DriveFrame *frame,
                              const DriveConfig *config,
                              const DriveOutput *output,
                              uint32_t now_us) {
    host_feedback(&state->host, &state->mailbox, frame, config, output);
    if (!state->ready || !state->streaming_active)
        return;
    if ((uint32_t)(now_us - state->last_tx_us) < state->tx_period_us)
        return;
    state->last_tx_us = now_us;

    const HostFeedback fb = state->mailbox.feedback;
    const HostCommandEcho echo = state->mailbox.command_echo;
    float rx_target_echo = 0.0f;
    if (echo.mode == 1 || echo.mode == 8 || echo.mode == -128) {
        rx_target_echo = state->host.position_rad;
    } else if (echo.mode == 3 || echo.mode == 9 || echo.mode == -126 || echo.mode == -125) {
        rx_target_echo = echo.speed_rad_s;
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
    put_u16_le(tx + 0, fb.statusword);
    tx[2] = (uint8_t)fb.mode;
    tx[3] = fb.valid;
    put_u32_le(tx + 4, fb.faults);
    put_u32_le(tx + 8, fb.sample_us);
    put_f32_le(tx + 12, fb.motor_position);
    put_f32_le(tx + 16, fb.motor_velocity);
    put_f32_le(tx + 20, fb.position);
    put_f32_le(tx + 24, fb.velocity);
    put_f32_le(tx + 28, fb.iq);
    put_f32_le(tx + 32, fb.electromagnetic_torque);
    put_f32_le(tx + 36, fb.load_torque);
    put_f32_le(tx + 40, fb.bus_voltage);
    put_u16_le(tx + 44, (uint16_t)inv_centi);
    put_u16_le(tx + 46, (uint16_t)mot_centi);
    put_f32_le(tx + 48, id_a);
    put_u16_le(tx + 52, (uint16_t)(fb.calibration_progress & 0xFFFFu));
    tx[54] = (uint8_t)((fb.calibration_progress >> 16) & 0xFFu);
    tx[55] = state->tx_seq++;
    put_f32_le(tx + 56, rx_target_echo);
    put_u16_le(tx + 60, echo.controlword);
    tx[62] = (uint8_t)echo.mode;
    tx[63] = (uint8_t)(state->host.completed_calibrations & 0xFFu);

    (void)canfd_port_send((uint16_t)(0x180u + state->node_id), tx, 64u, state->use_brs);
}
