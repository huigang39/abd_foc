#include "torque_filter.h"
#include <math.h>
#include <string.h>

bool torque_filter_validate(const TorqueFilterConfig *config) {
    if (!config || !isfinite(config->cutoff_hz) || config->cutoff_hz < 0)
        return false;
    for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
        if (!isfinite(config->motor_orders[i]) || config->motor_orders[i] < 0 ||
            (config->motor_orders[i] > 0 &&
             (!isfinite(config->tracking_q) || config->tracking_q < 0.1f)))
            return false;
    return true;
}

void torque_filter_reset(TorqueFilterState *state) {
    memset(state, 0, sizeof *state);
}
