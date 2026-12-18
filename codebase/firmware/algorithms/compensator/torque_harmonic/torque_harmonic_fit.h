#ifndef ABD_TORQUE_HARMONIC_FIT_H
#define ABD_TORQUE_HARMONIC_FIT_H
#include "torque_harmonic.h"

#define TORQUE_FIT_DIM (TORQUE_HARMONIC_TERMS + 2u)
typedef struct {
    /* Upper triangle of the Gram matrix, including DC and measured torque. */
    double gram[TORQUE_FIT_DIM][TORQUE_FIT_DIM];
} TorqueHarmonicFit;

void torque_harmonic_observe(TorqueHarmonicFit *fit, unsigned n, float motor_phase,
                             float output_phase, float torque);
bool torque_harmonic_eliminate(TorqueHarmonicFit *fit, unsigned k, unsigned n);
bool torque_harmonic_solve(TorqueHarmonicFit *fit, unsigned n, double *mean, double *variance);
#endif
