#include "hardware_runtime.h"
#include "application_runtime.h"
#include "current_runtime.h"
#include "board_peripherals.h"
#include "board_protection.h"
#include "drive.h"
#include "flash_storage.h"
#include "build_identity.h"
#include "platform.h"
#include "core_runtime.h"
#include "core_maintenance.h"
#include "algorithm_exchange.h"
#include "main_monitor_header.inc"

typedef struct {
    uint32_t magic, version, size, image;
    uint8_t build[32];
    uint32_t boot, boot_inverse, reset_handler, clock_hz;
} Identity;

_Static_assert(sizeof(Identity) == 64, "identity protocol size");
PLATFORM_NOINIT(".identity", 4) static volatile Identity identity;
static CurrentTransport control_transport;
static HardwareTransport hardware_transport;
static CoreSessionTransport session_transport;
static CoreRuntime runtime;
static CoreMaintenanceTransport maintenance_transport;
static CoreMaintenance maintenance;
static FlashStorage flash_storage;
static uint32_t reference_timeout_us, sample_timeout_us;

static int flash_acquire(void *context) {
    (void)context;
    const int acquired = core_maintenance_acquire(&maintenance, board_now_us());
    if (acquired != 1)
        return acquired;
    application_runtime_prepare_storage();
    return flash_storage.acquire ? flash_storage.acquire(flash_storage.context) : 1;
}

static void flash_release(void *context) {
    (void)context;
    if (flash_storage.release)
        flash_storage.release(flash_storage.context);
    core_maintenance_release(&maintenance);
}

static void publish_identity(void) {
    uint8_t build[32];
    firmware_build_identity(build);
    const uint32_t boot =
        identity.magic == 0x42415641u && (identity.boot ^ identity.boot_inverse) == UINT32_MAX
            ? identity.boot + 1u
            : 1u;
    identity.magic = 0;
    identity.version = 1;
    identity.size = sizeof(Identity);
    identity.image = PLATFORM_IMAGE_ADDRESS;
    for (unsigned i = 0; i < 32; ++i)
        identity.build[i] = build[i];
    identity.boot = boot ? boot : 1u;
    identity.boot_inverse = ~identity.boot;
    identity.reset_handler = platform_entry();
    identity.clock_hz = platform_clock_hz();
    platform_fence();
    identity.magic = 0x42415641u;
    platform_fence();
}

static void stop(void *context, CoreSessionError error) {
    (void)context;
    hardware_runtime_stop();
    current_runtime_stop();
    if (error != CORE_SESSION_OK)
        board_emergency_stop();
}

static bool pause_maintenance(void *context) {
    stop(context, CORE_SESSION_OK);
    return true;
}

static bool prepare_resume(void *context) {
    (void)context;
    if (!current_runtime_resume())
        return false;
    application_runtime_resume();
    return true;
}

static bool resume_maintenance(void *context) {
    (void)context;
    return core_session_resume(&runtime.session, board_now_us()) && hardware_runtime_start();
}

static bool quiesce(void *context) {
    (void)context;
    return true;
}

static bool reset(void *context, uint32_t session) {
    (void)context;
    current_transport_init(&control_transport, session);
    hardware_transport_init(&hardware_transport, session);
    core_maintenance_transport_init(&maintenance_transport, session);
    return true;
}

