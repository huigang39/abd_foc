#include "gpio.h"
#include "hpm_gpio_drv.h"
#include "hpm_gpiom_drv.h"
#include "hpm_iomux.h"
#include "hpm_soc.h"
#include "board_binding.h"

bool gpio_output_start(uint8_t port, uint8_t pin, bool high) {
    if (port < 1u || port > 6u || pin >= 32u || !board_gpio_output_allowed(port, pin))
        return false;
    unsigned index = (port - 1u) * 32u + pin;
    gpiom_set_pin_controller(HPM_GPIOM, port - 1u, pin, gpiom_soc_gpio0);
    gpio_write_pin(HPM_GPIO0, port - 1u, pin, high);
    HPM_IOC->PAD[index].FUNC_CTL = 0;
    gpio_set_pin_output(HPM_GPIO0, port - 1u, pin);
    return true;
}

void gpio_write(uint8_t port, uint8_t pin, bool high) {
    if (port >= 1 && port <= 6 && pin < 32 && board_gpio_output_allowed(port, pin))
        gpio_write_pin(HPM_GPIO0, port - 1u, pin, high);
}
