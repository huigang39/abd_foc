#include "torque_inertia.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

#define TAU 6.28318530717958647692

static void test_validation(void) {
    TorqueInertiaConfig cfg = {0};
    assert(torque_inertia_validate(&cfg));
    cfg.gain = 1.0f;
    assert(!torque_inertia_validate(&cfg)); /* J and K required when enabled */
    cfg.inertia_kg_m2 = 0.114f;
    cfg.stiffness_nm_rad = 10200.0f;
    cfg.internal_damping_nm_s = 1.5f;
    cfg.external_damping_nm_s = 0.0f;
    cfg.delay_ms = 4.6f;
    cfg.limit_nm = 10.0f;
    assert(torque_inertia_validate(&cfg));
    cfg.gain = -1.0f;
    assert(torque_inertia_validate(&cfg)); /* negative gain valid for external drag */
    cfg.gain = -2.5f;
    assert(!torque_inertia_validate(&cfg));
    cfg.gain = 1.0f;
    cfg.delay_ms = 35.0f;
    assert(!torque_inertia_validate(&cfg));
}

static void test_bumpless_constant_speed_zero_dc(void) {
    TorqueInertiaConfig cfg = {
        .gain = 1.0f, .inertia_kg_m2 = 0.25f, .stiffness_nm_rad = 10200.0f,
        .internal_damping_nm_s = 2.0f, .external_damping_nm_s = 10.0f,
        .delay_ms = 4.6f, .limit_nm = 10.0f
    };
    TorqueInertiaState st = {0};
    float out = 1.0f;
    /* Starting immediately at constant 3.5 rad/s must produce exact 0 output with zero jump */
    for (int i = 0; i < 500; ++i) {
        assert(torque_inertia_step(&cfg, &st, 3.5f, 0.001f, &out));
        assert(fabsf(out) < 1e-5f);
    }
}

static void test_low_freq_inertia_and_fractional_delay(void) {
    /* Active mode (C_ext = 0): for constant acceleration a = 2.0 rad/s^2,
     * steady inertia torque = J * a = 0.25 * 2.0 = 0.50 Nm.
     */
    TorqueInertiaConfig cfg = {
        .gain = 1.0f, .inertia_kg_m2 = 0.25f, .stiffness_nm_rad = 10200.0f,
        .internal_damping_nm_s = 15.0f, .external_damping_nm_s = 0.0f,
        .delay_ms = 4.6f, .limit_nm = 10.0f
    };
    TorqueInertiaState st = {0};
    float out = 0.0f;
    for (int i = 0; i < 400; ++i) {
        assert(torque_inertia_step(&cfg, &st, 2.0f * i * 0.001f, 0.001f, &out));
    }
    assert(fabsf(out - 0.50f) < 0.01f);

    /* Verify fractional delay (4.6 ms = 4.6 samples at 1 kHz) on a 5 Hz sine */
    torque_inertia_reset(&st);
    const double f = 5.0, dt = 0.001;
    double re = 0.0, im = 0.0;
    for (int n = 0; n < 1200; ++n) {
        const double t = n * dt;
        const float w = (float)sin(TAU * f * t);
        assert(torque_inertia_step(&cfg, &st, w, (float)dt, &out));
        if (n >= 400) {
            /* Expected ~ J * d/dt(sin(wt)) delayed by 4.6 ms = J*w*cos(w*(t - 0.0046)) */
            const double t_del = t - 0.0046;
            re += (double)out * cos(TAU * f * t_del);
            im += (double)out * sin(TAU * f * t_del);
        }
    }
    const double amp = 2.0 * hypot(re, im) / 800.0;
    const double phase_err_deg = fabs(atan2(im, re) * 180.0 / 3.14159265358979323846);
    const double expected_amp = 0.25 * TAU * f; /* ~7.854 Nm */
    assert(fabs(amp - expected_amp) / expected_amp < 0.03);
    assert(phase_err_deg < 1.5);
}

static void test_manual_drag_bandpass_rolloff(void) {
    /* Manual backdriving mode: C_int = 0, large C_ext => bandpass with HF rolloff */
    TorqueInertiaConfig cfg = {
        .gain = 1.0f, .inertia_kg_m2 = 0.25f, .stiffness_nm_rad = 10200.0f,
        .internal_damping_nm_s = 0.0f, .external_damping_nm_s = 80.0f,
        .delay_ms = 4.6f, .limit_nm = 20.0f
    };
    TorqueInertiaState st = {0};
    float peak_20hz = 0.0f, peak_250hz = 0.0f, out = 0.0f;
    for (int n = 0; n < 600; ++n) {
        assert(torque_inertia_step(&cfg, &st, (float)sin(TAU * 20.0 * n * 0.001), 0.001f, &out));
        if (n >= 300 && fabsf(out) > peak_20hz) peak_20hz = fabsf(out);
    }
    torque_inertia_reset(&st);
    for (int n = 0; n < 600; ++n) {
        assert(torque_inertia_step(&cfg, &st, (float)sin(TAU * 250.0 * n * 0.001), 0.001f, &out));
        if (n >= 300 && fabsf(out) > peak_250hz) peak_250hz = fabsf(out);
    }
    assert(peak_20hz > 10.0f);
    assert(peak_250hz < 0.25f * peak_20hz);
}

int main(void) {
    test_validation();
    test_bumpless_constant_speed_zero_dc();
    test_low_freq_inertia_and_fractional_delay();
    test_manual_drag_bandpass_rolloff();
    printf("test_torque_inertia: ALL PASSED\n");
    return 0;
}
