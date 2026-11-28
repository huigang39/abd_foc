#ifndef FEEDBACK_H
#define FEEDBACK_H
typedef enum { ANGLE_FORCED = 0, ANGLE_ENCODER = 1 } AngleSource;
float feedback_electrical_angle(float motor_angle_rad, float direction, float pole_pairs,
                                float electrical_offset_rad);
#endif
