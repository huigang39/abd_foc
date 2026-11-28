#ifndef CURRENT_H
#define CURRENT_H
#include <stdbool.h>
typedef struct {
    float kp_d, kp_q, ki, current_limit_a;
    bool feedforward;
    float angle_delay_cycles;
    float resistance_ohm, inductance_d_h, inductance_q_h, flux_wb;
} CurrentConfig;
typedef struct { float integral_d, integral_q, previous_angle; bool have_angle; } CurrentState;
typedef struct { float alpha_v, beta_v, id_a, iq_a; } CurrentOutput;
typedef struct {
    float delay_cycles;
    float delay_us;
    float fs;
} AngleDelayConfig;

bool angle_delay_validate(const AngleDelayConfig *config);
float angle_delay_compensate(const AngleDelayConfig *config, float angle_rad, float omega_rad_s);

typedef struct {
    bool capture_on_enable;
    float duration_ms;
    bool pwm_enabled;
    float pwm_duty_percent;
} CurrentCalibrationConfig;

typedef struct {
    CurrentCalibrationConfig config;
    float elapsed_ms;
    float sum[3];
    float offset[3];
    unsigned samples;
    bool active, done, failed;
    bool configured;
} CurrentCalibrationState;

bool current_calibration_init(CurrentCalibrationState *state, const CurrentCalibrationConfig *config);
void current_calibration_reset(CurrentCalibrationState *state);
bool current_calibration_begin(CurrentCalibrationState *state);
void current_calibration_cancel(CurrentCalibrationState *state);
bool current_calibration_active(const CurrentCalibrationState *state);
bool current_calibration_step(CurrentCalibrationState *state, const float current[3], float dt_s);
bool current_calibration_result(const CurrentCalibrationState *state, float offset[3]);

void current_reset(CurrentState *state);
bool current_validate_config(const CurrentConfig *config);
bool current_step(const CurrentConfig *config, CurrentState *state,
    const float phase_a[3], float angle_rad, float id_ref_a, float iq_ref_a,
    float voltage_limit_v, float dt_s, CurrentOutput *output);
#endif
