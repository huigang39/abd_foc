#include "report_harmonics.h"
#include <math.h>

#define TAU 6.28318530717958647692f

float report_harmonics_step(ReportHarmonics *state,
                            float phase,
                            float motor_velocity,
                            float sample_dt,
                            float reported_raw_nm) {
    const float p2 = 2.0f * phase;
    const float c2 = cosf(p2), s2 = sinf(p2);
    const float c4 = c2 * c2 - s2 * s2, s4 = 2.0f * s2 * c2;
    const float abs_wm = fabsf(motor_velocity);
    const float f2 = abs_wm / TAU * 2.0f * sample_dt;
    const float f4 = abs_wm / TAU * 4.0f * sample_dt;
    const float fade2 = fmaxf(0.0f, fminf(1.0f, (0.45f - f2) / 0.1f));
    const float fade4 = fmaxf(0.0f, fminf(1.0f, (0.45f - f4) / 0.1f));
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
