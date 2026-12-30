#include "harmonic_reducer_torque_harmonic_fit.h"

void harmonic_reducer_torque_harmonic_observe(HarmonicReducerTorqueHarmonicFit *fit,
                                              unsigned n,
                                              float motor_phase,
                                              float output_phase,
                                              float torque) {
    float x[HARMONIC_REDUCER_TORQUE_FIT_DIM] = {1};
    harmonic_reducer_torque_harmonic_basis(motor_phase, output_phase, x + 1);
    x[n] = torque;
    for (unsigned i = 0; i <= n; ++i)
        for (unsigned j = i; j <= n; ++j)
            fit->gram[i][j] += (double)x[i] * x[j];
}

bool harmonic_reducer_torque_harmonic_eliminate(HarmonicReducerTorqueHarmonicFit *fit,
                                                unsigned k,
                                                unsigned n) {
    double (*a)[HARMONIC_REDUCER_TORQUE_FIT_DIM] = fit->gram;
    if (!isfinite(a[k][k]) || a[k][k] <= a[0][0] * 1e-6)
        return false;
    for (unsigned i = k + 1; i <= n; ++i) {
        const double factor = a[k][i] / a[k][k];
        for (unsigned j = i; j <= n; ++j)
            a[i][j] -= factor * a[k][j];
    }
    return true;
}

bool harmonic_reducer_torque_harmonic_solve(HarmonicReducerTorqueHarmonicFit *fit,
                                            unsigned n,
                                            double *mean,
                                            double *variance) {
    double (*a)[HARMONIC_REDUCER_TORQUE_FIT_DIM] = fit->gram;
    for (unsigned i = n; i-- > 0;) {
        for (unsigned j = i + 1; j < n; ++j)
            a[i][n] -= a[i][j] * a[j][n];
        a[i][n] /= a[i][i];
        if (!isfinite(a[i][n]))
            return false;
        mean[i] += .5 * a[i][n];
    }
    if (!isfinite(a[n][n]))
        return false;
    *variance += .5 * fmax(0, a[n][n]) / a[0][0];
    return true;
}
