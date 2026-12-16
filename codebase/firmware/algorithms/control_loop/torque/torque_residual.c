#include "torque_residual.h"
#include <math.h>

bool torque_residual_validate(const TorqueResidualConfig *c, float step_rad, float gap_nm,
                              float sensor_gain) {
    /* Keep older raw-domain calibrations readable. With attenuation a valid
     * output-domain fit may be larger than half the gap in storage units. */
    const float scale = fabsf(sensor_gain);
    const float raw_limit = .5f * gap_nm / (scale > 0 && scale < 1 ? scale : 1);
    return c->mode <= RESIDUAL_MAXWELL && (c->mode == RESIDUAL_OFF || step_rad > 0) &&
           isfinite(c->model.positive_raw_nm) &&
           fabsf(c->model.positive_raw_nm) <= fminf(raw_limit, 1e6f) &&
           c->model.stiffness_raw_nm_rad >= 0 && c->model.stiffness_raw_nm_rad <= 1e6f &&
           c->stiffness_nm_rad >= 0 && c->stiffness_nm_rad <= 1e6f &&
           c->noise_nm >= 0 && c->noise_nm <= .1f;
}

static float wrapped_delta(float angle, float ref) {
    const float tau = 6.28318530717958647692f;
    const float d = angle - ref;
    return fabsf(d) > .5f * tau ? remainderf(d, tau) : d;
}

static float clamp_fraction(float x) {
    return fmaxf(-1, fminf(1, x));
}

float torque_residual_report(const TorqueResidualConfig *c, TorqueResidualState *s,
                             float step_rad, float gain, float angle_rad, float measured_nm) {
    const float positive_nm = c->model.positive_raw_nm * gain;
    if (!(step_rad > 0) || !isfinite(angle_rad) || !isfinite(positive_nm) || positive_nm == 0) {
        *s = (TorqueResidualState){0};
        return measured_nm;
    }
    const float stiffness = c->stiffness_nm_rad > 0 ? c->stiffness_nm_rad :
                            c->model.stiffness_raw_nm_rad * fabsf(gain);
    /* Track both estimates even in bypass, so changing the reporting mode
     * at rest does not erase the last known approach. No torque is learned. */
    if (!s->tracking) {
        s->tracking = true;
        s->angle_rad = s->direction_rad = angle_rad;
        /* After power-up or an encoder gap the initial spring deflection
         * is unknown. Propagate both extremes until they agree. */
        s->lower = s->direction ? (float)s->direction : -1;
        s->upper = s->direction ? (float)s->direction : 1;
    }
    const float travel = wrapped_delta(angle_rad, s->direction_rad);
    if (fabsf(travel) >= 8 * step_rad) {
        s->direction = travel > 0 ? 1 : -1;
        s->direction_rad = angle_rad;
    } else if (s->direction * travel > 0) {
        s->direction_rad = angle_rad;
    }
    const float delta = wrapped_delta(angle_rad, s->angle_rad);
    if (fabsf(delta) >= 2 * step_rad) {
        s->angle_rad = angle_rad;
        const float change = delta * stiffness / fabsf(positive_nm);
        s->lower = clamp_fraction(s->lower + change);
        s->upper = clamp_fraction(s->upper + change);
    }
    s->active_mode = RESIDUAL_OFF;
    s->applied_nm = 0;
    if (c->mode == RESIDUAL_OFF) return measured_nm;
    if (c->mode == RESIDUAL_MAXWELL && stiffness > 0) {
        if (s->lower != s->upper) return measured_nm;
        s->active_mode = RESIDUAL_MAXWELL;
        s->applied_nm = positive_nm * s->lower;
    } else {
        if (!s->direction) return measured_nm;
        s->active_mode = RESIDUAL_MEMORY;
        s->applied_nm = positive_nm * s->direction;
    }
    const float output = measured_nm - s->applied_nm;
    /* Optional display noise gate. Restore the full scale above 2x noise. */
    if (c->noise_nm > 0 && fabsf(output) < 2 * c->noise_nm) {
        const float t = fmaxf(0, fabsf(output) / c->noise_nm - 1);
        return output * t * t * (3 - 2 * t);
    }
    return output;
}
