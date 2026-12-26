#include "torque_sensor.h"

#include "platform.h"
#include <string.h>

static void discard(TorqueSensorParser *parser, size_t size) {
    parser->count -= size;
    memmove(parser->frame, parser->frame + size, parser->count);
}

static TorqueSensorEvent feed(TorqueSensorState *state, uint8_t byte, TorqueSensorResult *out) {
    TorqueSensorParser *parser = &state->parser;
    *out = (TorqueSensorResult){0};
    if (parser->count >= sizeof(parser->frame)) {
        parser->count = 0u;
        out->error = TORQUE_SENSOR_INVALID_DATA;
        return TORQUE_SENSOR_ERROR;
    }
    parser->frame[parser->count++] = byte;
    while (parser->count && !state->driver->accepted(parser->frame, parser->count))
        discard(parser, 1);
    if (!parser->count)
        return TORQUE_SENSOR_WAIT;
    const size_t size = state->driver->frame_size(parser->frame);
    if (size == 0u || size > sizeof(parser->frame) || parser->count < size)
        return TORQUE_SENSOR_WAIT;
    out->data_frame = !state->driver->smh_mode || size != 9u;
    if (!state->driver->valid(parser->frame, size)) {
        discard(parser, 1);
        out->error = TORQUE_SENSOR_CHECKSUM;
        return TORQUE_SENSOR_ERROR;
    }
    const TorqueSensorEvent event = state->driver->extract(parser->frame, size, out);
    discard(parser, size);
    if (out->error && event != TORQUE_SENSOR_DIAGNOSTIC) {
        out->torque_nm = 0;
        return TORQUE_SENSOR_ERROR;
    }
    return event;
}

static void fail_now(TorqueSensorState *state, uint32_t error) {
    state->error = error;
    state->pending_errors |= error;
    state->errors++;
    state->have_sample = false;
    if (state->driver->smh_mode) {
        if (!state->upload_fault)
            state->stop_pending = true;
        state->upload_fault = true;
        state->start_pending = false;
    }
}

PLATFORM_RAMFUNC static uint32_t
checksum_failure(uint32_t errors, uint32_t start, uint32_t now, uint32_t duration) {
    return errors && (uint32_t)(now - start) >= duration ? errors : 0u;
}

static void check_failure(TorqueSensorState *state, uint32_t now) {
    const uint32_t errors = checksum_failure(
        state->checksum_errors, state->checksum_started_us, now, state->config.checksum_failure_us);
    if (errors && (state->error & errors) != errors)
        fail_now(state, errors);
}

static void fail(TorqueSensorState *state, uint32_t error, uint32_t now) {
    if (error & 0x100u) {
        fail_now(state, error);
        return;
    }
    if (error & (TORQUE_SENSOR_CHECKSUM | TORQUE_SENSOR_INVALID_DATA))
        driver_count(&state->statistics.checksum_failures);
    if (error & TORQUE_SENSOR_TRANSPORT)
        driver_count(&state->statistics.uart_errors);
    if (error & (TORQUE_SENSOR_CHECKSUM | TORQUE_SENSOR_TRANSPORT | TORQUE_SENSOR_INVALID_DATA)) {
        if (!state->checksum_errors)
            state->checksum_started_us = now;
        state->checksum_errors |= error;
        check_failure(state, now);
    } else
        fail_now(state, error);
}

static bool starting_up(const TorqueSensorState *state, uint32_t now) {
    return !state->received && !state->startup_ready &&
           (uint32_t)(now - state->started_us) < state->config.startup_delay_us;
}

static void update_startup(TorqueSensorState *state, uint32_t now) {
    if (!state->startup_ready &&
        (uint32_t)(now - state->started_us) >= state->config.startup_delay_us)
        state->startup_ready = true;
}

static bool timed_out(const TorqueSensorState *state, uint32_t now) {
    if (state->received)
        return (uint32_t)(now - state->last_sample_us) > state->config.fresh_us;
    const uint32_t age = now - state->started_us;
    return (state->startup_ready || age >= state->config.startup_delay_us) &&
           (uint32_t)(age - state->config.startup_delay_us) > state->config.fresh_us;
}

static void check_timeout(TorqueSensorState *state, uint32_t now) {
    const bool expired = timed_out(state, now);
    if (expired) {
        state->pending_errors |= TORQUE_SENSOR_TIMEOUT;
        if (!state->timeout_active)
            driver_count(&state->statistics.timeout_events);
    }
    state->timeout_active = expired;
}

static void frame_received(TorqueSensorState *state, uint32_t now) {
    const uint32_t period = state->driver->sample_period_us;
    if (!period)
        return;
    if (!state->cadence_locked) {
        state->cadence_locked = true;

        state->frame_deadline_us = now + period + period / 2u;
    } else
        driver_count(&state->frame_credit);
}

