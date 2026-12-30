#include "detection_limits.h"
#include "fault_bits.h"
#include "friction_temperature.h"
#include <math.h>
#include <string.h>

static bool failed(FrictionThermal *t, FrictionIdentificationState *s, uint8_t code) {
    t->heater.id = t->heater.iq = 0;
    t->phase = FT_IDLE;
    t->finished = 0;
    s->active = s->completed = false;
    s->effort_a = s->integral_a = s->reference_rad_s = 0;
    s->error = code;
    return false;
}

static void prepare_point(FrictionThermal *t,
                          const FrictionIdentificationState *s,
                          const FrictionHeatInput *h) {
    unsigned i = 0;
    while (i < FT_POINTS && !((t->requested & ~t->finished) & (1u << i)))
        ++i;
    t->index = i;
    t->reheats = t->budget_us = t->measured_us = 0;
    t->window_us = t->total_us = 0;
    t->window_c_us = t->total_c_us = 0;
    t->heater = (FrictionHeater){.vector_limit = fminf(h->rated, h->imax), .filtered = h->motor_c};
    t->phase = FT_CHECK;
    t->previous_us = s->previous_us;
}

void friction_thermal_begin(FrictionThermal *t,
                            unsigned mask,
                            const FrictionTable *saved,
                            FrictionIdentificationState *s,
                            const FrictionHeatInput *h) {
    memset(t, 0, sizeof(*t));
    t->requested = mask;
    if (!s->active)
        return;
    if (!mask) {
        if (saved->mask)
            failed(t, s, CAL_REASON_FRICTION_THERMAL_CONFIG);
        return;
    }
    if (!h->temperatures_valid || !isfinite(h->motor_c) || !isfinite(h->board_c) ||
        !isfinite(h->trip_motor_c) || !isfinite(h->trip_board_c) ||
        h->board_c >= h->trip_board_c - 1 || h->motor_c >= h->trip_motor_c - 3) {
        failed(t, s, CAL_REASON_FRICTION_HEAT);
        return;
    }
    if ((mask & ~FT_ALL) || s->sample_count != FRICTION_VELOCITY_SAMPLES) {
        failed(t, s, CAL_REASON_FRICTION_THERMAL_CONFIG);
        return;
    }
    if (!isfinite(h->resistance) || h->resistance <= .01f || !isfinite(h->imax) ||
        !isfinite(h->rated) || h->imax <= 0 || h->rated <= 0 || !isfinite(h->velocity_limit) ||
        h->velocity_limit < 5 || !isfinite(h->heat_limit) || h->heat_limit < 0 ||
        !isfinite(h->heat_rate) || (h->heat_rate && (h->heat_rate < .04f || h->heat_rate > .45f))) {
        failed(t, s, CAL_REASON_FRICTION_THERMAL_CONFIG);
        return;
    }
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        if ((mask & (1u << i)) && friction_target(i) + 1 >= h->trip_motor_c - 3) {
            failed(t, s, CAL_REASON_FRICTION_HEAT);
            return;
        }
    }
    t->candidate = *saved;
    prepare_point(t, s, h);
    if (h->motor_c > friction_target(t->index) + FRICTION_BAND_C)
        failed(t, s, CAL_REASON_FRICTION_HOT);
}

static void
resume(FrictionThermal *t, FrictionIdentificationState *s, const FrictionIdentificationInput *in) {
    if (s->phase == FRICTION_RAMP) {
        s->transient[s->trial] = (FrictionTransient){0};
        s->phase = FRICTION_REST;
    }
    s->started_us = in->now_us - t->measured_us;
    s->phase_started_us = s->previous_us = s->velocity_window_us = in->now_us;
    s->previous_sample_us = in->position_sample_us;
    s->previous_rad = s->rest_rad = s->velocity_window_rad = in->position_rad;
    s->feedback_velocity_rad_s = s->mean_velocity_rad_s = s->filtered_velocity_rad_s =
        in->velocity_rad_s;
    s->trajectory = (SCurve){0};
    s->sampling = s->velocity_window_ready = s->have_sequence = false;
    s->count = s->stable_us = s->moving_us = s->overcurrent_us = 0;
    s->reference_rad_s = s->integral_a = s->effort_a = 0;
    s->controller_scale = 1;
    t->heater.overcurrent_us = 0;
    t->window_us = 0;
    t->window_c_us = 0;
    t->phase = FT_MEASURE;
}

