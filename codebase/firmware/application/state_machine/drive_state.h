#ifndef ABD_APPLICATION_STATE_MACHINE_DRIVE_STATE_H
#define ABD_APPLICATION_STATE_MACHINE_DRIVE_STATE_H

#include <stdbool.h>

struct DriveState;
struct DriveOutput;
struct DriveCommand;
struct DriveSetpoint;
struct DriveSample;

void drive_state_disable(struct DriveState *state, struct DriveOutput *output);
void drive_state_update(struct DriveState *state, struct DriveOutput *output);
void drive_state_command(struct DriveState *state, const struct DriveCommand *command);
void drive_state_setpoint(struct DriveState *state, struct DriveSetpoint *setpoint);
void drive_state_capture(struct DriveState *state, const struct DriveSample *sample);
bool drive_state_resume_feedback(const struct DriveState *state,
                                 const struct DriveCommand *command,
                                 bool torque_frame_valid,
                                 bool *pending);

#endif
