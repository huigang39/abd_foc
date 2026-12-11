#ifndef ABD_HARDWARE_ACTUATOR_POSITION_TRACKER_H
#define ABD_HARDWARE_ACTUATOR_POSITION_TRACKER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int64_t turns;
    float phase_rad;
    bool initialized, valid;
} PositionTracker;

void position_tracker_update(PositionTracker *state, float phase_rad, bool valid);
float position_tracker_radians(const PositionTracker *state, float direction);
double position_tracker_precise_radians(const PositionTracker *state, float direction);
double position_tracker_origin_offset(double measured_rad, double absolute_rad, double zero_rad);

#endif
