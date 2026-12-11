#ifndef ABD_HARDWARE_BOARD_PLATFORM_GPIO_H
#define ABD_HARDWARE_BOARD_PLATFORM_GPIO_H

#include <stdbool.h>
#include <stdint.h>

bool gpio_output_start(uint8_t port, uint8_t pin, bool high);

void gpio_write(uint8_t port, uint8_t pin, bool high);

#endif
