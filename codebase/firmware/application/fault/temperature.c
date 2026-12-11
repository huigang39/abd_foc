#include "temperature.h"
#include <math.h>

bool temperature_validate(const TemperatureProtection *protection) {
    return protection && isfinite(protection->recovery_c) && isfinite(protection->warning_c) &&
           isfinite(protection->trip_c) && protection->recovery_c >= -50.0f &&
           protection->trip_c <= 300.0f && protection->recovery_c < protection->warning_c &&
           protection->warning_c < protection->trip_c;
}

void temperature_update(const TemperatureProtection *protection,
                        float temperature,
                        bool valid,
                        bool *active,
                        bool *warning) {

    if (!valid || !isfinite(temperature))
        return;
    if (temperature >= protection->trip_c)
        *active = true;
    else if (temperature <= protection->recovery_c)
        *active = false;
    if (temperature >= protection->warning_c)
        *warning = true;
    else if (temperature <= protection->recovery_c)
        *warning = false;
}
