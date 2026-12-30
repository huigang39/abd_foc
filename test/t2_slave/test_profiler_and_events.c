#include "actuator.h"
#include "angle_math.h"
#include "board_peripherals.h"
#include "current_loop.h"
#include "encoder.h"
#include "event_log.h"
#include "fault_bits.h"
#include "hardware_runtime.h"
#include "platform.h"
#include "profiler.h"
#include "torque_sensor.h"
#include <assert.h>
#include <math.h>
#include <string.h>

const BoardConfig board_config = {.pwm_hz = 20000u};
const GateDriverConfig gate_driver_config = {0};
const EncoderConfig encoder_config = {0};
const UartConfig encoder_uart = {0};
const TorqueSensorUartConfig torque_sensor_uart_config = {0};

uint32_t test_platform_counter_ticks;
uint32_t test_platform_counter_hz = 100000000u;
uint32_t test_platform_counter_starts;

static uint32_t now_us;
static CurrentLoopState loop_state;

static const CurrentLoopConfig loop_config = {
    .current = {.kp_d = 1.2f,
                .kp_q = 1.4f,
                .ki = 6.0f,
                .current_limit_a = 12.0f,
                .feedforward = true,
                .angle_delay_cycles = 1.5f,
                .deadtime_compensation = 0.55f,
                .resistance_ohm = 0.12f,
                .inductance_d_h = 0.00024f,
                .inductance_q_h = 0.00027f,
                .flux_wb = 0.01f},
    .adc_current_scale_a = {80.0f, 80.0f, 80.0f},
    .adc_offset_tolerance = 0.05f,
    .pole_pairs = 14.0f,
    .control_interval_limit_us = 100u,
    .sample_period_us = 50u,
    .current_divider = 1u,
    .offset_samples = 1u,
    .fault_enabled_mask = UINT32_MAX,
    .phase_current_protection_enabled = true,
    .offset_fault_enabled = true,
    .deadtime_fraction = 0.006f,
};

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
    test_platform_counter_ticks += 120u;
}

