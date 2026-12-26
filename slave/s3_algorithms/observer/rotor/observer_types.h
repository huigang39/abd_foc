#ifndef OBSERVER_TYPES_H
#define OBSERVER_TYPES_H

#include <stdbool.h>

typedef enum {
    ROTOR_OBSERVER_NONE = 0,
    ROTOR_OBSERVER_FLUX = 1,
    ROTOR_OBSERVER_SLIDING_MODE = 2
} RotorObserverSource;

typedef struct {
    float angle_rad, velocity_rad_s;
    bool valid;
} RotorObserverFeedback;

#endif