static bool record_point(FrictionThermal *t, FrictionIdentificationState *s) {
    const unsigned i = t->index;
    const FrictionIdentificationResult *fit = &s->result;
    if (!t->total_us)
        return false;
    float p[FT_FIELDS] = {(float)(t->total_c_us / t->total_us),
                          fit->coulomb_a,
                          fit->viscous_a_s,
                          fit->static_positive_a,
                          fit->static_negative_a,
                          fit->stribeck_rad_s,
                          fit->sigma0_a_rad,
                          fit->sigma1_a_s_rad};
    if (!friction_point_valid(p, i))
        return false;
    memcpy(t->candidate.point[i], p, sizeof(p));
    t->candidate.mask |= 1u << i;
    t->reports[i].fit = *fit;
    memcpy(t->reports[i].velocity, s->velocity, sizeof(s->velocity));
    memcpy(t->reports[i].current, s->current, sizeof(s->current));
    t->finished |= 1u << i;
    return true;
}

static bool measure(FrictionThermal *t,
                    const FrictionIdentificationConfig *cfg,
                    FrictionIdentificationState *s,
                    const FrictionIdentificationInput *in,
                    const FrictionHeatInput *h,
                    uint32_t us) {
    const float delta = h->motor_c - friction_target(t->index);
    const bool collecting = s->phase < FRICTION_STOP;
    if (collecting && delta < -FRICTION_BAND_C) {
        if (++t->reheats > 8)
            return failed(t, s, CAL_REASON_FRICTION_TIMEOUT);
        friction_heat_stop(t);
        t->phase = FT_INTERRUPT;
        t->heater.reference = s->reference_rad_s;
        t->heater.velocity_integral = t->heater.iq = s->effort_a;
        t->heater.vector_limit = in->limit_a;
        return false;
    }
    t->measured_us += us;
    const unsigned before = s->plateau;
    const bool complete = friction_identification_step(cfg, s, in);
    if (!complete && !s->active)
        return failed(t, s, s->error);
    if (s->sampling || before != s->plateau) {
        t->window_c_us += (double)h->motor_c * us;
        t->window_us += us;
    }
    if (before != s->plateau) {
        t->total_c_us += t->window_c_us;
        t->total_us += t->window_us;
    }
    if (!s->sampling) {
        t->window_c_us = 0;
        t->window_us = 0;
    }
    if (!complete)
        return false;
    if (!record_point(t, s))
        return failed(t, s, CAL_REASON_FRICTION_LUGRE);
    if (t->finished != t->requested) {
        if (!friction_identification_begin(cfg, s, in))
            return failed(t, s, s->error);
        prepare_point(t, s, h);
    } else {
        s->completed = false;
        s->active = true;
        t->heater.stage_us = 0;
        t->phase = FT_RELEASE;
    }
    return false;
}

