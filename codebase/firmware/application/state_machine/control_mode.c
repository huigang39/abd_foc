#include "control_mode.h"
static const int8_t codes[CONTROL_MODE_COUNT] = {10, 9, -128, 1, 3, 4, 6, 8, -126, -125, -124};

bool control_mode_decode(int8_t code, ControlMode *mode) {
    for (unsigned i = 0; i < CONTROL_MODE_COUNT; ++i)
        if (codes[i] == code) {
            *mode = (ControlMode)i;
            return true;
        }
    return false;
}

int8_t control_mode_encode(ControlMode mode) {
    return (unsigned)mode < CONTROL_MODE_COUNT ? codes[mode] : 0;
}

bool control_mode_requires_feedback(ControlMode mode) {
    return mode == CONTROL_MODE_CSV || mode == CONTROL_MODE_PD || mode == CONTROL_MODE_PP ||
           mode == CONTROL_MODE_PV || mode == CONTROL_MODE_HM || mode == CONTROL_MODE_CSP;
}

bool control_mode_is_open_loop(ControlMode mode) {
    return mode == CONTROL_MODE_IF || mode == CONTROL_MODE_VF || mode == CONTROL_MODE_ASC;
}
