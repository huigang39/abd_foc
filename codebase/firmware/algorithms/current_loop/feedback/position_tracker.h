#ifndef ABD_ALGORITHMS_CURRENT_LOOP_FEEDBACK_POSITION_TRACKER_H
#define ABD_ALGORITHMS_CURRENT_LOOP_FEEDBACK_POSITION_TRACKER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int64_t turns;
    float phase_rad;
    bool initialized, valid;
} PositionTracker;

void position_tracker_update(PositionTracker *state, float phase_rad, bool valid);
double position_tracker_radians(const PositionTracker *state, float direction);

#endif
