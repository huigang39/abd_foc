#ifndef ECAT_PROTOCOL_H
#define ECAT_PROTOCOL_H
#include "ecat_shared.h"
#define ABD_PROTOCOL_MAGIC 0x41424431u
typedef struct __attribute__((packed)) {
    uint16_t controlword; int8_t mode; uint8_t flags; uint32_t sequence;
    float position,velocity,torque,iq,kp,kd;
    float speed_kp,speed_ki,speed_kd,position_kp,position_ki,position_kd,torque_kp,torque_ki,torque_kd;
} AbdCommand;
typedef struct {
    HostFeedback feedback;
    HostCommandEcho command_echo;
} AbdFeedback;
_Static_assert(sizeof(AbdCommand)==68,"RxPDO size");
_Static_assert(sizeof(AbdFeedback)==132,"TxPDO size");
#endif
