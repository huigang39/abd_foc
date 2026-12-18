#ifndef ABD_ALGORITHMS_CALIBRATION_CALIBRATION_H
#define ABD_ALGORITHMS_CALIBRATION_CALIBRATION_H

#include <stdbool.h>
#include <stdint.h>

/* Smooth velocity or current in normalized time with zero first and
 * second derivatives at both ends. */
static inline float calibration_blend(float u) {
    if (u <= 0) return 0;
    if (u >= 1) return 1;
    return u * u * u * (10 + u * (6 * u - 15));
}

struct DriveState;
struct DriveOutput;

typedef struct {
    float start_s, ramp_s, sweep_s, hold_s;
    float repeat_tolerance_rad, reverse_tolerance_rad;
    float output_min_ratio, output_max_ratio, coherence_min;
} CalibrationConfig;

typedef struct {
    float electrical_offset_rad, encoder_direction, output_encoder_direction;
    uint32_t faults, policy_faults;
    bool aligned, output_direction_ready, staged, committed;
} CalibrationAlignmentBackup;

bool calibration_validate(const CalibrationConfig *config);
bool calibration_set_alignment(struct DriveState *state,
                               float electrical_offset_rad,
                               int direction);
bool calibration_restore_alignment(struct DriveState *state,
                                   float offset,
                                   float motor_direction,
                                   float output_direction,
                                   float output_ready);
float calibration_encoder_angle(const struct DriveState *state);
float calibration_telemetry_angle(const struct DriveState *state);
void calibration_stage_alignment(struct DriveState *state);
void calibration_commit_alignment(struct DriveState *state);
void calibration_settle_alignment(struct DriveState *state);
uint32_t calibration_progress(const struct DriveState *state, const struct DriveOutput *output);
void calibration_step(struct DriveState *state, uint32_t elapsed_us);
void torque_ripple_calibration_step(struct DriveState *state, uint32_t elapsed_us);
void friction_calibration_step(struct DriveState *state, uint32_t elapsed_us);
void encoder_nonlinearity_step(struct DriveState *state, uint32_t elapsed_us);

#endif
