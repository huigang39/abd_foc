#include "detection_limits.h"
#include "fault_bits.h"
#include "friction_temperature.h"
#include "math_constants.h"
#include <math.h>

static float slew(float from, float to, float step) {
    return fabsf(to - from) <= step ? to : from + copysignf(step, to - from);
}

void friction_heat_start(FrictionThermal *t, const FrictionHeatInput *h, bool topup) {
    const float target = friction_target(t->index);
    const float gap = target - h->motor_c;
    t->heater =
        (FrictionHeater){.topup = topup,
                         .final = !t->index || topup || gap <= 1,
                         .cruise = fminf(topup ? .35f : 1, .5f * h->velocity_limit),
                         .direction = topup && (t->reheats & 1u) ? -1 : 1,
                         .vector_limit = fminf(h->imax, h->rated),
                         .filtered = h->motor_c,
                         .initial = h->motor_c,
                         .margin_start = h->motor_c,
                         .extra = t->heater.extra,
                         .integral_w = clamp_f32(.4f * h->imax, 12, 32) * clamp_f32(gap / 5, 0, 1)};
    t->phase = topup ? FT_REHEAT : FT_WARM;
}

void friction_heat_stop(FrictionThermal *t) {
    FrictionHeater *s = &t->heater;
    s->stage_us = s->stable_us = 0;
    s->ramp_down = false;
    s->trajectory = (SCurve){0};
    t->phase = FT_STOP;
}

static void board_margin(FrictionHeater *s,
                         const FrictionIdentificationInput *in,
                         float max_extra,
                         float board,
                         float configured,
                         bool driving,
                         uint32_t us) {
    if (s->topup || s->soaking || max_extra <= 0)
        return;
    const bool limited = driving && board > 2 && board < .97f * configured && s->limit_a >= board &&
                         s->id >= .93f * board && in->id_a >= .9f * board &&
                         s->filtered >= s->initial + .6f;
    if (limited) {
        s->limited_us += us;
        if (s->allow_extra)
            s->extra = fminf(max_extra, s->extra + .05e-6f * us);
    }
    s->margin_us += us;
    if (s->margin_us >= 30000000u) {
        s->allow_extra = s->limited_us >= .8f * s->margin_us && s->filtered - s->margin_start < .9f;
        s->margin_start = s->filtered;
        s->margin_us = s->limited_us = 0;
    }
}

static bool hold_balanced(FrictionHeater *s, float gap, float reserve, uint32_t us) {
    if (fabsf(gap - 2) > .4f || fabsf(s->rate) > .02f || s->integral_w <= 0 || reserve < .1f) {
        s->windows = s->window_us = 0;
        s->window_power = 0;
        return false;
    }
    if (s->integral_w <= 12)
        return true;
    s->window_power += s->integral_w * (us * 1e-6f);
    s->window_us += us;
    if (s->window_us < 30000000u)
        return false;
    const float mean = s->window_power / (s->window_us * 1e-6f);
    s->windows =
        s->windows && fabsf(mean - s->last_power) <= .03f * s->last_power ? s->windows + 1 : 1;
    s->last_power = mean;
    s->window_us = 0;
    s->window_power = 0;
    return s->windows >= 3;
}

static void heat_power(FrictionThermal *t,
                       const FrictionIdentificationInput *in,
                       const FrictionHeatInput *h,
                       uint32_t us,
                       float dt,
                       bool driving) {
    FrictionHeater *s = &t->heater;
    const float target = friction_target(t->index), gap = target - h->motor_c;
    const float copper =
        1.5f * h->resistance * clamp_f32(1 + .00393f * (h->motor_c - 25), .85f, 1.35f);
    const float base = clamp_f32(.85f * h->imax, 20, 68);
    const float automatic = fminf(22, fminf(.45f * h->imax, sqrtf(base / (1.5f * h->resistance))));
    const float configured = h->heat_limit > 0 ? fminf(automatic, h->heat_limit) : automatic;
    const float stop = h->trip_board_c - 1;
    const float high = fminf(target + 14 + s->extra, stop);
    const float factor = clamp_f32((stop - h->board_c - 1) / 8, 0, 1);
    const float board =
        configured * fminf(factor, target < 60 ? 1 : clamp_f32((high - h->board_c) / 4, 0, 1));
    const float vector = .90f * s->vector_limit;
    s->limit_a = fminf(board, sqrtf(fmaxf(0, vector * vector - s->iq * s->iq)));
    if (h->modulation > .82f)
        s->limit_a = fminf(s->limit_a, fmaxf(.5f, s->id));
    if (target >= 60)
        board_margin(
            s, in, stop - target - 14, board, configured, driving && s->filtered < target - 1, us);
    if (!s->topup && t->index && !s->lag_ready && driving && s->id > 2 && in->id_a > 2 &&
        s->limit_a >= .75f * automatic) {
        s->effective_us += us;
        if (s->filtered >= s->initial + .6f && s->rate > .02f) {
            s->lag_target = clamp_f32((s->effective_us * 1e-6f - 8) / 8, 0, 1);
            s->lag_ready = true;
        }
    }
    s->lag = slew(s->lag, s->lag_target, .5f * dt);
    const float max_w = copper * s->limit_a * s->limit_a;
    const float min_w = s->topup ? fminf(max_w, clamp_f32(.08f * h->imax, 3, 8)) : 0;
    if (!s->final && (s->soaking || t->budget_us >= 1080000000u ||
                      hold_balanced(s, gap, (max_w - s->integral_w) / base, us))) {
        s->final = true;
        if (gap > 0 && max_w > s->integral_w)
            s->integral_w += .085f * s->lag * base * fminf(1, gap);
    }
    const float r0 = h->heat_rate > 0 ? h->heat_rate : .2f;
    const float taper = s->final ? 5 - .4f * s->lag : 5;
    s->reference_rate = r0 * (s->topup ? clamp_f32(gap / 1.5f, .35f, 1)
                                       : clamp_f32((s->final ? gap : gap - 2) / taper, -1, 1));
    const float error_w = (s->reference_rate - s->rate) * base / r0;
    const bool closed = s->stage_us >= 4000000u;
    if (closed && driving && fabsf(s->reference) >= .8f * s->cruise)
        s->integral_w += (.025f - .002f * s->lag) * error_w * dt;
    s->integral_w = clamp_f32(s->integral_w, min_w, max_w);
    s->power_w = driving && gap > -1
                     ? clamp_f32(s->integral_w + (closed ? (.25f - .08f * s->lag) * error_w : 0),
                                 min_w,
                                 max_w)
                     : 0;
    const float goal = fminf(s->limit_a, sqrtf(s->power_w / copper));
    s->id = slew(s->id, goal, (goal < s->id ? 5 : s->topup ? 2.5f : 4) * dt);
}