static bool initialize(void *context, uint32_t session) {
    (void)context;
    flash_storage = flash_storage_open(0);
    FlashStorage storage = flash_storage;
    storage.acquire = flash_acquire;
    storage.release = flash_release;
    const CoreMaintenanceOps maintenance_ops = {
        .pause = pause_maintenance, .prepare_resume = prepare_resume, .resume = resume_maintenance};
    if (!algorithm_exchange_init(0, 0, 0, 0, 0) ||
        !application_runtime_init(&control_transport,
                                  &hardware_transport,
                                  storage,
                                  session,
                                  sample_timeout_us,
                                  reference_timeout_us,
                                  board_now_us,
                                  hardware_runtime_temperature_poll,
                                  hardware_runtime_communication_poll))
        return false;
    const DriveConfig *boot_config = application_runtime_config();
    uint32_t effective_reference_timeout_us = reference_timeout_us;
    {
        uint32_t min_bg = boot_config->task_period_us[0];
        for (unsigned i = 1; i < TASK_COUNT; ++i)
            if (boot_config->task_period_us[i] && boot_config->task_period_us[i] < min_bg)
                min_bg = boot_config->task_period_us[i];
        const uint64_t bg_t = (uint64_t)min_bg * 4u;
        const uint64_t sm_t = (uint64_t)boot_config->sample_period_us * 4u;
        const uint64_t ref_t = bg_t > sm_t ? bg_t : sm_t;
        if (min_bg && ref_t && ref_t < 0x80000000u)
            effective_reference_timeout_us = (uint32_t)ref_t;
    }
    const CurrentRuntimeOverrides current_overrides = {
        .adc_current_scale_a = {boot_config->adc_current_scale_a[0],
                                boot_config->adc_current_scale_a[1],
                                boot_config->adc_current_scale_a[2]},
        .offset_samples = boot_config->offset_samples,
        .sample_period_us = boot_config->sample_period_us,
        .current_divider = boot_config->current_divider,
        .control_interval_limit_us = boot_config->control_interval_limit_us,
        .foc_max_overruns = boot_config->foc_max_overruns,
        .adc_offset_tolerance = boot_config->adc_offset_tolerance,
        .adc_rail = boot_config->adc_rail,
        .deadtime_fraction = boot_config->deadtime_fraction};
    if (!current_runtime_init(&control_transport,
                              boot_config->control_budget_us,
                              boot_config->control_budget_us,
                              board_now_us,
                              &current_overrides))
        return false;
    const HardwareRuntimeConfig hardware = {
        .control_budget_us = boot_config->control_budget_us,
        .encoder_model = boot_config->encoder_model,
        .encoder_baud = boot_config->encoder_baud,
        .encoder_motor_bits = boot_config->encoder_motor_bits,
        .encoder_output_bits = boot_config->encoder_output_bits,
        .torque_baud = boot_config->torque_sensor_baud,
        .torque_model = boot_config->torque_sensor_model,
        .motor_ntc_model = boot_config->motor_ntc_model,
        .board_ntc_model = boot_config->board_ntc_model,
        .motor_ntc_divider_ohm = boot_config->motor_ntc_divider_ohm,
        .board_bus_scale = boot_config->board_bus_scale,
        .board_terminal_scale = boot_config->board_terminal_scale,
        .board_hardware_profile = boot_config->board_hardware_profile,
        .pwm_hz = boot_config->board_pwm_hz,
        .deadtime_ns = boot_config->board_deadtime_ns,
        .adc_bits = boot_config->board_adc_bits,
        .adc_trigger_divider = boot_config->board_adc_trigger_divider,
        .pwm_timer = boot_config->board_pwm_timer,
        .board_pwm_pins = {boot_config->board_pwm_pins[0],
                           boot_config->board_pwm_pins[1],
                           boot_config->board_pwm_pins[2],
                           boot_config->board_pwm_pins[3],
                           boot_config->board_pwm_pins[4],
                           boot_config->board_pwm_pins[5]},
        .duty_min = boot_config->modulation.duty_min,
        .duty_max = boot_config->modulation.duty_max,
        .board_amp_gain = boot_config->board_amp_gain,
        .board_adc_pins = {boot_config->board_adc_pins[0],
                           boot_config->board_adc_pins[1],
                           boot_config->board_adc_pins[2],
                           boot_config->board_adc_pins[3],
                           boot_config->board_adc_pins[4],
                           boot_config->board_adc_pins[5]},
        .board_terminal_adc_pins = {boot_config->board_terminal_adc_pins[0],
                                    boot_config->board_terminal_adc_pins[1],
                                    boot_config->board_terminal_adc_pins[2]},
        .gate_driver_override = boot_config->gate_driver_configurable,
        .gate_driver_model = boot_config->gate_driver_model,
        .gate_driver_enable_pin = boot_config->gate_driver_enable_pin,
        .gate_driver_enable_level = boot_config->gate_driver_enable_level,
        .gate_driver_spi_instance = boot_config->gate_driver_spi_instance,
        .gate_driver_spi_sck = boot_config->gate_driver_spi_sck,
        .gate_driver_spi_nss = boot_config->gate_driver_spi_nss,
        .gate_driver_spi_mosi = boot_config->gate_driver_spi_mosi,
        .gate_driver_spi_miso = boot_config->gate_driver_spi_miso,
        .gate_driver_source_high_ma = boot_config->gate_driver_source_high_ma,
        .gate_driver_sink_high_ma = boot_config->gate_driver_sink_high_ma,
        .gate_driver_source_low_ma = boot_config->gate_driver_source_low_ma,
        .gate_driver_sink_low_ma = boot_config->gate_driver_sink_low_ma,
        .gate_driver_deadtime_ns = boot_config->gate_driver_deadtime_ns,
        .gate_driver_vds_mv = boot_config->gate_driver_vds_mv,
        .gate_driver_deglitch_us = boot_config->gate_driver_deglitch_us,
        .encoder_uart_instance = boot_config->encoder_uart_instance,
        .encoder_uart_tx = boot_config->encoder_uart_tx,
        .encoder_uart_rx = boot_config->encoder_uart_rx,
        .encoder_uart_de = boot_config->encoder_uart_de,
        .torque_uart_instance = boot_config->torque_uart_instance,
        .torque_uart_tx = boot_config->torque_uart_tx,
        .torque_uart_rx = boot_config->torque_uart_rx,
        .torque_uart_de = boot_config->torque_uart_de,
        .motor_fresh_timeout_us = boot_config->motor_fresh_timeout_us,
        .output_fresh_timeout_us = boot_config->output_fresh_timeout_us,
        .checksum_failure_us = boot_config->checksum_failure_us,
        .torque_fresh_us = boot_config->torque_fresh_us,
        .torque_checksum_us = boot_config->torque_checksum_us,
        .encoder_query_us = boot_config->detection_limits.encoder_query_us,
        .encoder_tx_us = boot_config->detection_limits.encoder_tx_us,
        .encoder_single_us = boot_config->detection_limits.encoder_single_us,
        .encoder_both_us = boot_config->detection_limits.encoder_both_us,
        .reference_timeout_us = effective_reference_timeout_us,
        .foc_budget_us = boot_config->foc_budget_us,
        .foc_max_overruns = boot_config->foc_max_overruns,
        .fault_warning_mask = boot_config->fault_warning_mask,
        .fault_brake_mask = boot_config->fault_brake_mask,
        .encoder_enabled = boot_config->angle_source == ANGLE_ENCODER};
    return hardware_runtime_init(
               &control_transport, &hardware_transport, &hardware, current_runtime_notify, 0) &&
           hardware_runtime_set_current_executor(current_runtime_execute) &&
           hardware_runtime_set_current_direct(current_runtime_execute_direct,
                                               current_runtime_sample()) &&
           hardware_runtime_enable_direct_feedback() &&
           application_runtime_set_feedback_reader(hardware_runtime_read_feedback) &&
           core_maintenance_init(&maintenance,
                                 &maintenance_transport,
                                 0,
                                 0,
                                 1,
                                 session,
                                 100000,
                                 5000000,
                                 &maintenance_ops);
}

