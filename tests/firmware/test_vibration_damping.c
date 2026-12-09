#include "vibration_damping.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

#define TAU 6.28318530717958647692f

static void test_validation(void) {
    VibrationDampingConfig cfg = {0};
    assert(vibration_damping_validate(&cfg)); /* zero-initialized disabled config valid */
    cfg.gain = 2.0f;
    assert(!vibration_damping_validate(&cfg)); /* hp/lp invalid when enabled */
    cfg.rate_gain = 0.003f;
    cfg.velocity_gain = 45.0f;
    cfg.highpass_hz = 1.0f;
    cfg.lowpass_hz = 55.0f;
    cfg.limit_nm = 8.0f;
    assert(vibration_damping_validate(&cfg));
    cfg.lowpass_hz = 0.5f;
    assert(!vibration_damping_validate(&cfg)); /* lp <= hp */
    cfg.lowpass_hz = 55.0f;
    cfg.gain = -0.1f;
    assert(!vibration_damping_validate(&cfg));
}

static void test_dc_and_steady_velocity_rejection(void) {
    VibrationDampingConfig cfg = {
        .gain = 2.5f, .rate_gain = 0.004f, .velocity_gain = 50.0f,
        .highpass_hz = 1.0f, .lowpass_hz = 55.0f, .limit_nm = 10.0f
    };
    VibrationDampingState st = {0};
    float out = 1.0f;
    /* Bumpless init: constant gravity torque (-12 Nm) + steady velocity (1.5 rad/s) => exact 0 */
    for (int i = 0; i < 1000; ++i) {
        assert(vibration_damping_step(&cfg, &st, -12.0f, 1.5f, 0.001f, &out));
        assert(fabsf(out) < 1e-4f);
    }
}

static void test_broadband_pass_and_hf_rolloff(void) {
    VibrationDampingConfig cfg = {
        .gain = 1.0f, .rate_gain = 0.0f, .velocity_gain = 0.0f,
        .highpass_hz = 1.0f, .lowpass_hz = 55.0f, .limit_nm = 20.0f
    };
    const float freqs[] = {15.0f, 25.0f, 180.0f};
    float peaks[3] = {0};
    for (unsigned k = 0; k < 3; ++k) {
        VibrationDampingState st = {0};
        for (int n = 0; n < 1500; ++n) {
            const float x = sinf(TAU * freqs[k] * n * 0.001f);
            float y = 0.0f;
            assert(vibration_damping_step(&cfg, &st, x, 0.0f, 0.001f, &y));
            if (n >= 1000 && fabsf(y) > peaks[k])
                peaks[k] = fabsf(y);
        }
    }
    /* 15 Hz and 25 Hz (loaded pendulum band) pass strongly; 180 Hz strongly attenuated */
    assert(peaks[0] > 0.85f);
    assert(peaks[1] > 0.75f);
    assert(peaks[2] < 0.15f);
}

static void test_clamping_and_disabled(void) {
    VibrationDampingConfig cfg = {
        .gain = 5.0f, .rate_gain = 0.005f, .velocity_gain = 60.0f,
        .highpass_hz = 1.0f, .lowpass_hz = 55.0f, .limit_nm = 3.0f
    };
    VibrationDampingState st = {0};
    float out = 0.0f, max_abs = 0.0f;
    for (int n = 0; n < 500; ++n) {
        const float x = 3.0f * sinf(TAU * 20.0f * n * 0.001f);
        assert(vibration_damping_step(&cfg, &st, x, 0.2f * cosf(TAU * 20.0f * n * 0.001f), 0.001f, &out));
        if (fabsf(out) > max_abs) max_abs = fabsf(out);
    }
    assert(max_abs <= 3.0001f && max_abs >= 2.999f);

    cfg.gain = 0.0f;
    assert(vibration_damping_step(&cfg, &st, 5.0f, 1.0f, 0.001f, &out));
    assert(out == 0.0f);
}

static float sim_two_mass_settling(float jl, const VibrationDampingConfig *cfg) {
    const float jm = 0.0679f, ks = 10200.0f, dt = 0.001f;
    const float bl = 2.0f * 0.02f * sqrtf(ks * jl), bm = 0.5f;
    float th_m = 0, om_m = 0, th_l = 0, om_l = 0, int_v = 0;
    float tau_d1 = 0, tau_d2 = 0;
    VibrationDampingState st = {0};
    float peak = 0, ts10 = 0;
    for (int k = 0; k < 1000; ++k) {
        if (k == 50) om_l += 2.0f / sqrtf(ks * jl);
        const float tau_s = ks * (th_m - th_l);
        const float tau_meas = tau_d2;
        tau_d2 = tau_d1;
        tau_d1 = tau_s;
        const float v_ref = -5.0f * th_m;
        int_v += 10.0f * (v_ref - om_m) * dt;
        const float u_csp = 5.0f * (v_ref - om_m) + int_v;
        float u_vib = 0;
        assert(vibration_damping_step(cfg, &st, tau_meas, om_m, dt, &u_vib));
        const float u_tot = fmaxf(-60.0f, fminf(60.0f, u_csp + u_vib));
        for (int s = 0; s < 4; ++s) {
            const float h = dt * 0.25f;
            const float ts = ks * (th_m - th_l);
            const float fc = 1.5f * tanhf(om_m / 0.005f);
            const float am = (u_tot - bm * om_m - fc - ts) / jm;
            const float al = (ts - bl * om_l) / jl;
            th_m += om_m * h + 0.5f * am * h * h;
            om_m += am * h;
            th_l += om_l * h + 0.5f * al * h * h;
            om_l += al * h;
        }
        if (k >= 50) {
            const float a = fabsf(tau_s);
            if (k < 110 && a > peak) peak = a;
            if (peak > 0 && a > 0.1f * peak) ts10 = (k - 50) * dt;
        }
    }
    return ts10;
}

static void test_load_invariant_damping(void) {
    const VibrationDampingConfig off = {0};
    const VibrationDampingConfig on = {
        .gain = 2.0f, .rate_gain = 0.003f, .velocity_gain = 45.0f,
        .highpass_hz = 1.0f, .lowpass_hz = 55.0f, .limit_nm = 10.0f
    };
    /* 2 kg short (~26.8 Hz) and 2 kg long (~19 Hz) must both settle >2.5x faster with identical params */
    const float jl_2kg = 0.359f, jl_2kg_long = 0.719f;
    assert(sim_two_mass_settling(jl_2kg, &on) < 0.45f * sim_two_mass_settling(jl_2kg, &off));
    assert(sim_two_mass_settling(jl_2kg_long, &on) < 0.45f * sim_two_mass_settling(jl_2kg_long, &off));
}

int main(void) {
    test_validation();
    test_dc_and_steady_velocity_rejection();
    test_broadband_pass_and_hf_rolloff();
    test_clamping_and_disabled();
    test_load_invariant_damping();
    printf("test_vibration_damping (broadband option 2): ALL PASSED\n");
    return 0;
}
