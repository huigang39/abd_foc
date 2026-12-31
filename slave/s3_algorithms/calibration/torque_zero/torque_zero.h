#ifndef TORQUE_ZERO_H
#define TORQUE_ZERO_H

#include <stdbool.h>
#include <stdint.h>
#include "s_curve.h"

typedef struct {
    uint32_t samples, timeout_us, settle_us, sample_us;
    uint32_t pairs, warmup_cycles;
    float max_velocity_rad_s, max_std_nm, max_drift_nm;
    float travel_rad, velocity_rad_s, acceleration_rad_s2, current_a;
    float position_tolerance_rad, sample_current_a, velocity_kp, velocity_ki;
    float pair_gap_nm, repeat_nm, direction_repeat_nm;
    float output_step_rad;
} TorqueZeroConfig;

typedef struct {
    float positive_nm, stiffness_nm_rad;
} TorqueResidualModel;

typedef struct {
    double start_rad;
    float first_rad, last_rad, first_nm, last_nm;
    float mean_x, mean_y, xx, xy, yy;
    uint32_t sequence, count;
    bool finished;
} TorqueReversalFit;

typedef enum {
    TORQUE_ZERO_IDLE,
    TORQUE_ZERO_WARMUP,
    TORQUE_ZERO_PREPARE,
    TORQUE_ZERO_APPROACH,
    TORQUE_ZERO_SETTLE,
    TORQUE_ZERO_SAMPLE,
    TORQUE_ZERO_COMPLETE
} TorqueZeroStage;

typedef struct {
    uint32_t count, started_us, previous_us, settled_us, sample_started_us;
    uint32_t previous_sequence, last_sample_us, pair, direction, warmup_leg;
    double mean, square, time_mean, time_square, time_torque, result_sum;
    double origin, approach_extreme, sample_position, planned_rad;
    SCurve trajectory;
    bool planned;
    float velocity, integral, effort, current_square_a2;
    float sensor_gain;
    float means[2], direction_min[2], direction_max[2], result_min, result_max;
    float pair_means[8][2];
    TorqueReversalFit reversal;
    float slopes[2], pair_slopes[8][2];
    float recoil_rad[2], pair_recoil_rad[8][2];
    TorqueResidualModel model;
    TorqueZeroStage stage;
    uint8_t error;
    bool active, failed, completed, have_sequence, driving, repeat_pending;
} TorqueZeroState;

typedef struct {
    uint32_t now_us, sequence;
    double position_rad;
    float velocity_rad_s, id_a, iq_a, minimum_effort, maximum_effort;
    float measured_nm, sensor_gain;
    bool valid, stationary, pwm_enabled;
} TorqueZeroInput;

typedef struct {
    float motor_velocity_rad_s, output_velocity_rad_s;
} TorqueZeroMotion;

bool torque_zero_validate(const TorqueZeroConfig *config);
bool torque_zero_stationary(const TorqueZeroConfig *config,
                            TorqueZeroMotion *state,
                            float motor_velocity_rad_s,
                            float output_velocity_rad_s,
                            bool motor_valid,
                            bool output_valid,
                            float dt_s);
bool torque_zero_begin(const TorqueZeroConfig *config,
                       TorqueZeroState *state,
                       const TorqueZeroInput *input);
void torque_zero_cancel(TorqueZeroState *state);

bool torque_zero_step(const TorqueZeroConfig *config,
                      TorqueZeroState *state,
                      const TorqueZeroInput *input,
                      float *zero_nm);
uint32_t torque_zero_progress(const TorqueZeroConfig *config, const TorqueZeroState *state);

#endif
