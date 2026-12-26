#include "gpio.h"

#include "platform.h"
#include "stm32h7xx.h"

PLATFORM_RAMFUNC static GPIO_TypeDef *gpio_port(uint8_t letter) {
    static GPIO_TypeDef *const ports[] = {GPIOA, GPIOB, GPIOC, GPIOD, GPIOE, GPIOF, GPIOG, GPIOH};
    return letter >= 1u && letter <= 8u ? ports[letter - 1u] : NULL;
}

bool gpio_output_start(uint8_t port, uint8_t pin, bool high) {
    GPIO_TypeDef *gpio = gpio_port(port);
    if (!gpio || pin >= 16u)
        return false;
    RCC->AHB4ENR |= RCC_AHB4ENR_GPIOAEN << (port - 1u);
    (void)RCC->AHB4ENR;
    gpio->BSRR = UINT32_C(1) << (high ? pin : pin + 16u);
    const uint32_t shift = pin * 2u;
    gpio->OSPEEDR = (gpio->OSPEEDR & ~(3u << shift)) | (3u << shift);
    gpio->PUPDR &= ~(3u << shift);
    gpio->OTYPER &= ~(UINT32_C(1) << pin);
    gpio->MODER = (gpio->MODER & ~(3u << shift)) | (1u << shift);
    return true;
}

PLATFORM_RAMFUNC void gpio_write(uint8_t port, uint8_t pin, bool high) {
    GPIO_TypeDef *gpio = gpio_port(port);
    if (!gpio || pin >= 16u)
        return;
    gpio->BSRR = UINT32_C(1) << (high ? pin : pin + 16u);
}
