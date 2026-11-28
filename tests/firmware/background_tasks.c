#include "drive.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

static DriveConfig configuration(void) {
    return (DriveConfig){
        .task_period_us = {2000, 5000, 2500, 1000},
        .calibration = {.start_s = 1.2f,
                        .ramp_s = 1,
                        .sweep_s = 1,
                        .hold_s = 1,
                        .travel_min_rad = 3,
                        .travel_max_rad = 10,
                        .repeat_tolerance_rad = 0.5f,
                        .reverse_tolerance_rad = 1.5f,
                        .output_min_ratio = 0.25f,
                        .output_max_ratio = 4,
                        .coherence_min = 0.5f},
        .fault_enabled_mask = (FAULT_ALL & ~(uint32_t)(FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE)),
        .adc_rail = 0.01f,
        .control_interval_limit_us = 130,
        .control_budget_us = 40,
        
        .calibration_enabled = true,
        .current = {.kp_d = 0.5f, .kp_q = 0.5f, .ki = 10, .current_limit_a = 2},
        .modulation = {.duty_min = 0.04f, .duty_max = 0.96f},
        .adc_current_scale_a = {10, 10, 10},
        .adc_offset_tolerance = 0.025f,
        .offset_samples = 4,
        .sample_period_us = 50,
        .current_divider = 1,
        .command_timeout_us = 20000,
        .bus_min_v = 20,
        .bus_max_v = 60,
        .pole_pairs = 3,
        .ratio = 1,
        .calibration_current_a = 1,
        .angle_source = ANGLE_ENCODER,
        .selected_fault_policies = true,
        .bus_protection_enabled = true,
        .speed_observer = {.bandwidth_hz = 50, .max_sample_interval_s = 0.002f, .direction = 1},
        .speed = {.kp = 0.5f, .ki = 1, .current_limit_a = 2, .speed_limit_rad_s = 10}};
}
static void independent_tasks(void) {
    DriveConfig c = configuration();
    DriveState s;
    TaskScheduler scheduler;
    DriveSetpoint ref;
    assert(drive_init(&s, &c));
    assert(drive_set_alignment(&s, 0, 1));
    assert(scheduler_init(&scheduler, c.task_period_us, 0));
    drive_setpoint(&s, &ref);
    DriveFrame frame = {
        .phase_adc = {0.5f, 0.5f, 0.5f}, .bus_v = 48, .motor_valid = true, .output_valid = true};
    for (uint32_t now = 50; now <= 1000000; now += 50) {
        frame.now_us = now;
        frame.motor_angle_rad = (float)now * 1e-6f;
        frame.output_angle_rad = frame.motor_angle_rad;
        const float calibration_time = s.calibration_time_s;
        const float observer_phase = s.observer.phase_rad;
        drive_current_step(&s.realtime, &frame, &ref);
        assert(s.calibration_time_s == calibration_time && s.observer.phase_rad == observer_phase);
        const uint32_t due = scheduler_poll(&scheduler, now);
        if (!due)
            continue;
        drive_observe(&s, &s.realtime.sample);
        const DriveRealtime realtime = s.realtime;
        if (due & (1u << TASK_DIAGNOSTICS))
            drive_diagnostics(&s, &s.realtime.monitor, now,
                              scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
        if (due & (1u << TASK_CONTROL))
            drive_control(&s, scheduler.tasks[TASK_CONTROL].elapsed_us);
        if (due & (1u << TASK_COMMUNICATION)) {
            const DriveCommand cmd = {.valid = true,
                                      .enable = true,
                                      .mode = MODE_SPEED,
                                      .speed_rad_s = 1,
                                      .issued_us = now};
            drive_command(&s, &cmd);
        }
        if (due & (1u << TASK_CALIBRATION))
            drive_calibration(&s, scheduler.tasks[TASK_CALIBRATION].elapsed_us);
        drive_setpoint(&s, &ref);
        assert(!memcmp(&realtime, &s.realtime, sizeof(realtime)));
        if (due & (1u << TASK_DIAGNOSTICS))
            s.realtime.monitor = (DriveMonitor){0};
        assert(!s.faults && !s.policy_faults);
    }
    const uint32_t expected[TASK_COUNT] = {500, 200, 400, 1000};
    for (unsigned i = 0; i < TASK_COUNT; ++i)
        assert(scheduler.tasks[i].runs == expected[i] && !scheduler.tasks[i].skipped);
    assert(s.realtime.sample.output.gate_enabled);
    assert(fabsf(s.previous_output.speed_rad_s - 1) < 0.01f);
}
static void diagnostics_keep_transients_and_reset_requests(void) {
    DriveConfig c = configuration();
    DriveState s;
    DriveSetpoint ref;
    assert(drive_init(&s, &c));
    drive_setpoint(&s, &ref);
    DriveFrame frame = {
        .phase_adc = {0.5f, 0.5f, 0.5f}, .bus_v = 48, .motor_valid = true, .output_valid = true};
    for (uint32_t now = 50; now <= 5000; now += 50) {
        frame.now_us = now;
        frame.bus_v = now == 350 ? 80 : 48;
        drive_current_step(&s.realtime, &frame, &ref);
    }
    drive_observe(&s, &s.realtime.sample);
    assert(s.sample.frame.bus_v == 48 && !s.faults);
    drive_diagnostics(&s, &s.realtime.monitor, 5000, 5000);
    assert(s.policy_faults == FAULT_VOLTAGE);
    s.faults = FAULT_NUMERIC;
    DriveCommand cmd = {.valid = true, .reset_fault = true};
    drive_command(&s, &cmd);
    cmd.reset_fault = false;
    drive_command(&s, &cmd);
    assert(s.reset_pending);
    drive_diagnostics(&s, &s.realtime.monitor, 10000, 5000);
    assert(!s.reset_pending && !s.faults && !s.policy_faults && s.reset_sequence == 1);
}
static void rollover_and_late_release(void) {
    TaskScheduler s;
    const uint32_t periods[TASK_COUNT] = {1000, 2000, 2500, 4000};
    const uint32_t start = UINT32_MAX - 500u;
    assert(scheduler_init(&s, periods, start));
    assert(!scheduler_poll(&s, start + 999u));
    assert(scheduler_poll(&s, start + 1000u) == (1u << TASK_COMMUNICATION));
    assert(scheduler_poll(&s, start + 10000u) == 15u);
    assert(s.tasks[TASK_COMMUNICATION].runs == 2 && s.tasks[TASK_COMMUNICATION].skipped == 8);
    assert(s.tasks[TASK_COMMUNICATION].elapsed_us == 9000);
    assert(!scheduler_poll(&s, start + 10000u));
}
static void slow_calibration(void) {
    DriveConfig c = configuration();
    c.task_period_us[TASK_CALIBRATION] = 10000;
    DriveState s;
    TaskScheduler scheduler;
    DriveSetpoint ref;
    assert(drive_init(&s, &c));
    assert(scheduler_init(&scheduler, c.task_period_us, 0));
    drive_setpoint(&s, &ref);
    DriveFrame frame = {
        .phase_adc = {0.5f, 0.5f, 0.5f}, .bus_v = 48, .motor_valid = true, .output_valid = true};
    uint32_t finished = 0;
    for (uint32_t now = 50; now < 16000000; now += 50) {
        frame.now_us = now;
        const unsigned cycle = s.calibration_cycles;
        const float u = fmaxf(0, fminf(1, s.calibration_time_s));
        const float progress = u * u * (3 - 2 * u);
        float electrical =
            cycle < 3 ? 6.2831853f * (cycle + progress) : 6.2831853f * (6 - cycle - progress);
        if (cycle == 6)
            electrical = 0;
        frame.motor_angle_rad = remainderf((electrical + 0.7f) / 3, 6.2831853f);
        frame.output_angle_rad = frame.motor_angle_rad;
        drive_current_step(&s.realtime, &frame, &ref);
        const uint32_t due = scheduler_poll(&scheduler, now);
        if (!due)
            continue;
        drive_observe(&s, &s.realtime.sample);
        if (due & (1u << TASK_DIAGNOSTICS)) {
            drive_diagnostics(&s, &s.realtime.monitor, now,
                              scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
            s.realtime.monitor = (DriveMonitor){0};
        }
        if (due & (1u << TASK_CONTROL))
            drive_control(&s, scheduler.tasks[TASK_CONTROL].elapsed_us);
        if (due & (1u << TASK_COMMUNICATION)) {
            const DriveCommand cmd = {.valid = true, .calibrate = true, .issued_us = now};
            drive_command(&s, &cmd);
        }
        if (due & (1u << TASK_CALIBRATION))
            drive_calibration(&s, scheduler.tasks[TASK_CALIBRATION].elapsed_us);
        drive_setpoint(&s, &ref);
        assert(!s.faults && !s.calibration_error);
        if (s.aligned) {
            finished = now;
            break;
        }
    }
    assert(finished >= 14000000 && finished <= 14400000);
    assert(fabsf(s.electrical_offset_rad - 0.7f) < 0.01f);
    assert(!ref.enabled && !s.calibrating);
}
int main(void) {
    independent_tasks();
    diagnostics_keep_transients_and_reset_requests();
    rollover_and_late_release();
    slow_calibration();
    puts("independent background tasks, snapshot isolation, diagnostic peaks, reset retention, "
         "timer rollover: PASS");
}
