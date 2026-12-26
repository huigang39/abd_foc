#include "board_peripherals.h"
#include "encoder.h"
#include "fault_bits.h"
#include "hardware_runtime.h"
#include "platform.h"
#include "torque_sensor.h"
#include <assert.h>
#include <string.h>

const BoardConfig board_config = {.pwm_hz = 25000u};
const GateDriverConfig gate_driver_config = {0};
const EncoderConfig encoder_config = {0};
const UartConfig encoder_uart = {0};
const TorqueSensorUartConfig torque_sensor_uart_config = {0};

uint32_t test_platform_counter_ticks;
uint32_t test_platform_counter_hz = 480000000u;
uint32_t test_platform_counter_starts;

static uint32_t now_us;
static uint32_t gate_off_calls;
static uint32_t last_source_faults;

bool board_init(const BoardConfig *config) {
    (void)config;
    return true;
}

bool board_start(void) {
    return true;
}

void board_apply(const float duty[3], bool gate_enable, bool short_circuit) {
    (void)duty;
    (void)gate_enable;
    (void)short_circuit;
}

void board_gate_off(void) {
    ++gate_off_calls;
}

void board_poll(void) {
}

void board_temperature_poll(void) {
}

uint32_t board_now_us(void) {
    return now_us;
}

uint32_t board_uart_clock_hz(void) {
    return 100000000u;
}

bool platform_watchdog_start(void) {
    return true;
}

void platform_watchdog_feed(void) {
}

void uart_set_clock(uint32_t (*clock_us)(void)) {
    (void)clock_us;
}

bool encoder_start(const EncoderConfig *config,
                   const UartConfig *uart,
                   uint32_t kernel_hz,
                   uint32_t now) {
    (void)config;
    (void)uart;
    (void)kernel_hz;
    (void)now;
    return true;
}

void encoder_resume(uint32_t now) {
    (void)now;
}

void encoder_service(uint32_t now) {
    (void)now;
}

void encoder_control_step(uint32_t now) {
    (void)now;
}

EncoderSnapshot encoder_sample(uint32_t now) {
    (void)now;
    return (EncoderSnapshot){0};
}

DriverStatistics encoder_statistics(uint32_t now) {
    (void)now;
    return (DriverStatistics){0};
}

bool encoder_calibration_start(uint8_t target, uint32_t now) {
    (void)target;
    (void)now;
    return false;
}

void encoder_calibration_cancel(void) {
}

EncoderCalibrationStatus encoder_calibration_status(void) {
    return (EncoderCalibrationStatus){0};
}

bool torque_sensor_start(const TorqueSensorUartConfig *config, uint32_t kernel_hz, uint32_t now) {
    (void)config;
    (void)kernel_hz;
    (void)now;
    return true;
}

void torque_sensor_resume(uint32_t now) {
    (void)now;
}

void torque_sensor_service(uint32_t now) {
    (void)now;
}

TorqueSensorSnapshot torque_sensor_sample(uint32_t now) {
    (void)now;
    return (TorqueSensorSnapshot){0};
}

TorqueSensorSnapshot torque_sensor_sample_and_take_errors(uint32_t now, uint32_t *errors) {
    (void)now;
    if (errors)
        *errors = 0u;
    return (TorqueSensorSnapshot){0};
}

uint32_t torque_sensor_take_errors(uint32_t now) {
    (void)now;
    return 0u;
}

DriverStatistics torque_sensor_statistics(uint32_t now) {
    (void)now;
    return (DriverStatistics){0};
}

static void noop_notify(void *context) {
    (void)context;
}

static bool fake_executor(const CurrentRequest *request, CurrentResponse *response) {
    last_source_faults = request->frame.source_faults;
    *response = (CurrentResponse){
        .session = request->session,
        .cycle = request->cycle,
        .completed_us = now_us,
        .status = CURRENT_SERVICE_READY,
        .sample = {.frame = request->frame, .reset_sequence = request->setpoint.reset_sequence}};
    return true;
}

static void publish_reference(CurrentTransport *transport,
                              uint32_t session,
                              uint32_t reset_sequence,
                              bool enabled) {
    CurrentReference reference = {0};
    reference.session = session;
    reference.updated_us = now_us;
    reference.setpoint.reset_sequence = reset_sequence;
    reference.setpoint.enabled = enabled;
    assert(core_exchange_publish(&transport->references, &reference, sizeof(reference)));
}

static FocTiming poll_timing(HardwareTransport *transport, uint32_t session, uint32_t *sequence) {
    HardwareCommand command = {.session = session, .updated_us = now_us};
    assert(core_exchange_publish(&transport->commands, &command, sizeof(command)));
    hardware_runtime_poll();
    HardwareTelemetry telemetry = {0};
    assert(core_exchange_receive(&transport->telemetry, &telemetry, sizeof(telemetry), sequence));
    return telemetry.foc_timing;
}

