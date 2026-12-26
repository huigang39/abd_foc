#ifndef SENSORLESS_DRIVE_H
#define SENSORLESS_DRIVE_H

#include "hfi_observer.h"
#include "observer_types.h"

typedef struct {
    uint32_t source, startup;
    float current_a, switch_rad_s, acceleration_rad_s2, blend_s;
    uint32_t lock_us, timeout_us;
    HfiObserverConfig hfi;
} SensorlessConfig;

typedef struct {
    float angle_rad, velocity_rad_s, id_a, iq_a, alpha_v, beta_v, seed_iq_a;
    float blend;
    double position_rad;
    uint32_t stage, error;
    bool valid;
    HfiObserverOutput hfi;
} SensorlessOutput;

typedef struct {
    SensorlessOutput output;
    HfiObserverState hfi;
    float low_angle_rad, low_velocity_rad_s, blend, last_angle_rad;
    float hfi_fade, handoff_offset_rad, low_id_a;
    uint32_t elapsed_us, stable_us, lost_us, startup_us, hfi_drain_us;
    bool position_ready, hfi_active, hfi_fading_out, high_requested, configuration_valid;
    bool handoff_offset_valid;
    SensorlessConfig configuration;
} SensorlessState;

static inline void sensorless_drive_reset(SensorlessState *state) {
    if (!state)
        return;
    state->output = (SensorlessOutput){0};
    hfi_observer_reset(&state->hfi);
    memset(&state->low_angle_rad, 0, sizeof(*state) - offsetof(SensorlessState, low_angle_rad));
}

bool sensorless_drive_validate(const SensorlessConfig *config, float dt_s);
bool sensorless_drive_prepare(const SensorlessConfig *config, SensorlessState *state, float dt_s);
bool sensorless_drive_step(const SensorlessConfig *config,
                           SensorlessState *state,
                           RotorObserverFeedback observed,
                           float alpha_a,
                           float beta_a,
                           float target_rad_s,
                           float iq_a,
                           uint32_t elapsed_us);

#endif
