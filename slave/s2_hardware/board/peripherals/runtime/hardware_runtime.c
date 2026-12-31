#include "hardware_runtime.h"
#include "hardware_service.h"
#include "current_client.h"
#include "board_peripherals.h"
#include "encoder.h"
#include "torque_sensor.h"
#include "fault_bits.h"
#include "platform.h"
#include "profiler.h"
#include "event_log.h"
#include "math_constants.h"
#include <string.h>

extern const EncoderConfig encoder_config;
extern const UartConfig encoder_uart;

static CurrentClient current_client;
static HardwareService hardware_service;
static HardwareRuntimeConfig configuration;
static GateDriverConfig active_gate_driver;
static bool preparing_board, gate_driver_override_active;
static void (*current_notify)(void *);
static void *current_context;
static volatile uint32_t completed_frames;
static uint32_t fed_frame;
static bool initialized, sampling_started, torque_active;
static volatile bool started;
static volatile uint32_t foc_latest_ticks, foc_maximum_ticks, foc_samples, foc_overruns;
static volatile uint32_t foc_overrun_streak, control_budget_streak;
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

bool hardware_runtime_set_current_direct(CurrentDirectStep step, const DriveSample *sample) {
    if (!initialized || started || !step || !sample)
        return false;
    current_client.direct_step = step;
    current_client.direct_sample = sample;
    return true;
}

bool hardware_runtime_enable_direct_feedback(void) {
    if (!initialized || started || !current_client.direct_step || !current_client.direct_sample)
        return false;
    current_client.direct_feedback = true;
    return true;
}

bool hardware_runtime_read_feedback(CurrentFeedback *feedback, uint32_t *sequence) {
    return current_client_snapshot(&current_client, feedback, sequence);
}

