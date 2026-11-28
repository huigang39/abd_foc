#ifndef PROTECTION_FIXTURE_H
#define PROTECTION_FIXTURE_H
#include "drive_fixture.h"
#include <assert.h>

static DriveConfig protection_config(uint32_t mask) {
    return (DriveConfig){
        .task_period_us={1000,1000,1000,1000},
        .calibration={.start_s=1.2f,.ramp_s=1,.sweep_s=1,.hold_s=1,
            .travel_min_rad=3,.travel_max_rad=10,.repeat_tolerance_rad=0.5f,
            .reverse_tolerance_rad=1.5f,.output_min_ratio=0.25f,.output_max_ratio=4,.coherence_min=0.5f},
        .fault_enabled_mask=mask,.adc_rail=0.01f,.control_interval_limit_us=75,.control_budget_us=40,
        .current={.kp_d=0.5f,.kp_q=0.5f,.ki=10,.current_limit_a=2},
        .modulation={.duty_min=0.04f,.duty_max=0.96f},.adc_current_scale_a={8,8,8},
        .adc_offset_tolerance=0.03125f,.offset_samples=1,.sample_period_us=50,.current_divider=1,
        .command_timeout_us=20000,.bus_min_v=20,.bus_max_v=60,.pole_pairs=1,.ratio=1,
        .calibration_current_a=1,.angle_source=ANGLE_ENCODER,.selected_fault_policies=true,
        .motor_temperature={.warning_c=80,.trip_c=100,.recovery_c=70,.latched=true},
        .inverter_temperature={.warning_c=80,.trip_c=100,.recovery_c=70,.latched=true},
    };
}
static DriveFrame protection_frame(void) {
    return (DriveFrame){.phase_adc={0.5f,0.5f,0.5f},.bus_v=48,
        .motor_valid=true,.output_valid=true,.motor_temperature_c=50,.inverter_temperature_c=50,
        .motor_temperature_valid=true,.inverter_temperature_valid=true};
}
static void protection_tick(DriveState *s, DriveFrame *f, DriveCommand *cmd, DriveOutput *out) {
    f->now_us+=50;
    cmd->issued_us=f->now_us;
    drive_step(s,f,cmd,out);
}
static void protection_start(DriveState *s, DriveConfig *c, DriveFrame *f,
                             DriveCommand *cmd, DriveOutput *out) {
    assert(drive_init(s,c));
    *f=protection_frame();
    *cmd=(DriveCommand){.valid=true,.iq_a=0.1f};
    protection_tick(s,f,cmd,out);
    assert(drive_set_alignment(s,0,1));
    cmd->enable=true;
    protection_tick(s,f,cmd,out);
    assert(out->gate_enabled && !out->faults);
}
#endif
