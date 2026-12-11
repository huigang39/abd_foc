#ifndef ABD_ALGORITHMS_CURRENT_LOOP_FEEDBACK_CURRENT_FEEDBACK_H
#define ABD_ALGORITHMS_CURRENT_LOOP_FEEDBACK_CURRENT_FEEDBACK_H

#include <stdbool.h>
#include <stdint.h>

enum {
    CURRENT_ANGLE_FEEDBACK_SAMPLES = 8
};

typedef struct {
    float angle_rad, speed_rad_s;
    uint32_t sample_us;
    bool ready;
    float angle_deltas[CURRENT_ANGLE_FEEDBACK_SAMPLES];
    uint32_t interval_started_us[CURRENT_ANGLE_FEEDBACK_SAMPLES];
    unsigned history_index, history_count;
} CurrentAngleFeedback;

typedef enum {
    ANGLE_FORCED = 0,
    ANGLE_ENCODER = 1
} AngleSource;

float current_feedback_electrical_angle(float motor_angle_rad,
                                        float direction,
                                        float pole_pairs,
                                        float electrical_offset_rad);
bool current_feedback_predict(CurrentAngleFeedback *state,
                              float angle_rad,
                              uint32_t sample_us,
                              uint32_t now_us,
                              float *predicted_angle_rad);

#endif
