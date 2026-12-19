#include "canfd_internal.h"
#include "byte_order.h"
#include <string.h>

void canfd_transport_init(CanFdTransport *state,
                          Parameters *parameters,
                          uint8_t node_id,
                          uint32_t nominal_bps,
                          uint32_t data_bps) {
    memset(state, 0, sizeof(*state));
    state->node_id = (node_id >= 1u && node_id <= 31u) ? node_id : 1u;
    state->use_brs = data_bps > nominal_bps;
    state->tx_period_us = 1000u;
    host_init_checked(&state->host, &state->mailbox);
    if (parameters)
        parameters_mailbox_init(parameters, &state->param_mailbox);
    state->ready = canfd_port_init(nominal_bps, data_bps);
}

static void handle_stream_cfg_frame(CanFdTransport *state,
                                    const uint8_t *data,
                                    uint8_t len,
                                    uint32_t now_us) {
    if (len < 4u)
        return;
    state->last_master_rx_us = now_us;
    state->streaming_active = data[0] != 0u;
    const uint16_t period_us = byte_order_read_u16_le(data + 2);
    if (period_us >= 500u)
        state->tx_period_us = (uint32_t)period_us;

    uint8_t ack[8] = {0};
    ack[0] = state->streaming_active ? 1u : 0u;
    byte_order_write_u16_le(ack + 2, (uint16_t)state->tx_period_us);
    (void)canfd_port_send((uint16_t)(0x2B0u + state->node_id), ack, 8u, state->use_brs);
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
            canfd_pdo_receive(state, &rx, now_us);
        } else if (rx.id == (uint16_t)(0x220u + state->node_id)) {
            canfd_sound_receive(state, &rx, now_us);
        } else if (rx.id == (uint16_t)(0x240u + state->node_id)) {
            canfd_tuning_receive(state, &rx, now_us);
        } else if (rx.id == (uint16_t)(0x2A0u + state->node_id)) {
            handle_stream_cfg_frame(state, rx.data, rx.length, now_us);
        } else if (rx.id == (uint16_t)(0x600u + state->node_id) || rx.id == 0x600u) {
            canfd_sdo_receive(state, parameters, &rx, now_us);
        }
    }

    canfd_sdo_respond(state);
    if (state->streaming_active && (uint32_t)(now_us - state->last_master_rx_us) > 2500000u) {
        state->streaming_active = false;
    }
}
