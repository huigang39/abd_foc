#ifndef ABD_ALGORITHMS_COMPENSATOR_TORQUE_HARMONIC_H
#define ABD_ALGORITHMS_COMPENSATOR_TORQUE_HARMONIC_H

#include <stdbool.h>
#define TORQUE_HARMONIC_ORDERS 4u
typedef struct {
    float gain, limit_nm, delay_us;
    float cosine_nm[TORQUE_HARMONIC_ORDERS], sine_nm[TORQUE_HARMONIC_ORDERS];
} TorqueHarmonicConfig;
bool torque_harmonic_validate(const TorqueHarmonicConfig *config);

bool torque_harmonic_correction(const TorqueHarmonicConfig *config, float phase_rad,
                                float motor_speed_rad_s, float sample_dt, float *correction_nm);

#endif