static bool start(void *context) {
    (void)context;
    if (!hardware_runtime_start())
        return false;
    application_runtime_refresh_clock();
    return true;
}

static void poll(void *context) {
    (void)context;
    hardware_runtime_poll();
    application_runtime_poll();
}

int main(void) {
    if (!hardware_runtime_prepare())
        board_emergency_stop();
    const void *handoff = platform_boot_handoff();
    if (handoff)
        application_runtime_accept_boot_handoff((const BootHandoff *)handoff);
    publish_identity();
    uint32_t background_period_us = project_config.task_period_us[0];
    for (unsigned i = 1; i < TASK_COUNT; ++i)
        if (project_config.task_period_us[i] < background_period_us)
            background_period_us = project_config.task_period_us[i];
    const uint64_t background_timeout = (uint64_t)background_period_us * 4u;
    const uint64_t sample_timeout = (uint64_t)project_config.sample_period_us * 4u;
    const uint64_t reference_timeout =
        background_timeout > sample_timeout ? background_timeout : sample_timeout;
    if (!background_period_us || reference_timeout >= 0x80000000u)
        board_emergency_stop();
    reference_timeout_us = (uint32_t)reference_timeout;
    sample_timeout_us = (uint32_t)sample_timeout;
    CoreSessionConfig configuration = {.participants = 1,
                                       .roles = {7, 0},
                                       .startup_timeout_us = 5000000,
                                       .heartbeat_period_us = 1000,
                                       .heartbeat_timeout_us = 10000};
    firmware_build_identity(configuration.identity);
    const CoreRuntimeOps ops = {.stop = stop,
                                .quiesce = quiesce,
                                .reset = reset,
                                .initialize = initialize,
                                .start = start,
                                .poll = poll,
                                .clock_us = board_now_us};
    if (!core_runtime_init(
            &runtime, &session_transport, &configuration, 0, true, identity.boot, &ops))
        board_emergency_stop();
    for (;;) {
        if (core_session_running(&runtime.session)) {
            if (!maintenance.initialized || maintenance.session != runtime.session.session) {
                core_runtime_abort(&runtime, CORE_SESSION_PROTOCOL);
                continue;
            }
            const CoreMaintenanceResult state = core_maintenance_poll(&maintenance, board_now_us());
            if (state == CORE_MAINTENANCE_OWNER_WORK) {
                platform_watchdog_feed();
                application_runtime_maintenance();
                continue;
            }
            if (state == CORE_MAINTENANCE_WAITING)
                continue;
            if (state == CORE_MAINTENANCE_FAILED)
                core_runtime_abort(&runtime, CORE_SESSION_PROTOCOL);
        }
        core_runtime_poll(&runtime);
#include "main_monitor_poll.inc"
    }
}
