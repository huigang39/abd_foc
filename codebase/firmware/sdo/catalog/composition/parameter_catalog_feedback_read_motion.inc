#include "parameter_catalog_feedback_read_id.inc"
        return drive_config->speed_observer.bandwidth_hz;
    case 0x4001:
    case 0x4011:
        return drive_config->speed.kp;
    case 0x4002:
    case 0x4012:
        return drive_config->speed.ki;
