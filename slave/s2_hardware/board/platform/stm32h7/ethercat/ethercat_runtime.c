#include "composition/ethercat_runtime.inc"

uint32_t ethercat_platform_uid(uint8_t output[16]) {
    const uint32_t words[3] = {HAL_GetUIDw0(), HAL_GetUIDw1(), HAL_GetUIDw2()};
    for (unsigned i = 0u; i < 3u; ++i) {
        output[4u * i + 0u] = (uint8_t)(words[i] & 0xffu);
        output[4u * i + 1u] = (uint8_t)((words[i] >> 8) & 0xffu);
        output[4u * i + 2u] = (uint8_t)((words[i] >> 16) & 0xffu);
        output[4u * i + 3u] = (uint8_t)((words[i] >> 24) & 0xffu);
    }
    return 12u;
}

_Noreturn void ethercat_platform_restart(void) {
    NVIC_SystemReset();
}
