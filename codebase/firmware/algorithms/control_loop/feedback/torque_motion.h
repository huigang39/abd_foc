#ifndef ABD_ALGORITHMS_CONTROL_LOOP_FEEDBACK_TORQUE_MOTION_H
#define ABD_ALGORITHMS_CONTROL_LOOP_FEEDBACK_TORQUE_MOTION_H

#include <stdbool.h>

typedef struct {
    bool motor_ready;
    bool output_ready;
    float motor_at_output_rad_s;
} TorqueMotion;

struct DriveState;
TorqueMotion torque_motion_track(struct DriveState *drive, float dt);

#endif
