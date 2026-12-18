#include "friction.h"
#include "friction_identification.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static void dynamic_identification(void) {
    /* Independent, fine-step simulation sampled in the same 4 ms windows as
     * the drive. Both measured current and acceleration change on release. */
    FrictionIdentificationState s = {.fit_index = FRICTION_FIT_STEPS,
        .result = {.static_positive_a = .8f, .static_negative_a = .75f,
                   .stribeck_rad_s = .1f, .coulomb_a = .5f, .viscous_a_s = .3f, .bias_a = .01f},
        .dynamic.best = INFINITY};
    const double stiffness = 160 * pow(1000, 10. / 40), damping = 1.5, inertia = .012;
    for (unsigned d = 0; d < FRICTION_STATIC_TRIALS; ++d) {
        FrictionTransient *trace = &s.transient[d];
        const double sign = d % 2 ? -1 : 1;
        double z = sign * .45 / stiffness, last_v = 0;
        for (unsigned i = 0; i < FRICTION_TRANSIENT_SAMPLES; ++i) {
            double iq = 0, travel = 0;
            for (unsigned j = 0; j < 100; ++j) {
                const double t = (100 * i + j) * .00004;
                const double v = t < .008 ? 0 : sign * .025 * sin(61 * (t - .008));
                const double g = .5 + (v < 0 ? .25 : .3) * exp(-100 * v * v);
                const double dz = v - fabs(v) * stiffness * z / g;
                iq += stiffness * z + damping * dz + .3 * v + .01 +
                      inertia * (v - last_v) / .00004;
                travel += v;
                z += .00004 * dz;
                last_v = v;
            }
            trace->samples[trace->count++] = (FrictionInterval){.004f, travel / 100, iq / 100};
        }
    }
    for (unsigned i = 0; i < FRICTION_DYNAMIC_STEPS * FRICTION_STATIC_TRIALS; ++i)
        assert(friction_dynamic_fit_step(&s, .05f) ==
               (i + 1 == FRICTION_DYNAMIC_STEPS * FRICTION_STATIC_TRIALS));
    printf("LuGre fit k=%g d=%g error=%g\n", s.result.sigma0_a_rad, s.result.sigma1_a_s_rad,
           s.result.dynamic_residual_a);
    fflush(stdout);
    assert(fabs(s.result.sigma0_a_rad - stiffness) < .1 * stiffness);
    assert(fabs(s.result.sigma1_a_s_rad - damping) < .2 * damping);
    assert(s.result.dynamic_residual_a < .005f);
}

