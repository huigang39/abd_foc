#include "drive.h"
#include "cia402.h"
#include <math.h>
#include <stdlib.h>

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif
typedef struct {
    float phase[3],bus,motor_angle,output_angle,motor_temperature,inverter_temperature,load,target,forced_angle;
    unsigned now_us,mode,flags;
} SimInput;
typedef struct {
    float duty[3],id,iq,iq_reference,speed;
    unsigned faults,warnings,flags;
} SimOutput;
typedef struct {
    DriveState drive;
    DriveSetpoint setpoint;
    TaskScheduler scheduler;
    unsigned statusword;
    bool calibrate;
} Simulation;

EXPORT unsigned abd_sim_abi(void) {return 1u;}
EXPORT void *abd_sim_create(unsigned prealigned) {
    Simulation *s=calloc(1,sizeof(*s));
    if (!s) return NULL;
    if (!drive_init(&s->drive,&project_config) || !scheduler_init(&s->scheduler,project_config.task_period_us,0)) {
        free(s);return NULL;
    }
    s->statusword=0x40u;
    s->calibrate=!prealigned && project_config.calibration_enabled;
    if (prealigned && !drive_set_alignment(&s->drive,0.0f,1)) {free(s);return NULL;}
    drive_setpoint(&s->drive,&s->setpoint);
    return s;
}
EXPORT void abd_sim_destroy(void *state) {free(state);}
EXPORT void abd_sim_step(void *state,const SimInput *in,SimOutput *out) {
    Simulation *s=state;DriveState *d=&s->drive;
    DriveFrame frame={.bus_v=in->bus,.motor_angle_rad=in->motor_angle,.output_angle_rad=in->output_angle,
        .motor_valid=(in->flags&1u)==0,.output_valid=(in->flags&2u)==0,
        .motor_temperature_c=in->motor_temperature,.inverter_temperature_c=in->inverter_temperature,
        .motor_temperature_valid=true,.inverter_temperature_valid=true,
        .load_torque_nm=in->load,.load_torque_valid=true,.now_us=in->now_us};
    for (unsigned i=0;i<3;i++) frame.phase_adc[i]=0.5f+in->phase[i]/d->config.adc_current_scale_a[i];
    // Same current-ISR -> diagnostics -> control -> communication -> calibration
    // ordering as application/runtime/main.c. Simulated time drives the real scheduler.
    drive_current_step(&d->realtime,&frame,&s->setpoint);
    const unsigned ready=scheduler_poll(&s->scheduler,in->now_us);
    if (ready) {
    drive_observe(d,&d->realtime.sample);
    if (ready&(1u<<TASK_DIAGNOSTICS)) {
        const DriveMonitor monitor=d->realtime.monitor;d->realtime.monitor=(DriveMonitor){0};
        drive_diagnostics(d,&monitor,in->now_us,s->scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
    }
    if (ready&(1u<<TASK_CONTROL)) drive_control(d,s->scheduler.tasks[TASK_CONTROL].elapsed_us);
    if (ready&(1u<<TASK_COMMUNICATION)) {
        const DriveOutput *previous=&d->previous_output;
        if (s->calibrate && d->aligned) s->calibrate=false;
        const bool calibration=s->calibrate && previous->offset_ready && !d->calibration_error;
        if (previous->faults) s->statusword=8u;
        else {
            const unsigned word=s->statusword==0x40u?6u:s->statusword==0x21u?7u:15u;
            s->statusword=cia402_transition((uint16_t)s->statusword,(uint16_t)word,
                previous->offset_ready && (previous->alignment_ready || d->config.angle_source==ANGLE_FORCED) && !calibration);
        }
        DriveCommand command={.valid=true,.enable=s->statusword==0x27u,.calibrate=calibration,
            .mode=in->mode?MODE_SPEED:MODE_CURRENT,.iq_a=in->mode?0.0f:in->target,
            .speed_rad_s=in->mode?in->target:0.0f,.forced_angle_rad=in->forced_angle,.issued_us=in->now_us};
        drive_command(d,&command);
    }
    if (ready&(1u<<TASK_CALIBRATION)) drive_calibration(d,s->scheduler.tasks[TASK_CALIBRATION].elapsed_us);
    drive_setpoint(d,&s->setpoint);
    }
    const DriveOutput *output=&d->realtime.sample.output;
    for(unsigned i=0;i<3;i++)out->duty[i]=output->duty[i];
    out->id=output->id_a;out->iq=output->iq_a;out->iq_reference=s->setpoint.iq_a;
    out->speed=d->previous_output.speed_rad_s;
    out->faults=d->previous_output.faults;out->warnings=d->previous_output.warnings;
    out->flags=(output->gate_enabled?1u:0u)|(output->offset_ready?2u:0u)|(d->aligned?4u:0u)|(d->calibrating?8u:0u);
}
