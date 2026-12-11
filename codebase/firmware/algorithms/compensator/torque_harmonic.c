#include "torque_harmonic.h"
#include <math.h>
#define TAU 6.28318530717958647692f

bool torque_harmonic_correction(const TorqueHarmonicConfig *config,
                                float phase_rad,
                                float motor_speed_rad_s,
                                float sample_dt,
                                float *correction_nm) {
    *correction_nm = 0;
    if (config->gain == 0)
        return true;
    if (!isfinite(phase_rad) || !isfinite(motor_speed_rad_s) || !isfinite(sample_dt) ||
        sample_dt <= 0)
        return false;
    float sum = 0, amplitude = 0;
    const float phase = remainderf(phase_rad - motor_speed_rad_s * config->delay_us * 1e-6f, TAU);
    float cosine = cosf(phase), sine = sinf(phase);
    for (unsigned i = 0; i < TORQUE_HARMONIC_ORDERS; ++i) {
        const float order = (float)(1u << i);

        const float frequency = fabsf(motor_speed_rad_s) / TAU * order * sample_dt;
        const float fade = fmaxf(0, fminf(1, (0.45f - frequency) / 0.1f));
        sum += fade * (config->cosine_nm[i] * cosine +
                       config->sine_nm[i] * sine);
        amplitude += hypotf(config->cosine_nm[i], config->sine_nm[i]);
        const float next_cosine = cosine * cosine - sine * sine;
        sine = 2 * sine * cosine;
        cosine = next_cosine;
    }
    const float gain = amplitude > 0 ? fminf(config->gain, config->limit_nm / amplitude) : 0;
    *correction_nm = sum * gain;
    return isfinite(*correction_nm);
}