PLATFORM_RAMFUNC void board_control_timing(uint32_t started_ticks) {
    if (!started)
        return;
    const uint32_t elapsed = platform_counter_read() - started_ticks;
    if (elapsed >= 0x80000000u)
        return;
    profiler_note_isr_ticks(elapsed);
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
        const uint32_t max_overruns =
            configuration.foc_max_overruns ? configuration.foc_max_overruns : 1u;
        if (foc_overrun_streak != UINT32_MAX)
            ++foc_overrun_streak;
        if (foc_overrun_streak >= max_overruns) {
            if (!foc_timeout)
                event_log_record_isr((uint8_t)EVENT_KIND_TIMING_OVERRUN,
                                     (uint8_t)EVENT_LEVEL_ERROR,
                                     0u,
                                     board_now_us(),
                                     elapsed,
                                     foc_snapshot.budget_ticks);
            foc_timeout = true;
            if (!(configuration.fault_warning_mask & FAULT_TIMING)) {
                const DriveOutput *output = current_client_output(&current_client);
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
    } else {
        foc_overrun_streak = 0u;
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
                                             ((uint32_t)status.error << 24),
                                 .report = status.report};
}

static DriverStatistics encoder_counters(void *context, uint32_t now_us) {
    (void)context;
    return encoder_statistics(now_us);
}

static DriverStatistics torque_counters(void *context, uint32_t now_us) {
    (void)context;
    return torque_sensor_statistics(now_us);
}

static void apply_pin_override(uint32_t profile, uint32_t code, uint8_t *port, uint8_t *pin) {
    if (!code)
        return;
    if (profile == 1u) {
        *port = (uint8_t)((code >> 5u) & 0x07u);
        *pin = (uint8_t)(code & 0x1fu);
    } else {
        *port = (uint8_t)((code >> 4u) & 0x0fu);
        *pin = (uint8_t)(code & 0x0fu);
    }
}

static void
apply_adc_override(uint32_t profile, uint32_t code, uint32_t *ch, uint32_t *port, uint32_t *pin) {
    if (!code)
        return;
    *ch = (code >> 8u) & 0x1fu;
    if (profile == 1u) {
        *port = (code >> 5u) & 0x07u;
        *pin = code & 0x1fu;
    } else {
        *port = (code >> 4u) & 0x0fu;
        *pin = code & 0x0fu;
    }
}

bool hardware_runtime_prepare(void) {
    sampling_started = false;
    gate_driver_override_active = false;
    preparing_board = true;
    const bool ok = board_init(&board_config);
    preparing_board = false;
    return ok;
}

bool hardware_runtime_preparing(void) {
    return preparing_board;
}

const GateDriverConfig *hardware_runtime_gate_driver(void) {
    return gate_driver_override_active ? &active_gate_driver : &gate_driver_config;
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
    foc_overrun_streak = control_budget_streak = 0;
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
    current_client.max_overruns = config->foc_max_overruns;
    configuration = *config;
    BoardConfig effective_board = board_config;
    if (config->pwm_hz)
        effective_board.pwm_hz = config->pwm_hz;
    if (config->deadtime_ns)
        effective_board.deadtime_ns = config->deadtime_ns;
    if (config->adc_bits)
        effective_board.adc_bits = config->adc_bits;
    if (config->adc_trigger_divider)
        effective_board.adc_trigger_divider = config->adc_trigger_divider;
    if (config->board_terminal_scale > 0.0f && board_config.terminal_voltage_scale > 0.0f)
        effective_board.terminal_voltage_scale = config->board_terminal_scale;
    if (config->duty_min >= 0.0f && config->duty_max > config->duty_min &&
        config->duty_max <= 1.0f) {
        effective_board.duty_min = config->duty_min;
        effective_board.duty_max = config->duty_max;
    }
    for (unsigned i = 0; i < 6u; ++i)
        apply_adc_override(config->board_hardware_profile,
                           config->board_adc_pins[i],
                           &effective_board.adc_channels[i],
                           &effective_board.adc_ports[i],
                           &effective_board.adc_pins[i]);
    if (config->motor_ntc_divider_ohm >= 1.0f && config->motor_ntc_divider_ohm <= 1000000.0f) {
        effective_board.temperature_divider_ohm[1] = config->motor_ntc_divider_ohm;
    }
    if (config->motor_ntc_model == 0u) {
        effective_board.temperature_models[1] = 0u;
    } else if (effective_board.adc_ports[5] > 0u &&
               effective_board.temperature_divider_ohm[1] >= 1.0f) {
        effective_board.temperature_models[1] = config->motor_ntc_model;
    }
    for (unsigned i = 0; i < 3u; ++i)
        apply_adc_override(config->board_hardware_profile,
                           config->board_terminal_adc_pins[i],
                           &effective_board.terminal_adc_channels[i],
                           &effective_board.terminal_adc_ports[i],
                           &effective_board.terminal_adc_pins[i]);
    if (config->board_pwm_pins[0]) {
        effective_board.pwm_timer = config->pwm_timer;
        for (unsigned i = 0; i < 6u; ++i) {
            if (config->board_pwm_pins[i]) {
                uint8_t pwm_port = 0u, pwm_pin = 0u;
                apply_pin_override(
                    config->board_hardware_profile, config->board_pwm_pins[i], &pwm_port, &pwm_pin);
                effective_board.pwm_ports[i] = pwm_port;
                effective_board.pwm_pins[i] = pwm_pin;
            }
        }
    }
    GateDriverConfig effective_gate = gate_driver_config;
    if (config->gate_driver_override) {
        effective_gate.model = (uint8_t)config->gate_driver_model;
        effective_gate.enable_high = config->gate_driver_enable_level != 0u;
        apply_pin_override(config->board_hardware_profile,
                           config->gate_driver_enable_pin,
                           &effective_gate.port,
                           &effective_gate.pin);
        if (config->gate_driver_spi_instance)
            effective_gate.spi_instance = (uint8_t)config->gate_driver_spi_instance;
        apply_pin_override(config->board_hardware_profile,
                           config->gate_driver_spi_sck,
                           &effective_gate.spi_sck_port,
                           &effective_gate.spi_sck_pin);
        apply_pin_override(config->board_hardware_profile,
                           config->gate_driver_spi_miso,
                           &effective_gate.spi_miso_port,
                           &effective_gate.spi_miso_pin);
        apply_pin_override(config->board_hardware_profile,
                           config->gate_driver_spi_mosi,
                           &effective_gate.spi_mosi_port,
                           &effective_gate.spi_mosi_pin);
        apply_pin_override(config->board_hardware_profile,
                           config->gate_driver_spi_nss,
                           &effective_gate.spi_nss_port,
                           &effective_gate.spi_nss_pin);
        if (config->board_amp_gain > 0.0f)
            effective_gate.amp_gain = config->board_amp_gain;
        effective_gate.source_high_ma = (uint16_t)config->gate_driver_source_high_ma;
        effective_gate.sink_high_ma = (uint16_t)config->gate_driver_sink_high_ma;
        effective_gate.source_low_ma = (uint16_t)config->gate_driver_source_low_ma;
        effective_gate.sink_low_ma = (uint16_t)config->gate_driver_sink_low_ma;
        effective_gate.deadtime_ns = (uint16_t)config->gate_driver_deadtime_ns;
        effective_gate.vds_mv = (uint16_t)config->gate_driver_vds_mv;
        effective_gate.deglitch_us = (uint8_t)config->gate_driver_deglitch_us;
    }
    const bool board_changed =
        memcmp(&effective_board, &board_config, sizeof(effective_board)) != 0;
    const bool gate_changed =
        memcmp(&effective_gate, &gate_driver_config, sizeof(effective_gate)) != 0;
    const bool needs_gate_init = effective_gate.model != GATE_DRIVER_DISCRETE;
    active_gate_driver = effective_gate;
    gate_driver_override_active = config->gate_driver_override;
    if (board_changed || gate_changed || needs_gate_init) {
        if (!board_init(&effective_board)) {
            effective_board = board_config;
            gate_driver_override_active = false;
            if (!board_init(&board_config))
                return false;
        }
    }
    foc_snapshot.period_us = effective_board.pwm_hz ? 1000000u / effective_board.pwm_hz : 0;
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
    if (config->encoder_model)
        encoder.model = (uint8_t)config->encoder_model;
    if (config->encoder_motor_bits >= 1u && config->encoder_motor_bits <= 24u) {
        const uint32_t counts = UINT32_C(1) << config->encoder_motor_bits;
        const float sign = encoder.motor_scale_rad < 0.0f ? -1.0f : 1.0f;
        encoder.motor_counts_per_rev = counts;
        encoder.motor_scale_rad = sign * (MATH_TAU / (float)counts);
    }
    if (encoder.output_offset != 0u && config->encoder_output_bits >= 1u &&
        config->encoder_output_bits <= 24u) {
        const uint32_t counts = UINT32_C(1) << config->encoder_output_bits;
        const float sign = encoder.output_scale_rad < 0.0f ? -1.0f : 1.0f;
        encoder.output_counts_per_rev = counts;
        encoder.output_scale_rad = sign * (MATH_TAU / (float)counts);
    }
    if (config->motor_fresh_timeout_us && config->output_fresh_timeout_us) {
        encoder.motor_fresh_timeout_us = config->motor_fresh_timeout_us;
        encoder.output_fresh_timeout_us = config->output_fresh_timeout_us;
        encoder.checksum_failure_us = config->checksum_failure_us;
    }
    if (config->encoder_query_us)
        encoder.calibration_query_us = config->encoder_query_us;
    if (config->encoder_tx_us)
        encoder.calibration_tx_us = config->encoder_tx_us;
    if (config->encoder_single_us)
        encoder.calibration_single_us = config->encoder_single_us;
    if (config->encoder_both_us)
        encoder.calibration_both_us = config->encoder_both_us;
    UartConfig encoder_port = encoder_uart;
    TorqueSensorUartConfig torque_port = torque_sensor_uart_config;
    if (config->encoder_baud)
        encoder_port.baud = config->encoder_baud;
    if (config->encoder_uart_tx) {
        encoder_port.instance = (uint8_t)config->encoder_uart_instance;
        apply_pin_override(config->board_hardware_profile,
                           config->encoder_uart_tx,
                           &encoder_port.tx_port,
                           &encoder_port.tx_pin);
        apply_pin_override(config->board_hardware_profile,
                           config->encoder_uart_rx,
                           &encoder_port.rx_port,
                           &encoder_port.rx_pin);
        apply_pin_override(config->board_hardware_profile,
                           config->encoder_uart_de,
                           &encoder_port.de_port,
                           &encoder_port.de_pin);
    } else if (config->encoder_uart_instance) {
        encoder_port.instance = (uint8_t)config->encoder_uart_instance;
    }
    if (config->torque_fresh_us) {
        torque_port.sensor.fresh_us = config->torque_fresh_us;
        torque_port.sensor.checksum_failure_us = config->torque_checksum_us;
    }
    if (config->torque_baud)
        torque_port.uart.baud = config->torque_baud;
    if (config->torque_uart_instance)
        torque_port.uart.instance = (uint8_t)config->torque_uart_instance;
    apply_pin_override(config->board_hardware_profile,
                       config->torque_uart_tx,
                       &torque_port.uart.tx_port,
                       &torque_port.uart.tx_pin);
    apply_pin_override(config->board_hardware_profile,
                       config->torque_uart_rx,
                       &torque_port.uart.rx_port,
                       &torque_port.uart.rx_pin);
    apply_pin_override(config->board_hardware_profile,
                       config->torque_uart_de,
                       &torque_port.uart.de_port,
                       &torque_port.uart.de_pin);
    if (config->torque_model)
        torque_port.sensor.model = (TorqueSensorModel)config->torque_model;
    torque_active = torque_port.sensor.model != TORQUE_SENSOR_NONE;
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
    foc_overrun_streak = control_budget_streak = 0;
    board_gate_off();
    platform_irq_restore(interrupt_state);
}

PLATFORM_RAMFUNC static uint32_t encoder_faults(uint32_t errors) {
    return ((errors & ENCODER_TIMEOUT) ? FAULT_ENCODER_TIMEOUT : 0u) |
           ((errors & ENCODER_CHECKSUM) ? FAULT_ENCODER_CHECKSUM : 0u) |
           ((errors & ENCODER_GW_OVERVELOCITY) ? FAULT_GW_OVERVELOCITY : 0u) |
           ((errors & ENCODER_GW_AIRGAP) ? FAULT_GW_AIRGAP : 0u) |
           ((errors & ENCODER_GW_OVERTEMPERATURE) ? FAULT_GW_OVERTEMPERATURE : 0u);
}

PLATFORM_RAMFUNC void board_control_frame(const BoardFrame *raw) {
    if (!started)
        return;
    const uint32_t started_us = raw->now_us;
    const uint32_t sample_started = profiler_isr_begin();
    EncoderSnapshot encoder = {0};
    uint32_t motor_enc_faults = 0u, output_enc_faults = 0u, device_enc_faults = 0u;
    if (configuration.encoder_enabled) {
        encoder = encoder_sample(raw->now_us);
        encoder_control_step(raw->now_us);
        motor_enc_faults = encoder_faults(encoder.motor_errors);
        output_enc_faults = encoder_faults(encoder.output_errors);
        device_enc_faults = (motor_enc_faults | output_enc_faults) & FAULT_ENCODER_DEVICE;
    }
    TorqueSensorSnapshot torque = {0};
    uint32_t torque_faults = 0u;
    if (torque_active) {
        uint32_t torque_errors = 0u;
        torque = torque_sensor_sample_and_take_errors(raw->now_us, &torque_errors);
        torque_faults = ((torque_errors & 0x100u) ? FAULT_TORQUE_CHECKSUM : 0u) |
                        (!(torque_errors & 0x100u) && (torque_errors & TORQUE_SENSOR_TIMEOUT)
                             ? FAULT_TORQUE_TIMEOUT
                             : 0u) |
                        (!(torque_errors & 0x100u) && (torque_errors & (TORQUE_SENSOR_CHECKSUM |
                                                                        TORQUE_SENSOR_TRANSPORT |
                                                                        TORQUE_SENSOR_INVALID_DATA))
                             ? FAULT_TORQUE_CHECKSUM
                             : 0u);
    }
    DriveFrame frame = {.phase_adc = {raw->phase_adc[0], raw->phase_adc[1], raw->phase_adc[2]},
                        .bus_v = raw->bus_v,
                        .terminal_v = {raw->terminal_v[0], raw->terminal_v[1], raw->terminal_v[2]},
                        .terminal_v_valid = raw->terminal_v_valid,
                        .now_us = raw->now_us,
                        .hardware_fault = raw->hardware_fault,
                        .source_faults = raw->source_faults | torque_faults |
                                         (foc_timeout ? FAULT_TIMING : 0u) | device_enc_faults,
                        .motor_angle_rad = encoder.motor_angle_rad,
                        .motor_sample_us = encoder.sample_us,
                        .output_angle_rad = encoder.output_angle_rad,
                        .motor_valid = encoder.motor_valid,
                        .motor_encoder_faults = motor_enc_faults,
                        .output_encoder_faults = output_enc_faults,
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
    profiler_isr_end(PROFILER_ISR_SAMPLE, sample_started);
    current_client_step(&current_client, &frame, board_now_us, current_notify, current_context);
    if (current_client.reset_sequence != foc_reset_sequence) {
        foc_reset_sequence = current_client.reset_sequence;
        foc_maximum_ticks = 0;
        foc_overruns = 0;
        foc_overrun_streak = 0;
        control_budget_streak = 0;
        foc_window_max_ticks = 0;
        foc_window_sum_ticks = 0;
        foc_window_count = 0;
        foc_window_started_us = raw->now_us;
    }
    const uint32_t apply_started = profiler_isr_begin();
    const uint32_t completed_us =
        current_client.direct_step ? current_client.feedback.updated_us : board_now_us();
    if ((uint32_t)(completed_us - started_us) > configuration.control_budget_us) {
        const uint32_t max_overruns =
            configuration.foc_max_overruns ? configuration.foc_max_overruns : 1u;
        if (control_budget_streak != UINT32_MAX)
            ++control_budget_streak;
        if (control_budget_streak >= max_overruns)
            current_client_stop(&current_client, completed_us);
    } else {
        control_budget_streak = 0u;
    }
    const DriveOutput *output = current_client_output(&current_client);
    board_apply(output->duty, output->gate_enabled, output->short_circuit);
    current_client_commit(&current_client, completed_us);
    profiler_isr_end(PROFILER_ISR_APPLY, apply_started);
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
