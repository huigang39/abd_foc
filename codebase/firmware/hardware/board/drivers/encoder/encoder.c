#include "encoder.h"

#include "uart.h"
#include "platform_port.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

#define ENCODER_TAU 6.28318530717958647692f
#define ENCODER_TIME_HALF UINT32_C(0x80000000)

_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "encoder snapshot publication must be lock-free");

static bool interval_valid(uint32_t value) {
    return value > 0u && value < ENCODER_TIME_HALF;
}

static bool includes(uint8_t start, uint8_t index) {
    return index >= start && index < (unsigned)start + 3u;
}

static bool config_valid(const EncoderConfig *encoder_config) {
    if (encoder_config == NULL)
        return false;
    const bool dual = encoder_config->output_offset != 0u;
    if (encoder_config != NULL && encoder_config->output_offset != 0u && !encoder_driver.dual_axis)
        return false;
    if (encoder_config == NULL || encoder_config->frame_bytes < 9u ||
        encoder_config->frame_bytes > ENCODER_MAX_FRAME_BYTES ||
        encoder_config->motor_offset == 0u || encoder_config->header_offset > 1u ||
        (unsigned)encoder_config->motor_offset + 3u >= encoder_config->frame_bytes ||
        (dual && ((unsigned)encoder_config->output_offset + 3u >= encoder_config->frame_bytes ||
                  includes(encoder_config->motor_offset, encoder_config->output_offset) ||
                  includes(encoder_config->output_offset, encoder_config->motor_offset))) ||
        encoder_config->status_offset == 0u ||
        encoder_config->status_offset >= encoder_config->frame_bytes - 1u ||
        includes(encoder_config->motor_offset, encoder_config->status_offset) ||
        (dual && includes(encoder_config->output_offset, encoder_config->status_offset)) ||
        encoder_config->checksum_start >= encoder_config->frame_bytes - 1u ||
        (encoder_config->status_expected & (uint8_t)~encoder_config->status_mask) != 0u ||
        encoder_config->motor_counts_per_rev == 0u ||
        encoder_config->motor_counts_per_rev > UINT32_C(0x1000000) ||
        (dual && encoder_config->output_counts_per_rev == 0u) ||
        encoder_config->output_counts_per_rev > UINT32_C(0x1000000) ||
        !isfinite(encoder_config->motor_scale_rad) || encoder_config->motor_scale_rad == 0.0f ||
        !isfinite(encoder_config->output_scale_rad) ||
        (dual && encoder_config->output_scale_rad == 0.0f) ||
        !isfinite(encoder_config->motor_offset_rad) ||
        !isfinite(encoder_config->output_offset_rad) ||
        !interval_valid(encoder_config->request_period_us) ||
        !interval_valid(encoder_config->response_timeout_us) ||
        !interval_valid(encoder_config->motor_fresh_timeout_us) ||
        !interval_valid(encoder_config->output_fresh_timeout_us) ||
        encoder_config->startup_delay_us >= ENCODER_TIME_HALF ||
        encoder_config->checksum_failure_us >= ENCODER_TIME_HALF)
        return false;
    return isfinite((float)(encoder_config->motor_counts_per_rev - 1u) *
                        encoder_config->motor_scale_rad +
                    encoder_config->motor_offset_rad) &&
           (!dual || isfinite((float)(encoder_config->output_counts_per_rev - 1u) *
                                  encoder_config->output_scale_rad +
                              encoder_config->output_offset_rad));
}

bool encoder_init(EncoderState *encoder_state, const EncoderConfig *config, uint32_t now_us) {
    if (encoder_state == NULL)
        return false;
    EncoderConfig requested = {0};
    if (config != NULL)
        requested = *config;
    memset(encoder_state, 0, sizeof(*encoder_state));
    atomic_init(&encoder_state->published_index, 0u);
    atomic_init(&encoder_state->pending_errors, 0u);
    if (!config_valid(&requested))
        return false;
    encoder_state->config = requested;
    encoder_state->boot_us = now_us;
    encoder_state->configured = true;
    return true;
}

static void publish(EncoderState *encoder_state, EncoderSnapshot value) {
    const unsigned index =
        atomic_load_explicit(&encoder_state->published_index, memory_order_relaxed) ^ 1u;
    encoder_state->published[index] = value;
    atomic_store_explicit(&encoder_state->published_index, index, memory_order_release);
}