bool friction_thermal_step(FrictionThermal *t,
                           const FrictionIdentificationConfig *cfg,
                           FrictionIdentificationState *s,
                           const FrictionIdentificationInput *in,
                           const FrictionHeatInput *h) {
    if (!s->active || t->phase == FT_IDLE)
        return false;
    const uint32_t us = in->now_us - t->previous_us;
    t->previous_us = in->now_us;
    FrictionHeater *w = &t->heater;
    const float target = friction_target(t->index);
    if (!h->temperatures_valid || !isfinite(h->motor_c) || !isfinite(h->board_c) ||
        !isfinite(h->trip_motor_c) || !isfinite(h->trip_board_c) ||
        h->board_c >= h->trip_board_c - 1 || h->motor_c >= h->trip_motor_c - 3 ||
        ((t->phase == FT_WARM || t->phase == FT_REHEAT) && h->motor_c >= target + FRICTION_OVER_C))
        return failed(t, s, CAL_REASON_FRICTION_HEAT);
    if (h->motor_c > target + FRICTION_BAND_C)
        return failed(t, s, CAL_REASON_FRICTION_HOT);
    if (!in->valid || !isfinite(in->velocity_rad_s) || !isfinite(in->position_rad) ||
        !isfinite(in->id_a) || !isfinite(in->iq_a) || !isfinite(h->modulation) ||
        in->now_us - in->position_sample_us > FRICTION_FEEDBACK_US)
        return failed(t, s, CAL_REASON_FRICTION_FEEDBACK);
    if (us > FRICTION_STEP_US)
        return failed(t,
                      s,
                      (t->phase == FT_WARM || t->phase == FT_REHEAT) ? CAL_REASON_FRICTION_HEAT
                                                                     : CAL_REASON_FRICTION_TIMEOUT);
    if (t->phase == FT_RELEASE) {
        w->stage_us += us;
        if (w->stage_us > FRICTION_RELEASE_US)
            return failed(t, s, CAL_REASON_FRICTION_TIMEOUT);
        if (h->gate)
            return false;
        s->active = false;
        s->completed = true;
        return true;
    }
    if (!h->gate && t->phase != FT_CHECK)
        return failed(t, s, CAL_REASON_FRICTION_FEEDBACK);
    const float norm = hypotf(in->id_a, in->iq_a);
    const float soft_limit = w->vector_limit * 1.15f + fminf(0.35f, 0.35f * w->vector_limit);
    const float hard_limit = w->vector_limit * 1.5f + fminf(1.0f, w->vector_limit);
    if (norm > hard_limit ||
        fabsf(in->velocity_rad_s) >
            cfg->velocity_rad_s * FRICTION_VELOCITY_FACTOR + FRICTION_VELOCITY_MARGIN)
        return failed(t, s, CAL_REASON_FRICTION_LIMIT);
    if (norm > soft_limit) {
        w->overcurrent_us += us;
        if (w->overcurrent_us >= 5000u)
            return failed(t, s, CAL_REASON_FRICTION_LIMIT);
    } else {
        w->overcurrent_us = 0u;
    }
    if (!us)
        return false;
    w->filter_us += us;
    if (w->filter_us >= 100000u) {
        const float dt = w->filter_us * 1e-6f;
        const float slope = (h->motor_c - w->filtered) / (2 + dt);
        w->filtered += dt * slope;
        w->rate += dt / (3 + dt) * (slope - w->rate);
        w->filter_us = 0;
    }
    const bool still = h->gate && !w->id && !w->iq && fabsf(in->velocity_rad_s) <= .018f &&
                       norm <= fmaxf(.1f, .15f * in->limit_a);
    if (t->phase == FT_CHECK) {
        w->stage_us += us;
        if (w->stage_us > FRICTION_IDLE_US)
            return failed(t, s, CAL_REASON_FRICTION_TIMEOUT);
        w->stable_us = still ? w->stable_us + us : 0;
        if (w->stable_us >= 200000u) {
            if (h->motor_c < target - FRICTION_BAND_C)
                friction_heat_start(t, h, false);
            else
                resume(t, s, in);
        }
        return false;
    }
    if (t->phase == FT_MEASURE)
        return measure(t, cfg, s, in, h, us);
    const bool stopping = t->phase == FT_STOP || t->phase == FT_INTERRUPT;
    if (!stopping) {
        t->budget_us += us;
        if (t->budget_us > FRICTION_HEAT_US)
            return failed(t, s, CAL_REASON_FRICTION_HEAT);
    }
    uint8_t error = friction_heat_run(t, in, h, us);
    if (error)
        return failed(t, s, error);
    if (stopping) {
        w->stable_us = still ? w->stable_us + us : 0;
        if (w->stable_us >= 1500000u) {
            if (t->phase == FT_INTERRUPT)
                friction_heat_start(t, h, true);
            else
                resume(t, s, in);
        }
    }
    return false;
}

uint32_t friction_thermal_progress(const FrictionThermal *t, const FrictionIdentificationState *s) {
    const uint32_t raw = friction_identification_progress(s);
    if (!t->requested || !s->active)
        return raw;
    const unsigned stage = t->phase == FT_CHECK    ? 96
                           : t->phase == FT_WARM   ? (t->heater.soaking ? 98 : 97)
                           : t->phase == FT_REHEAT ? 99
                           : t->phase == FT_INTERRUPT || t->phase == FT_STOP ? 100
                           : t->phase == FT_RELEASE                          ? 101
                                                                             : (raw >> 16) & 255u;
    const unsigned local = t->phase == FT_RELEASE ? 999 : raw & 65535u;
    const unsigned fraction =
        t->requested == FT_ALL ? (1000 * t->index + local) / FT_POINTS : local;
    return (stage << 16) | fraction;
}
