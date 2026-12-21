#include "hardware_runtime.h"
#include "hardware_service.h"
#include "current_client.h"
#include "board_peripherals.h"
#include "encoder.h"
#include "torque_sensor.h"
#include "fault_flags.h"
#include "platform.h"

extern const EncoderConfig encoder_config;
extern const UartConfig encoder_uart;

static CurrentClient current_client;
static HardwareService hardware_service;
static HardwareRuntimeConfig configuration;
static void (*current_notify)(void *);
static void *current_context;
static volatile uint32_t completed_frames;
static uint32_t fed_frame;
static bool initialized, sampling_started;
static volatile bool started;
static volatile uint32_t foc_latest_ticks, foc_maximum_ticks, foc_samples, foc_overruns;
static volatile uint32_t foc_window_max_ticks, foc_window_count;
static volatile uint64_t foc_window_sum_ticks;
static volatile uint32_t foc_window_started_us;
static volatile uint32_t foc_reset_sequence;
static uint32_t foc_snapshot_reset_sequence;
static FocTiming foc_snapshot;
static bool foc_timeout;

bool hardware_runtime_set_current_executor(CurrentExecutor execute) {
    if (!initialized || started)
        return false;
    current_client.execute = execute;
    return true;
}

PLATFORM_RAMFUNC void board_control_timing(uint32_t started_ticks) {
    if (!started)
        return;
    const uint32_t elapsed = platform_counter_read() - started_ticks;
    if (elapsed >= 0x80000000u)
        return;
    foc_latest_ticks = elapsed;
    if (elapsed > foc_maximum_ticks)
        foc_maximum_ticks = elapsed;
    if (elapsed > foc_window_max_ticks)
        foc_window_max_ticks = elapsed;
    if (foc_samples != UINT32_MAX)
        ++foc_samples;
    if (elapsed > foc_snapshot.budget_ticks && foc_overruns != UINT32_MAX)
        ++foc_overruns;
    if (configuration.foc_budget_us && elapsed > foc_snapshot.budget_ticks) {
        foc_timeout = true;
        if (!(configuration.fault_ignore_mask & FAULT_TIMING)) {
            const DriveOutput *output = &current_client.feedback.response.sample.output;
            if (output->gate_enabled && output->offset_ready &&
                fault_requests_brake(output->faults | FAULT_TIMING,
                                     configuration.fault_brake_mask)) {
                const float duty[3] = {0, 0, 0};
                board_apply(duty, true, true);
            } else {
                board_gate_off();
            }
        }
    }
    if (foc_window_count != UINT32_MAX) {
        ++foc_window_count;
        foc_window_sum_ticks += elapsed;
    }
}

static FocTiming foc_statistics(void *context, uint32_t now_us) {
    (void)context;
    uint64_t sum = 0;
    uint32_t count = 0;
    const uint32_t key = platform_irq_save();
    if (foc_snapshot_reset_sequence != foc_reset_sequence) {
        foc_snapshot_reset_sequence = foc_reset_sequence;
        foc_snapshot.window_max_ticks = 0;
        foc_snapshot.average_ticks = 0;
    }
    foc_snapshot.latest_ticks = foc_latest_ticks;
    foc_snapshot.maximum_ticks = foc_maximum_ticks;
    foc_snapshot.samples = foc_samples;
    foc_snapshot.overruns = foc_overruns;
    if (now_us - foc_window_started_us >= 1000000u && foc_window_count) {
        foc_snapshot.window_max_ticks = foc_window_max_ticks;
        sum = foc_window_sum_ticks;
        count = foc_window_count;
        foc_window_sum_ticks = 0;
        foc_window_count = foc_window_max_ticks = 0;
        foc_window_started_us = now_us;
    }
    platform_irq_restore(key);
    if (count) {
        const uint64_t average = sum / count;
        foc_snapshot.average_ticks = average > UINT32_MAX ? UINT32_MAX : (uint32_t)average;
    }
    return foc_snapshot;
}

static bool calibration_start(void *context, uint8_t target, uint32_t now_us) {
    (void)context;
    encoder_service(now_us);
    return encoder_calibration_start(target, now_us);
}

static void calibration_cancel(void *context) {
    (void)context;
    encoder_calibration_cancel();
}

static HardwareCalibration calibration_status(void *context) {
    (void)context;
    const EncoderCalibrationStatus status = encoder_calibration_status();
    return (HardwareCalibration){.flags = (status.active ? HARDWARE_CALIBRATION_ACTIVE : 0u) |
                                          (status.completed ? HARDWARE_CALIBRATION_COMPLETED : 0u) |
                                          (status.failed ? HARDWARE_CALIBRATION_FAILED : 0u),
                                 .progress = status.progress | ((uint32_t)status.stage << 16) |
                                             ((uint32_t)status.error << 24)};
}

