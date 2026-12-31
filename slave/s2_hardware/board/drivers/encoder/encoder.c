#include "encoder.h"

#include "uart.h"
#include "math_constants.h"
#include "platform.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

#define ENCODER_TIME_HALF UINT32_C(0x80000000)

_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "encoder snapshot publication must be lock-free");

static bool interval_valid(uint32_t value) {
    return value > 0u && value < ENCODER_TIME_HALF;
}

static bool includes(uint8_t start, uint8_t index) {
    return index >= start && index < (unsigned)start + 3u;
}

static const EncoderDriver *driver_for(uint8_t model) {
    return model < encoder_driver_count ? encoder_drivers[model] : NULL;
}

PLATFORM_RAMFUNC static bool is_gw_packed(const EncoderConfig *encoder_config) {
    return encoder_config != NULL && encoder_config->model == ENCODER_MODEL_GW &&
           encoder_config->request_byte == 0x9au && encoder_config->header_byte == 0x9au &&
           encoder_config->header_offset == 0u && encoder_config->frame_bytes == 10u &&
           encoder_config->motor_offset == 1u && encoder_config->output_offset == 3u &&
           encoder_config->status_offset == 8u;
}

static bool config_valid(const EncoderConfig *encoder_config) {
    if (encoder_config == NULL)
        return false;
    const EncoderDriver *driver = driver_for(encoder_config->model);
    const bool dual = encoder_config->output_offset != 0u;
    const bool packed = is_gw_packed(encoder_config);
    const uint32_t max_counts = packed ? UINT32_C(0x100000) : UINT32_C(0x1000000);
    if (driver == NULL || (dual && !driver->dual_axis))
        return false;
    if (encoder_config->frame_bytes < 8u || encoder_config->frame_bytes > ENCODER_MAX_FRAME_BYTES ||
        encoder_config->motor_offset == 0u || encoder_config->header_offset > 1u ||
        (unsigned)encoder_config->motor_offset + 3u >= encoder_config->frame_bytes ||
        (dual &&
         ((unsigned)encoder_config->output_offset + 3u >= encoder_config->frame_bytes ||
          (!packed && (includes(encoder_config->motor_offset, encoder_config->output_offset) ||
                       includes(encoder_config->output_offset, encoder_config->motor_offset))))) ||
        encoder_config->status_offset == 0u ||
        encoder_config->status_offset >= encoder_config->frame_bytes - 1u ||
        includes(encoder_config->motor_offset, encoder_config->status_offset) ||
        (dual && includes(encoder_config->output_offset, encoder_config->status_offset)) ||
        encoder_config->checksum_start >= encoder_config->frame_bytes - 1u ||
        (encoder_config->status_expected & (uint8_t)~encoder_config->status_mask) != 0u ||
        encoder_config->motor_counts_per_rev == 0u ||
        encoder_config->motor_counts_per_rev > max_counts ||
        (dual && encoder_config->output_counts_per_rev == 0u) ||
        encoder_config->output_counts_per_rev > max_counts ||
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
    encoder_state->driver = driver_for(requested.model);
    encoder_state->boot_us = now_us;
    encoder_state->configured = true;
    return true;
}

PLATFORM_RAMFUNC static void publish(EncoderState *encoder_state, EncoderSnapshot value) {
    const unsigned index =
        atomic_load_explicit(&encoder_state->published_index, memory_order_relaxed) ^ 1u;
    encoder_state->published[index] = value;
    atomic_store_explicit(&encoder_state->published_index, index, memory_order_release);
}

PLATFORM_RAMFUNC static void invalidate(EncoderState *encoder_state, uint32_t error) {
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

PLATFORM_RAMFUNC static void check_failure(EncoderState *state, uint32_t now_us) {
    const EncoderSnapshot value =
        state->published[atomic_load_explicit(&state->published_index, memory_order_relaxed)];
    if (value.checksum_failing &&
        (uint32_t)(now_us - value.checksum_started_us) >= state->config.checksum_failure_us &&
        !(value.motor_errors & ENCODER_CHECKSUM))
        invalidate(state, ENCODER_CHECKSUM);
}

PLATFORM_RAMFUNC static void
receive_error(EncoderState *encoder_state, uint32_t now_us, bool frame_error) {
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

PLATFORM_RAMFUNC void encoder_transport_error(EncoderState *encoder_state) {
    if (encoder_state == NULL || !encoder_state->configured)
        return;

    encoder_state->waiting = false;
    encoder_state->used = 0u;
}

PLATFORM_RAMFUNC EncoderSnapshot encoder_snapshot(const EncoderState *encoder_state,
                                                  uint32_t now_us) {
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

PLATFORM_RAMFUNC bool encoder_poll(EncoderState *encoder_state, uint32_t now_us, uint8_t *request) {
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

PLATFORM_RAMFUNC static uint32_t read_le24(const uint8_t *bytes) {
    return (uint32_t)bytes[0] | ((uint32_t)bytes[1] << 8) | ((uint32_t)bytes[2] << 16);
}

PLATFORM_RAMFUNC static float angle(uint32_t count, float scale, float offset) {
    static const float tau_hi = 6.283203125f;
    static const float tau_lo = -1.78178204135e-5f;
    float phase = (float)count * scale + offset;
    if (!isfinite(phase))
        return NAN;
    if (phase < 0.0f || phase >= MATH_TAU) {
        if (fabsf(phase) < 131072.0f) {
            const int32_t turns = (int32_t)(phase * MATH_INV_TAU);
            const float tf = (float)turns;
            phase = (phase - tf * tau_hi) - tf * tau_lo;
        } else {
            phase = fmodf(phase, MATH_TAU);
        }
        if (phase < 0.0f)
            phase += MATH_TAU;
        if (phase >= MATH_TAU || phase < 0.0f)
            phase = 0.0f;
    }
    return phase;
}

PLATFORM_RAMFUNC void encoder_receive(EncoderState *encoder_state, uint8_t byte, uint32_t now_us) {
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
    const bool dual = encoder_state->config.output_offset != 0u;
    uint32_t motor;
    uint32_t output;
    if (is_gw_packed(&encoder_state->config)) {
        motor = (uint32_t)encoder_state->frame[1] | ((uint32_t)encoder_state->frame[2] << 8) |
                (((uint32_t)(encoder_state->frame[3] >> 4)) << 16);
        output = (uint32_t)(encoder_state->frame[3] & 0x0fu) |
                 ((uint32_t)encoder_state->frame[4] << 4) |
                 ((uint32_t)encoder_state->frame[5] << 12);
    } else {
        motor = read_le24(encoder_state->frame + encoder_state->config.motor_offset);
        output = dual ? read_le24(encoder_state->frame + encoder_state->config.output_offset) : 0u;
    }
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
    if (encoder_state->driver != NULL && encoder_state->driver->status_errors != NULL) {
        value.motor_errors =
            encoder_state->driver->status_errors(&encoder_state->config, value.device_status);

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
static volatile bool calibration_owned;
static bool calibration_handoff;
static _Atomic bool sync_driven;
static uint32_t calibration_handoff_us;

PLATFORM_RAMFUNC static bool received(void *context, uint8_t byte, uint32_t now_us) {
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
    const EncoderSnapshot previous =
        cell.published[atomic_load_explicit(&cell.published_index, memory_order_relaxed)];
    const uint32_t pending = atomic_load_explicit(&cell.pending_errors, memory_order_relaxed);
    if (cell.waiting && !cell.response_invalid)
        driver_count(&cell.statistics.missing_responses);
    resume_sampling(now_us - cell.config.startup_delay_us);
    cell.published[0].sequence = cell.published[1].sequence = previous.sequence;
    atomic_store_explicit(&cell.pending_errors, pending, memory_order_release);
    platform_irq_restore(interrupt_state);
}

bool encoder_calibration_start(uint8_t target, uint32_t now_us) {
    const EncoderDriver *driver = cell.driver;
    if (!uart_ready || calibration_owned || target > 2u || !driver || !driver->calibration_start ||
        !driver->calibration_service || !driver->calibration_status || !driver->calibration_cancel)
        return false;
    const uint32_t irq_state = platform_irq_save();
    calibration_owned = true;
    cell.waiting = false;
    cell.used = 0u;
    platform_irq_restore(irq_state);
    uart_cancel(uart_instance);
    uart_recover(uart_instance);
    const bool started = driver->calibration_start(target, now_us);
    if (!started) {
        calibration_owned = false;
        return false;
    }
    calibration_handoff = true;
    calibration_handoff_us = now_us;
    return true;
}

void encoder_calibration_cancel(void) {
    if (cell.driver && cell.driver->calibration_cancel)
        cell.driver->calibration_cancel();
}

EncoderCalibrationStatus encoder_calibration_status(void) {
    if (!cell.driver || !cell.driver->calibration_status)
        return (EncoderCalibrationStatus){0};
    EncoderCalibrationStatus status = cell.driver->calibration_status();
    status.report.motor_counts_per_rev = cell.config.motor_counts_per_rev;
    status.report.output_counts_per_rev = cell.config.output_counts_per_rev;
    return status;
}

bool encoder_start(const EncoderConfig *config,
                   const UartConfig *uart,
                   uint32_t kernel_hz,
                   uint32_t now_us) {
    uart_ready = false;
    atomic_store_explicit(&sync_driven, false, memory_order_release);
    if (!encoder_init(&cell, config, now_us) || uart == NULL || uart->baud == 0u ||
        !uart_start(uart, kernel_hz))
        return false;
    if (cell.driver && cell.driver->set_calibration_limits)
        cell.driver->set_calibration_limits(cell.config.calibration_query_us,
                                            cell.config.calibration_tx_us,
                                            cell.config.calibration_single_us,
                                            cell.config.calibration_both_us);
    uart_instance = uart->instance;
    uart_ready = true;
    return uart_set_receiver(uart_instance, received, &cell);
}

void encoder_service(uint32_t now_us) {
    if (!uart_ready)
        return;
    if (calibration_owned) {
        if (!cell.driver || !cell.driver->calibration_status || !cell.driver->calibration_service) {
            resume_sampling(now_us);
            return;
        }
        if (calibration_handoff) {
            if (!cell.driver->calibration_status().active) {
                resume_sampling(now_us);
            } else if (now_us - calibration_handoff_us >= 1000u) {
                uart_recover(uart_instance);
                calibration_handoff = false;
            }
            return;
        }
        cell.driver->calibration_service(uart_instance, now_us);
        if (!cell.driver->calibration_status().active)
            resume_sampling(now_us);
        return;
    }
    if (atomic_load_explicit(&sync_driven, memory_order_acquire))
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

PLATFORM_RAMFUNC void encoder_control_step(uint32_t now_us) {
    if (!uart_ready || calibration_owned)
        return;
    if (!atomic_load_explicit(&sync_driven, memory_order_relaxed))
        atomic_store_explicit(&sync_driven, true, memory_order_release);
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

PLATFORM_RAMFUNC EncoderSnapshot encoder_sample(uint32_t now_us) {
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
    if (cell.driver && cell.driver->vendor)
        stats.flags |= (strcmp(cell.driver->vendor, "gw") == 0   ? 1u
                        : strcmp(cell.driver->vendor, "jg") == 0 ? 2u
                                                                 : 0u)
                       << 8;
    if ((stats.flags >> 8) == 1u && cell.config.request_byte == 0x3bu) {
        stats.flags |= DRIVER_DEVICE_STATUS;
        if (sample.received)
            stats.flags |= DRIVER_STATUS_RECEIVED;
    }
    stats.last_valid_age_us = sample.received ? now_us - sample.sample_us : 0u;
    stats.device_status = sample.device_status;
    if (cell.config.request_period_us <= UINT16_MAX)
        stats.device_status |= cell.config.request_period_us << 16;
    return stats;
}
