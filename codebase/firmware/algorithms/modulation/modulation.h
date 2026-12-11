#ifndef ABD_ALGORITHMS_MODULATION_MODULATION_H
#define ABD_ALGORITHMS_MODULATION_MODULATION_H

#include <stdbool.h>

typedef struct {
    float duty_min, duty_max;
} ModulationConfig;

float modulation_voltage_limit(const ModulationConfig *config, float bus_v);
bool modulation_step(
    const ModulationConfig *config, float alpha_v, float beta_v, float bus_v, float duty[3]);

#endif