static DriverStatistics encoder_counters(void *context, uint32_t now_us) {
    (void)context;
    return encoder_statistics(now_us);
}

static DriverStatistics torque_counters(void *context, uint32_t now_us) {
    (void)context;
    return torque_sensor_statistics(now_us);
}

bool hardware_runtime_prepare(void) {
    sampling_started = false;
    return board_init(&board_config);
}

uint32_t hardware_runtime_ntc_model(unsigned channel) {
    return channel == 0 ? configuration.board_ntc_model : configuration.motor_ntc_model;
}

float hardware_runtime_bus_scale(void) {
    return configuration.board_bus_scale;
}

bool hardware_runtime_init(CurrentTransport *current,
                           HardwareTransport *hardware,
                           const HardwareRuntimeConfig *config,
                           void (*notify)(void *),
                           void *context) {
    initialized = started = false;
    completed_frames = fed_frame = 0;
    foc_latest_ticks = foc_maximum_ticks = foc_samples = foc_overruns = 0;
    foc_window_max_ticks = foc_window_count = 0;
    foc_window_sum_ticks = 0;
    foc_window_started_us = board_now_us();
    foc_reset_sequence = foc_snapshot_reset_sequence = 0;
    foc_snapshot = (FocTiming){0};
    foc_timeout = false;
    if (!config || !notify || config->foc_budget_us > config->control_budget_us)
        return false;
    const HardwareServiceOps ops = {.calibration_start = calibration_start,
                                    .calibration_cancel = calibration_cancel,
                                    .calibration_status = calibration_status,
                                    .encoder_statistics = encoder_counters,
                                    .torque_statistics = torque_counters,
                                    .foc_timing = foc_statistics};
    if (!current_client_init(
            &current_client, current, config->control_budget_us, config->reference_timeout_us) ||
        !hardware_service_init(&hardware_service, hardware, &ops, config->reference_timeout_us))
        return false;
    configuration = *config;
    foc_snapshot.period_us = board_config.pwm_hz ? 1000000u / board_config.pwm_hz : 0;
    foc_snapshot.counter_hz = platform_counter_hz();
    const uint32_t budget_us =
        config->foc_budget_us ? config->foc_budget_us : config->control_budget_us;
    const uint64_t budget_ticks = (uint64_t)budget_us * foc_snapshot.counter_hz / 1000000u;
    if (!foc_snapshot.counter_hz || !budget_ticks || budget_ticks >= 0x80000000u)
        return false;
    foc_snapshot.budget_ticks = (uint32_t)budget_ticks;
    platform_counter_start();
    current_notify = notify;
    current_context = context;
    uart_set_clock(board_now_us);
    EncoderConfig encoder = encoder_config;
    if (config->motor_fresh_timeout_us && config->output_fresh_timeout_us) {
        encoder.motor_fresh_timeout_us = config->motor_fresh_timeout_us;
        encoder.output_fresh_timeout_us = config->output_fresh_timeout_us;
        encoder.checksum_failure_us = config->checksum_failure_us;
    }
    UartConfig encoder_port = encoder_uart;
    TorqueSensorUartConfig torque_port = torque_sensor_uart_config;
    if (config->encoder_baud)
        encoder_port.baud = config->encoder_baud;
    if (config->torque_fresh_us) {
        torque_port.sensor.fresh_us = config->torque_fresh_us;
        torque_port.sensor.checksum_failure_us = config->torque_checksum_us;
    }
    if (config->torque_baud)
        torque_port.uart.baud = config->torque_baud;
    if (config->torque_model)
        torque_port.sensor.model = (TorqueSensorModel)config->torque_model;
    if (configuration.encoder_enabled &&
        !encoder_start(&encoder, &encoder_port, board_uart_clock_hz(), board_now_us()))
        return false;
    if (!torque_sensor_start(&torque_port, board_uart_clock_hz(), board_now_us()))
        return false;
    initialized = true;
    return true;
}

bool hardware_runtime_start(void) {
    if (!initialized || started)
        return false;
    if (!sampling_started && !platform_watchdog_start())
        return false;
    const uint32_t now = board_now_us();
    encoder_resume(now);
    torque_sensor_resume(now);
    hardware_service_poll(&hardware_service, board_now_us);
    platform_counter_start();
    started = true;
    if (!sampling_started && !board_start()) {
        started = false;
        return false;
    }
    sampling_started = true;
    return true;
}

void hardware_runtime_stop(void) {
    const uint32_t interrupt_state = platform_irq_save();
    started = false;
    foc_timeout = false;
    board_gate_off();
    platform_irq_restore(interrupt_state);
}