static void invalidate(EncoderState *encoder_state, uint32_t error) {
    if (encoder_state == NULL || !encoder_state->configured)
        return;
    EncoderSnapshot value = encoder_state->published[atomic_load_explicit(
        &encoder_state->published_index, memory_order_relaxed)];
    value.motor_valid = value.output_valid = false;
    value.motor_errors = error;
    value.output_errors = encoder_state->config.output_offset ? error : 0u;
    publish(encoder_state, value);
    atomic_fetch_or_explicit(&encoder_state->pending_errors, error, memory_order_release);
}

static void check_failure(EncoderState *state, uint32_t now_us) {
    const EncoderSnapshot value =
        state->published[atomic_load_explicit(&state->published_index, memory_order_relaxed)];
    if (value.checksum_failing &&
        (uint32_t)(now_us - value.checksum_started_us) >= state->config.checksum_failure_us &&
        !(value.motor_errors & ENCODER_CHECKSUM))
        invalidate(state, ENCODER_CHECKSUM);
}

static void receive_error(EncoderState *encoder_state, uint32_t now_us, bool frame_error) {
    if (frame_error && !encoder_state->response_invalid)
        driver_count(&encoder_state->statistics.checksum_failures);
    EncoderSnapshot value = encoder_state->published[atomic_load_explicit(
        &encoder_state->published_index, memory_order_relaxed)];
    if (!value.checksum_failing) {
        value.checksum_started_us = now_us;
        value.checksum_failing = true;
        publish(encoder_state, value);
    }
    check_failure(encoder_state, now_us);
    encoder_state->response_invalid = true;
}

void encoder_transport_error(EncoderState *encoder_state) {
    if (encoder_state == NULL || !encoder_state->configured)
        return;

    encoder_state->waiting = false;
    encoder_state->used = 0u;
}

EncoderSnapshot encoder_snapshot(const EncoderState *encoder_state, uint32_t now_us) {
    if (encoder_state == NULL || !encoder_state->configured)
        return (EncoderSnapshot){0};
    EncoderSnapshot value = encoder_state->published[atomic_load_explicit(
        &encoder_state->published_index, memory_order_acquire)];

    if (value.checksum_failing && (uint32_t)(now_us - value.checksum_started_us) >=
                                      encoder_state->config.checksum_failure_us) {
        value.motor_valid = value.output_valid = false;
        value.motor_errors |= ENCODER_CHECKSUM;
        if (encoder_state->config.output_offset)
            value.output_errors |= ENCODER_CHECKSUM;
    }

    const uint32_t startup_age = now_us - encoder_state->boot_us;
    if (!value.received && startup_age < encoder_state->config.startup_delay_us)
        return value;
    const uint32_t age = value.received ? now_us - value.sample_us
                                        : startup_age - encoder_state->config.startup_delay_us;
    if (age > encoder_state->config.motor_fresh_timeout_us || age >= ENCODER_TIME_HALF) {
        value.motor_valid = false;
        value.motor_errors |= ENCODER_TIMEOUT;
    }
    if (encoder_state->config.output_offset &&
        (age > encoder_state->config.output_fresh_timeout_us || age >= ENCODER_TIME_HALF)) {
        value.output_valid = false;
        value.output_errors |= ENCODER_TIMEOUT;
    }
    return value;
}

bool encoder_poll(EncoderState *encoder_state, uint32_t now_us, uint8_t *request) {
    if (encoder_state == NULL || !encoder_state->configured || request == NULL)
        return false;
    check_failure(encoder_state, now_us);
    const EncoderSnapshot sample = encoder_snapshot(encoder_state, now_us);
    const uint32_t since_boot = now_us - encoder_state->boot_us;
    const bool timeout = sample.received ? (uint32_t)(now_us - sample.sample_us) >
                                               encoder_state->config.motor_fresh_timeout_us
                                         : since_boot >= encoder_state->config.startup_delay_us &&
                                               since_boot - encoder_state->config.startup_delay_us >
                                                   encoder_state->config.motor_fresh_timeout_us;
    if (timeout && !encoder_state->timeout_active)
        driver_count(&encoder_state->statistics.timeout_events);
    encoder_state->timeout_active = timeout;
    if (!encoder_state->started) {
        const uint32_t age = now_us - encoder_state->boot_us;
        if (age >= ENCODER_TIME_HALF || age < encoder_state->config.startup_delay_us)
            return false;
        encoder_state->started = true;
    }
    if (encoder_state->waiting) {
        const uint32_t age = now_us - encoder_state->request_us;
        if (age <= encoder_state->config.response_timeout_us && age < ENCODER_TIME_HALF)
            return false;
        if (!encoder_state->response_invalid)
            driver_count(&encoder_state->statistics.missing_responses);
        encoder_transport_error(encoder_state);
    }
    if (encoder_state->requested) {
        const uint32_t age = now_us - encoder_state->request_us;
        if (age >= ENCODER_TIME_HALF) {
            encoder_transport_error(encoder_state);
            return false;
        }
        if (age < encoder_state->config.request_period_us)
            return false;
    }
    encoder_state->request_us = now_us;
    encoder_state->requested = encoder_state->waiting = true;
    encoder_state->response_invalid = false;
    encoder_state->used = 0u;
    *request = encoder_state->config.request_byte;
    return true;
}

