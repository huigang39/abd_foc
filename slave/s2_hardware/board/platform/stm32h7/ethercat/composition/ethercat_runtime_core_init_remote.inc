uint32_t SystemCoreClock = 200000000u, SystemD2Clock = 200000000u;
const uint8_t D1CorePrescTable[16] = {0, 0, 0, 0, 1, 2, 3, 4, 1, 2, 3, 4, 6, 7, 8, 9};

void SystemCoreClockUpdate(void) {
    SystemCoreClock = 200000000u;
}

void ExitRun0Mode(void) {
    RCC->AHB2ENR |= RCC_AHB2ENR_SRAM1EN | RCC_AHB2ENR_SRAM2EN | RCC_AHB2ENR_SRAM3EN;
}

void SystemInit(void) {
    SCB->CPACR |= 0xfu << 20;
    SCB->VTOR = 0x08100000u;
}

void SysTick_Handler(void) {
    HAL_IncTick();
}

__attribute__((section(".ramfunc"), noinline)) void ethercat_platform_flash_wait(void) {
    volatile uint32_t *request = (volatile uint32_t *)STM32_PARK_REQUEST_ADDR;
    volatile uint32_t *ack = (volatile uint32_t *)STM32_PARK_ACK_ADDR;
    if (!*request)
        return;
    const uint32_t interrupts = __get_PRIMASK();
    __disable_irq();
    *ack = 1;
    __DMB();
    while (*request)
        __NOP();
    __DMB();
    *ack = 0;
    __set_PRIMASK(interrupts);
}
