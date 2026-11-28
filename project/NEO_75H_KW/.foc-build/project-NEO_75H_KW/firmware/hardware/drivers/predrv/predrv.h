#ifndef PREDRV_H
#define PREDRV_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint8_t port, pin;
    bool enable_high;
} PredrvConfig;
extern const PredrvConfig predrv_config;

bool predrv_start(const PredrvConfig *config);

void predrv_set_enabled(bool enabled);
#endif
