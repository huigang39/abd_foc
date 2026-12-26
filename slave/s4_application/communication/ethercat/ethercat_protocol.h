#ifndef ETHERCAT_PROTOCOL_H
#define ETHERCAT_PROTOCOL_H

#include "ethercat_shared.h"
#include "variable_monitor.h"
#define ETHERCAT_PROTOCOL_MAGIC 0x41424431u

typedef struct {
    uint16_t controlword;
    int8_t mode;
    uint8_t flags;
    uint32_t sequence;

    float position, velocity, effort, reserved_current, kp, kd;
    float velocity_kp, velocity_ki, position_kp, torque_kt, torque_ks, torque_kv;
    uint32_t tuning_mask;
    float torque_limit;
    uint32_t reserved_tuning_1;
    VariableMonitorRequest monitor;
} EthercatCommand;

typedef struct {
    HostFeedback feedback;
    HostCommandEcho command_echo;
    uint32_t diagnostics[47];
    VariableMonitorSample monitor;
} EthercatFeedback;

_Static_assert(sizeof(EthercatCommand) == 244, "RxPDO size");
_Static_assert(sizeof(EthercatFeedback) == 468, "TxPDO size");

#endif
