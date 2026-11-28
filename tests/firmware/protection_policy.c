#include "drive_fixture.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static DriveConfig configuration(void) {
    return (DriveConfig){
        .task_period_us={1000,1000,1000,1000},
        .calibration={.start_s=1.2f,.ramp_s=1,.sweep_s=1,.hold_s=1,
            .travel_min_rad=3,.travel_max_rad=10,.repeat_tolerance_rad=0.5f,
            .reverse_tolerance_rad=1.5f,.output_min_ratio=0.25f,.output_max_ratio=4,.coherence_min=0.5f},
        .fault_enabled_mask=(FAULT_ALL & ~(uint32_t)(FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE)),.adc_rail=0.01f,.control_interval_limit_us=130,.control_budget_us=40,
        .calibration_enabled=true,.current={.kp_d=0.5f,.kp_q=0.5f,.ki=10,.current_limit_a=2},
        .modulation={.duty_min=0.04f,.duty_max=0.96f},.adc_current_scale_a={10,10,10},
        .adc_offset_tolerance=0.025f,.offset_samples=1,.sample_period_us=50,.current_divider=1,
        .command_timeout_us=20000,.bus_min_v=20,.bus_max_v=60,.pole_pairs=3,.ratio=51,
        .calibration_current_a=1,.angle_source=ANGLE_ENCODER,.selected_fault_policies=true,
        .bus_protection_enabled=true
    };
}

static void selected_faults_only(void) {
    const uint32_t bits[]={FAULT_ADC,FAULT_ENCODER_TIMEOUT,FAULT_ENCODER_CHECKSUM,FAULT_COMMAND,FAULT_NUMERIC,FAULT_TIMING,FAULT_CALIBRATION,FAULT_HARDWARE};
    for(unsigned i=0;i<sizeof(bits)/sizeof(bits[0]);++i) for(unsigned enabled=0;enabled<2;++enabled) {
        DriveConfig c=configuration();c.fault_enabled_mask=enabled?bits[i]:0u;
        DriveState s;DriveOutput out;
        DriveFrame f={.phase_adc={0.5f,0.5f,0.5f},.bus_v=48,.motor_valid=true,.output_valid=true};
        DriveCommand command={.valid=true};
        assert(drive_init(&s,&c));drive_step(&s,&f,&command,&out);
        assert(drive_set_alignment(&s,0,1));
        command.enable=true;command.iq_a=0.1f;f.now_us=50;
        drive_step(&s,&f,&command,&out);assert(out.gate_enabled && !out.faults);
        f.now_us=100;
        switch(bits[i]) {
        case FAULT_ADC: f.phase_adc[0]=0.005f;break;
        case FAULT_ENCODER_TIMEOUT: f.motor_valid=false;f.motor_encoder_faults=FAULT_ENCODER_TIMEOUT;break;
        case FAULT_ENCODER_CHECKSUM: f.motor_valid=false;f.motor_encoder_faults=FAULT_ENCODER_CHECKSUM;break;
        case FAULT_COMMAND: command.issued_us=f.now_us-c.command_timeout_us-1u;break;
        case FAULT_NUMERIC: command.iq_a=NAN;break;
        case FAULT_TIMING: f.now_us=181;break;
        case FAULT_CALIBRATION:
            command.enable=false;command.calibrate=true;s.was_calibrate=true;s.calibrating=true;s.calibration_time_s=2.1f;break;
        case FAULT_HARDWARE: f.hardware_fault=true;break;
        default: assert(false);
        }
        drive_step(&s,&f,&command,&out);
        assert(out.faults==(enabled?bits[i]:0u));
        if(enabled) assert(!out.gate_enabled);
        else if(bits[i]!=FAULT_NUMERIC && bits[i]!=FAULT_CALIBRATION) assert(out.gate_enabled);
        else assert(!out.gate_enabled);
    }
    DriveConfig c=configuration();c.fault_enabled_mask=0;c.command_timeout_us=0;
    DriveState s;DriveOutput out;
    DriveFrame f={.phase_adc={0.5f,0.5f,0.5f},.bus_v=19,.source_faults=FAULT_ADC|FAULT_TIMING};
    DriveCommand command={.valid=true};
    assert(drive_init(&s,&c));drive_step(&s,&f,&command,&out);
    assert(drive_set_alignment(&s,0,1));
    command.enable=true;command.iq_a=0.1f;f.now_us=50;
    drive_step(&s,&f,&command,&out);
    assert(out.gate_enabled && !out.faults && !s.policy_faults && !s.faults);
    drive_timing_fault(&s,&out);assert(out.gate_enabled && !out.faults);
    s.config.fault_enabled_mask=FAULT_TIMING;
    drive_timing_fault(&s,&out);assert(!out.gate_enabled && out.faults==FAULT_TIMING);
    c.fault_enabled_mask=FAULT_COMMAND;
    assert(!drive_init(&s,&c));
}

