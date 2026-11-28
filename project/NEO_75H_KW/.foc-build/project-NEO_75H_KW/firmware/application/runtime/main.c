#include "protection.h"
#include "peripherals.h"
#include "drive.h"
#include "host.h"
#include "parameters.h"
#include "parameter_flash.h"
#include "encoder.h"
#include "torque.h"
#include "build_identity.h"
#include "platform.h"
#include <string.h>
#include <stdatomic.h>

extern const BoardConfig board_config;
extern const EncoderConfig encoder_config;
extern const UartConfig encoder_uart;


typedef struct {
    uint32_t magic, version, size, image;
    uint8_t build[32];
    uint32_t boot, boot_inverse, reset_handler, clock_hz;
} Identity;
_Static_assert(sizeof(Identity) == 64, "identity protocol size");
__attribute__((section(".identity"), used, aligned(4))) static volatile Identity identity;
__attribute__((section(".host_mailbox"), used, aligned(4))) volatile HostMailbox host_mailbox;
__attribute__((section(".parameter_mailbox"), used, aligned(4))) static volatile ParameterMailbox parameter_mailbox;
static Parameters parameters;
#if ABD_ENABLE_ETHERCAT
#include "ecat_shared.h"
static HostState ethercat_host;
#endif
static DriveState drive;
static HostState host;
static DriveSetpoint setpoints[2];
static atomic_uint active_setpoint;
static uint32_t control_parameter_revision;
static TaskScheduler scheduler;
static volatile uint32_t completed_frames;


/* Flash maintenance can pause interrupts only after the gate is disabled.
 * Start timing afresh after that deliberate gap, without clearing real faults. */
static void parameter_flash_resumed(void) {
    drive.realtime.have_time=false;
    const uint32_t now=board_now_us();
    for (unsigned i=0; i<TASK_COUNT; ++i) {
        scheduler.tasks[i].released_us=now;
        scheduler.tasks[i].executed_us=now;
    }
}
static uint32_t encoder_faults(uint32_t errors) {
    return ((errors & ENCODER_TIMEOUT) ? FAULT_ENCODER_TIMEOUT : 0u) |
           ((errors & ENCODER_CHECKSUM) ? FAULT_ENCODER_CHECKSUM : 0u);
}

