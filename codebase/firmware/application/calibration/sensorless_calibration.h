#ifndef ABD_APPLICATION_CALIBRATION_SENSORLESS_CALIBRATION_H
#define ABD_APPLICATION_CALIBRATION_SENSORLESS_CALIBRATION_H

#include <stdbool.h>
#include <stdint.h>

struct DriveState;
bool sensorless_calibration_step(struct DriveState *state, uint32_t elapsed_us);

#endif
