#ifndef RUNTIME_DETECTION_LIMITS_H
#define RUNTIME_DETECTION_LIMITS_H

#include <stdint.h>

typedef struct DetectionLimits {
    uint32_t phase_min_window_us;
    uint32_t phase_max_window_us;
    uint32_t phase_min_samples;
    uint32_t phase_turns;
    double phase_current_rms_squared;
    double phase_energy_ratio;
    double phase_energy_floor;
    double phase_coverage;
    float sensor_angle_rad;
    float sensor_velocity_ratio;
    float sensor_velocity_floor;
    float encoder_lock_s;
    float encoder_lock_rad;
    float encoder_lock_ratio;
    uint32_t sensor_lost_us;
    float encoder_overvelocity_factor;
    uint32_t encoder_query_us;
    uint32_t encoder_tx_us;
    uint32_t encoder_single_us;
    uint32_t encoder_both_us;
    float angle_min_travel;
    float output_min_travel;
    uint32_t angle_wait_us;
    uint32_t friction_ready_us;
    float friction_idle_velocity;
    float friction_idle_current;
    uint32_t friction_step_us;
    uint32_t friction_release_us;
    uint32_t friction_idle_us;
    float friction_velocity_factor;
    float friction_velocity_margin;
    uint32_t friction_stall_us;
    float friction_stall_velocity;
    float friction_topup_max;
    uint32_t friction_feedback_us;
    uint32_t friction_min_samples;
    float friction_velocity_tolerance;
    float friction_deviation_factor;
    uint32_t friction_adjust_us;
    float friction_peak_factor;
    uint32_t friction_ramp_us;
    double friction_start_rad;
    float friction_start_velocity;
    float friction_spread;
    float friction_spread_factor;
    uint32_t friction_heat_us;
    float friction_over_c;
    uint32_t friction_soak_us;
    uint32_t friction_soak_min_us;
    uint32_t friction_stable_us;
    float friction_soak_rate;
    float friction_band_c;
    uint32_t harmonic_reducer_torque_ripple_ready_us;
    uint32_t harmonic_reducer_torque_ripple_data_us;
    uint32_t harmonic_reducer_torque_ripple_step_us;
    float harmonic_reducer_torque_ripple_mean_ratio;
    float harmonic_reducer_torque_ripple_velocity_ratio;
    float harmonic_reducer_torque_ripple_max_factor;
    float harmonic_reducer_torque_ripple_min_limit;
    uint32_t harmonic_reducer_torque_ripple_bin_samples;
    double harmonic_reducer_torque_ripple_step_turns;
    double harmonic_reducer_torque_ripple_amplitude;
    float zero_velocity_peak;
    uint32_t zero_step_us;
    uint32_t zero_frame_us;
    float zero_current_peak;
    float zero_recoil;
} DetectionLimits;

extern DetectionLimits runtime_detection_limits;

