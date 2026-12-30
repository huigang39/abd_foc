#include "torque_thermal_gradient.h"
#include <assert.h>
#include <math.h>
#include <stddef.h>

static void test_validation(void) {
    TorqueThermalGradientConfig zero_cfg = {0};
    assert(torque_thermal_gradient_validate(&zero_cfg));
    assert(!torque_thermal_gradient_validate(NULL));

    TorqueThermalGradientConfig cfg = {
        .gain = 1.0f,
        .temp_gain_nm_per_c = 0.012f,
        .conduction_tau_s = 80.0f,
        .friction_gain = 0.06f,
        .friction_tau_s = 960.0f,
        .limit_nm = 0.3f,
        .configured = true,
    };
    assert(torque_thermal_gradient_validate(&cfg));

    TorqueThermalGradientConfig bad = cfg;
    bad.conduction_tau_s = 2.0f;
    assert(!torque_thermal_gradient_validate(&bad));

    bad = cfg;
    bad.friction_tau_s = 5.0f;
    assert(!torque_thermal_gradient_validate(&bad));

    bad = cfg;
    bad.limit_nm = -0.1f;
    assert(!torque_thermal_gradient_validate(&bad));
}

static void test_stator_heating_soak_and_cooling_reversal(void) {
    const TorqueThermalGradientConfig cfg = {
        .gain = 1.0f,
        .temp_gain_nm_per_c = 0.012f,
        .conduction_tau_s = 80.0f,
        .friction_gain = 0.06f,
        .friction_tau_s = 960.0f,
        .limit_nm = 0.3f,
        .configured = true,
    };
    TorqueThermalGradientState st = {0};
    float out = 1.0f;

    for (int i = 0; i < 100; ++i)
        assert(torque_thermal_gradient_step(&cfg, &st, true, 35.0f, 0.0f, 0.1f, &out));
    assert(fabsf(out) < 1e-6f);

    for (int i = 0; i < 1000; ++i) {
        const float temp = 35.0f + 20.0f * ((float)(i + 1) / 1000.0f);
        assert(torque_thermal_gradient_step(&cfg, &st, true, temp, 0.0f, 0.1f, &out));
    }
    assert(out < -0.05f);

    for (int i = 0; i < 6000; ++i)
        assert(torque_thermal_gradient_step(&cfg, &st, true, 65.0f, 0.0f, 0.1f, &out));
    assert(fabsf(out) < 0.002f);

    for (int i = 0; i < 600; ++i) {
        const float temp = 65.0f - 15.0f * ((float)(i + 1) / 600.0f);
        assert(torque_thermal_gradient_step(&cfg, &st, true, temp, 0.0f, 0.1f, &out));
    }
    assert(out > 0.05f);
}

static void test_reducer_friction_heating_and_clamp(void) {
    TorqueThermalGradientConfig cfg = {
        .gain = 1.0f,
        .temp_gain_nm_per_c = 0.012f,
        .conduction_tau_s = 80.0f,
        .friction_gain = 0.06f,
        .friction_tau_s = 120.0f,
        .limit_nm = 0.12f,
        .configured = true,
    };
    TorqueThermalGradientState st = {0};
    float out = 0.0f;

    for (int i = 0; i < 1200; ++i)
        assert(torque_thermal_gradient_step(&cfg, &st, true, 37.0f, -5.0f, 0.1f, &out));
    assert(out > 0.08f && out <= cfg.limit_nm + 1e-6f);

    cfg.gain = 0.0f;
    assert(torque_thermal_gradient_step(&cfg, &st, true, 37.0f, 0.0f, 0.1f, &out));
    assert(out == 0.0f && st.friction_drift_nm > 0.05f);
    cfg.gain = 1.0f;
    assert(torque_thermal_gradient_step(&cfg, &st, true, 37.0f, 0.0f, 0.1f, &out));
    assert(out > 0.05f);

    assert(!torque_thermal_gradient_step(NULL, &st, true, 37.0f, 0.0f, 0.01f, &out));
    assert(!torque_thermal_gradient_step(&cfg, &st, true, 37.0f, NAN, 0.01f, &out));
    assert(!torque_thermal_gradient_step(&cfg, &st, true, 37.0f, 0.0f, 0.0f, &out));

    torque_thermal_gradient_reset(&st);
    assert(!st.temp_ready && st.output_nm == 0.0f);
}

int main(void) {
    test_validation();
    test_stator_heating_soak_and_cooling_reversal();
    test_reducer_friction_heating_and_clamp();
    return 0;
}