static void count_missing_frames(TorqueSensorState *state, uint32_t now) {
    const uint32_t period = state->driver->sample_period_us;
    if (!period || !state->cadence_locked || (state->upload_fault && !state->stop_pending))
        return;
    if ((int32_t)(now - state->frame_deadline_us) <= 0) {

        if (state->frame_credit > 2u)
            state->frame_credit = 2u;
        return;
    }
    const uint32_t due = 1u + (uint32_t)(now - state->frame_deadline_us - 1u) / period;
    state->frame_deadline_us += due * period;
    if (due > state->frame_credit) {
        driver_count_add(&state->statistics.missing_responses, due - state->frame_credit);
        state->frame_credit = 0;
    } else {
        state->frame_credit -= due;
        if (state->frame_credit > 2u)
            state->frame_credit = 2u;
    }
}

bool torque_sensor_init(TorqueSensorState *state, const TorqueSensorConfig *config, uint32_t now) {
    if (!state)
        return false;
    memset(state, 0, sizeof(*state));
    if (!config || (unsigned)config->model >= torque_sensor_driver_count ||
        !(state->driver = torque_sensor_drivers[config->model]))
        return false;
    if (!config->fresh_us || config->fresh_us >= 0x80000000U || config->retry_us >= 0x80000000U ||
        config->startup_delay_us >= 0x80000000U || config->checksum_failure_us >= 0x80000000U ||
        config->model == TORQUE_SENSOR_NONE || config->model != state->driver->model ||
        !state->driver->accepted || !state->driver->frame_size || !state->driver->valid ||
        !state->driver->extract)
        return false;
    state->config = *config;
    state->started_us = state->last_start_us = state->last_sample_us = now;
    state->configured = true;
    state->start_pending = true;
    return true;
}

void torque_sensor_receive(TorqueSensorState *state,
                           const uint8_t *data,
                           size_t size,
                           uint32_t now) {
    if (!state || !state->configured || (!data && size))
        return;
    update_startup(state, now);
    check_timeout(state, now);
    check_failure(state, now);
    for (size_t i = 0; i < size; ++i) {
        TorqueSensorResult result;
        const TorqueSensorEvent event = feed(state, data[i], &result);
        const bool in_startup = starting_up(state, now);
        if (result.data_frame && (event == TORQUE_SENSOR_SAMPLE || !in_startup))
            frame_received(state, now);
        if (event == TORQUE_SENSOR_DIAGNOSTIC) {
            state->diagnostic_status = result.status;
            state->diagnostic_valid = true;
            state->query_pending = state->query_sent = false;
            if (result.error)
                fail(state, result.error, now);
        } else if (event == TORQUE_SENSOR_ERROR) {
            if (state->driver->smh_mode && (result.error & 0x100U))
                state->query_pending = true;
            if ((result.error & 0x100U) || !in_startup)
                fail(state, result.error, now);
        } else if (event == TORQUE_SENSOR_SAMPLE && !state->upload_fault) {
            state->torque_nm = result.torque_nm;
            state->last_sample_us = now;
            state->have_sample = true;
            state->received = true;
            state->startup_ready = true;
            state->start_pending = false;
            state->error = 0;
            state->checksum_errors = 0;
            state->frames++;
            driver_count(&state->statistics.valid_frames);
            state->timeout_active = false;
        }
    }
}

void torque_sensor_poll(TorqueSensorState *state,
                        uint32_t now,
                        TorqueSensorSend send,
                        void *context) {
    if (!state || !state->configured)
        return;
    update_startup(state, now);
    check_failure(state, now);
    check_timeout(state, now);
    count_missing_frames(state, now);
    if (state->have_sample && (uint32_t)(now - state->last_sample_us) > state->config.fresh_us)
        state->have_sample = false;
    if (!send)
        return;
    if (state->upload_fault) {
        if (state->stop_pending) {
            static const uint8_t stop[30] = {255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                                             255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
                                             255, 255, 255, 255, 255, 255, 255, 255, 255, 255};
            if (send(context, stop, sizeof(stop)))
                state->stop_pending = false;
        } else if (state->query_pending &&
                   (!state->query_sent || (uint32_t)(now - state->last_query_us) >= 10000U)) {
            static const uint8_t query[] = {0x1a};
            if (send(context, query, sizeof(query))) {
                state->query_sent = true;
                state->last_query_us = now;
            }
        }
        return;
    }
    const uint32_t age = now - state->started_us;
    const uint32_t period =
        state->driver->sample_period_us ? state->driver->sample_period_us : 1000u;
    const uint32_t initial_delay =
        state->config.startup_delay_us < 2u * period ? state->config.startup_delay_us : 2u * period;
    if (!state->startup_ready && age < initial_delay)
        return;
    const uint32_t retry_interval =
        !state->received && state->config.retry_us > 50000u ? 50000u : state->config.retry_us;
    const bool retry = retry_interval &&
                       (uint32_t)(now - state->last_sample_us) >= retry_interval &&
                       (uint32_t)(now - state->last_start_us) >= retry_interval;
    if (state->start_pending || retry) {
        if (state->driver->start_size &&
            send(context, state->driver->start_command, state->driver->start_size)) {
            if (!state->start_pending && state->startup_ready)
                state->retries++;
            if (state->startup_ready && !state->cadence_locked && state->driver->sample_period_us)
                frame_received(state, now);
            state->start_pending = false;
            state->last_start_us = now;
        }
    }
}

