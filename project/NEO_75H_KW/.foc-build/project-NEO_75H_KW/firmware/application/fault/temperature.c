#include "temperature.h"
#include <math.h>

bool temperature_validate(const TemperatureProtection *p) {
    return p && isfinite(p->recovery_c) && isfinite(p->warning_c) && isfinite(p->trip_c) &&
        p->recovery_c >= -50.0f && p->trip_c <= 300.0f &&
        p->recovery_c < p->warning_c && p->warning_c < p->trip_c;
}
void temperature_update(const TemperatureProtection *p, float temperature, bool valid,
                        bool *active, bool *warning) {
    /* Missing samples cannot clear a measured overtemperature condition. */
    if (!valid || !isfinite(temperature)) return;
    if (temperature >= p->trip_c) *active = true;
    else if (temperature <= p->recovery_c) *active = false;
    if (temperature >= p->warning_c) *warning = true;
    else if (temperature <= p->recovery_c) *warning = false;
}
