#include "fault_bits.h"
#include "friction_temperature.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

static const FrictionIdentificationConfig cfg = {.current_a = 2,
                                                 .velocity_rad_s = 5,
                                                 .acceleration_rad_s2 = .5f,
                                                 .velocity_kp = 2.23f,
                                                 .velocity_ki = 4.46f,
                                                 .residual_a = .15f,
                                                 .settle_us = 1500000,
                                                 .sample_us = 2000000,
                                                 .timeout_us = 600000000,
                                                 .model = FRICTION_MODEL_LUGRE};

typedef struct {
    FrictionThermal t;
    FrictionIdentificationState s;
    FrictionIdentificationInput in;
    FrictionHeatInput h;
} Rig;

static Rig start(unsigned mask, float temp, const FrictionTable *saved) {
    Rig r = {.h = {.motor_c = temp,
                   .board_c = 30,
                   .trip_motor_c = 120,
                   .trip_board_c = 105,
                   .resistance = .15f,
                   .imax = 33,
                   .rated = 10.889f,
                   .velocity_limit = 23,
                   .heat_rate = .18f,
                   .temperatures_valid = true,
                   .gate = true},
             .in = {.now_us = UINT32_MAX - 4000000,
                    .position_sample_us = UINT32_MAX - 4000000,
                    .limit_a = 2,
                    .valid = true}};
    assert(friction_identification_begin(&cfg, &r.s, &r.in));
    friction_thermal_begin(&r.t, mask, saved, &r.s, &r.h);
    return r;
}

static bool tick(Rig *r, unsigned us) {
    r->in.now_us += us;
    r->in.position_sample_us = r->in.now_us;
    r->in.sequence++;
    return friction_thermal_step(&r->t, &cfg, &r->s, &r->in, &r->h);
}

static void point_boundaries(void) {
    const FrictionTable empty = {0};
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        const float target = friction_target(i);
        assert(target == 30.f + i * 20.f);
        float p[FT_FIELDS] = {0, .25f, .01f, .3f, .3f, .2f, 500, 1};
        for (int side = -1; side <= 1; ++side) {
            p[FT_MEAN_C] = target + side * 10;
            assert(friction_point_valid(p, i));
            Rig r = start(1u << i, p[FT_MEAN_C], &empty);
            for (int k = 0; k < 220; ++k)
                tick(&r, 1000);
            assert(r.s.active && !r.s.error && r.t.phase == FT_MEASURE);
            assert(r.t.heater.id == 0);
            r.h.motor_c = target + 10.01f;
            tick(&r, 1000);
            assert(!r.s.active && r.s.error == CAL_REASON_FRICTION_HOT && !r.t.finished);
        }
        p[FT_MEAN_C] = target - 10.01f;
        assert(!friction_point_valid(p, i));
        Rig cold = start(1u << i, p[FT_MEAN_C], &empty);
        for (int k = 0; k < 220; ++k)
            tick(&cold, 1000);
        assert(cold.s.active && cold.t.phase == FT_WARM);
        p[FT_MEAN_C] = target + 10.01f;
        assert(!friction_point_valid(p, i));
        Rig hot = start(1u << i, p[FT_MEAN_C], &empty);
        assert(!hot.s.active && hot.s.error == CAL_REASON_FRICTION_HOT);
    }
    float cv[FT_FIELDS] = {30, .25f, .02f, 0, 0, 0, 0, 0};
    assert(friction_point_valid(cv, 0));
    float sb[FT_FIELDS] = {30, .25f, .02f, .35f, .33f, .2f, 0, 0};
    assert(friction_point_valid(sb, 0));
}

