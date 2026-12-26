#ifndef ANGLE_DELAY_H
#define ANGLE_DELAY_H

static inline float
angle_delay_predict(float angle_rad, float omega_rad_s, float dt_s, float delay_cycles) {
    return angle_rad + omega_rad_s * dt_s * delay_cycles;
}

#endif
