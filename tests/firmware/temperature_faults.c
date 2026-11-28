#include "protection_fixture.h"
#include "host.h"
#include <math.h>
#include <stdio.h>

static void channel(uint32_t bit) {
    DriveConfig c=protection_config(FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE);
    DriveState s; DriveFrame f; DriveCommand cmd; DriveOutput out;
    protection_start(&s,&c,&f,&cmd,&out);
    float *t=bit==FAULT_MOTOR_TEMPERATURE?&f.motor_temperature_c:&f.inverter_temperature_c;
    bool *valid=bit==FAULT_MOTOR_TEMPERATURE?&f.motor_temperature_valid:&f.inverter_temperature_valid;
    *t=79;protection_tick(&s,&f,&cmd,&out);assert(!out.warnings && !out.faults);
    *t=80;protection_tick(&s,&f,&cmd,&out);
    assert(out.warnings==bit && !out.faults && out.gate_enabled);
    HostState host;HostMailbox mailbox;host_init(&host,&mailbox);host.statusword=0x27;
    host_feedback(&host,&mailbox,&f,&c,&out);
    const uint16_t indicator=bit==FAULT_MOTOR_TEMPERATURE?0x4000:0x8000;
    assert(mailbox.feedback.statusword==(uint16_t)(0x27|0x80|indicator));
    assert(!mailbox.feedback.faults);
    assert((mailbox.command_echo.reserved_word & 0x0600)==0x0600);
    *t=79;protection_tick(&s,&f,&cmd,&out);assert(out.warnings==bit);
    *t=70;protection_tick(&s,&f,&cmd,&out);assert(!out.warnings);
    *t=100;protection_tick(&s,&f,&cmd,&out);
    assert(out.faults==bit && out.warnings==bit && !out.gate_enabled);
    cmd.enable=false;cmd.reset_fault=true;
    protection_tick(&s,&f,&cmd,&out);assert(out.faults==bit);
    cmd.reset_fault=false;*t=99;
    protection_tick(&s,&f,&cmd,&out);assert(out.faults==bit);
    *t=NAN;protection_tick(&s,&f,&cmd,&out);assert(out.faults==bit && !out.gate_enabled);
    *valid=false;*t=25;
    protection_tick(&s,&f,&cmd,&out);assert(out.faults==bit && out.warnings==bit);
    *valid=true;*t=70;
    protection_tick(&s,&f,&cmd,&out);assert(!out.faults && !out.warnings && !out.gate_enabled);
    cmd.enable=true;protection_tick(&s,&f,&cmd,&out);assert(out.gate_enabled);
    *valid=false;protection_tick(&s,&f,&cmd,&out);
    assert(!out.gate_enabled && !out.faults && !out.warnings);
    host_feedback(&host,&mailbox,&f,&c,&out);
    assert((mailbox.feedback.statusword & 0x6f)==0x23);
}
int main(void) {
    channel(FAULT_MOTOR_TEMPERATURE);
    channel(FAULT_INVERTER_TEMPERATURE);
    DriveConfig c=protection_config(FAULT_MOTOR_TEMPERATURE | FAULT_INVERTER_TEMPERATURE);
    c.motor_temperature.latched=c.inverter_temperature.latched=false;
    DriveState s;DriveFrame f;DriveCommand cmd;DriveOutput out;
    protection_start(&s,&c,&f,&cmd,&out);
    f.motor_temperature_c=100;f.inverter_temperature_c=80;
    protection_tick(&s,&f,&cmd,&out);
    assert(out.faults==FAULT_MOTOR_TEMPERATURE);
    assert(out.warnings==(FAULT_MOTOR_TEMPERATURE|FAULT_INVERTER_TEMPERATURE));
    f.inverter_temperature_c=100;protection_tick(&s,&f,&cmd,&out);
    assert(out.faults==(FAULT_MOTOR_TEMPERATURE|FAULT_INVERTER_TEMPERATURE));
    f.motor_temperature_c=70;protection_tick(&s,&f,&cmd,&out);
    assert(out.faults==FAULT_INVERTER_TEMPERATURE);
    f.inverter_temperature_c=70;protection_tick(&s,&f,&cmd,&out);
    assert(!out.faults && !out.warnings);
    c.motor_temperature.warning_c=c.motor_temperature.trip_c;assert(!drive_init(&s,&c));
    c.fault_enabled_mask=0;protection_start(&s,&c,&f,&cmd,&out);
    f.motor_temperature_c=f.inverter_temperature_c=NAN;
    protection_tick(&s,&f,&cmd,&out);assert(out.gate_enabled && !out.faults && !out.warnings);
    puts("motor/inverter temperature warnings, trip, hysteresis, reset and missing samples: PASS");
}