static inline DetectionLimits detection_limits_defaults(void) {
    return (DetectionLimits){
        .phase_min_window_us = PHASE_MIN_WINDOW_US,
        .phase_max_window_us = PHASE_MAX_WINDOW_US,
        .phase_min_samples = PHASE_MIN_SAMPLES,
        .phase_turns = PHASE_TURNS,
        .phase_current_rms_squared = PHASE_CURRENT_RMS_SQUARED,
        .phase_energy_ratio = PHASE_ENERGY_RATIO,
        .phase_energy_floor = PHASE_ENERGY_FLOOR,
        .phase_coverage = PHASE_COVERAGE,
        .sensor_angle_rad = SENSOR_ANGLE_RAD,
        .sensor_velocity_ratio = SENSOR_VELOCITY_RATIO,
        .sensor_velocity_floor = SENSOR_VELOCITY_FLOOR,
        .encoder_lock_s = ENCODER_LOCK_S,
        .encoder_lock_rad = ENCODER_LOCK_RAD,
        .encoder_lock_ratio = ENCODER_LOCK_RATIO,
        .sensor_lost_us = SENSOR_LOST_US,
        .encoder_overvelocity_factor = ENCODER_OVERVELOCITY_FACTOR,
        .encoder_query_us = ENCODER_QUERY_US,
        .encoder_tx_us = ENCODER_TX_US,
        .encoder_single_us = ENCODER_SINGLE_US,
        .encoder_both_us = ENCODER_BOTH_US,
        .angle_min_travel = ANGLE_MIN_TRAVEL,
        .output_min_travel = OUTPUT_MIN_TRAVEL,
        .angle_wait_us = ANGLE_WAIT_US,
        .friction_ready_us = FRICTION_READY_US,
        .friction_idle_velocity = FRICTION_IDLE_VELOCITY,
        .friction_idle_current = FRICTION_IDLE_CURRENT,
        .friction_step_us = FRICTION_STEP_US,
        .friction_release_us = FRICTION_RELEASE_US,
        .friction_idle_us = FRICTION_IDLE_US,
        .friction_velocity_factor = FRICTION_VELOCITY_FACTOR,
        .friction_velocity_margin = FRICTION_VELOCITY_MARGIN,
        .friction_stall_us = FRICTION_STALL_US,
        .friction_stall_velocity = FRICTION_STALL_VELOCITY,
        .friction_topup_max = FRICTION_TOPUP_MAX,
        .friction_feedback_us = FRICTION_FEEDBACK_US,
        .friction_min_samples = FRICTION_MIN_SAMPLES,
        .friction_velocity_tolerance = FRICTION_VELOCITY_TOLERANCE,
        .friction_deviation_factor = FRICTION_DEVIATION_FACTOR,
        .friction_adjust_us = FRICTION_ADJUST_US,
        .friction_peak_factor = FRICTION_PEAK_FACTOR,
        .friction_ramp_us = FRICTION_RAMP_US,
        .friction_start_rad = FRICTION_START_RAD,
        .friction_start_velocity = FRICTION_START_VELOCITY,
        .friction_spread = FRICTION_SPREAD,
        .friction_spread_factor = FRICTION_SPREAD_FACTOR,
        .friction_heat_us = FRICTION_HEAT_US,
        .friction_over_c = FRICTION_OVER_C,
        .friction_soak_us = FRICTION_SOAK_US,
        .friction_soak_min_us = FRICTION_SOAK_MIN_US,
        .friction_stable_us = FRICTION_STABLE_US,
        .friction_soak_rate = FRICTION_SOAK_RATE,
        .friction_band_c = FRICTION_BAND_C,
        .harmonic_reducer_torque_ripple_ready_us = HARMONIC_REDUCER_TORQUE_RIPPLE_READY_US,
        .harmonic_reducer_torque_ripple_data_us = HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US,
        .harmonic_reducer_torque_ripple_step_us = HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US,
        .harmonic_reducer_torque_ripple_mean_ratio = HARMONIC_REDUCER_TORQUE_RIPPLE_MEAN_RATIO,
        .harmonic_reducer_torque_ripple_velocity_ratio =
            HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY_RATIO,
        .harmonic_reducer_torque_ripple_max_factor = HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR,
        .harmonic_reducer_torque_ripple_min_limit = HARMONIC_REDUCER_TORQUE_RIPPLE_MIN_LIMIT,
        .harmonic_reducer_torque_ripple_bin_samples = HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES,
        .harmonic_reducer_torque_ripple_step_turns = HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_TURNS,
        .harmonic_reducer_torque_ripple_amplitude = HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE,
        .zero_velocity_peak = ZERO_VELOCITY_PEAK,
        .zero_step_us = ZERO_STEP_US,
        .zero_frame_us = ZERO_FRAME_US,
        .zero_current_peak = ZERO_CURRENT_PEAK,
        .zero_recoil = ZERO_RECOIL,
    };
}

