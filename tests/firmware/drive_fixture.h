#ifndef DRIVE_FIXTURE_H
#define DRIVE_FIXTURE_H
#include "drive.h"
static void drive_step(DriveState *s, const DriveFrame *f, const DriveCommand *cmd,
                       DriveOutput *out) {
    DriveSetpoint ref;
    drive_command(s, cmd);
    drive_setpoint(s, &ref);
    drive_current_step(&s->realtime, f, &ref);
    drive_observe(s, &s->realtime.sample);
    const DriveMonitor monitor = s->realtime.monitor;
    s->realtime.monitor = (DriveMonitor){0};
    drive_diagnostics(s, &monitor, f->now_us, s->sample.elapsed_us);
    drive_calibration(s, s->sample.elapsed_us);
    drive_control(s, s->sample.elapsed_us);
    *out = s->previous_output;
}
#endif