static void protections(void) {
    const FrictionTable empty = {0};
    Rig r = start(4, 59, &empty);
    for (int i = 0; i < 201; ++i)
        tick(&r, 1000);
    assert(r.t.index == 2 && r.t.phase == FT_WARM);
    const Rig warm = r;
    tick(&r, 20001);
    assert(r.s.error == CAL_REASON_FRICTION_HEAT && !r.s.active);
    r = warm;
    r.h.temperatures_valid = false;
    tick(&r, 1000);
    assert(r.s.error == CAL_REASON_FRICTION_HEAT);
    r = warm;
    r.in.valid = false;
    tick(&r, 1000);
    assert(r.s.error == CAL_REASON_FRICTION_FEEDBACK);
    r = warm;
    r.h.board_c = 104;
    tick(&r, 1000);
    assert(r.s.error == CAL_REASON_FRICTION_HEAT);
    r = warm;
    r.t.budget_us = 1800000000;
    tick(&r, 1000);
    assert(r.s.error == CAL_REASON_FRICTION_HEAT && !r.t.finished);
    r = warm;
    r.in.velocity_rad_s = .95f;
    r.h.motor_c = 70;
    r.t.heater.first_soak_us = 59999999;
    tick(&r, 1000);
    assert(r.s.error == CAL_REASON_FRICTION_SOAK);
    r = warm;
    for (int i = 0; i < 10; ++i) {
        r.in.velocity_rad_s = r.t.heater.reference;
        r.in.id_a = 11.9f * ((i & 1) ? 1.f : .85f);
        r.in.iq_a = .45f * ((i & 1) ? 1.f : -1.f);
        tick(&r, 1000);
        assert(r.s.active && !r.s.error);
    }
    r = warm;
    for (int i = 0; i < 4; ++i) {
        r.in.velocity_rad_s = r.t.heater.reference;
        r.in.id_a = 13.5f;
        tick(&r, 1000);
        assert(r.s.active && !r.s.error);
    }
    r.in.id_a = 13.5f;
    tick(&r, 1000);
    assert(!r.s.active && r.s.error == CAL_REASON_FRICTION_LIMIT && !r.t.heater.id &&
           !r.t.heater.iq);
    r = warm;
    r.in.id_a = 17.5f;
    tick(&r, 1000);
    assert(!r.s.active && r.s.error == CAL_REASON_FRICTION_LIMIT && !r.t.heater.id &&
           !r.t.heater.iq);
    r = warm;
    for (int i = 0; i < 4000 && r.s.active; ++i) {
        tick(&r, 1000);
        assert(!r.t.heater.id);
    }
    assert(r.s.error == CAL_REASON_FRICTION_LIMIT && !r.t.heater.iq);
    r = start(1, 43, &empty);
    tick(&r, 1000);
    assert(!r.s.active);
    r = start(4, 45, &empty);
    r.h.modulation = .92f;
    for (int i = 0; i < 4000; ++i) {
        r.in.velocity_rad_s = r.t.heater.reference;
        tick(&r, 1000);
        assert(r.t.heater.id <= .501f);
    }
    assert(r.t.heater.id > .4f);
    r.h.modulation = .60f;
    for (int i = 0; i < 4000; ++i)
        tick(&r, 1000);
    assert(r.t.heater.id > 3);
    r.h.motor_c = NAN;
    tick(&r, 1000);
    assert(!r.t.heater.id && !r.t.heater.iq && r.s.error == CAL_REASON_FRICTION_HEAT);
}

