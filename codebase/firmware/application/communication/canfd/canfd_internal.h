#ifndef ABD_APPLICATION_COMMUNICATION_CANFD_INTERNAL_H
#define ABD_APPLICATION_COMMUNICATION_CANFD_INTERNAL_H

#include "canfd_transport.h"
#include "canfd_port.h"

void canfd_pdo_receive(CanFdTransport *state, const CanFdRawFrame *rx, uint32_t now_us);
void canfd_sound_receive(CanFdTransport *state, const CanFdRawFrame *rx, uint32_t now_us);
void canfd_tuning_receive(CanFdTransport *state, const CanFdRawFrame *rx, uint32_t now_us);
void canfd_sdo_receive(CanFdTransport *state,
                       Parameters *parameters,
                       const CanFdRawFrame *rx,
                       uint32_t now_us);
void canfd_sdo_respond(CanFdTransport *state);

#endif
