#ifndef HARMONIC_REDUCER_TORQUE_HARMONIC_FIT_H
#define HARMONIC_REDUCER_TORQUE_HARMONIC_FIT_H
#include "harmonic_reducer_torque_harmonic.h"

#define HARMONIC_REDUCER_TORQUE_FIT_DIM (HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS + 2u)

typedef struct {
    double gram[HARMONIC_REDUCER_TORQUE_FIT_DIM][HARMONIC_REDUCER_TORQUE_FIT_DIM];
} HarmonicReducerTorqueHarmonicFit;

void harmonic_reducer_torque_harmonic_observe(HarmonicReducerTorqueHarmonicFit *fit,
                                              unsigned n,
                                              float motor_phase,
                                              float output_phase,
                                              float torque);
bool harmonic_reducer_torque_harmonic_eliminate(HarmonicReducerTorqueHarmonicFit *fit,
                                                unsigned k,
                                                unsigned n);
bool harmonic_reducer_torque_harmonic_solve(HarmonicReducerTorqueHarmonicFit *fit,
                                            unsigned n,
                                            double *mean,
                                            double *variance);
#endif
