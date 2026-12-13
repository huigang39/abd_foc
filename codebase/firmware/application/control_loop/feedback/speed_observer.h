#ifndef ABD_APPLICATION_CONTROL_LOOP_FEEDBACK_SPEED_OBSERVER_H
#define ABD_APPLICATION_CONTROL_LOOP_FEEDBACK_SPEED_OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float bandwidth_hz;
    float max_sample_age_s;
    float max_sample_interval_s;
    int8_t direction;
    float resolution_rad;
} SpeedObserverConfig;

typedef struct {

    float angle_rad;

    float dt_s;
    bool valid;
} SpeedObserverInput;

typedef struct {

    float angle_rad;

    float velocity_rad_s;

    bool valid;
    bool initialized;
} SpeedObserverOutput;

typedef struct {
    SpeedObserverConfig config;
    float pole_rad_s;
    double phase_rad;
    double rate_phase_rad, rate_travel_rad;
    float rate_elapsed_s, rate_velocity_rad_s;
    float active_bandwidth_hz;
    float velocity_rad_s;
    float elapsed_since_valid_s;
    uint32_t last_sample_us;
    bool sample_valid;
    bool configured;
    bool initialized;
} SpeedObserverState;

bool speed_observer_init(SpeedObserverState *state, const SpeedObserverConfig *config);

void speed_observer_reset(SpeedObserverState *state);
SpeedObserverOutput speed_observer_update(SpeedObserverState *state, SpeedObserverInput input);

SpeedObserverOutput speed_observer_sample(SpeedObserverState *state, float angle_rad,
                                          uint32_t sample_us, uint32_t now_us, bool valid);

#endif
