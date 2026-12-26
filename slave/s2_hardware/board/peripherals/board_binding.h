#ifndef BOARD_BINDING_H
#define BOARD_BINDING_H

#include <stdbool.h>
#include <stdint.h>

bool board_gpio_output_allowed(uint8_t port, uint8_t pin);

#endif
