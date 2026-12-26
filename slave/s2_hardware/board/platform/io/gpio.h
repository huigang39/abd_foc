#ifndef GPIO_H
#define GPIO_H

#include <stdbool.h>
#include <stdint.h>

bool gpio_output_start(uint8_t port, uint8_t pin, bool high);

void gpio_write(uint8_t port, uint8_t pin, bool high);

#endif
