#ifndef MODULATION_H
#define MODULATION_H

#include <stdbool.h>
#include <stdint.h>

enum {
    MODULATION_SVPWM = 0u,
    MODULATION_SPWM = 1u
};

typedef struct {
    float duty_min, duty_max;
    uint8_t method;
} ModulationConfig;

float modulation_voltage_limit(const ModulationConfig *config, float bus_v);
bool modulation_step(
    const ModulationConfig *config, float alpha_v, float beta_v, float bus_v, float duty[3]);

#endif