#ifdef DETECTION_LIMITS_DEFINE_STORAGE
DetectionLimits runtime_detection_limits = {
    .phase_min_window_us = PHASE_MIN_WINDOW_US,
    .phase_max_window_us = PHASE_MAX_WINDOW_US,
    .phase_min_samples = PHASE_MIN_SAMPLES,
    .phase_turns = PHASE_TURNS,
    .phase_current_rms_squared = PHASE_CURRENT_RMS_SQUARED,
    .phase_energy_ratio = PHASE_ENERGY_RATIO,
    .phase_energy_floor = PHASE_ENERGY_FLOOR,
    .phase_coverage = PHASE_COVERAGE,
    .sensor_angle_rad = SENSOR_ANGLE_RAD,
    .sensor_velocity_ratio = SENSOR_VELOCITY_RATIO,
    .sensor_velocity_floor = SENSOR_VELOCITY_FLOOR,
    .encoder_lock_s = ENCODER_LOCK_S,
    .encoder_lock_rad = ENCODER_LOCK_RAD,
    .encoder_lock_ratio = ENCODER_LOCK_RATIO,
    .sensor_lost_us = SENSOR_LOST_US,
    .encoder_overvelocity_factor = ENCODER_OVERVELOCITY_FACTOR,
    .encoder_query_us = ENCODER_QUERY_US,
    .encoder_tx_us = ENCODER_TX_US,
    .encoder_single_us = ENCODER_SINGLE_US,
    .encoder_both_us = ENCODER_BOTH_US,
    .angle_min_travel = ANGLE_MIN_TRAVEL,
    .output_min_travel = OUTPUT_MIN_TRAVEL,
    .angle_wait_us = ANGLE_WAIT_US,
    .friction_ready_us = FRICTION_READY_US,
    .friction_idle_velocity = FRICTION_IDLE_VELOCITY,
    .friction_idle_current = FRICTION_IDLE_CURRENT,
    .friction_step_us = FRICTION_STEP_US,
    .friction_release_us = FRICTION_RELEASE_US,
    .friction_idle_us = FRICTION_IDLE_US,
    .friction_velocity_factor = FRICTION_VELOCITY_FACTOR,
    .friction_velocity_margin = FRICTION_VELOCITY_MARGIN,
    .friction_stall_us = FRICTION_STALL_US,
    .friction_stall_velocity = FRICTION_STALL_VELOCITY,
    .friction_topup_max = FRICTION_TOPUP_MAX,
    .friction_feedback_us = FRICTION_FEEDBACK_US,
    .friction_min_samples = FRICTION_MIN_SAMPLES,
    .friction_velocity_tolerance = FRICTION_VELOCITY_TOLERANCE,
    .friction_deviation_factor = FRICTION_DEVIATION_FACTOR,
    .friction_adjust_us = FRICTION_ADJUST_US,
    .friction_peak_factor = FRICTION_PEAK_FACTOR,
    .friction_ramp_us = FRICTION_RAMP_US,
    .friction_start_rad = FRICTION_START_RAD,
    .friction_start_velocity = FRICTION_START_VELOCITY,
    .friction_spread = FRICTION_SPREAD,
    .friction_spread_factor = FRICTION_SPREAD_FACTOR,
    .friction_heat_us = FRICTION_HEAT_US,
    .friction_over_c = FRICTION_OVER_C,
    .friction_soak_us = FRICTION_SOAK_US,
    .friction_soak_min_us = FRICTION_SOAK_MIN_US,
    .friction_stable_us = FRICTION_STABLE_US,
    .friction_soak_rate = FRICTION_SOAK_RATE,
    .friction_band_c = FRICTION_BAND_C,
    .harmonic_reducer_torque_ripple_ready_us = HARMONIC_REDUCER_TORQUE_RIPPLE_READY_US,
    .harmonic_reducer_torque_ripple_data_us = HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US,
    .harmonic_reducer_torque_ripple_step_us = HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US,
    .harmonic_reducer_torque_ripple_mean_ratio = HARMONIC_REDUCER_TORQUE_RIPPLE_MEAN_RATIO,
    .harmonic_reducer_torque_ripple_velocity_ratio = HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY_RATIO,
    .harmonic_reducer_torque_ripple_max_factor = HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR,
    .harmonic_reducer_torque_ripple_min_limit = HARMONIC_REDUCER_TORQUE_RIPPLE_MIN_LIMIT,
    .harmonic_reducer_torque_ripple_bin_samples = HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES,
    .harmonic_reducer_torque_ripple_step_turns = HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_TURNS,
    .harmonic_reducer_torque_ripple_amplitude = HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE,
    .zero_velocity_peak = ZERO_VELOCITY_PEAK,
    .zero_step_us = ZERO_STEP_US,
    .zero_frame_us = ZERO_FRAME_US,
    .zero_current_peak = ZERO_CURRENT_PEAK,
    .zero_recoil = ZERO_RECOIL,
};
#endif

