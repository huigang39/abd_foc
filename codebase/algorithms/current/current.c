#include "current.h"
#include "angle_delay.h"
#include <math.h>
#include <stddef.h>

void current_reset(CurrentState *state) {
    if (state != NULL) *state = (CurrentState){0};
}
static bool positive(float value) { return isfinite(value) && value > 0.0f; }
bool current_validate_config(const CurrentConfig *c) {
    return c && positive(c->kp_d) && positive(c->kp_q) && positive(c->ki) && positive(c->current_limit_a) &&
        isfinite(c->angle_delay_cycles) && c->angle_delay_cycles >= 0.0f &&
        (!c->feedforward || (positive(c->resistance_ohm) && positive(c->inductance_d_h) &&
         positive(c->inductance_q_h) && positive(c->flux_wb)));
}
bool current_step(const CurrentConfig *c, CurrentState *s,
    const float phase[3], float angle, float rd, float rq,
    float limit, float dt, CurrentOutput *out) {
    if (out == NULL) return false;
    *out = (CurrentOutput){0};
    if (!current_validate_config(c) || s == NULL || phase == NULL || !isfinite(angle) ||
        !isfinite(rd) || !isfinite(rq) || !isfinite(dt) || dt <= 0.0f ||
        !isfinite(limit) || limit <= 0.0f) {
        current_reset(s); return false;
    }
    for (unsigned i = 0; i < 3; ++i) if (!isfinite(phase[i])) { current_reset(s); return false; }
    const float magnitude = hypotf(rd, rq);
    if (!isfinite(magnitude)) { current_reset(s); return false; }
    if (magnitude > c->current_limit_a) { const float scale = c->current_limit_a / magnitude; rd *= scale; rq *= scale; }
    const float alpha = (2.0f * phase[0] - phase[1] - phase[2]) / 3.0f;
    const float beta = (phase[1] - phase[2]) * 0.5773502691896258f;

    const float omega = s->have_angle ? remainderf(angle - s->previous_angle, 6.28318530717958647692f) / dt : 0.0f;
    s->previous_angle = angle; s->have_angle = true;
    const float predicted=angle_delay_predict(angle, omega, dt, c->angle_delay_cycles);
    if(!isfinite(predicted)) {current_reset(s);return false;}
    const float sn=sinf(remainderf(predicted,6.28318530717958647692f)),cs=cosf(remainderf(predicted,6.28318530717958647692f));
    const float id=cs*alpha+sn*beta,iq=-sn*alpha+cs*beta;
    const float ff_d = c->feedforward ? c->resistance_ohm * rd - omega * c->inductance_q_h * iq : 0.0f;
    const float ff_q = c->feedforward ? c->resistance_ohm * rq + omega * (c->inductance_d_h * id + c->flux_wb) : 0.0f;
    const float ed = rd - id, eq = rq - iq;
    const float pd = c->kp_d * ed, pq = c->kp_q * eq;
    if (s->have_gains) {
        s->integral_d += (s->previous_kp_d-c->kp_d)*ed;
        s->integral_q += (s->previous_kp_q-c->kp_q)*eq;
    }
    s->previous_kp_d=c->kp_d; s->previous_kp_q=c->kp_q; s->have_gains=true;
    const float candidate_d = s->integral_d + c->ki * dt * ed;
    const float candidate_q = s->integral_q + c->ki * dt * eq;
    float vd = pd + candidate_d + ff_d, vq = pq + candidate_q + ff_q;
    const float vmag = hypotf(vd, vq);
    if (!isfinite(vmag) || !isfinite(candidate_d) || !isfinite(candidate_q)) { current_reset(s); return false; }
    if (vmag > limit) { const float scale = limit / vmag; vd *= scale; vq *= scale; }

    s->integral_d = fmaxf(-limit, fminf(limit, vd - pd - ff_d));
    s->integral_q = fmaxf(-limit, fminf(limit, vq - pq - ff_q));
    out->alpha_v = cs * vd - sn * vq;
    out->beta_v = sn * vd + cs * vq;
    out->id_a = id; out->iq_a = iq;
    if (!isfinite(out->alpha_v) || !isfinite(out->beta_v)) { *out = (CurrentOutput){0}; current_reset(s); return false; }
    return true;
}