static uint32_t read_le24(const uint8_t *bytes) {
    return (uint32_t)bytes[0] | ((uint32_t)bytes[1] << 8) | ((uint32_t)bytes[2] << 16);
}

static float angle(uint32_t count, float scale, float offset) {
    const float phase = fmodf((float)count * scale + offset, ENCODER_TAU);
    return phase < 0.0f ? phase + ENCODER_TAU : phase;
}

void encoder_receive(EncoderState *encoder_state, uint8_t byte, uint32_t now_us) {
    if (encoder_state == NULL || !encoder_state->configured || !encoder_state->waiting)
        return;
    const uint32_t age = now_us - encoder_state->request_us;
    if (age > encoder_state->config.response_timeout_us || age >= ENCODER_TIME_HALF) {
        if (!encoder_state->response_invalid)
            driver_count(&encoder_state->statistics.missing_responses);
        encoder_transport_error(encoder_state);
        return;
    }
    encoder_state->frame[encoder_state->used++] = byte;
    if (encoder_state->used < encoder_state->config.frame_bytes)
        return;
    uint8_t checksum = 0u;
    for (unsigned i = encoder_state->config.checksum_start; i < encoder_state->config.frame_bytes;
         ++i)
        checksum ^= encoder_state->frame[i];
    if (encoder_state->frame[encoder_state->config.header_offset] !=
            encoder_state->config.header_byte ||
        checksum != 0u) {
        receive_error(encoder_state, now_us, true);
        --encoder_state->used;
        memmove(encoder_state->frame, encoder_state->frame + 1, encoder_state->used);
        return;
    }
    const uint32_t motor = read_le24(encoder_state->frame + encoder_state->config.motor_offset);
    const bool dual = encoder_state->config.output_offset != 0u;
    const uint32_t output =
        dual ? read_le24(encoder_state->frame + encoder_state->config.output_offset) : 0u;
    if ((encoder_state->frame[encoder_state->config.status_offset] &
         encoder_state->config.status_mask) != encoder_state->config.status_expected ||
        motor >= encoder_state->config.motor_counts_per_rev ||
        (dual && output >= encoder_state->config.output_counts_per_rev)) {
        receive_error(encoder_state, now_us, true);
        encoder_state->waiting = false;
        encoder_state->used = 0u;
        return;
    }
    const unsigned index =
        atomic_load_explicit(&encoder_state->published_index, memory_order_relaxed);
    EncoderSnapshot value = {
        .motor_angle_rad = angle(
            motor, encoder_state->config.motor_scale_rad, encoder_state->config.motor_offset_rad),
        .output_angle_rad = angle(output,
                                  encoder_state->config.output_scale_rad,
                                  encoder_state->config.output_offset_rad),
        .motor_count = motor,
        .output_count = output,
        .sample_us = encoder_state->request_us,
        .received_us = now_us,
        .sequence = encoder_state->published[index].sequence + 1u,
        .device_status = encoder_state->frame[encoder_state->config.status_offset],
        .motor_valid = true,
        .received = true,
        .output_valid = dual,
    };
    if (!isfinite(value.motor_angle_rad) || !isfinite(value.output_angle_rad)) {
        receive_error(encoder_state, now_us, true);
        encoder_state->waiting = false;
        encoder_state->used = 0u;
        return;
    }
    if (encoder_driver.status_errors != NULL) {
        value.motor_errors =
            encoder_driver.status_errors(&encoder_state->config, value.device_status);

        atomic_fetch_or_explicit(
            &encoder_state->pending_errors, value.motor_errors, memory_order_release);
    }
    check_failure(encoder_state, now_us);
    const EncoderSnapshot previous = encoder_snapshot(encoder_state, now_us);
    atomic_fetch_or_explicit(&encoder_state->pending_errors,
                             previous.motor_errors | previous.output_errors,
                             memory_order_release);
    publish(encoder_state, value);
    driver_count(&encoder_state->statistics.valid_frames);
    encoder_state->timeout_active = false;
    encoder_state->waiting = false;
    encoder_state->used = 0u;
}

