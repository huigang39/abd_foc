#ifndef FOC_BUS_HEALTH_H
#define FOC_BUS_HEALTH_H

#include "ethercat.h"
enum {
  FOC_BUS_FOREIGN = -7,
  FOC_BUS_ADDRESS = -8,
  FOC_BUS_NO_RESPONSE = -9,
  FOC_BUS_STATE = -10,
  FOC_BUS_TOPOLOGY = -11
};

int ethercat_bus_health(ecx_contextt *ctx, uint16 expected_state, char *detail,
                   size_t capacity);

#endif
