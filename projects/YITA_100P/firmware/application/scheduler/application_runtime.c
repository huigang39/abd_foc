#include "application_runtime.h"
#include "control_exchange.h"
#include "hardware_exchange.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include "calibration.h"
#include "control.h"
#include "host.h"
#include "parameters.h"
#include "sound.h"
#include "platform.h"
#include <string.h>

PLATFORM_NOINIT(".host_mailbox", 4) volatile HostMailbox host_mailbox;
PLATFORM_NOINIT(".parameter_mailbox", 4) volatile ParameterMailbox parameter_mailbox;
static Parameters parameters;
#include "board_policy.h"
#include "canfd_transport.h"
static CanFdTransport canfd_transport;
static DriveState drive;
static ControlExchange control_exchange;
static HardwareExchange hardware_exchange;
static HostState host;
static uint32_t control_parameter_revision;
static TaskScheduler scheduler;
static uint32_t (*application_clock_us)(void);
static void (*temperature_task)(void);
static void (*service_communication)(void);
static uint32_t power_resume_us;
static bool power_resume_pending;

void application_runtime_resume(void) {
    if (!application_clock_us)
        return;
    const uint32_t now = application_clock_us();
    power_resume_us = now;
    power_resume_pending = true;
    control_exchange_resume(&control_exchange, now);
    hardware_exchange_cancel(&hardware_exchange, now);
    hardware_exchange_publish(&hardware_exchange, now);
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        scheduler.tasks[i].released_us = now;
        scheduler.tasks[i].executed_us = now;
    }
}