#undef PHASE_MIN_WINDOW_US
#undef PHASE_MAX_WINDOW_US
#undef PHASE_MIN_SAMPLES
#undef PHASE_TURNS
#undef PHASE_CURRENT_RMS_SQUARED
#undef PHASE_ENERGY_RATIO
#undef PHASE_ENERGY_FLOOR
#undef PHASE_COVERAGE
#undef SENSOR_ANGLE_RAD
#undef SENSOR_VELOCITY_RATIO
#undef SENSOR_VELOCITY_FLOOR
#undef ENCODER_LOCK_S
#undef ENCODER_LOCK_RAD
#undef ENCODER_LOCK_RATIO
#undef SENSOR_LOST_US
#undef ENCODER_OVERVELOCITY_FACTOR
#undef ENCODER_QUERY_US
#undef ENCODER_TX_US
#undef ENCODER_SINGLE_US
#undef ENCODER_BOTH_US
#undef ANGLE_MIN_TRAVEL
#undef OUTPUT_MIN_TRAVEL
#undef ANGLE_WAIT_US
#undef FRICTION_READY_US
#undef FRICTION_IDLE_VELOCITY
#undef FRICTION_IDLE_CURRENT
#undef FRICTION_STEP_US
#undef FRICTION_RELEASE_US
#undef FRICTION_IDLE_US
#undef FRICTION_VELOCITY_FACTOR
#undef FRICTION_VELOCITY_MARGIN
#undef FRICTION_STALL_US
#undef FRICTION_STALL_VELOCITY
#undef FRICTION_TOPUP_MAX
#undef FRICTION_FEEDBACK_US
#undef FRICTION_MIN_SAMPLES
#undef FRICTION_VELOCITY_TOLERANCE
#undef FRICTION_DEVIATION_FACTOR
#undef FRICTION_ADJUST_US
#undef FRICTION_PEAK_FACTOR
#undef FRICTION_RAMP_US
#undef FRICTION_START_RAD
#undef FRICTION_START_VELOCITY
#undef FRICTION_SPREAD
#undef FRICTION_SPREAD_FACTOR
#undef FRICTION_HEAT_US
#undef FRICTION_OVER_C
#undef FRICTION_SOAK_US
#undef FRICTION_SOAK_MIN_US
#undef FRICTION_STABLE_US
#undef FRICTION_SOAK_RATE
#undef FRICTION_BAND_C
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_READY_US
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_MEAN_RATIO
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY_RATIO
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_MIN_LIMIT
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_TURNS
#undef HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE
#undef ZERO_VELOCITY_PEAK
#undef ZERO_STEP_US
#undef ZERO_FRAME_US
#undef ZERO_CURRENT_PEAK
#undef ZERO_RECOIL