void board_control_frame(const BoardFrame *raw) {
    const uint32_t started_us = board_now_us();
    const EncoderSnapshot encoder = encoder_sample(raw->now_us);
    DriveFrame frame = {.phase_adc = {raw->phase_adc[0], raw->phase_adc[1], raw->phase_adc[2]},
                        .bus_v = raw->bus_v,
                        .now_us = raw->now_us,
                        .hardware_fault = raw->hardware_fault,
                        .source_faults = raw->source_faults,
                        .motor_angle_rad = encoder.motor_angle_rad,
                        .output_angle_rad = encoder.output_angle_rad,
                        .motor_valid = encoder.motor_valid,
                        .motor_encoder_faults = encoder_faults(encoder.motor_errors),
                        .output_encoder_faults = encoder_faults(encoder.output_errors),
                        .output_valid = encoder.output_valid};
    frame.inverter_temperature_c = raw->inverter_temperature_c;
    frame.motor_temperature_c = raw->motor_temperature_c;
    frame.inverter_temperature_valid = raw->inverter_temperature_valid;
    frame.motor_temperature_valid = raw->motor_temperature_valid;
    const unsigned index = atomic_load_explicit(&active_setpoint, memory_order_acquire);
    drive_current_step(&drive.realtime, &frame, &setpoints[index]);
    if ((uint32_t)(board_now_us() - started_us) > project_config.control_budget_us)
        drive_current_timing_fault(&drive.realtime);
    board_apply(drive.realtime.sample.output.duty, drive.realtime.sample.output.gate_enabled);
    completed_frames++;
}
static void background_tasks(uint32_t now) {
    const uint32_t ready = scheduler_poll(&scheduler, now);
    if (!ready || !completed_frames)
        return;
    const uint32_t interrupt_state = platform_irq_save();
    DriveSample sample = drive.realtime.sample;
    const DriveMonitor monitor = drive.realtime.monitor;
    if (ready & (1u << TASK_DIAGNOSTICS))
        drive.realtime.monitor = (DriveMonitor){0};
    platform_irq_restore(interrupt_state);
    const TorqueSnapshot torque = torque_sample(now);
    sample.frame.load_torque_nm = torque.torque_nm;
    sample.frame.load_torque_valid = torque.valid;
    drive_observe(&drive, &sample);
    if (ready & (1u << TASK_DIAGNOSTICS))
        drive_diagnostics(&drive, &monitor, now, scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
    if (ready & (1u << TASK_CONTROL)) {
        drive_control(&drive, scheduler.tasks[TASK_CONTROL].elapsed_us);
        control_parameter_revision=parameters.revision;
    }
    if (ready & (1u << TASK_COMMUNICATION)) {
#if ABD_ENABLE_ETHERCAT
        DriveCommand command =
            host_dual_command(&host, &host_mailbox, &ethercat_host, ECAT_MAILBOX, now,
                              &drive.config, &drive.previous_output);
#else
        DriveCommand command =
            host_command(&host, &host_mailbox, now, &drive.config, &drive.previous_output);
#endif
        if (parameters_saving(&parameters)) {
            command.enable=false; command.calibrate=false; command.reset_fault=false;
            host.enable_requested=false; host.calibration_requested=false; host.reset_pending=false;
#if ABD_ENABLE_ETHERCAT
            ethercat_host.enable_requested=false; ethercat_host.calibration_requested=false; ethercat_host.reset_pending=false;
#endif
        }
        drive_command(&drive, &command);
        if (!parameters_saving(&parameters)) host_parameters(&host, &drive, &project_config);
#if ABD_ENABLE_ETHERCAT
        if (!parameters_saving(&parameters)) host_parameters(&ethercat_host, &drive, &project_config);
#endif
    }
    if (ready & (1u << TASK_CALIBRATION))
        drive_calibration(&drive, scheduler.tasks[TASK_CALIBRATION].elapsed_us);
    const unsigned next = 1u - atomic_load_explicit(&active_setpoint, memory_order_relaxed);
    drive_setpoint(&drive, &setpoints[next]);
    setpoints[next].parameter_revision=parameters.revision;
    atomic_store_explicit(&active_setpoint, next, memory_order_release);
    parameters_service(&parameters,&drive,&project_config,&parameter_mailbox,0,host.owner,
        sample.parameter_revision==control_parameter_revision ? sample.parameter_revision : 0,
        host.owner && !host.timed_out && !host.command_bad,
        !drive.command.enable && !drive.command.calibrate && !drive.previous_output.gate_enabled &&
        !sample.output.gate_enabled && !drive.calibrating && !host.calibration_requested);
    if (ready & (1u << TASK_COMMUNICATION)) {
        host_feedback_on_request(&host, &host_mailbox, &sample.frame, &drive.config,
                                 &drive.previous_output);
#if ABD_ENABLE_ETHERCAT
        host_feedback(&ethercat_host, ECAT_MAILBOX, &sample.frame, &drive.config,
                      &drive.previous_output);
#endif
    }
}
static void publish_identity(void) {
    const uint8_t build[32] = BUILD_ID_BYTES;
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
    identity.boot = boot;
    identity.boot_inverse = ~boot;
    identity.reset_handler = platform_entry();
    identity.clock_hz = platform_clock_hz();
    platform_fence();
    identity.magic = 0x42415641u;
    platform_fence();
}
int main(void) {
    if (!board_init(&board_config))
        protection_stop();
#if ABD_ENABLE_ETHERCAT
    ABD_SHARED->ready = 0;
    ABD_SHARED->operational = 0;
    ABD_SHARED->transport_fault = 0;
#endif
    host_init_checked(&host, &host_mailbox);
#if ABD_ENABLE_ETHERCAT
    host_init(&ethercat_host, ECAT_MAILBOX);
    platform_fence();
#endif
    if (!drive_init(&drive, &project_config))
        protection_stop();
    publish_identity();
    parameters_init(&parameters,&drive,&project_config,parameter_flash_storage(parameter_flash_resumed),identity.boot);
    parameters_mailbox_init(&parameters,&parameter_mailbox);
    control_parameter_revision=parameters.revision;
#if ABD_ENABLE_ETHERCAT
    platform_fence(); ABD_SHARED->ready=1; platform_fence();
#endif
    drive_setpoint(&drive, &setpoints[0]);
    setpoints[0].parameter_revision=parameters.revision;
    setpoints[1] = setpoints[0];
    atomic_init(&active_setpoint, 0);
    if (project_config.angle_source == ANGLE_ENCODER &&
        (!encoder_start(&encoder_config, &encoder_uart, board_uart_clock_hz(), board_now_us())))
        protection_stop();
    if (!torque_start(&torque_uart_config, board_uart_clock_hz(), board_now_us()))
        protection_stop();
    if (!platform_watchdog_start())
        protection_stop();
    if (!scheduler_init(&scheduler, project_config.task_period_us, board_now_us()))
        protection_stop();
    if (!board_start())
        protection_stop();
    uint32_t fed_frame = 0;
    for (;;) {
        encoder_service(board_now_us());
        torque_service(board_now_us());
        board_poll();
        background_tasks(board_now_us());
        const uint32_t frame = completed_frames;
        if (frame != fed_frame) {
            fed_frame = frame;
            platform_watchdog_feed();
        }
    }
}
