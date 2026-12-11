#ifndef ABD_HARDWARE_BOARD_PERIPHERALS_BOARD_RESOURCES_H
#define ABD_HARDWARE_BOARD_PERIPHERALS_BOARD_RESOURCES_H

#include <stddef.h>

typedef struct {
    const char *signal, *pin;
} BoardPin;

typedef struct {
    const char *key, *text;
    double number;
} BoardSetting;

typedef struct {
    const char *id, *kind, *instance, *preset, *role;
    const BoardPin *pins;
    size_t pin_count;
    const BoardSetting *settings;
    size_t setting_count;
} BoardResource;

extern const BoardResource board_resources[];
extern const size_t board_resource_count;

#endif
