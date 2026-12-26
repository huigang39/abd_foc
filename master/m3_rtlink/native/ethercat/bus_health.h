#ifndef BUS_HEALTH_H
#define BUS_HEALTH_H

#include "ethercat.h"

enum {
    ETHERCAT_BUS_FOREIGN = -7,
    ETHERCAT_BUS_ADDRESS = -8,
    ETHERCAT_BUS_NO_RESPONSE = -9,
    ETHERCAT_BUS_STATE = -10,
    ETHERCAT_BUS_TOPOLOGY = -11
};

int ethercat_bus_health(ecx_contextt *ctx, uint16 expected_state, char *detail, size_t capacity);

#endif
