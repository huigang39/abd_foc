#include "drive_internal.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

#define TAU 6.28318530717958647692f

static DriveState checkpoint(uint32_t mask) {
    DriveConfig config = {
        .task_period_us = {1000, 1000, 1000, 1000},
        .calibration = {.start_s=1.2f, .ramp_s=1, .sweep_s=1, .hold_s=1,
            .travel_min_rad=3, .travel_max_rad=10, .repeat_tolerance_rad=0.5f,
            .reverse_tolerance_rad=1.5f, .output_min_ratio=0.25f, .output_max_ratio=4,
            .coherence_min=0.5f},
        .fault_enabled_mask=mask, .adc_rail=0.002f, .control_interval_limit_us=1500,
        .control_budget_us=1000, .calibration_enabled=true,
        .current={.kp_d=0.5f, .kp_q=0.5f, .ki=10, .current_limit_a=2},
        .modulation={.duty_min=0.04f, .duty_max=0.96f}, .adc_current_scale_a={10,10,10},
        .adc_offset_tolerance=0.025f, .offset_samples=1, .sample_period_us=1000,
        .current_divider=1, .command_timeout_us=60000, .bus_min_v=20, .bus_max_v=60,
        .pole_pairs=3, .ratio=51, .calibration_current_a=1, .angle_source=ANGLE_ENCODER,
#if ABD_ENABLE_SPEED
        .speed_observer={.bandwidth_hz=100, .max_sample_interval_s=0.01f, .direction=1},
        .speed={.kp=0.1f, .ki=1, .current_limit_a=2, .speed_limit_rad_s=100},
        .speed_output_axis=true,
#endif
    };
    DriveState s;
    assert(drive_init(&s, &config));
    s.command = (DriveCommand){.valid=true, .calibrate=true};
    s.calibrating = s.was_calibrate = true;
    s.sample.output.offset_ready = true;
    s.sample.frame.motor_valid = s.sample.frame.output_valid = true;
    s.calibration_cycles = 1;
    s.calibration_time_s = 2;
    s.calibration_motion = TAU / config.pole_pairs;
    s.calibration_output_motion = s.calibration_motion / config.ratio;
    s.calibration_output_valid = s.output_direction_ready = true;
    s.previous_output.gate_enabled = true;
    return s;
}

int main(void) {
    const uint32_t bits[] = {FAULT_CALIBRATION_TRAVEL, FAULT_CALIBRATION_DIRECTION,
        FAULT_CALIBRATION_ANGLE, FAULT_CALIBRATION_OUTPUT, FAULT_CALIBRATION_COHERENCE};
    for (unsigned reason=0; reason<5; ++reason) {
#if !ABD_ENABLE_SPEED
        if (reason == 3) continue;
#endif
        for (unsigned selection=0; selection<3; ++selection) {
            const uint32_t mask = selection == 0 ? bits[reason] : selection == 1 ? FAULT_CALIBRATION : 0;
            DriveState s = checkpoint(mask);
            switch (reason) {
                case 0: s.calibration_motion=0; break;
                case 1: s.encoder_direction=-1; break;
                case 2: s.calibration_reference=1; break;
                case 3: s.sample.frame.output_valid=false; break;
                case 4:
                    s.calibration_cycles=5;
                    s.calibration_motion=-s.calibration_motion;
                    s.calibration_output_motion=-s.calibration_output_motion;
                    s.calibration_cos_sum=-1;
                    break;
            }
            drive_calibration(&s, 1000);
            assert(s.calibration_error == reason + 1);
            assert(s.faults == mask);
            assert(s.previous_output.faults == mask);
            assert(!s.calibrating && !s.aligned && !s.previous_output.gate_enabled);
            assert((s.previous_output.calibration_progress >> 24) == reason + 1);
        }
    }
    puts("specific calibration fault masks and legacy compatibility: PASS");
}
