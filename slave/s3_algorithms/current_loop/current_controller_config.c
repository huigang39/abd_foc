#include "current_controller.h"
#include <math.h>
#include <string.h>

void current_controller_reset(CurrentControllerState *state) {
    if (state != NULL)
        *state = (CurrentControllerState){0};
}

bool current_controller_validate(const CurrentControllerConfig *controller_config) {
    return controller_config && positive_f32(controller_config->kp_d) &&
           positive_f32(controller_config->kp_q) && positive_f32(controller_config->ki) &&
           positive_f32(controller_config->current_limit_a) &&
           isfinite(controller_config->angle_delay_cycles) &&
           controller_config->angle_delay_cycles >= 0.0f &&
           isfinite(controller_config->deadtime_compensation) &&
           controller_config->deadtime_compensation >= 0.0f &&
           controller_config->deadtime_compensation <= 2.0f &&
           (!controller_config->feedforward || (positive_f32(controller_config->resistance_ohm) &&
                                                positive_f32(controller_config->inductance_d_h) &&
                                                positive_f32(controller_config->inductance_q_h) &&
                                                positive_f32(controller_config->flux_wb)));
}
