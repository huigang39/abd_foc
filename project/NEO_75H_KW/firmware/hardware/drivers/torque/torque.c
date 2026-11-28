#include "torque.h"

#include "stm32h7xx.h"
#include <string.h>

__attribute__((weak)) const TorqueDriver torque_driver = {0};

static void discard(TorqueParser *parser, size_t size) {
    parser->count -= size;
    memmove(parser->frame, parser->frame + size, parser->count);
}

static TorqueEvent feed(TorqueParser *parser, uint8_t byte, TorqueResult *out) {
    *out = (TorqueResult){0};
    if (parser->count >= sizeof(parser->frame)) { out->error = 2; return TORQUE_ERROR; }
    parser->frame[parser->count++] = byte;
    while (parser->count && !torque_driver.accepted(parser->frame, parser->count)) discard(parser, 1);
    if (!parser->count) return TORQUE_WAIT;
    const size_t size = torque_driver.frame_size(parser->frame);
    if (size == 0u || size > sizeof(parser->frame) || parser->count < size) return TORQUE_WAIT;
    if (!torque_driver.valid(parser->frame, size)) { discard(parser, 1); out->error = 2; return TORQUE_ERROR; }
    const TorqueEvent event = torque_driver.extract(parser->frame, size, out);
    discard(parser, size);
    if (out->error && event != TORQUE_DIAGNOSTIC) { out->torque_nm = 0; return TORQUE_ERROR; }
    return event;
}

static void fail(TorqueState *state, uint32_t error) {
    state->error = error;
    state->errors++;
    state->have_sample = false;
    if (torque_driver.smh_mode) {
        if (!state->upload_fault) state->stop_pending = true;
        state->upload_fault = true;
        state->start_pending = false;
    }
}

bool torque_init(TorqueState *state, const TorqueConfig *config, uint32_t now) {
    if (!state) return false;
    memset(state, 0, sizeof(*state));
    if (!config || !config->fresh_us || config->fresh_us >= 0x80000000U || config->retry_us >= 0x80000000U ||
        config->startup_delay_us >= 0x80000000U || config->model != torque_driver.model) return false;
    state->config = *config;
    state->started_us = state->last_start_us = state->last_sample_us = now;
    state->configured = true;
    state->start_pending = true;
    return true;
}

void torque_receive(TorqueState *state, const uint8_t *data, size_t size, uint32_t now) {
    if (!state || !state->configured || (!data && size)) return;
    for (size_t i = 0; i < size; ++i) {
        TorqueResult result;
        const TorqueEvent event = feed(&state->parser, data[i], &result);
        if (event == TORQUE_DIAGNOSTIC) {
            state->diagnostic_status = result.status;
            state->diagnostic_valid = true;
            state->query_pending = state->query_sent = false;
            if (result.error) fail(state, result.error);
        } else if (event == TORQUE_ERROR) {
            if (torque_driver.smh_mode && (result.error & 0x100U)) state->query_pending = true;
            fail(state, result.error);
        } else if (event == TORQUE_SAMPLE && !state->upload_fault) {
            state->torque_nm = result.torque_nm;
            state->last_sample_us = now;
            state->have_sample = true;
            state->error = 0;
            state->frames++;
        }
    }
}

void torque_poll(TorqueState *state, uint32_t now, TorqueSend send, void *context) {
    if (!state || !state->configured) return;
    if (state->have_sample && (uint32_t)(now - state->last_sample_us) > state->config.fresh_us) state->have_sample = false;
    if (!send) return;
    if (state->upload_fault) {
        if (state->stop_pending) {
            static const uint8_t stop[30] = {
                255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
                255,255,255,255,255,255,255,255,255,255,255,255,255,255,255};
            if (send(context, stop, sizeof(stop))) state->stop_pending = false;
        } else if (state->query_pending && (!state->query_sent || (uint32_t)(now - state->last_query_us) >= 10000U)) {
            static const uint8_t query[] = {0x1a};
            if (send(context, query, sizeof(query))) { state->query_sent = true; state->last_query_us = now; }
        }
        return;
    }
    if (!state->startup_ready) {
        if ((uint32_t)(now - state->started_us) < state->config.startup_delay_us) return;
        state->startup_ready = true;
    }
    const bool retry = state->config.retry_us && (uint32_t)(now - state->last_sample_us) >= state->config.retry_us &&
        (uint32_t)(now - state->last_start_us) >= state->config.retry_us;
    if (state->start_pending || retry) {
        if (torque_driver.start_size && send(context, torque_driver.start_command, torque_driver.start_size)) {
            if (!state->start_pending) state->retries++;
            state->start_pending = false;
            state->last_start_us = now;
        }
    }
}

TorqueSnapshot torque_snapshot(const TorqueState *state, uint32_t now) {
    if (!state || !state->configured) return (TorqueSnapshot){0};
    return (TorqueSnapshot){.torque_nm = state->torque_nm, .sample_us = state->last_sample_us,
        .error = state->error, .diagnostic_status = state->diagnostic_status,
        .valid = state->have_sample && !state->upload_fault && (uint32_t)(now - state->last_sample_us) <= state->config.fresh_us,
        .diagnostic_valid = state->diagnostic_valid, .upload_fault = state->upload_fault};
}

void torque_transport_error(TorqueState *state) {
    if (!state || !state->configured) return;
    memset(&state->parser, 0, sizeof(state->parser));
    state->parser.model = state->config.model;
    fail(state, 2);
}

static TorqueState sensor;
static TorqueSnapshot published;
static uint32_t fresh_us;
static bool ready;
static uint8_t uart_instance;

static bool transport_send(void *context, const uint8_t *data, size_t size) {
    (void)context;
    return uart_send(uart_instance, data, size);
}

bool torque_start(const TorqueUartConfig *config, uint32_t kernel_hz, uint32_t now) {
    ready = false;
    published = (TorqueSnapshot){0};
    if (!config) return false;
    if (!config->enabled) return true;
    if (!config->uart.baud || !kernel_hz || !torque_init(&sensor, &config->sensor, now)) return false;
    if (!uart_start(&config->uart, kernel_hz)) return false;
    uart_instance = config->uart.instance;
    fresh_us = config->sensor.fresh_us;
    ready = true;
    return true;
}

void torque_service(uint32_t now) {
    if (!ready) return;
    uint8_t bytes[32u];
    for (unsigned count = 0; count < 32u; ++count) {
        if (uart_failed(uart_instance)) {
            torque_transport_error(&sensor);
            uart_recover(uart_instance);
            break;
        }
        if (uart_read(uart_instance, bytes, 1u) == 0u) break;
        torque_receive(&sensor, bytes, 1u, now);
    }
    torque_poll(&sensor, now, transport_send, NULL);
    uart_service(uart_instance);
    const TorqueSnapshot next = torque_snapshot(&sensor, now);
    const uint32_t interrupts = __get_PRIMASK();
    __disable_irq();
    published = next;
    __DMB();
    __set_PRIMASK(interrupts);
}

TorqueSnapshot torque_sample(uint32_t now) {
    if (!ready) return (TorqueSnapshot){0};
    const uint32_t interrupts = __get_PRIMASK();
    __disable_irq();
    TorqueSnapshot result = published;
    __set_PRIMASK(interrupts);
    if ((uint32_t)(now - result.sample_us) > fresh_us || uart_failed(uart_instance)) result.valid = false;
    return result;
}
