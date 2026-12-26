#include "bus_health.h"
#include <stdio.h>
#include <string.h>

static int physical_read(ecx_contextt *ctx, uint16 slave, uint16 reg, uint16 size, void *data) {
    int wkc = 0;
    for (int attempt = 0; attempt < 3; ++attempt) {
        memset(data, 0, size);
        wkc = ecx_APRD(ctx->port, (uint16)(1 - slave), reg, size, data, EC_TIMEOUTSAFE);
        if (wkc > 0)
            break;
    }
    return wkc;
}

int ethercat_bus_health(ecx_contextt *ctx, uint16 expected_state, char *detail, size_t capacity) {
    if (!ctx || !ctx->slavecount || !detail || capacity == 0)
        return ETHERCAT_BUS_NO_RESPONSE;
    uint16 type = 0;
    int count = 0;
    for (int attempt = 0; attempt < 3; ++attempt) {
        count = ecx_BRD(ctx->port, 0, ECT_REG_TYPE, sizeof(type), &type, EC_TIMEOUTSAFE);
        if (count == *ctx->slavecount)
            break;
    }
    if (count != *ctx->slavecount) {
        snprintf(
            detail, capacity, "Discovery BRD WKC=%d; expected slaves=%d", count, *ctx->slavecount);
        return count <= 0 ? ETHERCAT_BUS_NO_RESPONSE : ETHERCAT_BUS_TOPOLOGY;
    }
    for (uint16 slave = 1; slave <= *ctx->slavecount; ++slave) {
        uint16 address = 0, status[3] = {0};
        int wkc = physical_read(ctx, slave, ECT_REG_STADR, sizeof(address), &address);
        if (wkc != 1) {
            snprintf(detail, capacity, "Slave %u APRD reg=0x0010 WKC=%d; expected=1", slave, wkc);
            return wkc > 1 ? ETHERCAT_BUS_TOPOLOGY : ETHERCAT_BUS_NO_RESPONSE;
        }
        address = etohs(address);
        if (address != ctx->slavelist[slave].configadr) {
            snprintf(detail,
                     capacity,
                     "Slave %u station address changed: expected=0x%04X actual=0x%04X",
                     slave,
                     ctx->slavelist[slave].configadr,
                     address);
            return ETHERCAT_BUS_ADDRESS;
        }
        wkc = physical_read(ctx, slave, ECT_REG_ALSTAT, sizeof(status), status);
        if (wkc != 1) {
            snprintf(detail, capacity, "Slave %u APRD reg=0x0130 WKC=%d; expected=1", slave, wkc);
            return wkc > 1 ? ETHERCAT_BUS_TOPOLOGY : ETHERCAT_BUS_NO_RESPONSE;
        }
        uint16 state = etohs(status[0]), code = etohs(status[2]);
        ctx->slavelist[slave].state = state;
        ctx->slavelist[slave].ALstatuscode = code;
        if ((state & 0x1f) != expected_state || code) {
            snprintf(detail,
                     capacity,
                     "Slave %u AL state=0x%04X expected=0x%04X; AL code=0x%04X (%s)",
                     slave,
                     state,
                     expected_state,
                     code,
                     ec_ALstatuscode2string(code));
            return ETHERCAT_BUS_STATE;
        }
    }
    detail[0] = 0;
    return 1;
}
