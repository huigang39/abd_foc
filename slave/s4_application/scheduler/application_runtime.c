#include "application_runtime.h"
#include "control_exchange.h"
#include "hardware_exchange.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include "calibration.h"
#include "control.h"
#include "host.h"
#include "sdo.h"
#include "sound.h"
#include "platform.h"
#include "profiler.h"
#include "event_log.h"
#include <math.h>
#include <string.h>

PLATFORM_NOINIT(".host_mailbox", 4) volatile HostMailbox host_mailbox;
PLATFORM_NOINIT(".sdo_mailbox", 4) volatile SdoMailbox sdo_mailbox;
COLD_RAM static SdoService sdo;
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
static bool scheduler_clock_armed;
static uint32_t cpu_window_started_us;
static uint64_t cpu_busy_ticks;
static uint32_t cpu_window_peak_ticks;
static uint32_t event_prev_faults[FAULT_WORD_COUNT];
static uint32_t event_prev_warnings[FAULT_WORD_COUNT];
static uint32_t event_prev_reset_sequence;
static uint8_t event_prev_comm_source;
static uint8_t event_prev_enable_state;
static bool event_state_initialized;

void application_runtime_accept_boot_handoff(const BootHandoff *handoff) {
    BootReason reason = BOOT_REASON_COLD;
    uint32_t version = 0u;
    (void)boot_handoff_read(handoff, &reason, &version);
}

static void record_comm_source(uint8_t source, uint32_t owner, uint32_t now) {
    if (!event_log_is_enabled())
        return;
    if (source != event_prev_comm_source) {
        const uint32_t code = ((uint32_t)event_prev_comm_source << 8) | (uint32_t)source;
        event_prev_comm_source = source;
        event_log_record_fg(
            (uint8_t)EVENT_KIND_COMM_SOURCE, (uint8_t)EVENT_LEVEL_INFO, source, now, code, owner);
    }
}

