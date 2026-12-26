#include "friction_temperature.h"
#include <math.h>
#include <stddef.h>

bool friction_point_valid(const float p[FT_FIELDS], unsigned i) {
    for (unsigned j = 0; j < FT_FIELDS; ++j)
        if (!isfinite(p[j]) || p[j] < 0)
            return false;
    const bool stribeck_ok =
        (p[FT_POSITIVE] == 0 && p[FT_NEGATIVE] == 0 && p[FT_STRIBECK] == 0) ||
        (p[FT_POSITIVE] >= p[FT_COULOMB] && p[FT_NEGATIVE] >= p[FT_COULOMB] && p[FT_STRIBECK] > 0);
    const bool dynamic_ok =
        (p[FT_SIGMA0] == 0 && p[FT_SIGMA1] == 0) ||
        (p[FT_SIGMA0] > 0 && p[FT_SIGMA0] <= 1e6f && p[FT_SIGMA1] <= .05f * p[FT_SIGMA0]);
    return i < FT_POINTS && fabsf(p[FT_MEAN_C] - friction_target(i)) <= FT_TOLERANCE_C &&
           stribeck_ok && dynamic_ok;
}

void friction_interpolate(const FrictionTable *table, float temperature_c, FrictionConfig *model) {
    if (!table->mask || !isfinite(temperature_c))
        return;
    const float *lo = NULL, *hi = NULL;
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        if (!(table->mask & (1u << i)))
            continue;
        hi = table->point[i];
        if (!lo)
            lo = hi;
        if (temperature_c <= hi[FT_MEAN_C])
            break;
        lo = hi;
    }
    if (!lo)
        return;
    const float span = hi[FT_MEAN_C] - lo[FT_MEAN_C];
    const float weight = span > 0 ? (temperature_c - lo[FT_MEAN_C]) / span : 0;
    float p[FT_FIELDS];
    for (unsigned j = 1; j < FT_FIELDS; ++j)
        p[j] = lo[j] + weight * (hi[j] - lo[j]);
    model->coulomb_a = p[FT_COULOMB];
    model->viscous_a_s = p[FT_VISCOUS];
    if (p[FT_STRIBECK] > 0 && p[FT_POSITIVE] >= p[FT_COULOMB] && p[FT_NEGATIVE] >= p[FT_COULOMB]) {
        model->static_positive_a = p[FT_POSITIVE];
        model->static_negative_a = p[FT_NEGATIVE];
        model->stribeck_rad_s = p[FT_STRIBECK];
    } else {
        model->static_positive_a = 0;
        model->static_negative_a = 0;
        model->stribeck_rad_s = 0;
    }
    if (p[FT_SIGMA0] > 0) {
        model->sigma0_a_rad = p[FT_SIGMA0];
        model->sigma1_a_s_rad = p[FT_SIGMA1];
    } else {
        model->sigma0_a_rad = 0;
        model->sigma1_a_s_rad = 0;
    }
}
