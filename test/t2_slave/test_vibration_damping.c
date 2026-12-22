#include "vibration_damping.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

#define TAU 6.28318530717958647692f

static void test_validation(void) {
    VibrationDampingConfig cfg = {
        .gain = 2.0f,
        .rate_gain = 0.003f,
        .velocity_gain = 45.0f,
        .highpass_hz = 1.0f,
        .lowpass_hz = 55.0f,
        .limit_nm = 8.0f,
        .configured = true,
    };
    assert(vibration_damping_validate(&cfg));
    assert(!vibration_damping_validate(NULL));

    VibrationDampingConfig bad = cfg;
    bad.lowpass_hz = 1.0f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.highpass_hz = 0.05f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.gain = 0.0f;
    bad.highpass_hz = 0.0f;
    bad.lowpass_hz = 0.0f;
    assert(vibration_damping_validate(&bad));

    bad = cfg;
    bad.gain = -0.1f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.gain = 10.5f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.rate_gain = 0.06f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.velocity_gain = 201.0f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.limit_nm = 31.0f;
    assert(!vibration_damping_validate(&bad));

    bad = cfg;
    bad.limit_nm = NAN;
    assert(!vibration_damping_validate(&bad));
}

static void test_dc_and_steady_velocity_rejection(void) {
    VibrationDampingConfig cfg = {
        .gain = 2.5f,
        .rate_gain = 0.004f,
        .velocity_gain = 50.0f,
        .highpass_hz = 1.0f,
        .lowpass_hz = 55.0f,
        .limit_nm = 10.0f,
        .configured = true,
    };
    VibrationDampingState st = {0};
    float out = 1.0f;
    for (int i = 0; i < 1000; ++i) {
        assert(vibration_damping_step(&cfg, &st, -12.0f, 1.5f, 0.001f, &out));
        assert(fabsf(out) < 1e-4f);
    }

    cfg.gain = 0.0f;
    assert(vibration_damping_step(&cfg, &st, 6.0f, -2.0f, 0.001f, &out));
    assert(out == 0.0f && !st.ready);

    cfg.gain = 2.5f;
    for (int i = 0; i < 200; ++i) {
        assert(vibration_damping_step(&cfg, &st, 6.0f, -2.0f, 0.001f, &out));
        assert(fabsf(out) < 1e-4f);
    }
}

static void test_broadband_pass_and_hf_rolloff(void) {
    VibrationDampingConfig cfg = {
        .gain = 1.0f,
        .rate_gain = 0.0f,
        .velocity_gain = 0.0f,
        .highpass_hz = 1.0f,
        .lowpass_hz = 55.0f,
        .limit_nm = 20.0f,
        .configured = true,
    };
    const float freqs[] = {15.0f, 25.0f, 180.0f};
    float peaks[3] = {0};
    for (unsigned k = 0; k < 3; ++k) {
        VibrationDampingState st = {0};
        for (int n = 0; n < 1500; ++n) {
            const float x = sinf(TAU * freqs[k] * (float)n * 0.001f);
            float y = 0.0f;
            assert(vibration_damping_step(&cfg, &st, x, 0.0f, 0.001f, &y));
            if (n >= 1000 && fabsf(y) > peaks[k])
                peaks[k] = fabsf(y);
        }
    }
    assert(peaks[0] > 0.85f);
    assert(peaks[1] > 0.75f);
    assert(peaks[2] < 0.15f);
}

static void test_clamping_and_errors(void) {
    VibrationDampingConfig cfg = {
        .gain = 5.0f,
        .rate_gain = 0.005f,
        .velocity_gain = 60.0f,
        .highpass_hz = 1.0f,
        .lowpass_hz = 55.0f,
        .limit_nm = 3.0f,
        .configured = true,
    };
    VibrationDampingState st = {0};
    float out = 0.0f;
    float max_abs = 0.0f;
    for (int n = 0; n < 500; ++n) {
        const float x = 3.0f * sinf(TAU * 20.0f * (float)n * 0.001f);
        const float v = 0.2f * cosf(TAU * 20.0f * (float)n * 0.001f);
        assert(vibration_damping_step(&cfg, &st, x, v, 0.001f, &out));
        if (fabsf(out) > max_abs)
            max_abs = fabsf(out);
    }
    assert(max_abs <= 3.0001f && max_abs >= 2.999f);

    assert(!vibration_damping_step(NULL, &st, 0.0f, 0.0f, 0.001f, &out));
    assert(!vibration_damping_step(&cfg, &st, NAN, 0.0f, 0.001f, &out));
    assert(!vibration_damping_step(&cfg, &st, 0.0f, 0.0f, 0.0f, &out));

    vibration_damping_reset(&st);
    assert(!st.ready && st.output_nm == 0.0f);
}

static float sim_two_mass_settling(float jl, const VibrationDampingConfig *cfg) {
    const float jm = 0.0679f;
    const float ks = 10200.0f;
    const float dt = 0.001f;
    const float bl = 2.0f * 0.02f * sqrtf(ks * jl);
    const float bm = 0.5f;
    float th_m = 0.0f;
    float om_m = 0.0f;
    float th_l = 0.0f;
    float om_l = 0.0f;
    float int_v = 0.0f;
    float tau_d1 = 0.0f;
    float tau_d2 = 0.0f;
    VibrationDampingState st = {0};
    float peak = 0.0f;
    float ts10 = 0.0f;
    for (int k = 0; k < 1000; ++k) {
        if (k == 50)
            om_l += 2.0f / sqrtf(ks * jl);
        const float tau_s = ks * (th_m - th_l);
        const float tau_meas = tau_d2;
        tau_d2 = tau_d1;
        tau_d1 = tau_s;
        const float v_ref = -5.0f * th_m;
        int_v += 10.0f * (v_ref - om_m) * dt;
        const float u_csp = 5.0f * (v_ref - om_m) + int_v;
        float u_vib = 0.0f;
        assert(vibration_damping_step(cfg, &st, tau_meas, om_m, dt, &u_vib));
        const float u_tot = fmaxf(-50.0f, fminf(50.0f, u_csp + u_vib));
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
            if (k < 110 && a > peak)
                peak = a;
            if (peak > 0.0f && a > 0.1f * peak)
                ts10 = (float)(k - 50) * dt;
        }
    }
    return ts10;
}

static void test_load_invariant_damping(void) {
    const VibrationDampingConfig off = {0};
    const VibrationDampingConfig on = {
        .gain = 2.0f,
        .rate_gain = 0.003f,
        .velocity_gain = 45.0f,
        .highpass_hz = 1.0f,
        .lowpass_hz = 55.0f,
        .limit_nm = 8.0f,
        .configured = true,
    };
    const float jl_short = 0.359f;
    const float jl_long = 0.719f;
    assert(sim_two_mass_settling(jl_short, &on) < 0.50f * sim_two_mass_settling(jl_short, &off));
    assert(sim_two_mass_settling(jl_long, &on) < 0.45f * sim_two_mass_settling(jl_long, &off));
}

int main(void) {
    test_validation();
    test_dc_and_steady_velocity_rejection();
    test_broadband_pass_and_hf_rolloff();
    test_clamping_and_errors();
    test_load_invariant_damping();
    puts("Vibration damping checks passed");
    return 0;
}
