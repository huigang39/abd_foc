#ifndef RUNTIME_SDO_H
#define RUNTIME_SDO_H

#include <stdlib.h>

static float runtime_sdo_value(const DriveConfig *config, uint32_t id) {
    (void)config;
    (void)id;
    abort();
}

static void runtime_sdo_assign(DriveConfig *config, uint32_t id, float value) {
    (void)config;
    (void)id;
    (void)value;
    abort();
}

static void runtime_sdo_init(SdoService *sdo, const DriveConfig *limits) {
    (void)sdo;
    (void)limits;
    abort();
}

#endif
