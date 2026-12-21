#ifndef ABD_TESTS_FIRMWARE_SUPPORT_PLATFORM_PORT_H
#define ABD_TESTS_FIRMWARE_SUPPORT_PLATFORM_PORT_H

#include <stdint.h>

#define PLATFORM_IMAGE_ADDRESS 0u

extern uint32_t test_platform_counter_ticks;
extern uint32_t test_platform_counter_hz;
extern uint32_t test_platform_counter_starts;

static inline void platform_counter_start(void) {
    ++test_platform_counter_starts;
}

static inline uint32_t platform_counter_read(void) {
    return test_platform_counter_ticks;
}

static inline uint32_t platform_counter_hz(void) {
    return test_platform_counter_hz;
}

static inline uint32_t platform_irq_save(void) {
    return 0u;
}

static inline void platform_irq_restore(uint32_t state) {
    (void)state;
}

static inline void platform_fence(void) {
}

#endif
