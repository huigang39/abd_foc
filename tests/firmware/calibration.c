#include "drive_fixture.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#define TAU 6.28318530717958647692f
static DriveState simulate(float reverse_lag, bool inconsistent) {
    DriveConfig config={
        .task_period_us={1000,1000,1000,1000},
        .calibration={.start_s=1.2f,.ramp_s=1,.sweep_s=1,.hold_s=1,
            .travel_min_rad=TAU/2,.travel_max_rad=1.5f*TAU,.repeat_tolerance_rad=TAU/12,
            .reverse_tolerance_rad=TAU/4,.output_min_ratio=0.25f,.output_max_ratio=4,.coherence_min=0.5f},
        .fault_enabled_mask=(FAULT_ALL & ~(uint32_t)(FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE)),.adc_rail=0.002f,.control_interval_limit_us=1500,.control_budget_us=1000,.calibration_enabled=true,
        .current={.kp_d=0.5f,.kp_q=0.5f,.ki=10,.current_limit_a=2},
        .modulation={.duty_min=0.04f,.duty_max=0.96f},.adc_current_scale_a={10,10,10},
        .adc_offset_tolerance=0.025f,.offset_samples=1,.sample_period_us=1000,.current_divider=1,
        .command_timeout_us=60000,.bus_min_v=20,.bus_max_v=60,.pole_pairs=3,.ratio=51,
        .calibration_current_a=1,.angle_source=ANGLE_ENCODER,
        .selected_fault_policies=true,.electrical_fault_enabled=true,.electrical_fault_latched=true};
    DriveState s;assert(drive_init(&s,&config));
    DriveFrame f={.phase_adc={0.5f,0.5f,0.5f},.bus_v=48,.motor_valid=true,.output_valid=true};
    DriveCommand command={.valid=true};DriveOutput out;
    drive_step(&s,&f,&command,&out);
    command.calibrate=true;
    for(unsigned i=1;i<20000;i++) {
        f.now_us=i*1000;command.issued_us=f.now_us;
        unsigned cycle=s.calibration_cycles;
        float lag=cycle<3?-0.6f:reverse_lag;
        if(inconsistent && cycle==1)lag+=0.7f;
        float u=fmaxf(0.0f,fminf(1.0f,s.calibration_time_s));
        float progress=u*u*(3.0f-2.0f);
        float electrical=cycle<3 ? TAU*((float)cycle+progress) : TAU*((float)(6-cycle)-progress);
        if(cycle==6)electrical=0;
        float mechanical=remainderf((electrical+1.0f+lag)/3.0f,TAU);
        f.motor_angle_rad=mechanical;f.output_angle_rad=mechanical/51.0f;
        drive_step(&s,&f,&command,&out);
        if(s.faults || s.aligned)break;
    }
    return s;
}
int main(void) {
    DriveState s=simulate(0.6f,false);
    assert(s.aligned && !s.faults && !s.policy_faults);
    assert(fabsf(remainderf(s.electrical_offset_rad-1.0f,TAU))<0.01f);
    const float saved=s.electrical_offset_rad;
    DriveState restored;assert(drive_init(&restored,&s.config));
    DriveFrame frame={.phase_adc={0.5f,0.5f,0.5f},.bus_v=48,.motor_valid=true,.output_valid=true};
    DriveCommand idle={.valid=true};DriveOutput output;
    drive_step(&restored,&frame,&idle,&output);
    assert(!output.gate_enabled && !output.alignment_ready && output.offset_ready);
    assert(drive_restore_alignment(&restored,saved,-1,-1,1));
    frame.now_us+=1000;idle.issued_us=frame.now_us;
    drive_step(&restored,&frame,&idle,&output);
    assert(output.alignment_ready && output.offset_ready && !output.gate_enabled && !output.faults);
    assert(restored.encoder_direction==-1 && restored.output_encoder_direction==-1);
    assert(!drive_restore_alignment(&restored,NAN,1,1,1));
    assert(!drive_restore_alignment(&restored,0,0,1,1));
    assert(!drive_restore_alignment(&restored,0,1,1,2));
    restored.previous_output.gate_enabled=true;
    assert(!drive_restore_alignment(&restored,0,1,1,1));
    restored.previous_output.gate_enabled=false;restored.calibrating=true;
    assert(!drive_restore_alignment(&restored,0,1,1,1));
    restored.calibrating=false;restored.faults=FAULT_CURRENT;
    assert(!drive_restore_alignment(&restored,0,1,1,1));
    assert(restored.electrical_offset_rad==saved);
    s=simulate(0.6f,true);assert(!s.aligned && s.calibration_error==3);
    s=simulate(1.2f,false);assert(!s.aligned && s.calibration_error==3);
    puts("bidirectional calibration: PASS");
}
