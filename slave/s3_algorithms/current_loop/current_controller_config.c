#include "current_controller.h"
#include <math.h>
#include <string.h>

void current_controller_reset(CurrentControllerState *state) {
    if (state != NULL)
        *state = (CurrentControllerState){0};
}

static bool positive(float value) {
    return isfinite(value) && value > 0.0f;
}

bool current_controller_validate(const CurrentControllerConfig *controller_config) {
    return controller_config && positive(controller_config->kp_d) &&
           positive(controller_config->kp_q) && positive(controller_config->ki) &&
           positive(controller_config->current_limit_a) &&
           isfinite(controller_config->angle_delay_cycles) &&
           controller_config->angle_delay_cycles >= 0.0f &&
           isfinite(controller_config->deadtime_compensation) &&
           controller_config->deadtime_compensation >= 0.0f &&
           controller_config->deadtime_compensation <= 2.0f &&
           (!controller_config->feedforward ||
            (positive(controller_config->resistance_ohm) &&
             positive(controller_config->inductance_d_h) &&
             positive(controller_config->inductance_q_h) && positive(controller_config->flux_wb)));
}
