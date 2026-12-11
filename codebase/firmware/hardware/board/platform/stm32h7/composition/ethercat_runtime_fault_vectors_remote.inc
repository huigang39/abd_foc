void HardFault_Handler(void) {
    ethercat_application_fault();
}

volatile void *platform_shared_region(PlatformSharedRegion region) {
    return stm32_shared_region(region);
}
