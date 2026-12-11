#ifndef ABD_HARDWARE_ACTUATOR_ACTUATOR_H
#define ABD_HARDWARE_ACTUATOR_ACTUATOR_H

#include <stdbool.h>
#include <stdint.h>

#define ACTUATOR_TORQUE_POINTS 32u

typedef struct {
    uint32_t count;
    float current_a[ACTUATOR_TORQUE_POINTS];
    float torque_nm[ACTUATOR_TORQUE_POINTS];
} TorqueCalibration;

bool actuator_current_to_effort(const TorqueCalibration *table, float current, float *effort);

bool actuator_torque_validate(const TorqueCalibration *table);

bool actuator_effort_to_current(const TorqueCalibration *table,
                                float effort,
                                float current_limit_a,
                                float *iq_a);
bool actuator_effort_limits(const TorqueCalibration *table,
                            float current_limit_a,
                            float *minimum,
                            float *maximum);

float actuator_mechanical_angle(float angle_rad, float direction);
float actuator_electrical_angle(float motor_angle_rad,
                                float direction,
                                float pole_pairs,
                                float electrical_offset_rad);
float actuator_output_from_motor(float value, float ratio);
float actuator_motor_from_output(float value, float ratio);
float actuator_electromagnetic_torque(float pole_pairs,
                                      float flux_wb,
                                      float inductance_d_h,
                                      float inductance_q_h,
                                      float id_a,
                                      float iq_a);

#endif
