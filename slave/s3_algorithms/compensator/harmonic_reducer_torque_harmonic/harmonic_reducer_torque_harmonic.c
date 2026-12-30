#include "harmonic_reducer_torque_harmonic.h"
#include "math_constants.h"
#include <math.h>

bool harmonic_reducer_torque_harmonic_correction(const HarmonicReducerTorqueHarmonicConfig *config,
                                                 float phase_rad,
                                                 float motor_velocity_rad_s,
                                                 float output_phase_rad,
                                                 float output_velocity_rad_s,
                                                 float sample_dt,
                                                 float *correction_nm) {
    *correction_nm = 0;
    if (config->gain == 0)
        return true;
    if (!isfinite(phase_rad) || !isfinite(motor_velocity_rad_s) || !isfinite(sample_dt) ||
        sample_dt <= 0)
        return false;
    float sum = 0.0f, sum_sq = 0.0f;
    unsigned active_count = 0u;
    const float delay_s = config->delay_us * 1e-6f;
    const float phase = angle_wrap_signed(phase_rad - motor_velocity_rad_s * delay_s);
    const bool output_valid = isfinite(output_phase_rad) && isfinite(output_velocity_rad_s) &&
                              (config->cosine_nm[HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND] != 0.0f ||
                               config->sine_nm[HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND] != 0.0f);
    const float output = output_valid ? output_phase_rad - output_velocity_rad_s * delay_s : NAN;
    float basis[HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS];
    harmonic_reducer_torque_harmonic_basis(phase, output, basis);
    static const unsigned orders[HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS] = {1, 2, 4, 8, 20, 2};
    const float inv_tau_dt = MATH_INV_TAU * sample_dt;
    for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS; ++i) {
        const float c = config->cosine_nm[i], s = config->sine_nm[i];
        if (c == 0.0f && s == 0.0f)
            continue;
        ++active_count;
        sum_sq += c * c + s * s;
        if (i == HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND && !output_valid)
            continue;
        const float velocity = i == HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND ? output_velocity_rad_s
                                                                          : motor_velocity_rad_s;
        const float frequency = fabsf(velocity) * inv_tau_dt * (float)orders[i];
        const float fade = fmaxf(0.0f, fminf(1.0f, (0.45f - frequency) * 10.0f));
        sum += fade * (c * basis[2 * i] + s * basis[2 * i + 1]);
    }
    if (!active_count) {
        *correction_nm = 0.0f;
        return true;
    }
    float gain = config->gain;
    if (!(config->gain > 0.0f && config->limit_nm >= 0.0f &&
          (float)active_count * sum_sq * (config->gain * config->gain) <=
              0.999999f * (config->limit_nm * config->limit_nm))) {
        float amplitude = 0.0f;
        for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS; ++i) {
            const float c = config->cosine_nm[i], s = config->sine_nm[i];
            if (c != 0.0f || s != 0.0f)
                amplitude += angle_vector_norm(c, s);
        }
        gain = amplitude > 0.0f ? fminf(config->gain, config->limit_nm / amplitude) : 0.0f;
    }
    *correction_nm = sum * gain;
    return isfinite(*correction_nm);
}
