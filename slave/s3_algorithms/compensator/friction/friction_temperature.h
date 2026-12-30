#ifndef FRICTION_TEMPERATURE_H
#define FRICTION_TEMPERATURE_H

#include "friction.h"
#include "friction_identification.h"

enum {
    FT_MEAN_C,
    FT_COULOMB,
    FT_VISCOUS,
    FT_POSITIVE,
    FT_NEGATIVE,
    FT_STRIBECK,
    FT_SIGMA0,
    FT_SIGMA1,
    FT_FIELDS
};

enum {
    FT_POINTS = 3,
    FT_ALL = 7,
    FT_COMPLETED_SHIFT = 8
};

typedef struct {
    float point[FT_POINTS][FT_FIELDS];
    uint8_t mask;
} FrictionTable;

#define FT_TOLERANCE_C 10.0f

static inline float friction_target(unsigned index) {
    return 30.f + 20.f * index;
}

bool friction_point_valid(const float point[FT_FIELDS], unsigned index);
void friction_interpolate(const FrictionTable *table, float temperature_c, FrictionConfig *model);

typedef enum {
    FT_IDLE,
    FT_CHECK,
    FT_WARM,
    FT_REHEAT,
    FT_STOP,
    FT_INTERRUPT,
    FT_MEASURE,
    FT_RELEASE
} FrictionHeatPhase;

typedef struct {
    SCurve trajectory;
    float reference, velocity_integral, id, iq, vector_limit, cruise, direction;
    float filtered, rate, initial, integral_w, reference_rate, power_w, limit_a;
    float lag, lag_target, extra, margin_start, window_power, last_power;
    uint32_t filter_us, effective_us, margin_us, limited_us, window_us;
    uint32_t stage_us, stalled_us, soak_us, stable_us, first_soak_us, overcurrent_us;
    unsigned windows;
    bool lag_ready, allow_extra, final, soaking, ramp_down, topup;
} FrictionHeater;

typedef struct {
    float motor_c, board_c, trip_motor_c, trip_board_c, resistance, imax, rated;
    float velocity_limit, modulation, heat_limit, heat_rate;
    bool temperatures_valid, gate;
} FrictionHeatInput;

typedef struct {
    FrictionTable candidate;
    FrictionHeater heater;
    FrictionHeatPhase phase;
    uint32_t previous_us, budget_us, measured_us;
    unsigned requested, index, reheats;
    double window_c_us, total_c_us;
    uint32_t window_us, total_us;

    struct {
        FrictionIdentificationResult fit;
        float velocity[FRICTION_VELOCITY_SAMPLES], current[FRICTION_VELOCITY_SAMPLES];
    } reports[FT_POINTS];

    unsigned finished;
} FrictionThermal;

void friction_thermal_begin(FrictionThermal *thermal,
                            unsigned mask,
                            const FrictionTable *saved,
                            FrictionIdentificationState *state,
                            const FrictionHeatInput *heat);
bool friction_thermal_step(FrictionThermal *thermal,
                           const FrictionIdentificationConfig *config,
                           FrictionIdentificationState *state,
                           const FrictionIdentificationInput *input,
                           const FrictionHeatInput *heat);
uint32_t friction_thermal_progress(const FrictionThermal *thermal,
                                   const FrictionIdentificationState *state);
void friction_heat_start(FrictionThermal *thermal, const FrictionHeatInput *heat, bool topup);
uint8_t friction_heat_run(FrictionThermal *thermal,
                          const FrictionIdentificationInput *input,
                          const FrictionHeatInput *heat,
                          uint32_t elapsed);
void friction_heat_stop(FrictionThermal *thermal);
#endif