uint8_t friction_heat_run(FrictionThermal *t,
                          const FrictionIdentificationInput *in,
                          const FrictionHeatInput *h,
                          uint32_t us) {
    FrictionHeater *s = &t->heater;
    const float dt = clamp_f32(us * 1e-6f, .0002f, .010f);
    const float velocity = in->velocity_rad_s, target = friction_target(t->index);
    const bool stop = t->phase == FT_STOP || t->phase == FT_INTERRUPT;
    s->stage_us += us;
    const float accel = stop && t->phase == FT_INTERRUPT ? .5f : 1;
    s->reference = s_curve_ramp(&s->trajectory,
                                s->reference,
                                stop ? 0.0f : s->direction * s->cruise,
                                accel,
                                accel,
                                0.25f,
                                dt);
    if (stop && s->reference == 0 && !s->trajectory.count && fabsf(velocity) < .04f)
        s->ramp_down = true;
    if (s->ramp_down) {
        s->iq = slew(s->iq, 0, 2.5f * dt);
    } else {
        const bool low = s->topup || t->phase == FT_INTERRUPT;
        const float iq_max = low ? in->limit_a : fminf(fmaxf(5, 2.5f * in->limit_a), .4f * h->imax);
        const float cap = .90f * s->vector_limit;
        const float limit = fminf(iq_max, sqrtf(fmaxf(0, cap * cap - s->id * s->id)));
        const float error = s->reference - velocity;
        const float prop = (low ? 1.4f : .6f) * error;
        const float next = s->velocity_integral + (low ? 4 : 2) * error * dt;
        if (!(fabsf(next + prop) > limit && (next + prop) * error > 0))
            s->velocity_integral = clamp_f32(next, -limit, limit);
        s->iq = clamp_f32(prop + s->velocity_integral, -limit, limit);
    }
    if (stop) {
        s->id = slew(s->id, 0, 5 * dt);
        s->power_w = 0;
        return s->stage_us > FRICTION_IDLE_US ? CAL_REASON_FRICTION_TIMEOUT : 0;
    }
    const float aligned = s->direction * velocity;
    if (fabsf(velocity) > (s->topup
                               ? FRICTION_TOPUP_MAX
                               : FRICTION_VELOCITY_FACTOR * s->cruise + FRICTION_VELOCITY_MARGIN))
        return CAL_REASON_FRICTION_LIMIT;
    s->stalled_us =
        fabsf(s->reference) >= fminf(1, .8f * s->cruise) && aligned < FRICTION_STALL_VELOCITY
            ? s->stalled_us + us
            : 0;
    if (s->stalled_us > FRICTION_STALL_US)
        return CAL_REASON_FRICTION_LIMIT;
    const bool driving = aligned >= .2f && (!s->topup || aligned <= .55f);
    if (s->topup && h->motor_c >= target) {
        friction_heat_stop(t);
        return 0;
    }
    if (!s->topup) {
        const bool in_band = fabsf(target - h->motor_c) <= FRICTION_BAND_C;
        if (h->motor_c >= target - 1)
            s->soaking = true;
        if (s->soaking)
            s->first_soak_us += us;
        s->soak_us = in_band && driving ? s->soak_us + us : 0;
        s->stable_us =
            in_band && driving && fabsf(s->rate) <= FRICTION_SOAK_RATE ? s->stable_us + us : 0;
        if (s->soak_us >= FRICTION_SOAK_MIN_US && s->stable_us >= FRICTION_STABLE_US) {
            friction_heat_stop(t);
            return 0;
        }
        if (s->first_soak_us >= FRICTION_SOAK_US)
            return CAL_REASON_FRICTION_SOAK;
    }
    heat_power(t, in, h, us, dt, driving);
    return 0;
}
