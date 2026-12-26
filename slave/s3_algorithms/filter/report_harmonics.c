#include "report_harmonics.h"
#include "angle_math.h"
#include <math.h>

#define INV_TAU 0.15915494309189533577f

float report_harmonics_step(ReportHarmonics *state,
                            float phase,
                            float motor_velocity,
                            float sample_dt,
                            float reported_raw_nm) {
    const float p2 = 2.0f * phase;
    float s2, c2;
    angle_sincos(p2, &s2, &c2);
    const float c4 = c2 * c2 - s2 * s2, s4 = 2.0f * s2 * c2;
    const float abs_wm = fabsf(motor_velocity);
    const float wm_cycles = abs_wm * INV_TAU * sample_dt;
    const float f2 = wm_cycles * 2.0f;
    const float f4 = wm_cycles * 4.0f;
    const float fade2 = fmaxf(0.0f, fminf(1.0f, (0.45f - f2) * 10.0f));
    const float fade4 = fmaxf(0.0f, fminf(1.0f, (0.45f - f4) * 10.0f));
    const float lms_corr = fade2 * (state->weight[0] * c2 + state->weight[1] * s2) +
                           fade4 * (state->weight[2] * c4 + state->weight[3] * s4);
    reported_raw_nm -= lms_corr;
    if (!state->ready) {
        state->slow_nm = reported_raw_nm;
        state->ready = true;
    } else if (abs_wm > 0.05f && abs_wm < 30.0f) {
        const float dphi = abs_wm * sample_dt;
        const float alpha = fminf(1.0f, dphi * 0.5f);
        state->slow_nm += alpha * (reported_raw_nm - state->slow_nm);
        const float err = fmaxf(-0.30f, fminf(0.30f, reported_raw_nm - state->slow_nm));
        const float step = fminf(0.05f, 0.8f * dphi);
        const float decay = 1.0f - fminf(0.02f, 0.02f * dphi);
        const float u[4] = {fade2 * c2, fade2 * s2, fade4 * c4, fade4 * s4};
        for (unsigned k = 0; k < 4u; ++k) {
            const float wk = state->weight[k] * decay + step * err * u[k];
            state->weight[k] = fmaxf(-0.20f, fminf(0.20f, wk));
        }
    }
    return reported_raw_nm;
}
