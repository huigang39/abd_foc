#include "gpio.h"
#include "hpm_gpio_drv.h"
#include "hpm_iomux.h"
#include "hpm_soc.h"
/* Output whitelist avoids driving unverified pads (notably PD00/MT_FAULT). */
bool gpio_output_start(uint8_t port, uint8_t pin, bool high) {
  if (!((port == 6 && pin == 6) || (port == 3 && (pin == 2 || pin == 18))))
    return false;
  unsigned index = (port - 1u) * 32u + pin;
  gpio_write_pin(HPM_GPIO0, port - 1u, pin, high);
  HPM_IOC->PAD[index].FUNC_CTL = 0;
  gpio_set_pin_output(HPM_GPIO0, port - 1u, pin);
  return true;
}
void gpio_write(uint8_t port, uint8_t pin, bool high) {
  if (port >= 1 && port <= 6 && pin < 32)
    gpio_write_pin(HPM_GPIO0, port - 1u, pin, high);
}
