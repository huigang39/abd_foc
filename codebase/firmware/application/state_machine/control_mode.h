#ifndef ABD_APPLICATION_STATE_MACHINE_CONTROL_MODE_H
#define ABD_APPLICATION_STATE_MACHINE_CONTROL_MODE_H

#include <stdbool.h>
#include <stdint.h>

typedef enum {
    CONTROL_MODE_CST = 0,
    CONTROL_MODE_CSV,
    CONTROL_MODE_PD,
    CONTROL_MODE_PP,
    CONTROL_MODE_PV,
    CONTROL_MODE_PT,
    CONTROL_MODE_HM,
    CONTROL_MODE_CSP,
    CONTROL_MODE_IF,
    CONTROL_MODE_VF,
    CONTROL_MODE_ASC,
    CONTROL_MODE_COUNT
} ControlMode;

#define CONTROL_MODE_BIT(mode) (1u << (unsigned)(mode))
#define CONTROL_MODE_ALL ((1u << CONTROL_MODE_COUNT) - 1u)
bool control_mode_decode(int8_t code, ControlMode *mode);
int8_t control_mode_encode(ControlMode mode);
bool control_mode_requires_feedback(ControlMode mode);
bool control_mode_is_open_loop(ControlMode mode);

#endif