PLATFORM_RAMFUNC static uint32_t encoder_faults(uint32_t errors) {
    return ((errors & ENCODER_TIMEOUT) ? FAULT_ENCODER_TIMEOUT : 0u) |
           ((errors & ENCODER_CHECKSUM) ? FAULT_ENCODER_CHECKSUM : 0u) |
           ((errors & ENCODER_GW_OVERSPEED) ? FAULT_GW_OVERSPEED : 0u) |
           ((errors & ENCODER_GW_AIRGAP) ? FAULT_GW_AIRGAP : 0u) |
           ((errors & ENCODER_GW_OVERTEMPERATURE) ? FAULT_GW_OVERTEMPERATURE : 0u);
}

PLATFORM_RAMFUNC void board_control_frame(const BoardFrame *raw) {
    if (!started)
        return;
    const uint32_t started_us = board_now_us();
    const EncoderSnapshot encoder = encoder_sample(raw->now_us);
    if (configuration.encoder_enabled)
        encoder_control_step(raw->now_us);
    const TorqueSensorSnapshot torque = torque_sensor_sample(raw->now_us);
    const uint32_t torque_errors = torque_sensor_take_errors(raw->now_us);
    const uint32_t torque_faults =
        ((torque_errors & 0x100u) ? FAULT_TORQUE_SENSOR : 0u) |
        (!(torque_errors & 0x100u) && (torque_errors & TORQUE_SENSOR_TIMEOUT) ? FAULT_TORQUE_TIMEOUT
                                                                              : 0u) |
        (!(torque_errors & 0x100u) &&
                 (torque_errors &
                  (TORQUE_SENSOR_CHECKSUM | TORQUE_SENSOR_TRANSPORT | TORQUE_SENSOR_INVALID_DATA))
             ? FAULT_TORQUE_CHECKSUM
             : 0u);
    DriveFrame frame = {
        .phase_adc = {raw->phase_adc[0], raw->phase_adc[1], raw->phase_adc[2]},
        .bus_v = raw->bus_v,
        .terminal_v = {raw->terminal_v[0], raw->terminal_v[1], raw->terminal_v[2]},
        .terminal_v_valid = raw->terminal_v_valid,
        .now_us = raw->now_us,
        .hardware_fault = raw->hardware_fault,
        .source_faults =
            raw->source_faults | torque_faults | (foc_timeout ? FAULT_TIMING : 0u) |
            (encoder_faults(encoder.motor_errors | encoder.output_errors) & FAULT_ENCODER_DEVICE),
        .motor_angle_rad = encoder.motor_angle_rad,
        .motor_sample_us = encoder.sample_us,
        .output_angle_rad = encoder.output_angle_rad,
        .motor_valid = encoder.motor_valid,
        .motor_encoder_faults = encoder_faults(encoder.motor_errors),
        .output_encoder_faults = encoder_faults(encoder.output_errors),
        .output_valid = encoder.output_valid,
        .load_torque_nm = torque.torque_nm,
        .raw_load_torque_nm = torque.torque_nm,
        .load_torque_sample_us = torque.sample_us,
        .load_torque_sequence = torque.sequence,
        .load_torque_valid = torque.valid,
        .inverter_temperature_c = raw->inverter_temperature_c,
        .motor_temperature_c = raw->motor_temperature_c,
        .inverter_temperature_valid = raw->inverter_temperature_valid,
        .motor_temperature_valid = raw->motor_temperature_valid};
    foc_timeout = false;
    DriveOutput output;
    current_client_step(
        &current_client, &frame, board_now_us, current_notify, current_context, &output);
    if (current_client.reset_sequence != foc_reset_sequence) {
        foc_reset_sequence = current_client.reset_sequence;
        foc_maximum_ticks = 0;
        foc_overruns = 0;
        foc_window_max_ticks = 0;
        foc_window_sum_ticks = 0;
        foc_window_count = 0;
        foc_window_started_us = raw->now_us;
    }
    const uint32_t completed_us = board_now_us();
    if ((uint32_t)(completed_us - started_us) > configuration.control_budget_us)
        current_client_stop(&current_client, completed_us, &output);
    board_apply(output.duty, output.gate_enabled, output.short_circuit);
    current_client_commit(&current_client, board_now_us(), &output);
    completed_frames++;
}

void hardware_runtime_communication_poll(void) {
    if (!started)
        return;
    encoder_service(board_now_us());
    torque_sensor_service(board_now_us());
}

void hardware_runtime_poll(void) {
    if (!started)
        return;
    hardware_runtime_communication_poll();
    hardware_service_poll(&hardware_service, board_now_us);
    board_poll();
    const uint32_t frame = completed_frames;
    if (frame != fed_frame) {
        fed_frame = frame;
        platform_watchdog_feed();
    }
}

void hardware_runtime_temperature_poll(void) {
    if (started)
        board_temperature_poll();
}