static EncoderState cell;
static uint8_t uart_instance;
static bool uart_ready;
static bool calibration_owned;
static bool calibration_handoff;
static bool sync_driven;
static uint32_t calibration_handoff_us;

static bool received(void *context, uint8_t byte, uint32_t now_us) {
    if (calibration_owned)
        return false;
    encoder_receive(context, byte, now_us);
    return true;
}

static void resume_sampling(uint32_t now_us) {
    uart_cancel(uart_instance);
    uart_recover(uart_instance);
    const uint32_t interrupt_state = platform_irq_save();
    const DriverStatistics statistics = cell.statistics;
    const EncoderConfig config = cell.config;
    encoder_init(&cell, &config, now_us);
    cell.statistics = statistics;
    cell.started = true;
    platform_irq_restore(interrupt_state);
    calibration_owned = false;
    calibration_handoff = false;
    sync_driven = false;
}

void encoder_resume(uint32_t now_us) {
    if (!uart_ready || calibration_owned)
        return;
    const uint32_t interrupt_state = platform_irq_save();
    const EncoderSnapshot previous = cell.published[atomic_load_explicit(
        &cell.published_index, memory_order_relaxed)];
    const uint32_t pending = atomic_load_explicit(&cell.pending_errors, memory_order_relaxed);
    if (cell.waiting && !cell.response_invalid)
        driver_count(&cell.statistics.missing_responses);
    resume_sampling(now_us - cell.config.startup_delay_us);
    cell.published[0].sequence = cell.published[1].sequence = previous.sequence;
    atomic_store_explicit(&cell.pending_errors, pending, memory_order_release);
    platform_irq_restore(interrupt_state);
}

bool encoder_calibration_start(uint8_t target, uint32_t now_us) {
    if (!uart_ready || calibration_owned || target > 2u || !encoder_driver.calibration_start ||
        !encoder_driver.calibration_service || !encoder_driver.calibration_status ||
        !encoder_driver.calibration_cancel)
        return false;
    uart_cancel(uart_instance);
    uart_recover(uart_instance);
    calibration_owned = encoder_driver.calibration_start(target, now_us);
    calibration_handoff = calibration_owned;
    calibration_handoff_us = now_us;
    return calibration_owned;
}

void encoder_calibration_cancel(void) {
    if (encoder_driver.calibration_cancel)
        encoder_driver.calibration_cancel();
}

EncoderCalibrationStatus encoder_calibration_status(void) {
    return encoder_driver.calibration_status ? encoder_driver.calibration_status()
                                             : (EncoderCalibrationStatus){0};
}

bool encoder_start(const EncoderConfig *config,
                   const UartConfig *uart,
                   uint32_t kernel_hz,
                   uint32_t now_us) {
    uart_ready = false;
    sync_driven = false;
    if (!encoder_init(&cell, config, now_us) || uart == NULL || uart->baud == 0u ||
        !uart_start(uart, kernel_hz))
        return false;
    uart_instance = uart->instance;
    uart_ready = true;
    return uart_set_receiver(uart_instance, received, &cell);
}