TorqueSensorSnapshot torque_sensor_snapshot(const TorqueSensorState *state, uint32_t now) {
    if (!state || !state->configured)
        return (TorqueSensorSnapshot){0};
    const uint32_t checksum = checksum_failure(
        state->checksum_errors, state->checksum_started_us, now, state->config.checksum_failure_us);
    return (TorqueSensorSnapshot){
        .torque_nm = state->torque_nm,
        .sample_us = state->last_sample_us,
        .sequence = state->frames,
        .error = state->error | checksum | (timed_out(state, now) ? TORQUE_SENSOR_TIMEOUT : 0u),
        .checksum_errors = state->checksum_errors,
        .checksum_started_us = state->checksum_started_us,
        .events = state->pending_errors,
        .received = state->received,
        .startup_ready = state->startup_ready,
        .diagnostic_status = state->diagnostic_status,
        .valid = state->have_sample && !state->upload_fault && !checksum &&
                 (uint32_t)(now - state->last_sample_us) <= state->config.fresh_us,
        .diagnostic_valid = state->diagnostic_valid,
        .upload_fault = state->upload_fault};
}

void torque_sensor_transport_error(TorqueSensorState *state, uint32_t now) {
    if (!state || !state->configured)
        return;
    update_startup(state, now);
    memset(&state->parser, 0, sizeof(state->parser));
    state->parser.model = state->config.model;
    if (starting_up(state, now))
        return;
    fail(state, TORQUE_SENSOR_TRANSPORT, now);
}

static TorqueSensorState sensor;
static TorqueSensorSnapshot published;
static uint32_t fresh_us, started_us, startup_delay_us, checksum_failure_us;
static bool ready;
static uint8_t uart_instance;

static bool transport_send(void *context, const uint8_t *data, size_t size) {
    return uart_send(uart_instance, data, size, *(const uint32_t *)context);
}

bool torque_sensor_start(const TorqueSensorUartConfig *config, uint32_t kernel_hz, uint32_t now) {
    ready = false;
    published = (TorqueSensorSnapshot){0};
    if (!config)
        return false;
    if (!config->enabled)
        return true;
    if (!config->uart.baud || !kernel_hz || !torque_sensor_init(&sensor, &config->sensor, now))
        return false;
    if (!uart_start(&config->uart, kernel_hz))
        return false;
    uart_instance = config->uart.instance;
    fresh_us = config->sensor.fresh_us;
    checksum_failure_us = config->sensor.checksum_failure_us;
    started_us = now;
    startup_delay_us = config->sensor.startup_delay_us;
    published = torque_sensor_snapshot(&sensor, now);
    ready = true;
    return true;
}

void torque_sensor_resume(uint32_t now) {
    if (!ready)
        return;
    const uint32_t interrupts = platform_irq_save();
    count_missing_frames(&sensor, now);
    const DriverStatistics statistics = sensor.statistics;
    const TorqueSensorConfig config = sensor.config;
    const uint32_t frames = sensor.frames, errors = sensor.errors, retries = sensor.retries;
    const uint32_t events = sensor.pending_errors | published.events;
    const bool start_pending = sensor.start_pending;
    const bool first_start = start_pending && !sensor.received;
    const uint32_t period =
        sensor.driver && sensor.driver->sample_period_us ? sensor.driver->sample_period_us : 1000u;
    uint32_t resync_us = config.fresh_us;
    if (resync_us > 3u * period)
        resync_us = 3u * period;
    if (resync_us > config.startup_delay_us)
        resync_us = config.startup_delay_us;
    uart_recover(uart_instance);
    torque_sensor_init(
        &sensor, &config, first_start ? now : now - (config.startup_delay_us - resync_us));
    sensor.statistics = statistics;
    sensor.frames = frames;
    sensor.errors = errors;
    sensor.retries = retries;
    sensor.startup_ready = !first_start && resync_us == 0u;
    sensor.start_pending = start_pending;
    sensor.last_start_us = sensor.last_sample_us = now;
    started_us = sensor.started_us;
    published = torque_sensor_snapshot(&sensor, now);
    published.events = events;
    platform_irq_restore(interrupts);
}

