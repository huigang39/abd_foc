#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_ALIAS_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_ALIAS_H

#include <stdint.h>
#include "platform_memory.h"

typedef struct {
    uint32_t boot_alias, saved, request, value, response, status, uncertain;
} EthercatAliasMailbox;

#define ETHERCAT_ALIAS                                                                             \
    ((volatile EthercatAliasMailbox *)platform_shared_region(PLATFORM_ECAT_ALIAS))

static inline uint8_t ethercat_sii_crc(const uint8_t *header) {
    uint8_t crc = 0xff;
    for (unsigned i = 0; i < 14; ++i) {
        crc ^= header[i];
        for (unsigned bit = 0; bit < 8; ++bit)
            crc = (uint8_t)((crc << 1) ^ ((crc & 0x80u) ? 7u : 0u));
    }
    return crc;
}

#endif
