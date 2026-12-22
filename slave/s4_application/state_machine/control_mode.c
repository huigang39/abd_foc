#include "control_mode.h"
static const int8_t codes[CONTROL_MODE_COUNT] = {10, 9, -128, 1, 3, 4, 6, 8, -126, -125, -124};

bool control_mode_decode(int8_t code, ControlMode *mode) {
    if (!mode)
        return false;
    switch (code) {
    case 10:
        *mode = CONTROL_MODE_CST;
        return true;
    case 9:
        *mode = CONTROL_MODE_CSV;
        return true;
    case -128:
        *mode = CONTROL_MODE_PD;
        return true;
    case 1:
        *mode = CONTROL_MODE_PP;
        return true;
    case 3:
        *mode = CONTROL_MODE_PV;
        return true;
    case 4:
        *mode = CONTROL_MODE_PT;
        return true;
    case 6:
        *mode = CONTROL_MODE_HM;
        return true;
    case 8:
        *mode = CONTROL_MODE_CSP;
        return true;
    case -126:
        *mode = CONTROL_MODE_IF;
        return true;
    case -125:
        *mode = CONTROL_MODE_VF;
        return true;
    case -124:
        *mode = CONTROL_MODE_ASC;
        return true;
    default:
        return false;
    }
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
