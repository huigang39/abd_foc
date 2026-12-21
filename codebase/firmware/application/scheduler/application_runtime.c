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
#include "composition/main_transport_state.inc"
static DriveState drive;
static ControlExchange control_exchange;
static HardwareExchange hardware_exchange;
static HostState host;
#include "composition/main_control_revision.inc"
static TaskScheduler scheduler;
static uint32_t (*application_clock_us)(void);
static void (*temperature_task)(void);
static void (*service_communication)(void);
static uint32_t power_resume_us;
static bool power_resume_pending;
static bool storage_busy;
static uint32_t cpu_window_started_us;
static uint64_t cpu_busy_ticks;
static uint32_t cpu_window_peak_ticks;

static void cpu_load_reset_window(uint32_t now) {
    cpu_window_started_us = now;
    cpu_busy_ticks = 0u;
    cpu_window_peak_ticks = 0u;
}

static void cpu_load_record(uint32_t now, uint32_t elapsed_ticks) {
    if (elapsed_ticks < 0x80000000u) {
        cpu_busy_ticks += elapsed_ticks;
        if (elapsed_ticks > cpu_window_peak_ticks)
            cpu_window_peak_ticks = elapsed_ticks;
    }
    const uint32_t window_us = now - cpu_window_started_us;
    if (window_us < 1000000u)
        return;
    const uint32_t counter_hz = platform_counter_hz();
    if (counter_hz > 0u) {
        const uint64_t window_ticks = ((uint64_t)window_us * counter_hz) / 1000000u;
        if (window_ticks > 0u) {
            const uint64_t bp = (cpu_busy_ticks * 10000u + window_ticks / 2u) / window_ticks;
            const uint64_t peak =
                ((uint64_t)cpu_window_peak_ticks * 1000000u + counter_hz / 2u) / counter_hz;
            uint32_t total_skipped = 0u;
            for (unsigned i = 0u; i < TASK_COUNT; ++i) {
                const uint32_t s = scheduler.tasks[i].skipped;
                if (UINT32_MAX - total_skipped < s)
                    total_skipped = UINT32_MAX;
                else
                    total_skipped += s;
            }
            const uint32_t comm_period = project_config.task_period_us[TASK_COMMUNICATION];
            parameters.cpu_load = (ParameterCpuLoad){
                .background_busy_bp = bp > 10000u ? 10000u : (uint32_t)bp,
                .background_peak_us = peak > UINT32_MAX ? UINT32_MAX : (uint32_t)peak,
                .background_skipped = total_skipped,
                .communication_skipped = scheduler.tasks[TASK_COMMUNICATION].skipped,
                .communication_hz = comm_period ? 1000000u / comm_period : 0u,
                .valid = true};
        }
    }
    cpu_load_reset_window(now);
}

void application_runtime_refresh_clock(void) {
    if (!application_clock_us)
        return;
    const uint32_t now = application_clock_us();
    control_exchange_resume(&control_exchange, now);
    hardware_exchange_cancel(&hardware_exchange, now);
    hardware_exchange_publish(&hardware_exchange, now);
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        scheduler.tasks[i].released_us = now;
        scheduler.tasks[i].executed_us = now;
    }
    cpu_load_reset_window(now);
}

void application_runtime_resume(void) {
    if (!application_clock_us)
        return;
    storage_busy = false;
    power_resume_us = application_clock_us();
    power_resume_pending = true;
    if (host.owner && !host.timed_out)
        host.last_command_us = power_resume_us;
    application_runtime_refresh_clock();
}

