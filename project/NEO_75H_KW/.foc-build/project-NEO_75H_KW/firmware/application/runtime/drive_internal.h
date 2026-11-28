#ifndef DRIVE_INTERNAL_H
#define DRIVE_INTERNAL_H
#include "drive.h"
#include <math.h>
static inline uint32_t drive_encoder_faults(bool valid, float angle, uint32_t reported) {
    uint32_t faults = reported & (FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM);
    if (!isfinite(angle)) faults |= FAULT_ENCODER_CHECKSUM;
    if (!valid && !faults) faults = FAULT_ENCODER_TIMEOUT;
    return faults;
}
void drive_off(DriveState *state, DriveOutput *output);
void drive_finish(DriveState *state, DriveOutput *output);
void drive_trip(DriveState *state, uint32_t faults, DriveOutput *output);
#endif
