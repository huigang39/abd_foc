#ifndef TORQUE_HARMONIC_H
#define TORQUE_HARMONIC_H

#include "angle_math.h"
#include <stdbool.h>
#include <math.h>

#define TORQUE_HARMONIC_ORDERS 6u
#define TORQUE_OUTPUT_SECOND 5u
#define TORQUE_HARMONIC_TERMS (2u * TORQUE_HARMONIC_ORDERS)

static inline void torque_harmonic_basis(float motor, float output, float *x) {
    float s1, c1;
    angle_sincos(motor, &s1, &c1);
    x[0] = c1;
    x[1] = s1;
    for (unsigned i = 2; i <= 8; i += 2) {
        const float c = x[i - 2], s = x[i - 1];
        x[i] = c * c - s * s;
        x[i + 1] = 2.0f * c * s;
    }
    const float c16 = x[8], s16 = x[9];
    x[8] = c16 * x[4] - s16 * x[5];
    x[9] = c16 * x[5] + s16 * x[4];
    if (isfinite(output)) {
        float so, co;
        angle_sincos(2.0f * output, &so, &co);
        x[10] = co;
        x[11] = so;
    } else {
        x[10] = 0.0f;
        x[11] = 0.0f;
    }
}

typedef struct {
    float gain, limit_nm, delay_us;
    float cosine_nm[TORQUE_HARMONIC_ORDERS], sine_nm[TORQUE_HARMONIC_ORDERS];
} TorqueHarmonicConfig;

bool torque_harmonic_validate(const TorqueHarmonicConfig *config);

bool torque_harmonic_correction(const TorqueHarmonicConfig *config,
                                float phase_rad,
                                float motor_velocity_rad_s,
                                float output_phase_rad,
                                float output_velocity_rad_s,
                                float sample_dt,
                                float *correction_nm);

#endif
