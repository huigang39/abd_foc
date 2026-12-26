#include "gpio.h"
#include "cy_pdl.h"
#include "board_binding.h"

bool gpio_output_start(uint8_t port, uint8_t pin, bool high) {
    if (port >= IOSS_GPIO_GPIO_PORT_NR || pin >= 8u || !board_gpio_output_allowed(port, pin))
        return false;
    Cy_GPIO_Pin_FastInit(
        Cy_GPIO_PortToAddr(port), pin, CY_GPIO_DM_STRONG_IN_OFF, high, HSIOM_SEL_GPIO);
    return true;
}

void gpio_write(uint8_t port, uint8_t pin, bool high) {
    if (port < IOSS_GPIO_GPIO_PORT_NR && pin < 8u && board_gpio_output_allowed(port, pin))
        Cy_GPIO_Write(Cy_GPIO_PortToAddr(port), pin, high);
}