static void background_tasks(uint32_t now) {
    const uint32_t ready = scheduler_poll(&scheduler, now);
    if (!ready)
        return;
    DriveSample sample;
    if (!control_exchange_read(&control_exchange, application_clock_us, &sample))
        return;
    if (ready & (1u << TASK_DIAGNOSTICS))
        control_exchange_request_diagnostics(&control_exchange);
    DriveMonitor monitor = control_exchange.monitor;
    if (!control_exchange.healthy)
        monitor.events |= FAULT_TIMING;
    hardware_exchange_read(&hardware_exchange, application_clock_us);
    hardware_exchange_capture(&hardware_exchange, &sample.frame);
    const bool torque_valid = sample.frame.load_torque_valid;
    if (!hardware_exchange.healthy)
        monitor.events |= FAULT_TIMING;
    if (sample.reset_sequence == drive.reset_sequence)
        monitor.events |= control_exchange.feedback.delivery_faults;
    drive_state_capture(&drive, &sample);

    if (drive.config.torque.sensor_enabled) {
        drive.sample.frame.load_torque_nm = drive.torque.reported_nm;
        drive.sample.frame.load_torque_valid = torque_valid && drive.torque.valid;
    }
    for (unsigned index = 0; index < TASK_COUNT; ++index) {
        if (service_communication) service_communication();
        const unsigned task = scheduler.order[index];
        if (!(ready & (1u << task)) &&
            !(task == TASK_DIAGNOSTICS && control_exchange.monitor_ready))
            continue;
        if (task == TASK_DIAGNOSTICS &&
            (control_exchange.monitor_ready ||
             (!control_exchange.healthy && (ready & (1u << TASK_DIAGNOSTICS)))))
            fault_update_diagnostics(&drive,
                                     &monitor,
                                     now,
                                     control_exchange.monitor_ready
                                         ? control_exchange.diagnostics_elapsed_us
                                         : scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
        if (task == TASK_CONTROL) {
            drive.sample.frame.load_torque_valid = torque_valid;
            control_loop_step(&drive, scheduler.tasks[TASK_CONTROL].elapsed_us);
        control_parameter_revision = parameters.revision;
        }
        if (task == TASK_COMMUNICATION) {
        canfd_transport_poll(&canfd_transport, &parameters, &drive.config, now);
        DriveCommand command = host_dual_command(&host,
                                                 &host_mailbox,
                                                 &canfd_transport.host,
                                                 &canfd_transport.mailbox,
                                                 now,
                                                 &drive.config,
                                                 &drive.previous_output);
            if (parameters_control_saving(&parameters)) {
                command.enable = false;
                command.calibrate = false;
                command.reset_fault = false;
                command.zero_torque = false;
                command.zero_position = false;
                host.enable_requested = false;
                host.calibration_requested = false;
                host.reset_pending = false;
                canfd_transport.host.enable_requested = false;
                canfd_transport.host.calibration_requested = false;
                canfd_transport.host.reset_pending = false;
            }
            const bool power_idle = !sample.output.gate_enabled &&
                !drive.calibrating && !drive.torque.zero.active;
            const bool temperature_ready =
                (!(drive.config.fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) ||
                 sample.frame.motor_temperature_valid) &&
                (!(drive.config.fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) ||
                 sample.frame.inverter_temperature_valid);
            const uint32_t temperature_period = scheduler.tasks[TASK_TEMPERATURE].period_us;
            const uint32_t resume_delay = temperature_period < 10000u ? 20000u :
                temperature_period < 0x40000000u ? temperature_period * 2u : 0x7fffffffu;
            if (power_resume_pending && now - power_resume_us >= resume_delay &&
                control_exchange.healthy && hardware_exchange.healthy &&
                temperature_ready && sample.output.offset_ready &&
                (!drive.config.torque.sensor_enabled || (torque_valid && drive.torque.valid)))
                power_resume_pending = false;
            parameters_guard_power(&parameters, &command, power_idle, !power_resume_pending);
            drive_state_command(&drive, &command);
            if (!parameters_saving(&parameters))
                host_parameters(&host, &drive, &project_config);
            if (!parameters_saving(&parameters))
                host_parameters(&canfd_transport.host, &drive, &project_config);
        }
        if (task == TASK_CALIBRATION) {
            calibration_step(&drive, scheduler.tasks[TASK_CALIBRATION].elapsed_us);
            if (drive.calibrating && drive.calibration_kind && drive.encoder_calibration_ready &&
                !drive.encoder_calibration_requested) {
                drive.encoder_calibration_requested = true;
                const uint8_t target = drive.calibration_kind == 1u   ? 0u
                                       : drive.calibration_kind == 2u ? 1u
                                                                      : 2u;
                if (!hardware_exchange_calibrate(&hardware_exchange, target, now)) {
                    drive.calibration_error = 0xf4u;
                    drive.calibrating = false;
                    fault_trip(&drive, FAULT_CALIBRATION, &drive.previous_output);
                }
            }
        }
        if (task == TASK_TEMPERATURE && temperature_task)
            temperature_task();
        if (task == TASK_SOUND)
            sound_step(&drive, now);
    }
    calibration_settle_alignment(&drive);
    if (!drive.calibrating || !drive.command.valid || !drive.command.calibrate)
        hardware_exchange_cancel(&hardware_exchange, now);
    DriveSetpoint setpoint;
    drive_state_setpoint(&drive, &setpoint);
    setpoint.parameter_revision = parameters.revision;
    hardware_exchange_guard(&hardware_exchange, &setpoint);
    hardware_exchange_publish(&hardware_exchange, application_clock_us());
    control_exchange_publish(&control_exchange, &setpoint, application_clock_us());
    const uint32_t applied_parameter_revision =
        sample.parameter_revision == control_parameter_revision ? sample.parameter_revision : 0;
    const bool disabled = !drive.command.enable && !drive.command.calibrate &&
                          !drive.previous_output.gate_enabled && !sample.output.gate_enabled &&
                          !drive.calibrating && !drive.torque.zero.active &&
                          !host.calibration_requested;
    if (service_communication) service_communication();
    parameters.diagnostics[0] = 0x31474444u;
    parameters.diagnostics[1] = now;
    parameters.diagnostics[2] = drive.previous_output.faults;
    parameters.diagnostics[3] = drive.previous_output.warnings;
    memcpy(parameters.diagnostics + 4, &hardware_exchange.encoder, sizeof(DriverStatistics));
    memcpy(parameters.diagnostics + 12, &hardware_exchange.torque, sizeof(DriverStatistics));
    parameters.diagnostics[20] = 0x324d4954u;
    memcpy(parameters.diagnostics + 21, &hardware_exchange.telemetry.foc_timing, 8u * sizeof(uint32_t));
    parameters.diagnostics[36] = hardware_exchange.telemetry.foc_timing.counter_hz;
    parameters.diagnostics[29] = 0x31444e53u;
    memcpy(parameters.diagnostics + 30, &sample.sound_amplitude_a, sizeof(float));
    memcpy(parameters.diagnostics + 31, &sample.sound_available_a, sizeof(float));
    memcpy(parameters.diagnostics + 32, &drive.config.current.current_limit_a, sizeof(float));
    parameters.diagnostics[33] = 0x31534e53u;
    parameters.diagnostics[34] = sample.output.sensorless_stage;
    parameters.diagnostics[35] = sample.output.sensorless_error;
    parameters_service(&parameters,
                       &drive,
                       &project_config,
                       &canfd_transport.param_mailbox,
                       1,
                       canfd_transport.host.owner,
                       applied_parameter_revision,
                       (canfd_transport.host.owner && !canfd_transport.host.timed_out &&
                        !canfd_transport.host.command_bad) ||
                           disabled,
                       disabled);
    parameters_service(&parameters,
                       &drive,
                       &project_config,
                       &parameter_mailbox,
                       0,
                       host.owner,
                       applied_parameter_revision,
                       host.owner && !host.timed_out && !host.command_bad,
                       disabled);
    if (ready & (1u << TASK_COMMUNICATION)) {
        if (service_communication) service_communication();
        DriveOutput feedback = drive.previous_output;
        feedback.gate_enabled = sample.output.gate_enabled;
        host.completed_calibrations = parameters.completed_calibrations;
        if (!host.parameter_sequence)
            host.parameter_values[5] = calibration_encoder_angle(&drive);
        host_feedback(
            &host, &host_mailbox, &drive.sample.frame, &drive.config, &feedback);
        canfd_transport.host.completed_calibrations = parameters.completed_calibrations;
        canfd_transport_feedback(
            &canfd_transport, &drive.sample.frame, &drive.config, &feedback, now);
    }
}

bool application_runtime_init(CurrentTransport *current,
                              HardwareTransport *hardware,
                              ParameterStorage storage,
                              uint32_t session,
                              uint32_t feedback_timeout_us,
                              uint32_t hardware_timeout_us,
                              uint32_t (*clock_us)(void),
                              void (*temperature_poll)(void),
                              void (*communication_poll)(void)) {
    application_clock_us = 0;
    temperature_task = temperature_poll;
    service_communication = communication_poll;
    if (!clock_us || !session || !drive_init(&drive, &project_config) ||
        !control_exchange_init(&control_exchange, current, feedback_timeout_us) ||
        !hardware_exchange_init(&hardware_exchange, hardware, hardware_timeout_us))
        return false;
    host_init_checked(&host, &host_mailbox);
    canfd_transport_init(&canfd_transport,
                         &parameters,
                         BOARD_CANFD_NODE_ID,
                         BOARD_CANFD_NOMINAL_BPS,
                         BOARD_CANFD_DATA_BPS);
    parameters_init(&parameters, &drive, &project_config, storage, session);
    parameters_mailbox_init(&parameters, &parameter_mailbox);
    control_parameter_revision = parameters.revision;
    if (!scheduler_init(
            &scheduler, project_config.task_period_us, project_config.task_priority, clock_us()))
        return false;
    DriveSetpoint setpoint;
    drive_state_setpoint(&drive, &setpoint);
    setpoint.parameter_revision = parameters.revision;
    if (!control_exchange_publish(&control_exchange, &setpoint, clock_us()) ||
        !hardware_exchange_publish(&hardware_exchange, clock_us()))
        return false;
    application_clock_us = clock_us;
    return true;
}

void application_runtime_poll(void) {
    if (!application_clock_us) {
        return;
    }
    canfd_transport_poll(&canfd_transport, &parameters, &drive.config, application_clock_us());
    background_tasks(application_clock_us());
}

void application_runtime_maintenance(void) {
    if (!application_clock_us)
        return;
    parameters_backup_poll(&parameters);
    if (parameters.save_client == 0)
        parameters_service(&parameters,
                           &drive,
                           &project_config,
                           &parameter_mailbox,
                           0,
                           host.owner,
                           parameters.revision,
                           false,
                           true);
    if (parameters.external_save) {
        const bool disabled = false;
        (void)disabled;
    }
}

void application_runtime_prepare_storage(void) {
    if (application_clock_us)
        host_storage_begin(&host_mailbox);
}
