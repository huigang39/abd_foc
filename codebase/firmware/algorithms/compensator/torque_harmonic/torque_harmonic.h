#ifndef ABD_ALGORITHMS_COMPENSATOR_TORQUE_HARMONIC_H
#define ABD_ALGORITHMS_COMPENSATOR_TORQUE_HARMONIC_H

#include <stdbool.h>
#include <math.h>

/* Storage order: motor 1, 2, 4, 8, 20 then output encoder 2. */
#define TORQUE_HARMONIC_ORDERS 6u
#define TORQUE_OUTPUT_SECOND 5u
#define TORQUE_HARMONIC_TERMS (2u * TORQUE_HARMONIC_ORDERS)

/* Use the same angle convention and basis for calibration and compensation. */
static inline void torque_harmonic_basis(float motor, float output, float *x) {
    x[0] = cosf(motor);
    x[1] = sinf(motor);
    for (unsigned i = 2; i <= 8; i += 2) {
        const float c = x[i - 2], s = x[i - 1];
        x[i] = c * c - s * s;
        x[i + 1] = 2 * c * s;
    }
    /* 20 = 16 + 4. */
    const float c16 = x[8], s16 = x[9];
    x[8] = c16 * x[4] - s16 * x[5];
    x[9] = c16 * x[5] + s16 * x[4];
    x[10] = isfinite(output) ? cosf(2 * output) : 0;
    x[11] = isfinite(output) ? sinf(2 * output) : 0;
}

typedef struct {
    float gain, limit_nm, delay_us;
    float cosine_nm[TORQUE_HARMONIC_ORDERS], sine_nm[TORQUE_HARMONIC_ORDERS];
} TorqueHarmonicConfig;
bool torque_harmonic_validate(const TorqueHarmonicConfig *config);

bool torque_harmonic_correction(const TorqueHarmonicConfig *config, float phase_rad,
                                float motor_speed_rad_s, float output_phase_rad,
                                float output_speed_rad_s, float sample_dt, float *correction_nm);

#endif
