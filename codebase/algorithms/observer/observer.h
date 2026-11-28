#ifndef OBSERVER_H
#define OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float bandwidth_hz;
    float max_sample_interval_s;
    int8_t direction;
} ObserverConfig;

typedef struct {

    float angle_rad;

    float dt_s;
    bool valid;
} ObserverInput;

typedef struct {

    float angle_rad;

    float velocity_rad_s;

    bool valid;
    bool initialized;
} ObserverOutput;

typedef struct {
    ObserverConfig config;
    float pole_rad_s;
    float phase_rad;
    float velocity_rad_s;
    float elapsed_since_valid_s;
    bool configured;
    bool initialized;
} ObserverState;

bool observer_init(ObserverState *state, const ObserverConfig *config);

void observer_reset(ObserverState *state);
ObserverOutput observer_update(ObserverState *state, ObserverInput input);

#endif
