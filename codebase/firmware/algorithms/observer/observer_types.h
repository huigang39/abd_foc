#ifndef ABD_ALGORITHMS_OBSERVER_OBSERVER_TYPES_H
#define ABD_ALGORITHMS_OBSERVER_OBSERVER_TYPES_H

#include <stdbool.h>

typedef enum {
    ROTOR_OBSERVER_NONE = 0,
    ROTOR_OBSERVER_FLUX = 1,
    ROTOR_OBSERVER_SLIDING_MODE = 2
} RotorObserverSource;

typedef struct {
    float angle_rad, speed_rad_s;
    bool valid;
} RotorObserverFeedback;

#endif