int main(void) {
    dynamic_identification();
    FrictionConfig cfg = {
        .gain = 1.0f,
        .coulomb_a = 0.28f,
        .viscous_a_s = 0.03f,
        .transition_rad_s = 0.08f,
        .limit_a = 1.5f,
        .slew_a_s = 1000.0f,
        .static_positive_a = 0.46f,
        .static_negative_a = 0.44f,
        .stribeck_rad_s = 1.2f,
        .sigma0_a_rad = 500, .sigma1_a_s_rad = .05f,
    };
    assert(friction_validate(&cfg));

    FrictionState st = {0};
    float out_a = NAN;
    assert(friction_step(&cfg, &st, 0.0f, 0.0f, false, 0.001f, &out_a));
    assert(fabsf(out_a) < 1e-6f);

    /* At omega = 1.2 rad/s (> transition): coulomb + (Is+ - Ic)*exp(-1) + B*1.2 */
    for (unsigned i = 0; i < 32; ++i)
        assert(friction_step(&cfg, &st, 1.2f, 0.0f, false, 0.001f, &out_a));
    float expected_pos = 0.28f + (0.46f - 0.28f) * expf(-1.0f) + 0.03f * 1.2f;
    assert(fabsf(out_a - expected_pos) < 1e-5f);

    /* Negative direction uses static_negative_a */
    for (unsigned i = 0; i < 32; ++i)
        assert(friction_step(&cfg, &st, -1.2f, 0.0f, false, 0.001f, &out_a));
    float expected_neg = -(0.28f + (0.44f - 0.28f) * expf(-1.0f) + 0.03f * 1.2f);
    assert(fabsf(out_a - expected_neg) < 1e-5f);

    st = (FrictionState){0};
    for (unsigned i = 0; i < 100; ++i)
        assert(friction_step(&cfg, &st, 0, .01f, true, .001f, &out_a));
    const float g = .28f + .18f * expf(-.01f * .01f / (1.2f * 1.2f));
    assert(fabsf(st.bristle_a - g * (1 - expf(-.5f / g))) < 1e-5f);
    assert(friction_step(&cfg, &st, .01f, -.01f, true, .001f, &out_a));
    assert(st.bristle_a > 0 && out_a > 0); /* no sign jump at reversal */
    assert(friction_step(&cfg, &st, .01f, 0, true, .001f, &out_a));
    assert(out_a == 0 && st.bristle_a == 0);
    /* Measured oscillation at standstill must not create velocity feedforward. */
    for (unsigned i = 0; i < 128; ++i) {
        assert(friction_step(&cfg, &st, .03f * sinf(.25f * i), 0, true, .002f, &out_a));
        assert(out_a == 0 && st.bristle_a == 0);
    }
    cfg.sigma0_a_rad = 0;
    assert(!friction_validate(&cfg));
    cfg.sigma1_a_s_rad = 0;
    assert(friction_validate(&cfg)); /* legacy curve */
    assert(friction_step(&cfg, &st, 0, .01f, true, .001f, &out_a) && out_a > 0);
    cfg.gain = 0;
    assert(friction_step(&cfg, &st, 0, .01f, true, .001f, &out_a) && !out_a && !st.bristle_a);
    cfg.gain = 1;
    /* Clamp & slew check in current domain (A and A/s) */
    st = (FrictionState){0};
    cfg.slew_a_s = 10.0f;
    assert(friction_step(&cfg, &st, 4.0f, 0.0f, false, 0.001f, &out_a));
    assert(fabsf(out_a - 0.01f) < 1e-6f);

    /* Unloaded iq_a plant simulation for friction_identification */
    FrictionIdentificationConfig id_cfg = {
        .current_a = 1.5f,
        .speed_rad_s = 5.0f,
        .acceleration_rad_s2 = 12.0f,
        .speed_kp = 0.8f,
        .speed_ki = 4.0f,
        .residual_a = 0.12f,
        .settle_us = 120000u,
        .sample_us = 500000u,
        .timeout_us = 300000000u,
    };
    assert(friction_identification_validate(&id_cfg));

    FrictionIdentificationState id_state = {0};
    double pos = 0.0;
    float vel = 0.0f;
    float iq = 0.0f;
    const float inertia_a_s2 = 0.025f;
    const float dt = 0.001f;
    uint32_t now_us = 1000u;
    uint32_t seq = 1u;

    FrictionIdentificationInput in = {
        .now_us = now_us,
        .sequence = seq,
        .position_sample_us = now_us,
        .position_rad = pos,
        .speed_rad_s = vel,
        .id_a = 0.0f,
        .iq_a = 0.0f,
        .limit_a = 3.0f,
        .valid = true,
    };
    assert(friction_identification_begin(&id_cfg, &id_state, &in));

    assert(id_state.sample_count == 36);
    /* Enforce the smaller of the workflow and drive limits, in both directions. */
    for (int direction = -1; direction <= 1; direction += 2) {
        FrictionIdentificationConfig cfg = id_cfg;
        FrictionIdentificationState guarded = id_state;
        FrictionIdentificationInput test = in;
        cfg.current_a = direction < 0 ? 2.f : 3.f;
        test.limit_a = direction < 0 ? 3.f : 2.f;
        test.iq_a = direction * 2.f;
        test.position_sample_us = test.now_us += 1000;
        assert(!friction_identification_step(&cfg, &guarded, &test));
        assert(guarded.active && !guarded.error);
        guarded.effort_a = guarded.integral_a = guarded.reference_rad_s = .4f;
        test.iq_a = direction * 1.99f;
        test.id_a = .25f;
        test.position_sample_us = test.now_us += 1000;
        assert(!friction_identification_step(&cfg, &guarded, &test));
        assert(!guarded.active && !guarded.completed && guarded.error == 0x52u);
        assert(!guarded.effort_a && !guarded.integral_a && !guarded.reference_rad_s);
    }

    /* After breakaway, release current smoothly before checking retained travel. */
    FrictionIdentificationState moving = id_state;
    FrictionIdentificationInput moving_in = in;
    moving.phase = FRICTION_RAMP;
    moving.ramp_a = moving.measured_a = moving_in.iq_a = 1.2f;
    moving_in.position_rad = .0011;
    moving_in.now_us += 1000;
    moving_in.position_sample_us = moving_in.now_us;
    friction_identification_step(&id_cfg, &moving, &moving_in);
    assert(moving.moving_us == 1000 && moving.trial == 0 && moving.effort_a > 0);
    assert(fabsf(moving.static_raw[0] - 1.2f) < .0001f);
    /* Recorded NEO_75H_KW pattern: 1.11 mrad then 0.65 mrad after release. */
    FrictionIdentificationState coast = moving;
    FrictionIdentificationInput coast_in = moving_in;
    coast_in.position_rad = .00065;
    coast_in.iq_a = 0;
    for (unsigned i = 0; i < 48; ++i) {
        coast_in.now_us += 1000;
        coast_in.position_sample_us = coast_in.now_us;
        const float previous = coast.effort_a;
        friction_identification_step(&id_cfg, &coast, &coast_in);
        assert(coast.effort_a >= 0 && coast.effort_a <= previous);
        if (i >= 15) assert(!coast.effort_a);
    }
    assert(coast.trial == 1 && coast.phase == FRICTION_REST && coast.static_raw[0] == moving.static_raw[0]);
    /* A rebound must not produce a step back to the previous peak. */
    moving_in.position_rad = 0;
    moving_in.iq_a = 0;
    moving_in.now_us += 16000;
    moving_in.position_sample_us = moving_in.now_us;
    friction_identification_step(&id_cfg, &moving, &moving_in);
    assert(!moving.moving_us && !moving.trial && !moving.effort_a && !moving.ramp_a);
    assert(fabsf(moving.recoil_rad - .0011f) < .00001f);
    /* A second purely elastic stroke must not retrigger the same release. */
    moving_in.position_rad = .0011;
    moving_in.iq_a = .7f;
    moving_in.position_sample_us = moving_in.now_us += 1000;
    friction_identification_step(&id_cfg, &moving, &moving_in);
    assert(!moving.moving_us && moving.effort_a > 0);
    moving_in.position_rad = .0022;
    moving_in.position_sample_us = moving_in.now_us += 1000;
    friction_identification_step(&id_cfg, &moving, &moving_in);
    assert(moving.moving_us && moving.effort_a > 0);

    for (unsigned step = 0; step < 250000 && id_state.active; ++step) {
        now_us += 1000u;
        seq += 1u;
        in.now_us = now_us;
        in.sequence = seq;
        in.position_sample_us = now_us;
        in.position_rad = pos;
        in.speed_rad_s = vel;
        in.iq_a = iq;
        (void)friction_identification_step(&id_cfg, &id_state, &in);

        iq = id_state.effort_a;
        const float true_ic = 0.25f;
        const float true_is_pos = 0.42f;
        const float true_is_neg = 0.40f;
        const float true_ws = 0.35f;
        const float true_b = 0.028f;
        if (fabsf(vel) < 0.002f) {
            float breakaway = iq >= 0.0f ? true_is_pos : true_is_neg;
            if (fabsf(iq) <= breakaway) {
                vel = 0.0f;
            } else {
                float net = iq - copysignf(breakaway, iq);
                vel += (net / inertia_a_s2) * dt;
            }
        } else {
            float is_dir = vel >= 0.0f ? true_is_pos : true_is_neg;
            float fric = copysignf(true_ic + (is_dir - true_ic) * expf(-fabsf(vel) / true_ws), vel) +
                         true_b * vel;
            vel += ((iq - fric) / inertia_a_s2) * dt;
        }
        pos += (double)vel * (double)dt;
    }

    printf("Fitted: Ic=%.4f B=%.4f Is+=%.4f Is-=%.4f ws=%.4f res=%.4f\n",
           id_state.result.coulomb_a,
           id_state.result.viscous_a_s,
           id_state.result.static_positive_a,
           id_state.result.static_negative_a,
           id_state.result.stribeck_rad_s,
           id_state.result.residual_a);
    fflush(stdout);
    assert(id_state.completed);
    assert(id_state.error == 0u);
    assert(fabsf(id_state.result.coulomb_a - 0.25f) < 0.05f);
    assert(fabsf(id_state.result.viscous_a_s - 0.028f) < 0.015f);
    assert(id_state.result.static_positive_a >= id_state.result.coulomb_a);
    assert(id_state.result.static_negative_a >= id_state.result.coulomb_a);
    assert(id_state.result.residual_a <= id_cfg.residual_a);

    puts("Friction current compensation and unloaded iq_a identification checks passed");
    return 0;
}
