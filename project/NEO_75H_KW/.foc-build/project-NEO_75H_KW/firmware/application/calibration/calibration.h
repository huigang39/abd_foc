#ifndef CALIBRATION_H
#define CALIBRATION_H
#include <stdbool.h>

typedef struct {
    float start_s, ramp_s, sweep_s, hold_s;
    float travel_min_rad, travel_max_rad, repeat_tolerance_rad, reverse_tolerance_rad;
    float output_min_ratio, output_max_ratio, coherence_min;
} CalibrationConfig;
bool calibration_validate(const CalibrationConfig *config);
#endif