static void run_frame(uint32_t elapsed_ticks) {
    const uint32_t started_ticks = test_platform_counter_ticks;
    BoardFrame frame = {.now_us = now_us};
    board_control_frame(&frame);
    test_platform_counter_ticks = started_ticks + elapsed_ticks;
    board_control_timing(started_ticks);
}

int main(void) {
    CurrentTransport current;
    HardwareTransport hardware;
    const uint32_t session = 1u;
    current_transport_init(&current, session);
    hardware_transport_init(&hardware, session);

    const HardwareRuntimeConfig config = {.control_budget_us = 40u,
                                          .reference_timeout_us = 20000u,
                                          .foc_budget_us = 40u,
                                          .fault_warning_mask = 0u,
                                          .fault_brake_mask = 0u,
                                          .encoder_enabled = false};
    now_us = 1000u;
    test_platform_counter_ticks = 10000u;
    test_platform_counter_starts = 0u;
    gate_off_calls = 0u;

    assert(hardware_runtime_init(&current, &hardware, &config, noop_notify, NULL));
    assert(test_platform_counter_starts == 1u);
    assert(hardware_runtime_set_current_executor(fake_executor));
    assert(hardware_runtime_start());
    assert(test_platform_counter_starts == 2u);

    uint32_t telemetry_seq = 0u;
    publish_reference(&current, session, 0u, false);
    run_frame(6720u);
    FocTiming timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.budget_ticks == 19200u);
    assert(timing.latest_ticks == 6720u);
    assert(timing.maximum_ticks == 6720u);
    assert(timing.overruns == 0u);
    assert(timing.samples == 1u);
    assert((last_source_faults & FAULT_TIMING) == 0u);

    now_us += 40u;
    publish_reference(&current, session, 0u, false);
    run_frame(129163070u);
    assert(gate_off_calls >= 1u);

    now_us += 40u;
    publish_reference(&current, session, 0u, false);
    run_frame(7200u);
    assert((last_source_faults & FAULT_TIMING) != 0u);

    now_us += 1000000u;
    timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.latest_ticks == 7200u);
    assert(timing.maximum_ticks == 129163070u);
    assert(timing.window_max_ticks == 129163070u);
    assert(timing.average_ticks > 0u);
    assert(timing.overruns == 1u);
    assert(timing.samples == 3u);

    now_us += 40u;
    publish_reference(&current, session, 0u, false);
    run_frame(6800u);
    timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.maximum_ticks == 129163070u);
    assert(timing.overruns == 1u);

    now_us += 40u;
    publish_reference(&current, session, 1u, false);
    run_frame(6720u);
    timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.latest_ticks == 6720u);
    assert(timing.maximum_ticks == 6720u);
    assert(timing.window_max_ticks == 0u);
    assert(timing.average_ticks == 0u);
    assert(timing.overruns == 0u);
    assert(timing.samples == 5u);

    now_us += 1000000u;
    timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.window_max_ticks == 6720u);
    assert(timing.average_ticks == 6720u);

    now_us += 40u;
    publish_reference(&current, session, 1u, false);
    run_frame(25000u);
    timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.maximum_ticks == 25000u);
    assert(timing.overruns == 1u);

    hardware_runtime_stop();
    assert(hardware_runtime_start());
    assert(test_platform_counter_starts == 3u);
    now_us += 40u;
    publish_reference(&current, session, 1u, false);
    run_frame(6500u);
    assert((last_source_faults & FAULT_TIMING) == 0u);

    hardware_runtime_stop();
    const HardwareRuntimeConfig multi_cfg = {.control_budget_us = 40u,
                                             .reference_timeout_us = 20000u,
                                             .foc_budget_us = 40u,
                                             .foc_max_overruns = 3u,
                                             .fault_warning_mask = 0u,
                                             .fault_brake_mask = 0u,
                                             .encoder_enabled = false};
    gate_off_calls = 0u;
    last_source_faults = 0u;
    assert(hardware_runtime_init(&current, &hardware, &multi_cfg, noop_notify, NULL));
    assert(hardware_runtime_set_current_executor(fake_executor));
    assert(hardware_runtime_start());

    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(25000u);
    assert(gate_off_calls == 0u);

    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(25000u);
    assert(gate_off_calls == 0u);

    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(6500u);
    assert((last_source_faults & FAULT_TIMING) == 0u);
    assert(gate_off_calls == 0u);

    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(25000u);
    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(25000u);
    assert(gate_off_calls == 0u);

    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(25000u);
    assert(gate_off_calls >= 1u);

    now_us += 40u;
    publish_reference(&current, session, 2u, false);
    run_frame(6500u);
    assert((last_source_faults & FAULT_TIMING) != 0u);
    timing = poll_timing(&hardware, session, &telemetry_seq);
    assert(timing.overruns == 5u);
    return 0;
}
