#include "protection_fixture.h"
#include <math.h>
#include <stdio.h>
#define TAU 6.28318530717958647692f

static void currents(void) {
    for(unsigned phase=0;phase<3;++phase) for(int sign=-1;sign<=1;sign+=2) {
        DriveConfig c=protection_config(FAULT_CURRENT);c.phase_current_protection_enabled=true;
        DriveState s;DriveFrame f;DriveCommand cmd;DriveOutput out;
        protection_start(&s,&c,&f,&cmd,&out);
        f.phase_adc[phase]=0.5f+sign*0.25f;
        protection_tick(&s,&f,&cmd,&out);assert(!out.faults);
        f.phase_adc[phase]=0.5f+sign*0.3125f;
        protection_tick(&s,&f,&cmd,&out);assert(out.faults==FAULT_CURRENT && !out.gate_enabled);
    }
    for(unsigned phase=0;phase<3;++phase) {
        DriveConfig c=protection_config(FAULT_CURRENT_OFFSET);c.offset_fault_enabled=true;
        DriveState s;DriveFrame f=protection_frame();DriveCommand cmd={.valid=true};DriveOutput out;
        assert(drive_init(&s,&c));f.phase_adc[phase]=0.5625f;
        protection_tick(&s,&f,&cmd,&out);assert(out.faults==FAULT_CURRENT_OFFSET && !out.gate_enabled);
    }
}
static void missing_phase(int missing, bool moving) {
    DriveConfig c=protection_config(FAULT_PHASE_LOSS);
    c.phase_loss_enabled=true;c.phase_loss_latched=true;c.phase_loss_duration_us=20000;
    DriveState s;DriveFrame f;DriveCommand cmd;DriveOutput out;
    protection_start(&s,&c,&f,&cmd,&out);
    for(unsigned n=1;n<=2000 && !out.faults;++n) {
        const float angle=(float)n*TAU/400.0f;
        f.motor_angle_rad=moving?angle:0;
        for(unsigned i=0;i<3;++i) {
            float current=1.8f*sinf(angle-(float)i*TAU/3);
            if(missing>=0) {
                if(i==(unsigned)missing) current=0;
                else current=(i==((unsigned)missing+1)%3?1.8f:-1.8f)*sinf(angle);
            }
            f.phase_adc[i]=0.5f+current/8.0f;
        }
        protection_tick(&s,&f,&cmd,&out);
    }
    assert(out.faults==((moving && missing>=0)?FAULT_PHASE_LOSS:0u));
    if(out.faults)assert(!out.gate_enabled);
}
int main(void) {
    currents();
    for(int missing=0;missing<3;++missing) missing_phase(missing,true);
    missing_phase(-1,true);missing_phase(0,false);
    puts("measured phase overcurrent, ADC offset and missing-phase detection: PASS");
}
