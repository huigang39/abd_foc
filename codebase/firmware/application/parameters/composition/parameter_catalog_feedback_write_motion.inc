#include "parameter_catalog_feedback_write_id.inc"
        drive_config->speed_observer.bandwidth_hz = v;
        break;
    case 0x4001:
    case 0x4011:
        drive_config->speed.kp = v;
        break;
    case 0x4002:
    case 0x4012:
        drive_config->speed.ki = v;
        break;
    case 0x4003:
    case 0x4013:
        drive_config->speed.kd = v;
        break;
