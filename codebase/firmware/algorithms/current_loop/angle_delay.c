#include "angle_delay.h"

float angle_delay_predict(float angle_rad, float omega_rad_s, float dt_s, float delay_cycles) {
    return angle_rad + omega_rad_s * dt_s * delay_cycles;
}
