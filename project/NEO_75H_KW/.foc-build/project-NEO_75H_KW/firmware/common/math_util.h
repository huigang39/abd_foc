#ifndef MATH_UTIL_H
#define MATH_UTIL_H

#include <stdbool.h>
#include <stdint.h>

bool finite_positive(float value);
float clampf(float value, float limit);
float wrap_pi(float angle);
float wrap_tau(float angle);
void lpf_coeffs(float cutoff_hz, float fs, float *alpha, float *beta);
bool f32_le(const uint8_t *data, float *value);
#endif
