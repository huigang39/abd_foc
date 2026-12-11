#ifndef ABD_APPLICATION_FAULT_TEMPERATURE_H
#define ABD_APPLICATION_FAULT_TEMPERATURE_H

#include <stdbool.h>

typedef struct {
    float warning_c, trip_c, recovery_c;
    bool latched;
} TemperatureProtection;

bool temperature_validate(const TemperatureProtection *config);
void temperature_update(const TemperatureProtection *config,
                        float temperature,
                        bool valid,
                        bool *active,
                        bool *warning);

#endif
