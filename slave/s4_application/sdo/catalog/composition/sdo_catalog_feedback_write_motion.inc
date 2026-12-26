    case 0x4101:
        drive_config->velocity_observer.method = (uint8_t)v;
        break;
#include "sdo_catalog_feedback_write_id.inc"
        drive_config->velocity_observer.bandwidth_hz = v;
        break;
    case 0x4402:
    case 0x4404:
        drive_config->velocity.kp = v;
        break;
    case 0x4403:
    case 0x4405:
        drive_config->velocity.ki = v;
        break;