#define PHASE_MIN_WINDOW_US (runtime_detection_limits.phase_min_window_us)
#define PHASE_MAX_WINDOW_US (runtime_detection_limits.phase_max_window_us)
#define PHASE_MIN_SAMPLES (runtime_detection_limits.phase_min_samples)
#define PHASE_TURNS (runtime_detection_limits.phase_turns)
#define PHASE_CURRENT_RMS_SQUARED (runtime_detection_limits.phase_current_rms_squared)
#define PHASE_ENERGY_RATIO (runtime_detection_limits.phase_energy_ratio)
#define PHASE_ENERGY_FLOOR (runtime_detection_limits.phase_energy_floor)
#define PHASE_COVERAGE (runtime_detection_limits.phase_coverage)
#define SENSOR_ANGLE_RAD (runtime_detection_limits.sensor_angle_rad)
#define SENSOR_VELOCITY_RATIO (runtime_detection_limits.sensor_velocity_ratio)
#define SENSOR_VELOCITY_FLOOR (runtime_detection_limits.sensor_velocity_floor)
#define ENCODER_LOCK_S (runtime_detection_limits.encoder_lock_s)
#define ENCODER_LOCK_RAD (runtime_detection_limits.encoder_lock_rad)
#define ENCODER_LOCK_RATIO (runtime_detection_limits.encoder_lock_ratio)
#define SENSOR_LOST_US (runtime_detection_limits.sensor_lost_us)
#define ENCODER_OVERVELOCITY_FACTOR (runtime_detection_limits.encoder_overvelocity_factor)
#define ENCODER_QUERY_US (runtime_detection_limits.encoder_query_us)
#define ENCODER_TX_US (runtime_detection_limits.encoder_tx_us)
#define ENCODER_SINGLE_US (runtime_detection_limits.encoder_single_us)
#define ENCODER_BOTH_US (runtime_detection_limits.encoder_both_us)
#define ANGLE_MIN_TRAVEL (runtime_detection_limits.angle_min_travel)
#define OUTPUT_MIN_TRAVEL (runtime_detection_limits.output_min_travel)
#define ANGLE_WAIT_US (runtime_detection_limits.angle_wait_us)
#define FRICTION_READY_US (runtime_detection_limits.friction_ready_us)
#define FRICTION_IDLE_VELOCITY (runtime_detection_limits.friction_idle_velocity)
#define FRICTION_IDLE_CURRENT (runtime_detection_limits.friction_idle_current)
#define FRICTION_STEP_US (runtime_detection_limits.friction_step_us)
#define FRICTION_RELEASE_US (runtime_detection_limits.friction_release_us)
#define FRICTION_IDLE_US (runtime_detection_limits.friction_idle_us)
#define FRICTION_VELOCITY_FACTOR (runtime_detection_limits.friction_velocity_factor)
#define FRICTION_VELOCITY_MARGIN (runtime_detection_limits.friction_velocity_margin)
#define FRICTION_STALL_US (runtime_detection_limits.friction_stall_us)
#define FRICTION_STALL_VELOCITY (runtime_detection_limits.friction_stall_velocity)
#define FRICTION_TOPUP_MAX (runtime_detection_limits.friction_topup_max)
#define FRICTION_FEEDBACK_US (runtime_detection_limits.friction_feedback_us)
#define FRICTION_MIN_SAMPLES (runtime_detection_limits.friction_min_samples)
#define FRICTION_VELOCITY_TOLERANCE (runtime_detection_limits.friction_velocity_tolerance)
#define FRICTION_DEVIATION_FACTOR (runtime_detection_limits.friction_deviation_factor)
#define FRICTION_ADJUST_US (runtime_detection_limits.friction_adjust_us)
#define FRICTION_PEAK_FACTOR (runtime_detection_limits.friction_peak_factor)
#define FRICTION_RAMP_US (runtime_detection_limits.friction_ramp_us)
#define FRICTION_START_RAD (runtime_detection_limits.friction_start_rad)
#define FRICTION_START_VELOCITY (runtime_detection_limits.friction_start_velocity)
#define FRICTION_SPREAD (runtime_detection_limits.friction_spread)
#define FRICTION_SPREAD_FACTOR (runtime_detection_limits.friction_spread_factor)
#define FRICTION_HEAT_US (runtime_detection_limits.friction_heat_us)
#define FRICTION_OVER_C (runtime_detection_limits.friction_over_c)
#define FRICTION_SOAK_US (runtime_detection_limits.friction_soak_us)
#define FRICTION_SOAK_MIN_US (runtime_detection_limits.friction_soak_min_us)
#define FRICTION_STABLE_US (runtime_detection_limits.friction_stable_us)
#define FRICTION_SOAK_RATE (runtime_detection_limits.friction_soak_rate)
#define FRICTION_BAND_C (runtime_detection_limits.friction_band_c)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_READY_US                                                    \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_ready_us)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US                                                     \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_data_us)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US                                                     \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_step_us)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_MEAN_RATIO                                                  \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_mean_ratio)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY_RATIO                                              \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_velocity_ratio)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR                                                  \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_max_factor)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_MIN_LIMIT                                                   \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_min_limit)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES                                                 \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_bin_samples)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_TURNS                                                  \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_step_turns)
#define HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE                                                   \
    (runtime_detection_limits.harmonic_reducer_torque_ripple_amplitude)
#define ZERO_VELOCITY_PEAK (runtime_detection_limits.zero_velocity_peak)
#define ZERO_STEP_US (runtime_detection_limits.zero_step_us)
#define ZERO_FRAME_US (runtime_detection_limits.zero_frame_us)
#define ZERO_CURRENT_PEAK (runtime_detection_limits.zero_current_peak)
#define ZERO_RECOIL (runtime_detection_limits.zero_recoil)

#endif
