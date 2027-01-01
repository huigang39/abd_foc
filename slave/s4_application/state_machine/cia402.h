#ifndef CIA402_H
#define CIA402_H

#include <stdbool.h>
#include <stdint.h>

static inline uint16_t cia402_transition(uint16_t statusword, uint16_t controlword, bool ready) {
    const uint16_t control = controlword & 0x8fu;
    if (control == 6u)
        return 0x21u;
    if (control == 7u && (statusword == 0x21u || statusword == 0x23u || statusword == 0x27u))
        return 0x23u;
    if (control == 15u && (statusword == 0x23u || statusword == 0x27u))
        return ready ? 0x27u : (statusword == 0x27u ? 0x40u : 0x23u);
    return 0x40u;
}

#endif