static void simulate(unsigned mask, FrictionTable *saved, float initial, bool dropout) {
    Rig r = start(mask, initial, saved);
    double temp = initial, v = 0, bristle = 0;
    bool interrupted = false, reheated = false, released = false;
    unsigned resume_at = 0;
    for (unsigned k = 0; k < 5000000 && r.s.active; ++k) {
        if (dropout && !interrupted && r.s.sampling && r.s.plateau == 6) {
            interrupted = true;
            resume_at = r.s.plateau;
            temp -= 12;
        }
        const FrictionHeatPhase phase = r.t.phase;
        const float old_id = r.t.heater.id;
        r.h.motor_c = (float)temp;
        r.h.board_c = 25 + .55f * (r.h.motor_c - 25);
        r.in.velocity_rad_s = (float)v;
        const bool complete = tick(&r, 1000);
        if (r.t.phase == FT_RELEASE && !complete) {
            assert(!r.s.completed && r.s.active);
            r.h.gate = false;
            released = true;
        }
        if (r.s.error) {
            printf("error %x after %u ms, phase %d T=%.3f velocity %.4f trial %u "
                   "plateau %u k %.2f "
                   "best %.5f\n",
                   r.s.error,
                   k,
                   phase,
                   temp,
                   v,
                   r.s.trial,
                   r.s.plateau,
                   r.s.result.sigma0_a_rad,
                   r.s.dynamic.best);
            fflush(stdout);
            break;
        }
        if (r.t.phase == FT_REHEAT) {
            reheated = true;
            assert(r.s.plateau == resume_at);
        }
        const bool sampling = r.t.phase == FT_MEASURE;
        const float cmd_id = sampling ? 0 : r.t.heater.id;
        const float cmd_iq = sampling ? r.s.effort_a : r.t.heater.iq;
        const float ripple = !sampling && cmd_id > 5.f ? 1.15f * sinf(3.06f * (float)k) : 0.f;
        r.in.id_a = sampling ? 0 : fmaxf(0.f, cmd_id + ripple);
        r.in.iq_a = cmd_iq + (!sampling && cmd_id > 5.f ? .35f * cosf(3.06f * (float)k) : 0.f);
        assert(cmd_id >= 0 && cmd_id <= old_id + .0041f);
        assert(hypot(cmd_id, cmd_iq) <= (sampling ? cfg.current_a : .90f * r.h.rated) + .0001);
        assert(!sampling || !r.t.heater.id);
        temp += .001 *
                (.225 * (1 + .00393 * (temp - 25)) * r.in.id_a * r.in.id_a - .025 * (temp - 25)) /
                150;
        for (int j = 0; j < 5; ++j) {
            const double g = .25 + (v < 0 ? .15 : .17) * exp(-v * v / (.35 * .35));
            const double decay = .0002 * fabs(v) * 550 / g;
            const double dz = (copysign(g / 550, v) - bristle) * -expm1(-decay) / .0002;
            const double force = 550 * bristle + 1.7 * dz + .028 * v;
            bristle += .0002 * dz;
            v += .0002 * (r.in.iq_a - force) / .025;
            r.in.position_rad += .0002 * v;
        }
    }
    assert(released && r.s.completed && !r.s.error && r.t.finished == mask);
    assert(!dropout || reheated);
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        if (mask & (1u << i)) {
            assert(friction_point_valid(r.t.candidate.point[i], i));
            assert(r.t.reports[i].fit.sigma0_a_rad > 0);
            for (int j = 0; j < 36; ++j)
                assert(fabsf(r.t.reports[i].velocity[j]) > .014f);
            printf("T%.0f: %.3f degC, k %.1f d %.3f\n",
                   friction_target(i),
                   r.t.candidate.point[i][0],
                   r.t.reports[i].fit.sigma0_a_rad,
                   r.t.reports[i].fit.sigma1_a_s_rad);
        } else
            assert(!memcmp(saved->point[i], r.t.candidate.point[i], sizeof(saved->point[i])));
    }
    *saved = r.t.candidate;
}

int main(void) {
    point_boundaries();
    protections();
    FrictionTable sparse = {0};
    simulate(4, &sparse, 26, true);
    assert(sparse.mask == 4);
    Rig legacy = start(0, 25, &sparse);
    assert(!legacy.s.active && legacy.s.error == CAL_REASON_FRICTION_THERMAL_CONFIG);
    Rig hot = start(1, 45, &sparse);
    assert(!hot.s.active && hot.s.error == CAL_REASON_FRICTION_HOT);
    FrictionConfig model = {.gain = .7f, .limit_a = 1};
    friction_interpolate(&sparse, 5, &model);
    assert(model.sigma0_a_rad == sparse.point[2][FT_SIGMA0]);
    simulate(1, &sparse, 28, false);
    assert(sparse.mask == 5);
    sparse.point[0][FT_SIGMA0] = 200;
    sparse.point[2][FT_SIGMA0] = 600;
    friction_interpolate(&sparse, .5f * (sparse.point[0][0] + sparse.point[2][0]), &model);
    assert(fabsf(model.sigma0_a_rad - 400) < .001f && model.gain == .7f && model.limit_a == 1);
    friction_interpolate(&sparse, 100, &model);
    assert(model.sigma0_a_rad == 600);
    simulate(FT_ALL, &sparse, 25, false);
    assert(sparse.mask == FT_ALL);
    simulate(4, &sparse, 78, false);
    assert(sparse.point[2][FT_MEAN_C] > 74);
    simulate(4, &sparse, 75, false);
    assert(sparse.mask == FT_ALL);
    for (unsigned i = 1; i < FT_POINTS; ++i) {
        const float edge = 20 + 20 * i;
        sparse.mask = 3u << (i - 1);
        sparse.point[i - 1][0] = sparse.point[i][0] = edge;
        for (int j = -1; j <= 1; ++j) {
            friction_interpolate(&sparse, edge + .01f * j, &model);
            assert(isfinite(model.sigma0_a_rad) && model.sigma0_a_rad > 0);
        }
    }
}