static void record_runtime_events(const uint32_t wire_faults[FAULT_WORD_COUNT],
                                  const uint32_t wire_warnings[FAULT_WORD_COUNT],
                                  bool gate_enabled,
                                  uint32_t now) {
    if (!event_log_is_enabled())
        return;
    const uint8_t enable_state = (gate_enabled ? 1u : 0u) | (drive.calibrating ? 2u : 0u);
    if (!event_state_initialized) {
        for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
            event_prev_faults[i] = wire_faults[i];
            event_prev_warnings[i] = wire_warnings[i];
            if (wire_faults[i]) {
                const uint32_t code = i | ((uint32_t)drive.previous_output.error_code << 16);
                event_log_record_fg((uint8_t)EVENT_KIND_FAULT_SET,
                                    (uint8_t)EVENT_LEVEL_ERROR,
                                    (uint8_t)i,
                                    now,
                                    code,
                                    wire_faults[i]);
            }
            if (wire_warnings[i]) {
                event_log_record_fg((uint8_t)EVENT_KIND_WARNING_SET,
                                    (uint8_t)EVENT_LEVEL_WARN,
                                    (uint8_t)i,
                                    now,
                                    i,
                                    wire_warnings[i]);
            }
        }
        event_prev_reset_sequence = drive.reset_sequence;
        event_prev_enable_state = enable_state;
        event_state_initialized = true;
        return;
    }
    if (drive.reset_sequence != event_prev_reset_sequence) {
        event_prev_reset_sequence = drive.reset_sequence;
        event_log_record_fg((uint8_t)EVENT_KIND_RESET,
                            (uint8_t)EVENT_LEVEL_INFO,
                            0u,
                            now,
                            drive.reset_sequence,
                            event_prev_faults[0]);
    }
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i) {
        const uint32_t f_added = wire_faults[i] & ~event_prev_faults[i];
        const uint32_t f_cleared = event_prev_faults[i] & ~wire_faults[i];
        if (f_added) {
            const uint32_t code = i | ((uint32_t)drive.previous_output.error_code << 16);
            event_log_record_fg((uint8_t)EVENT_KIND_FAULT_SET,
                                (uint8_t)EVENT_LEVEL_ERROR,
                                (uint8_t)i,
                                now,
                                code,
                                f_added);
        }
        if (f_cleared) {
            event_log_record_fg((uint8_t)EVENT_KIND_FAULT_CLEAR,
                                (uint8_t)EVENT_LEVEL_INFO,
                                (uint8_t)i,
                                now,
                                i,
                                f_cleared);
        }
        event_prev_faults[i] = wire_faults[i];

        const uint32_t w_added = wire_warnings[i] & ~event_prev_warnings[i];
        const uint32_t w_cleared = event_prev_warnings[i] & ~wire_warnings[i];
        if (w_added) {
            event_log_record_fg((uint8_t)EVENT_KIND_WARNING_SET,
                                (uint8_t)EVENT_LEVEL_WARN,
                                (uint8_t)i,
                                now,
                                i,
                                w_added);
        }
        if (w_cleared) {
            event_log_record_fg((uint8_t)EVENT_KIND_WARNING_CLEAR,
                                (uint8_t)EVENT_LEVEL_INFO,
                                (uint8_t)i,
                                now,
                                i,
                                w_cleared);
        }
        event_prev_warnings[i] = wire_warnings[i];
    }
    if (enable_state != event_prev_enable_state) {
        const uint32_t code = (uint32_t)enable_state | ((uint32_t)event_prev_enable_state << 8) |
                              (((uint32_t)(uint8_t)drive.command.mode) << 16);
        event_prev_enable_state = enable_state;
        event_log_record_fg((uint8_t)EVENT_KIND_ENABLE_CHANGE,
                            (uint8_t)EVENT_LEVEL_INFO,
                            enable_state,
                            now,
                            code,
                            drive.previous_output.error_code);
    }
}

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
            const uint32_t comm_period = drive.config.task_period_us[TASK_COMMUNICATION];
            sdo.cpu_load =
                (SdoCpuLoad){.background_busy_bp = bp > 10000u ? 10000u : (uint32_t)bp,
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
    scheduler_clock_armed = false;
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
    if (drive.command.valid)
        drive.command.issued_us = power_resume_us;
    event_log_record_fg((uint8_t)EVENT_KIND_RESET,
                        (uint8_t)EVENT_LEVEL_INFO,
                        1u,
                        power_resume_us,
                        drive.reset_sequence,
                        0u);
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
    if (hardware_exchange.calibration.report.sequence != 0u)
        sdo.gw_calibration_report = hardware_exchange.calibration.report;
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
    uint32_t completed_tasks = 0u;
    if (ready & (1u << TASK_COMMUNICATION)) {
        if (service_communication)
            service_communication();
        const ProfilerSpan comm_span = profiler_task_begin();
#include "composition/main_command.inc"
        record_comm_source(comm_source, comm_owner, now);
        if (sdo_control_saving(&sdo)) {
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
        const uint32_t resume_delay = temperature_period < 10000u        ? 20000u
                                      : temperature_period < 0x40000000u ? temperature_period * 2u
                                                                         : 0x7fffffffu;
        bool feedback_ready = !power_resume_pending;
        if (power_resume_pending && now - power_resume_us >= resume_delay &&
            control_exchange.healthy && hardware_exchange.healthy && temperature_ready &&
            sample.output.offset_ready)
            feedback_ready =
                drive_state_resume_feedback(&drive, &command, torque_valid, &power_resume_pending);
        sdo_guard_power(&sdo, &command, power_idle, feedback_ready);
        drive_state_command(&drive, &command);
        if (!sdo_saving(&sdo))
            host_tuning(&host, &drive, &project_config);
#include "composition/main_tuning.inc"
        profiler_task_end(PROFILER_TASK_COMMUNICATION, comm_span);
        completed_tasks |= 1u << TASK_COMMUNICATION;
    }
    for (unsigned index = 0; index < TASK_COUNT; ++index) {
        const unsigned task = scheduler.order[index];
        if (completed_tasks & (1u << task))
            continue;
        if (!(ready & (1u << task)) &&
            !(task == TASK_DIAGNOSTICS && control_exchange.monitor_ready))
            continue;
        if (service_communication)
            service_communication();
        if (task == TASK_DIAGNOSTICS &&
            (control_exchange.monitor_ready ||
             (!control_exchange.healthy && (ready & (1u << TASK_DIAGNOSTICS))))) {
            const ProfilerSpan diag_span = profiler_task_begin();
            fault_update_diagnostics(&drive,
                                     &monitor,
                                     now,
                                     control_exchange.monitor_ready
                                         ? control_exchange.diagnostics_elapsed_us
                                         : scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
            profiler_task_end(PROFILER_TASK_DIAGNOSTICS, diag_span);
        }
        if (task == TASK_CONTROL) {
            const ProfilerSpan control_span = profiler_task_begin();
            drive.sample.frame.load_torque_valid = torque_valid;
            control_loop_step(&drive, scheduler.tasks[TASK_CONTROL].elapsed_us);
#include "composition/main_revision_update.inc"
            profiler_task_end(PROFILER_TASK_CONTROL, control_span);
        }
        if (task == TASK_CALIBRATION) {
            const ProfilerSpan cal_span = profiler_task_begin();
            calibration_step(&drive, scheduler.tasks[TASK_CALIBRATION].elapsed_us);
            if (drive.calibrating && drive.calibration_kind && drive.encoder_calibration_ready &&
                !drive.encoder_calibration_requested) {
                drive.encoder_calibration_requested = true;
                const uint8_t target = drive.calibration_kind == 1u   ? 0u
                                       : drive.calibration_kind == 2u ? 1u
                                                                      : 2u;
                if (!hardware_exchange_calibrate(&hardware_exchange, target, now)) {
                    drive.calibration_error = CAL_REASON_ENCODER_UNAVAILABLE;
                    drive.calibrating = false;
                    fault_trip(&drive, FAULT_CALIBRATION, &drive.previous_output);
                }
            }
            profiler_task_end(PROFILER_TASK_CALIBRATION, cal_span);
        }
        if (task == TASK_TEMPERATURE && temperature_task) {
            const ProfilerSpan temp_span = profiler_task_begin();
            temperature_task();
            profiler_task_end(PROFILER_TASK_TEMPERATURE, temp_span);
        }
#include "composition/main_sound_step.inc"
    }
    calibration_settle_alignment(&drive);
    if (!drive.calibrating || !drive.command.valid || !drive.command.calibrate)
        hardware_exchange_cancel(&hardware_exchange, now);
    DriveSetpoint setpoint;
    drive_state_setpoint(&drive, &setpoint);
    setpoint.sdo_revision = sdo.revision;
    hardware_exchange_guard(&hardware_exchange, &setpoint);
    hardware_exchange_publish(&hardware_exchange, application_clock_us());
    control_exchange_publish(&control_exchange, &setpoint, application_clock_us());
#include "composition/main_revision_confirmation.inc"
    const bool run_service =
        (ready & ((1u << TASK_COMMUNICATION) | (1u << TASK_DIAGNOSTICS))) != 0u ||
        control_exchange.monitor_ready || sdo_saving(&sdo) || sdo.external_save ||
        sdo.startup_sound_cancelling || sdo.diagnostics[0] != 0x31474444u ||
        (sdo.requests[0][0] != 0u && sdo.requests[0][0] != sdo.sequence[0]) ||
        (sdo.requests[1][0] != 0u && sdo.requests[1][0] != sdo.sequence[1]);
    if (run_service) {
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
        sdo.diagnostics[0] = 0x31474444u;
        sdo.diagnostics[1] = now;
        sdo.diagnostics[2] = wire_faults[0];
        sdo.diagnostics[3] = wire_warnings[0];
        memcpy(sdo.diagnostics + 4, &hardware_exchange.encoder, sizeof(DriverStatistics));
        memcpy(sdo.diagnostics + 12, &hardware_exchange.torque, sizeof(DriverStatistics));
        sdo.diagnostics[20] = SDO_TIMING_MAGIC;
        memcpy(
            sdo.diagnostics + 21, &hardware_exchange.telemetry.foc_timing, 8u * sizeof(uint32_t));
        sdo.diagnostics[36] = hardware_exchange.telemetry.foc_timing.counter_hz;
        sdo.diagnostics[29] = 0x31444e53u;
        float sound_avail_a = sample.sound_available_a;
        if (sound_avail_a == SOUND_AVAILABLE_LAZY_SENTINEL) {
            const float limit_a = drive.config.current.current_limit_a;
            const float iq_abs = fabsf(sample.output.iq_a);
            const float id_abs = fabsf(sample.output.id_a);
            const float avail =
                iq_abs == 0.0f ? limit_a : sqrtf(fmaxf(0.0f, limit_a * limit_a - iq_abs * iq_abs));
            sound_avail_a = fmaxf(0.0f, avail - id_abs);
        }
        memcpy(sdo.diagnostics + 30, &sample.sound_amplitude_a, sizeof(float));
        memcpy(sdo.diagnostics + 31, &sound_avail_a, sizeof(float));
        memcpy(sdo.diagnostics + 32, &drive.config.current.current_limit_a, sizeof(float));
        sdo.diagnostics[33] = 0x31534e53u;
        sdo.diagnostics[34] = sample.output.sensorless_stage;
        sdo.diagnostics[35] = sample.output.sensorless_error;
        for (unsigned i = 0u; i < FAULT_WORD_COUNT - 1u; ++i) {
            sdo.diagnostics[37u + i] = wire_faults[i + 1u];
            sdo.diagnostics[37u + (FAULT_WORD_COUNT - 1u) + i] = wire_warnings[i + 1u];
        }
        record_runtime_events(wire_faults, wire_warnings, sample.output.gate_enabled, now);
#include "composition/main_diagnostics.inc"
        const ProfilerSpan sdo_span = profiler_task_begin();
        sdo_service(&sdo,
                    &drive,
                    &project_config,
                    &sdo_mailbox,
                    0,
                    host.owner,
                    applied_sdo_revision,
                    host.owner && !host.timed_out && !host.command_bad,
                    disabled);
        if (profiler_is_enabled() != drive.config.profiling_enabled)
            profiler_set_enabled(drive.config.profiling_enabled);
        if (event_log_is_enabled() != drive.config.event_log_enabled)
            event_log_set_enabled(drive.config.event_log_enabled);
        profiler_task_end(PROFILER_TASK_SDO, sdo_span);
    }
    if ((ready & (1u << TASK_COMMUNICATION)) && !storage_busy) {
        const ProfilerSpan fb_span = profiler_task_begin();
        if (service_communication)
            service_communication();
        DriveOutput feedback = drive.previous_output;
        feedback.gate_enabled = sample.output.gate_enabled;
        if (!feedback.gate_enabled) {
            feedback.id_a = 0.0f;
            feedback.iq_a = 0.0f;
        }
        feedback.input_power_w = sample.output.gate_enabled ? sample.output.input_power_w : 0.0f;
        host.completed_calibrations = sdo.completed_calibrations;
        if (!host.tuning_sequence)
            host.tuning_values[5] = calibration_telemetry_angle(&drive);
        host_feedback(&host, &host_mailbox, &drive.sample.frame, &drive.config, &feedback);
#include "composition/main_feedback.inc"
        profiler_task_end(PROFILER_TASK_FEEDBACK, fb_span);
    }
}

static void background_tasks(uint32_t now) {
    if (!scheduler_clock_armed) {
        for (unsigned i = 0u; i < TASK_COUNT; ++i) {
            scheduler.tasks[i].released_us = now;
            scheduler.tasks[i].executed_us = now;
        }
        cpu_load_reset_window(now);
        scheduler_clock_armed = true;
        return;
    }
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
                              FlashStorage storage,
                              uint32_t session,
                              uint32_t feedback_timeout_us,
                              uint32_t hardware_timeout_us,
                              uint32_t (*clock_us)(void),
                              void (*temperature_poll)(void),
                              void (*communication_poll)(void)) {
    application_clock_us = 0;
    storage_busy = false;
    scheduler_clock_armed = false;
    temperature_task = temperature_poll;
    service_communication = communication_poll;
    if (!clock_us || !session || !drive_init(&drive, &project_config) ||
        !control_exchange_init(&control_exchange, current, feedback_timeout_us) ||
        !hardware_exchange_init(&hardware_exchange, hardware, hardware_timeout_us))
        return false;
#include "composition/main_transport_reset.inc"
    host_init(&host, &host_mailbox);
    sdo_init(&sdo, &drive, &project_config, storage, session);
    sdo_mailbox_init(&sdo, &sdo_mailbox);
#include "composition/main_transport_init.inc"
#include "composition/main_revision_init.inc"
#include "composition/main_alias_init.inc"
#include "composition/main_transport_task_init.inc"
    if (!scheduler_init(
            &scheduler, drive.config.task_period_us, drive.config.task_priority, clock_us()))
        return false;
    platform_counter_start();
    profiler_init(platform_counter_hz(),
                  drive.config.foc_budget_us ? drive.config.foc_budget_us
                                             : drive.config.control_budget_us,
                  drive.config.task_period_us,
                  TASK_COUNT);
    profiler_set_enabled(drive.config.profiling_enabled);
    event_log_init();
    event_log_set_enabled(drive.config.event_log_enabled);
    memset(event_prev_faults, 0, sizeof(event_prev_faults));
    memset(event_prev_warnings, 0, sizeof(event_prev_warnings));
    event_prev_reset_sequence = drive.reset_sequence;
    event_prev_comm_source = (uint8_t)EVENT_COMM_NONE;
    event_prev_enable_state = 0u;
    event_state_initialized = false;
    event_log_record_fg(
        (uint8_t)EVENT_KIND_BOOT, (uint8_t)EVENT_LEVEL_INFO, 0u, clock_us(), session, sdo.boot);
    sdo.cpu_load = (SdoCpuLoad){0};
    cpu_load_reset_window(clock_us());
    DriveSetpoint setpoint;
    drive_state_setpoint(&drive, &setpoint);
    setpoint.sdo_revision = sdo.revision;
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

bool application_runtime_set_feedback_reader(CurrentFeedbackReader reader) {
    if (!application_clock_us || !reader)
        return false;
    control_exchange_set_reader(&control_exchange, reader);
    return true;
}

void application_runtime_maintenance(void) {
    if (!application_clock_us)
        return;
    sdo_backup_poll(&sdo);
    if (sdo.save_client == 0)
        sdo_service(
            &sdo, &drive, &project_config, &sdo_mailbox, 0, host.owner, sdo.revision, false, true);
    if (sdo.external_save) {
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