void torque_sensor_service(uint32_t now) {
    if (!ready)
        return;
    uart_service(uart_instance, now);
    uint8_t byte;
    uint32_t received_us;

    for (unsigned count = 0; count < 256u; ++count) {
        if (uart_failed(uart_instance)) {
            torque_sensor_transport_error(&sensor, now);
            uart_recover(uart_instance);
            break;
        }
        if (uart_read_timed(uart_instance, &byte, &received_us, 1u) == 0u)
            break;
        torque_sensor_receive(&sensor, &byte, 1u, received_us);
        if (received_us - now < 0x80000000u)
            now = received_us;
    }
    torque_sensor_poll(&sensor, now, transport_send, &now);
    uart_service(uart_instance, now);
    TorqueSensorSnapshot next = torque_sensor_snapshot(&sensor, now);
    const uint32_t interrupts = platform_irq_save();
    next.events |= published.events;
    published = next;
    sensor.pending_errors = 0;
    platform_fence();
    platform_irq_restore(interrupts);
}

PLATFORM_RAMFUNC static TorqueSensorSnapshot sample_status(uint32_t now, bool consume) {
    if (!ready)
        return (TorqueSensorSnapshot){0};
    const uint32_t interrupts = platform_irq_save();
    TorqueSensorSnapshot result = published;
    if (consume)
        published.events = 0;
    platform_irq_restore(interrupts);
    const uint32_t age = now - started_us;
    const bool startup = !result.received && !result.startup_ready && age < startup_delay_us;
    const bool timeout = result.received ? (uint32_t)(now - result.sample_us) > fresh_us
                                         : (result.startup_ready || age >= startup_delay_us) &&
                                               (uint32_t)(age - startup_delay_us) > fresh_us;
    if (timeout)
        result.error |= TORQUE_SENSOR_TIMEOUT;
    result.error |= checksum_failure(
        result.checksum_errors, result.checksum_started_us, now, checksum_failure_us);
    if (!startup && !checksum_failure_us && uart_failed(uart_instance))
        result.error |= TORQUE_SENSOR_TRANSPORT;
    if (result.error)
        result.valid = false;
    return result;
}

PLATFORM_RAMFUNC TorqueSensorSnapshot torque_sensor_sample(uint32_t now) {
    return sample_status(now, false);
}

PLATFORM_RAMFUNC TorqueSensorSnapshot torque_sensor_sample_and_take_errors(uint32_t now,
                                                                           uint32_t *errors) {
    const TorqueSensorSnapshot snapshot = sample_status(now, true);
    if (errors)
        *errors = snapshot.error | snapshot.events;
    return snapshot;
}

PLATFORM_RAMFUNC uint32_t torque_sensor_take_errors(uint32_t now) {
    const TorqueSensorSnapshot snapshot = sample_status(now, true);
    return snapshot.error | snapshot.events;
}

DriverStatistics torque_sensor_statistics(uint32_t now) {
    if (!ready)
        return (DriverStatistics){0};
    const uint32_t interrupts = platform_irq_save();
    const TorqueSensorSnapshot sample = torque_sensor_snapshot(&sensor, now);
    DriverStatistics stats = sensor.statistics;
    const uint8_t model = sensor.config.model;
    const uint32_t period_us = sensor.driver->sample_period_us;
    const uint32_t err = sensor.error;
    platform_irq_restore(interrupts);
    stats.flags = DRIVER_PRESENT | (sample.received ? DRIVER_RECEIVED : 0u) |
                  (sample.valid ? DRIVER_VALID : 0u) | ((uint32_t)model << 8);
    stats.last_valid_age_us = sample.received ? now - sample.sample_us : 0u;
    if (period_us) {
        stats.flags |= DRIVER_RESPONSE_COUNT | DRIVER_ESTIMATED_LOSS;
        stats.device_status |= period_us << 16;
    }
    if (model == TORQUE_SENSOR_SMH) {
        stats.flags |= DRIVER_DEVICE_STATUS;
        if (sample.diagnostic_valid)
            stats.flags |= DRIVER_STATUS_RECEIVED;
        stats.device_status |=
            sample.diagnostic_status | ((err & 0x100u) ? (err & 0xffu) << 8 : 0u);
    }
    return stats;
}
