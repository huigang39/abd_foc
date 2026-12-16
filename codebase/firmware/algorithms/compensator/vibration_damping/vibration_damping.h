#ifndef ABD_ALGORITHMS_COMPENSATOR_VIBRATION_DAMPING_H
#define ABD_ALGORITHMS_COMPENSATOR_VIBRATION_DAMPING_H

#include <stdbool.h>

typedef struct {
    float gain;
    float rate_gain;
    float velocity_gain;
    float highpass_hz;
    float lowpass_hz;
    float limit_nm;
    bool configured;
} VibrationDampingConfig;

typedef struct {
    float torque_lp_hp;
    float lp1, lp2, prev_lp2;
    float velocity_lp_hp;
    float output_nm;
    bool ready;
} VibrationDampingState;

bool vibration_damping_validate(const VibrationDampingConfig *config);
void vibration_damping_reset(VibrationDampingState *state);
bool vibration_damping_step(const VibrationDampingConfig *config,
                            VibrationDampingState *state,
                            float load_torque_nm,
                            float motor_speed_output_rad_s,
                            float dt,
                            float *output_nm);

#endif
