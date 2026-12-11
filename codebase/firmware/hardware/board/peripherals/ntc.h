#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_NTC_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_NTC_H

#include <stdbool.h>
#include <stdint.h>

enum {
    NTC_NONE,
    NTC_PT5_25E2,
    NTC_NCP15XV103J03RC,
    NTC_CA_NTC24C018,
    NTC_B3900_100K
};

bool ntc_temperature(uint32_t model, float adc_fraction, float divider_ohm, float *temperature_c);

#endif
