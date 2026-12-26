#ifndef VELOCITY_OBSERVER_H
#define VELOCITY_OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float bandwidth_hz;
    float max_sample_age_s;
    float max_sample_interval_s;
    int8_t direction;
    uint8_t method;
    float resolution_rad;
} VelocityObserverConfig;

typedef struct {

    float angle_rad;

    float dt_s;
    bool valid;
} VelocityObserverInput;

typedef struct {

    float angle_rad;

    float velocity_rad_s;

    bool valid;
    bool initialized;
} VelocityObserverOutput;

typedef struct {
    VelocityObserverConfig config;
    float pole_rad_s;
    float phase_rad;
    float rate_phase_rad, rate_travel_rad;
    float rate_elapsed_s, rate_velocity_rad_s;
    float active_bandwidth_hz;
    float velocity_rad_s;
    float elapsed_since_valid_s;
    uint32_t last_sample_us;
    bool sample_valid;
    bool configured;
    bool initialized;
} VelocityObserverState;

bool velocity_observer_init(VelocityObserverState *state, const VelocityObserverConfig *config);

void velocity_observer_reset(VelocityObserverState *state);
VelocityObserverOutput velocity_observer_update(VelocityObserverState *state,
                                                VelocityObserverInput input);

VelocityObserverOutput velocity_observer_sample(
    VelocityObserverState *state, float angle_rad, uint32_t sample_us, uint32_t now_us, bool valid);

#endif
