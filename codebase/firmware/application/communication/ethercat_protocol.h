#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_PROTOCOL_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_PROTOCOL_H

#include "ethercat_shared.h"
#include "variable_monitor.h"
#define ABD_PROTOCOL_MAGIC 0x41424431u

typedef struct {
    uint16_t controlword;
    int8_t mode;
    uint8_t flags;
    uint32_t sequence;

    float position, velocity, effort, reserved_current, kp, kd;
    float speed_kp, speed_ki, speed_kd, position_kp, position_ki, position_kd, torque_kp, torque_ki,
        torque_kd;
    VariableMonitorRequest monitor;
} EthercatCommand;

typedef struct {
    HostFeedback feedback;
    HostCommandEcho command_echo;
    uint32_t diagnostics[37];
    VariableMonitorSample monitor;
} EthercatFeedback;

_Static_assert(sizeof(EthercatCommand) == 244, "RxPDO size");
_Static_assert(sizeof(EthercatFeedback) == 428, "TxPDO size");

#endif
