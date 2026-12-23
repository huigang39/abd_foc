#include "velocity_observer.h"
#include <assert.h>
#include <math.h>

static VelocityObserverOutput advance(VelocityObserverState *state,
                                      uint32_t *stamp,
                                      float *angle,
                                      uint32_t step_us,
                                      uint32_t age_us) {
    *stamp += step_us;
    *angle = remainderf(*angle + 17.28f * step_us * 1e-6f, 6.283185307f);
    return velocity_observer_sample(state, *angle, *stamp, *stamp + age_us, true);
}

int main(void) {
    VelocityObserverConfig config = {
        .bandwidth_hz = 159.0f,
        .max_sample_age_s = 0.0005f,
        .max_sample_interval_s = 0.001f,
        .direction = 1,
        .resolution_rad = 4.79369e-5f,
    };
    VelocityObserverState state;
    assert(velocity_observer_init(&state, &config));
    uint32_t stamp = UINT32_MAX - 50100u;
    float angle = 2.93f;
    VelocityObserverOutput out;
    for (unsigned i = 0; i < 200; i++)
        out = advance(&state, &stamp, &angle, 250, 100);
    assert(out.valid && fabsf(out.velocity_rad_s - 17.28f) < 0.01f);
    out = advance(&state, &stamp, &angle, 550, 50);
    assert(out.valid && fabsf(out.velocity_rad_s - 17.28f) < 0.01f);
    assert(!advance(&state, &stamp, &angle, 250, 501).valid);
    assert(!advance(&state, &stamp, &angle, 250, 50).valid);
    assert(advance(&state, &stamp, &angle, 250, 50).valid);
    assert(!advance(&state, &stamp, &angle, 1001, 50).valid);
    assert(!velocity_observer_sample(&state, angle, stamp, stamp - 1, true).valid);
    return 0;
}
