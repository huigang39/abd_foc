#include "feedback.h"
#include <math.h>

float feedback_electrical_angle(float motor_angle_rad, float direction, float pole_pairs,
                                float electrical_offset_rad) {
    return remainderf(direction * motor_angle_rad * pole_pairs - electrical_offset_rad,
                      6.28318530717958647692f);
}
