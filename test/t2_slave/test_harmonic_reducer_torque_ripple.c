#include "fault_bits.h"
#include "harmonic_reducer_torque_ripple_identification.h"
#include <assert.h>
#include <math.h>

static const double tau = 6.283185307179586;

static HarmonicReducerTorqueHarmonicConfig identify(bool output, bool stuck) {
    const HarmonicReducerTorqueRippleIdentificationConfig cfg = {.ratio = 51,
                                                                 .current_a = 2,
                                                                 .velocity_rad_s = .29f,
                                                                 .acceleration_rad_s2 = .2f,
                                                                 .velocity_kp = 1,
                                                                 .velocity_ki = 1,
                                                                 .residual_nm = .05f,
                                                                 .settle_us = 200000,
                                                                 .timeout_us = 90000000};
    HarmonicReducerTorqueRippleIdentificationState s;
    HarmonicReducerTorqueRippleIdentificationInput in = {
        .valid = true, .minimum_nm = -2, .maximum_nm = 2, .output_valid = output};
    assert(harmonic_reducer_torque_ripple_identification_begin(&cfg, &s, &in));
    for (unsigned k = 0; s.active && k < 90000; ++k) {
        in.now_us += 1000;
        ++in.sequence;
        in.velocity_rad_s = s.reference_rad_s;
        in.position_rad += in.velocity_rad_s * .001;
        in.phase_rad = (float)remainder(51 * in.position_rad + .3, tau);
        in.output_phase_rad = stuck ? .5f : (float)remainder(in.position_rad - .7, tau);
        const double m = in.phase_rad, o = in.output_phase_rad;
        in.raw_nm =
            (float)((s.stage < 2 ? .71 : -.31) + .02 * cos(m) - .11 * sin(2 * m) +
                    .013 * sin(4 * m) + .009 * cos(8 * m) + .027 * cos(20 * m) -
                    .015 * sin(20 * m) + (output ? .04 * cos(2 * o) + .02 * sin(2 * o) : 0));
        harmonic_reducer_torque_ripple_identification_step(&cfg, &s, &in);
    }
    if (stuck) {
        assert(!s.completed && s.error == CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_COVERAGE &&
               s.effort_nm == 0);
        return s.result;
    }
    assert(s.completed && !s.error && s.effort_nm == 0);
    assert(fabs(s.zero_nm - .2) < .00001 && s.residual_nm < .00001);
    const double c[] = {.02, 0, 0, .009, .027, output ? .04 : 0};
    const double b[] = {0, -.11, .013, 0, -.015, output ? .02 : 0};
    for (unsigned i = 0; i < HARMONIC_REDUCER_TORQUE_HARMONIC_ORDERS; ++i) {
        assert(fabs(s.result.cosine_nm[i] - c[i]) < .00001);
        assert(fabs(s.result.sine_nm[i] - b[i]) < .00001);
    }
    return s.result;
}

int main(void) {
    (void)identify(false, false);
    (void)identify(true, true);
    HarmonicReducerTorqueHarmonicConfig h = identify(true, false);
    float correction = 1;
    assert(harmonic_reducer_torque_harmonic_correction(&h, 0, 0, 0, 0, .001f, &correction) &&
           correction == 0);
    h.gain = 1;
    assert(harmonic_reducer_torque_harmonic_validate(&h));
    assert(harmonic_reducer_torque_harmonic_correction(&h, 0, 0, 0, 0, .001f, &correction));
    assert(fabs(correction - .096) < .00001);
    assert(harmonic_reducer_torque_harmonic_correction(&h, 0, 0, tau / 4, 0, .001f, &correction));
    assert(fabs(correction - .016) < .00001);
    assert(harmonic_reducer_torque_harmonic_correction(&h, 0, 0, NAN, NAN, .001f, &correction));
    assert(fabs(correction - .056) < .00001);
    assert(harmonic_reducer_torque_harmonic_correction(&h, 0, 160, 0, 3, .001f, &correction));
    assert(fabs(correction - .069) < .00001);
    h.limit_nm = .003f;
    h.gain = 2;
    for (unsigned i = 0; i < 999; ++i) {
        assert(harmonic_reducer_torque_harmonic_correction(
            &h, i * .01f, 3, i * .04f, .1f, .001f, &correction));
        assert(fabsf(correction) <= h.limit_nm);
    }
    h.sine_nm[HARMONIC_REDUCER_TORQUE_OUTPUT_SECOND] = NAN;
    assert(!harmonic_reducer_torque_harmonic_validate(&h));
    return 0;
}
