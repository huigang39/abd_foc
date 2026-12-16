#ifndef ABD_ALGORITHMS_CALIBRATION_TORQUE_ZERO_TORQUE_ZERO_CONTROL_H
#define ABD_ALGORITHMS_CALIBRATION_TORQUE_ZERO_TORQUE_ZERO_CONTROL_H

#include "drive.h"
#include "torque_motion.h"

bool torque_zero_control_step(DriveState *drive, TorqueMotion motion, float dt);

#endif