void encoder_service(uint32_t now_us) {
    if (!uart_ready)
        return;
    if (calibration_owned) {
        if (calibration_handoff) {
            if (!encoder_driver.calibration_status().active) {
                resume_sampling(now_us);
            } else if (now_us - calibration_handoff_us >= 1000u) {
                uart_recover(uart_instance);
                calibration_handoff = false;
            }
            return;
        }
        encoder_driver.calibration_service(uart_instance, now_us);
        if (!encoder_driver.calibration_status().active)
            resume_sampling(now_us);
        return;
    }
    if (sync_driven)
        return;
    const uint32_t interrupt_state = platform_irq_save();
    uart_service(uart_instance, now_us);
    uint8_t bytes[16u];
    uint32_t received_us[16u];
    for (unsigned batch = 0; batch < 32u; ++batch) {
        if (uart_failed(uart_instance)) {
            driver_count(&cell.statistics.uart_errors);
            receive_error(&cell, now_us, false);
            cell.waiting = false;
            cell.used = 0u;
            uart_recover(uart_instance);
            platform_irq_restore(interrupt_state);
            return;
        }
        const size_t received = uart_read_timed(uart_instance, bytes, received_us, sizeof bytes);
        for (size_t index = 0; index < received; ++index) {
            encoder_receive(&cell, bytes[index], received_us[index]);
            if (received_us[index] - now_us < 0x80000000u)
                now_us = received_us[index];
        }
        if (received < sizeof bytes)
            break;
    }
    if (uart_failed(uart_instance)) {
        driver_count(&cell.statistics.uart_errors);
        receive_error(&cell, now_us, false);
        cell.waiting = false;
        cell.used = 0u;
        uart_recover(uart_instance);
        platform_irq_restore(interrupt_state);
        return;
    }
    uart_service(uart_instance, now_us);
    if (uart_busy(uart_instance)) {
        platform_irq_restore(interrupt_state);
        return;
    }
    uint8_t request;
    if (encoder_poll(&cell, now_us, &request)) {
        if (!uart_send(uart_instance, &request, 1u, now_us))
            encoder_transport_error(&cell);
        uart_service(uart_instance, now_us);
    }
    platform_irq_restore(interrupt_state);
}

void encoder_control_step(uint32_t now_us) {
    if (!uart_ready || calibration_owned)
        return;
    sync_driven = true;
    const uint32_t interrupt_state = platform_irq_save();
    uart_service(uart_instance, now_us);
    if (uart_failed(uart_instance)) {
        driver_count(&cell.statistics.uart_errors);
        receive_error(&cell, now_us, false);
        cell.waiting = false;
        cell.used = 0u;
        uart_recover(uart_instance);
        platform_irq_restore(interrupt_state);
        return;
    }
    if (!uart_busy(uart_instance)) {
        const uint32_t effective_now =
            cell.requested && !cell.waiting &&
                    (uint32_t)(now_us - cell.request_us) < ENCODER_TIME_HALF
                ? now_us + 4u
                : now_us;
        uint8_t request;
        if (encoder_poll(&cell, effective_now, &request)) {
            cell.request_us = now_us;
            if (!uart_submit(uart_instance, &request, 1u, now_us, 2000u))
                encoder_transport_error(&cell);
        }
    }
    platform_irq_restore(interrupt_state);
}

EncoderSnapshot encoder_sample(uint32_t now_us) {
    if (!uart_ready)
        return (EncoderSnapshot){0};
    EncoderSnapshot snapshot = encoder_snapshot(&cell, now_us);

    const uint32_t pending =
        atomic_exchange_explicit(&cell.pending_errors, 0u, memory_order_acquire);
    snapshot.motor_errors |= pending;
    if (cell.config.output_offset)
        snapshot.output_errors |= pending;
    if (!cell.config.checksum_failure_us && uart_failed(uart_instance)) {
        snapshot.motor_valid = snapshot.output_valid = false;
        snapshot.motor_errors |= ENCODER_CHECKSUM;
        if (cell.config.output_offset)
            snapshot.output_errors |= ENCODER_CHECKSUM;
    }
    return snapshot;
}

DriverStatistics encoder_statistics(uint32_t now_us) {
    if (!uart_ready)
        return (DriverStatistics){0};
    const EncoderSnapshot sample = encoder_snapshot(&cell, now_us);
    DriverStatistics stats = cell.statistics;
    stats.flags = DRIVER_PRESENT | DRIVER_RESPONSE_COUNT |
                  (sample.received ? DRIVER_RECEIVED : 0u) |
                  (sample.motor_valid ? DRIVER_VALID : 0u);
    if (encoder_driver.vendor)
        stats.flags |= (strcmp(encoder_driver.vendor, "gw") == 0   ? 1u
                        : strcmp(encoder_driver.vendor, "jg") == 0 ? 2u
                                                                   : 0u)
                       << 8;
    if ((stats.flags >> 8) == 1u && cell.config.request_byte == 0x3bu) {
        stats.flags |= DRIVER_DEVICE_STATUS;
        if (sample.received)
            stats.flags |= DRIVER_STATUS_RECEIVED;
    }
    stats.last_valid_age_us = sample.received ? now_us - sample.sample_us : 0u;
    stats.device_status = sample.device_status;
    return stats;
}