static void encoder_fault_selection(void) {
    const uint32_t bits[]={FAULT_ENCODER_TIMEOUT,FAULT_ENCODER_CHECKSUM};
    for(unsigned configured=0;configured<2;configured++) for(unsigned reported=0;reported<2;reported++) {
        DriveConfig c=configuration();
        c.fault_enabled_mask=bits[configured];
        c.current_divider=4;
        DriveState s;
        DriveOutput out;
        DriveFrame f={.phase_adc={0.5f,0.5f,0.5f},.bus_v=48,.motor_valid=true,.output_valid=true};
        DriveCommand command={.valid=true};
        assert(drive_init(&s,&c));
        drive_step(&s,&f,&command,&out);
        assert(drive_set_alignment(&s,0,1));
        command.enable=true;command.iq_a=0.1f;
        for(unsigned i=1;i<=5;i++) {
            f.now_us=i*50;
            drive_step(&s,&f,&command,&out);
        }
        assert(out.gate_enabled);
        f.motor_valid=false;f.motor_encoder_faults=bits[reported];f.now_us+=50;
        DriveSetpoint ref;
        drive_setpoint(&s,&ref);
        drive_current_step(&s.realtime,&f,&ref);
        if(configured==reported) assert(!s.realtime.sample.output.gate_enabled);
        f.motor_valid=true;f.motor_encoder_faults=0;f.now_us+=50;
        drive_current_step(&s.realtime,&f,&ref);
        drive_observe(&s,&s.realtime.sample);
        drive_diagnostics(&s,&s.realtime.monitor,f.now_us,1000);
        assert(s.faults==(configured==reported?bits[reported]:0u));
        if(configured==reported) assert(!s.previous_output.gate_enabled);
    }
}

int main(void) {
    DriveConfig c=configuration();
    DriveState s;
    DriveFrame f={.phase_adc={0.5f,0.5f,0.5f},.bus_v=48,.motor_valid=true,.output_valid=true};
    DriveCommand command={.valid=true};
    DriveOutput out;
    assert(drive_init(&s,&c));
    drive_step(&s,&f,&command,&out);
    f.now_us=100;drive_step(&s,&f,&command,&out);
    assert(!out.faults);
    f.now_us=231;drive_step(&s,&f,&command,&out);
    assert(out.faults==FAULT_TIMING && !out.gate_enabled);

    assert(drive_init(&s,&c));
    f.now_us=0;f.bus_v=19;drive_step(&s,&f,&command,&out);
    assert(out.faults==FAULT_VOLTAGE && !out.gate_enabled);
    f.now_us=50;f.bus_v=48;drive_step(&s,&f,&command,&out);
    assert(!out.faults && !out.gate_enabled);

    c.bus_fault_latched=true;assert(drive_init(&s,&c));
    f.now_us=0;f.bus_v=61;drive_step(&s,&f,&command,&out);
    assert(out.faults==FAULT_VOLTAGE);
    f.now_us=50;f.bus_v=48;drive_step(&s,&f,&command,&out);
    assert(out.faults==FAULT_VOLTAGE);
    command.reset_fault=true;f.now_us=100;drive_step(&s,&f,&command,&out);
    assert(!out.faults && !out.gate_enabled);

    command.reset_fault=false;assert(drive_init(&s,&c));
    f.now_us=0;f.phase_adc[0]=0.005f;drive_step(&s,&f,&command,&out);
    assert(out.faults==FAULT_ADC);
    f.phase_adc[0]=0.5f;

    c.calibration_enabled=false;assert(drive_init(&s,&c));
    drive_step(&s,&f,&command,&out);
    command.calibrate=true;f.now_us+=50;drive_step(&s,&f,&command,&out);
    assert(out.faults==FAULT_COMMAND && !out.calibrating);
    command.calibrate=false;

    assert(drive_init(&s,&c));
    f.now_us=0;drive_step(&s,&f,&command,&out);
    assert(drive_set_alignment(&s,0,1));
    command.enable=true;command.iq_a=0.1f;
    for(unsigned i=1;i<=401;i++) {
        f.now_us=i*50;drive_step(&s,&f,&command,&out);
        if(i<=400)assert(!out.faults);
    }
    assert(out.faults==FAULT_COMMAND && !out.gate_enabled);
    selected_faults_only();
    encoder_fault_selection();
    puts("configured protection and individual fault enable/disable selection: PASS");
}
