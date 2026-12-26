#include "current_feedback.h"
#include "actuator.h"
#include "angle_math.h"
#include <math.h>

FAST_FUNC float current_feedback_electrical_angle(float motor_angle_rad,
                                                  float direction,
                                                  float pole_pairs,
                                                  float electrical_offset_rad) {
    return actuator_electrical_angle(motor_angle_rad, direction, pole_pairs, electrical_offset_rad);
}

FAST_FUNC bool current_feedback_predict(CurrentAngleFeedback *state,
                                        float angle_rad,
                                        uint32_t sample_us,
                                        uint32_t now_us,
                                        float *predicted_angle_rad) {
    if (!state || !predicted_angle_rad || !isfinite(angle_rad) ||
        (uint32_t)(now_us - sample_us) >= UINT32_C(0x80000000))
        return false;
    if (!state->ready) {
        *state =
            (CurrentAngleFeedback){.angle_rad = angle_rad, .sample_us = sample_us, .ready = true};
    } else if (sample_us != state->sample_us) {
        const uint32_t elapsed_us = sample_us - state->sample_us;
        if (elapsed_us >= UINT32_C(0x80000000)) {
            *state = (CurrentAngleFeedback){0};
            return false;
        }
        state->angle_deltas[state->history_index] = angle_wrap_signed(angle_rad - state->angle_rad);
        state->interval_started_us[state->history_index] = state->sample_us;
        state->history_index = (state->history_index + 1u) % CURRENT_ANGLE_FEEDBACK_SAMPLES;
        if (state->history_count < CURRENT_ANGLE_FEEDBACK_SAMPLES)
            ++state->history_count;
        const unsigned first =
            state->history_count == CURRENT_ANGLE_FEEDBACK_SAMPLES ? state->history_index : 0;
        const uint32_t duration_us = sample_us - state->interval_started_us[first];
        if (!duration_us || duration_us >= UINT32_C(0x80000000)) {
            *state = (CurrentAngleFeedback){0};
            return false;
        }
        float distance_rad = 0;
        for (unsigned i = 0; i < state->history_count; ++i)
            distance_rad += state->angle_deltas[i];
        state->velocity_rad_s = distance_rad * (1e6f / (float)duration_us);
        state->angle_rad = angle_rad;
        state->sample_us = sample_us;
    }
    *predicted_angle_rad =
        state->angle_rad + state->velocity_rad_s * ((float)(now_us - sample_us) * 1e-6f);
    return isfinite(state->velocity_rad_s) && isfinite(*predicted_angle_rad);
}