static void background_tasks_run(uint32_t now, uint32_t ready) {
    DriveSample sample;
    if (!control_exchange_read(&control_exchange, application_clock_us, &sample))
        return;
    if (ready & (1u << TASK_DIAGNOSTICS))
        control_exchange_request_diagnostics(&control_exchange);
    const bool output_active = drive.previous_output.gate_enabled || drive.command.enable ||
                               drive.command.calibrate || drive.calibrating;
    DriveMonitor monitor = control_exchange.monitor;
    if (!control_exchange.healthy && output_active)
        monitor.events |= FAULT_TIMING;
    hardware_exchange_read(&hardware_exchange, application_clock_us);
    hardware_exchange_capture(&hardware_exchange, &sample.frame);
    const bool torque_valid = sample.frame.load_torque_valid;
    if (!hardware_exchange.healthy && output_active)
        monitor.events |= FAULT_TIMING;
    if (sample.reset_sequence == drive.reset_sequence)
        monitor.events |= control_exchange.feedback.delivery_faults;
    drive_state_capture(&drive, &sample);

    if (drive.config.torque.sensor_enabled) {
        drive.sample.frame.load_torque_nm = drive.torque.reported_nm;
        drive.sample.frame.load_torque_valid = torque_valid && drive.torque.valid;
    }
    for (unsigned index = 0; index < TASK_COUNT; ++index) {
        if (service_communication)
            service_communication();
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
#include "composition/main_revision_update.inc"
        }
        if (task == TASK_COMMUNICATION) {
#include "composition/main_command.inc"
            if (parameters_control_saving(&parameters)) {
                command.enable = false;
                command.calibrate = false;
                command.reset_fault = false;
                command.zero_torque = false;
                command.zero_position = false;
                host.enable_requested = false;
                host.calibration_requested = false;
                host.reset_pending = false;
#include "composition/main_command_reset.inc"
            }
            const bool power_idle =
                !sample.output.gate_enabled && !drive.calibrating && !drive.torque.zero.active;
            const bool temperature_ready =
                (!(drive.config.fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) ||
                 sample.frame.motor_temperature_valid) &&
                (!(drive.config.fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) ||
                 sample.frame.inverter_temperature_valid);
            const uint32_t temperature_period = scheduler.tasks[TASK_TEMPERATURE].period_us;
            const uint32_t resume_delay = temperature_period < 10000u ? 20000u
                                          : temperature_period < 0x40000000u
                                              ? temperature_period * 2u
                                              : 0x7fffffffu;
            bool feedback_ready = !power_resume_pending;
            if (power_resume_pending && now - power_resume_us >= resume_delay &&
                control_exchange.healthy && hardware_exchange.healthy && temperature_ready &&
                sample.output.offset_ready)
                feedback_ready = drive_state_resume_feedback(
                    &drive, &command, torque_valid, &power_resume_pending);
            parameters_guard_power(&parameters, &command, power_idle, feedback_ready);
            drive_state_command(&drive, &command);
            if (!parameters_saving(&parameters))
                host_parameters(&host, &drive, &project_config);
#include "composition/main_parameters.inc"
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
#include "composition/main_sound_step.inc"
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
#include "composition/main_revision_confirmation.inc"
    const bool disabled = !drive.command.enable && !drive.command.calibrate &&
                          !drive.previous_output.gate_enabled && !sample.output.gate_enabled &&
                          !drive.calibrating && !drive.torque.zero.active &&
                          !host.calibration_requested;
#include "composition/main_alias_service.inc"
    if (service_communication)
        service_communication();
    uint32_t wire_faults[FAULT_WORD_COUNT];
    uint32_t wire_warnings[FAULT_WORD_COUNT];
    fault_words_encode(
        drive.previous_output.fault_words, drive.config.fault_word_bits, wire_faults);
    fault_words_encode(
        drive.previous_output.warning_words, drive.config.fault_word_bits, wire_warnings);
    parameters.diagnostics[0] = 0x31474444u;
    parameters.diagnostics[1] = now;
    parameters.diagnostics[2] = wire_faults[0];
    parameters.diagnostics[3] = wire_warnings[0];
    memcpy(parameters.diagnostics + 4, &hardware_exchange.encoder, sizeof(DriverStatistics));
    memcpy(parameters.diagnostics + 12, &hardware_exchange.torque, sizeof(DriverStatistics));
    parameters.diagnostics[20] = 0x324d4954u;
    memcpy(parameters.diagnostics + 21,
           &hardware_exchange.telemetry.foc_timing,
           8u * sizeof(uint32_t));
    parameters.diagnostics[36] = hardware_exchange.telemetry.foc_timing.counter_hz;
    parameters.diagnostics[29] = 0x31444e53u;
    memcpy(parameters.diagnostics + 30, &sample.sound_amplitude_a, sizeof(float));
    memcpy(parameters.diagnostics + 31, &sample.sound_available_a, sizeof(float));
    memcpy(parameters.diagnostics + 32, &drive.config.current.current_limit_a, sizeof(float));
    parameters.diagnostics[33] = 0x31534e53u;
    parameters.diagnostics[34] = sample.output.sensorless_stage;
    parameters.diagnostics[35] = sample.output.sensorless_error;
    for (unsigned i = 0u; i < 4u; ++i) {
        parameters.diagnostics[37u + i] = wire_faults[i + 1u];
        parameters.diagnostics[41u + i] = wire_warnings[i + 1u];
    }
#include "composition/main_diagnostics.inc"
    parameters_service(&parameters,
                       &drive,
                       &project_config,
                       &parameter_mailbox,
                       0,
                       host.owner,
                       applied_parameter_revision,
                       host.owner && !host.timed_out && !host.command_bad,
                       disabled);
    if ((ready & (1u << TASK_COMMUNICATION)) && !storage_busy) {
        if (service_communication)
            service_communication();
        DriveOutput feedback = drive.previous_output;
        feedback.gate_enabled = sample.output.gate_enabled;
        host.completed_calibrations = parameters.completed_calibrations;
        if (!host.parameter_sequence)
            host.parameter_values[5] = calibration_telemetry_angle(&drive);
        host_feedback(&host, &host_mailbox, &drive.sample.frame, &drive.config, &feedback);
#include "composition/main_feedback.inc"
    }
}

static void background_tasks(uint32_t now) {
    const uint32_t ready = scheduler_poll(&scheduler, now);
    if (!ready)
        return;
    const uint32_t started_ticks = platform_counter_read();
    background_tasks_run(now, ready);
    cpu_load_record(now, platform_counter_read() - started_ticks);
}

const DriveConfig *application_runtime_config(void) {
    return &drive.config;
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
    storage_busy = false;
    temperature_task = temperature_poll;
    service_communication = communication_poll;
    if (!clock_us || !session || !drive_init(&drive, &project_config) ||
        !control_exchange_init(&control_exchange, current, feedback_timeout_us) ||
        !hardware_exchange_init(&hardware_exchange, hardware, hardware_timeout_us))
        return false;
#include "composition/main_transport_reset.inc"
    host_init_checked(&host, &host_mailbox);
#include "composition/main_transport_init.inc"
    parameters_init(&parameters, &drive, &project_config, storage, session);
    parameters_mailbox_init(&parameters, &parameter_mailbox);
#include "composition/main_revision_init.inc"
#include "composition/main_alias_init.inc"
#include "composition/main_transport_task_init.inc"
    if (!scheduler_init(
            &scheduler, project_config.task_period_us, project_config.task_priority, clock_us()))
        return false;
    platform_counter_start();
    parameters.cpu_load = (ParameterCpuLoad){0};
    cpu_load_reset_window(clock_us());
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
#include "composition/main_transport_task_poll.inc"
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
#include "composition/main_alias_service.inc"
    }
}

void application_runtime_prepare_storage(void) {
    if (application_clock_us) {
        storage_busy = true;
        host_storage_begin(&host_mailbox);
    }
}