void board_gate_off(void) {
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
    test_platform_counter_ticks += 150u;
    return (EncoderSnapshot){.motor_angle_rad = 0.25f,
                             .output_angle_rad = 0.1f,
                             .sample_us = now,
                             .motor_valid = true,
                             .output_valid = true};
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

static bool real_loop_executor(const CurrentRequest *request, CurrentResponse *response) {
    current_loop_step(&loop_state, &request->frame, &request->setpoint);
    test_platform_counter_ticks += 300u;
    *response = (CurrentResponse){.sample = loop_state.sample,
                                  .session = request->session,
                                  .cycle = request->cycle,
                                  .completed_us = now_us,
                                  .status = CURRENT_SERVICE_READY};
    return true;
}

static void test_current_loop_and_hardware_profiling(void) {
    const uint32_t periods[6] = {1000u, 1000u, 1000u, 2000u, 10000u, 1000u};
    profiler_init(100000000u, 40u, periods, 6u);
    event_log_init();
    assert(profiler_is_enabled());
    assert(event_log_is_enabled());

    assert(current_loop_init(&loop_state, &loop_config));
    static CurrentTransport current_transport;
    static HardwareTransport hardware_transport;
    current_transport_init(&current_transport, 1u);
    hardware_transport_init(&hardware_transport, 1u);

    const HardwareRuntimeConfig hw_cfg = {.control_budget_us = 40u,
                                          .foc_budget_us = 40u,
                                          .reference_timeout_us = 10000u,
                                          .encoder_enabled = true};
    assert(
        hardware_runtime_init(&current_transport, &hardware_transport, &hw_cfg, noop_notify, NULL));
    assert(hardware_runtime_set_current_executor(real_loop_executor));
    assert(hardware_runtime_start());

    CurrentReference reference = {.session = 1u,
                                  .updated_us = 100u,
                                  .setpoint = {.current = loop_config.current,
                                               .modulation = {.duty_min = 0.03f, .duty_max = 0.97f},
                                               .encoder_direction = 1.0f,
                                               .pole_pairs = loop_config.pole_pairs,
                                               .iq_a = 1.5f,
                                               .electrical_offset_rad = 0.3f,
                                               .enabled = true}};
    assert(core_exchange_publish(&current_transport.references, &reference, sizeof(reference)));

    for (unsigned step = 0u; step < 3u; ++step) {
        now_us = 100u + step * 50u;
        reference.updated_us = now_us;
        assert(core_exchange_publish(&current_transport.references, &reference, sizeof(reference)));
        const uint32_t isr_start = test_platform_counter_ticks;
        BoardFrame raw = {.phase_adc = {0.5f, 0.5f, 0.5f},
                          .bus_v = 48.0f,
                          .now_us = now_us,
                          .motor_temperature_c = 30.0f,
                          .inverter_temperature_c = 30.0f,
                          .motor_temperature_valid = true,
                          .inverter_temperature_valid = true};
        board_control_frame(&raw);
        board_control_timing(isr_start);
    }

    ProfilerRecord rec;
    assert(profiler_read(PROFILER_ISR_SAMPLE, &rec));
    assert(rec.calls == 3u && rec.domain == PROFILER_DOMAIN_ISR && rec.latest_ticks >= 150u);
    assert(profiler_read(PROFILER_ISR_APPLY, &rec));
    assert(rec.calls == 3u && rec.latest_ticks >= 120u);
    assert(profiler_read(PROFILER_ISR_TOTAL, &rec));
    assert(rec.calls == 3u);
    assert(profiler_read(PROFILER_ISR_FEEDBACK, &rec));
    assert(rec.calls == 3u);
    assert(profiler_read(PROFILER_ISR_OBSERVER, &rec));
    assert(rec.calls == 2u);
    assert(profiler_read(PROFILER_ISR_FRICTION, &rec));
    assert(rec.calls == 2u);
    assert(profiler_read(PROFILER_ISR_CURRENT, &rec));
    assert(rec.calls == 2u);
    assert(profiler_read(PROFILER_ISR_MODULATION, &rec));
    assert(rec.calls == 2u);

    const uint32_t overrun_start = test_platform_counter_ticks;
    test_platform_counter_ticks += 5000u;
    board_control_timing(overrun_start);
    EventLogSummary isr_sum = event_log_summary(EVENT_DOMAIN_ISR);
    assert(isr_sum.count == 1u);
    EventLogEntry entry = {0};
    assert(event_log_read(EVENT_DOMAIN_ISR, 0u, &entry, 1u, &isr_sum) == 1u);
    assert((entry.meta & 0xffu) == EVENT_KIND_TIMING_OVERRUN);
    assert(entry.code == 5000u && entry.detail == 4000u);

    DriveFrame fault_frame = {.phase_adc = {NAN, 0.5f, 0.5f},
                              .bus_v = 48.0f,
                              .now_us = 300u,
                              .motor_valid = true,
                              .output_valid = true,
                              .motor_temperature_valid = true,
                              .inverter_temperature_valid = true};
    current_loop_step(&loop_state, &fault_frame, &reference.setpoint);
    current_loop_step(&loop_state, &fault_frame, &reference.setpoint);
    isr_sum = event_log_summary(EVENT_DOMAIN_ISR);
    assert(isr_sum.count == 2u);
    assert(event_log_read(EVENT_DOMAIN_ISR, 1u, &entry, 1u, &isr_sum) == 1u);
    assert((entry.meta & 0xffu) == EVENT_KIND_ISR_FAULT);
    assert(entry.code == FAULT_ADC);

    hardware_runtime_stop();
}

static void test_background_preemption_and_ring_wrap(void) {
    const uint32_t periods[6] = {1000u, 1000u, 1000u, 2000u, 10000u, 1000u};
    profiler_init(100000000u, 40u, periods, 6u);
    const uint32_t gen_before = profiler_generation();

    const ProfilerSpan span = profiler_task_begin();
    test_platform_counter_ticks += 1000u;
    profiler_note_isr_ticks(400u);
    profiler_task_end(PROFILER_TASK_CONTROL, span);

    ProfilerRecord rec;
    assert(profiler_read(PROFILER_TASK_CONTROL, &rec));
    assert(rec.calls == 1u && rec.latest_ticks == 600u && rec.min_ticks == 600u &&
           rec.max_ticks == 600u && rec.total_ticks == 600u && rec.overruns == 0u);

    const ProfilerSpan overrun_span = profiler_task_begin();
    test_platform_counter_ticks += 150000u;
    profiler_task_end(PROFILER_TASK_CONTROL, overrun_span);
    assert(profiler_read(PROFILER_TASK_CONTROL, &rec));
    assert(rec.calls == 2u && rec.overruns == 1u && rec.min_ticks == 600u &&
           rec.max_ticks == 150000u && rec.total_ticks == 150600u);

    profiler_reset();
    assert(profiler_generation() == gen_before + 1u);
    assert(profiler_read(PROFILER_TASK_CONTROL, &rec));
    assert(rec.calls == 0u && rec.overruns == 0u && rec.total_ticks == 0u);

    event_log_init();
    for (uint32_t i = 0u; i < 70u; ++i)
        event_log_record_fg(
            (uint8_t)EVENT_KIND_ENABLE_CHANGE, (uint8_t)EVENT_LEVEL_INFO, 0u, i * 10u, i, i + 100u);
    EventLogSummary sum = {0};
    EventLogEntry page[6];
    assert(event_log_read(EVENT_DOMAIN_FOREGROUND, 0u, page, 6u, &sum) == 6u);
    assert(sum.count == EVENT_LOG_CAPACITY && sum.dropped == 6u && sum.latest_sequence == 70u);
    assert(page[0].sequence == 7u && page[0].code == 6u);
    assert(page[5].sequence == 12u && page[5].code == 11u);

    assert(event_log_read(EVENT_DOMAIN_FOREGROUND, 60u, page, 6u, &sum) == 4u);
    assert(page[3].sequence == 70u && page[3].code == 69u);

    event_log_clear();
    sum = event_log_summary(EVENT_DOMAIN_FOREGROUND);
    assert(sum.count == 0u && sum.dropped == 0u && sum.latest_sequence == 0u);
}

int main(void) {
    test_current_loop_and_hardware_profiling();
    test_background_preemption_and_ring_wrap();
    return 0;
}
