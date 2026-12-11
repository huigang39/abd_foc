#ifndef ABD_APPLICATION_STATE_MACHINE_CIA402_H
#define ABD_APPLICATION_STATE_MACHINE_CIA402_H

#include <stdbool.h>
#include <stdint.h>
uint16_t cia402_transition(uint16_t statusword, uint16_t controlword, bool ready);

#endif
