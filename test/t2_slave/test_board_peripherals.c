#include "board_peripherals.h"
#include <assert.h>
#include <stddef.h>

typedef struct {
    uint32_t DEMCR;
} DebugRegisters;

typedef struct {
    uint32_t CTRL, CYCCNT;
} TraceRegisters;

static DebugRegisters debug;
static TraceRegisters trace;
static uint32_t irq_mask, barriers, waited;

#define __CORTEX_M 33u
#define CoreDebug (&debug)
#define DWT (&trace)
#define DWT_CTRL_CYCCNTENA_Msk 1u
#define CoreDebug_DEMCR_TRCENA_Msk 0x1000000u
#define SystemCoreClock 180000000u
#define __get_PRIMASK() irq_mask
#define __set_PRIMASK(value) (irq_mask = (value))
#define __disable_irq() (irq_mask = 1u)
#define __DSB() (++barriers)
#define __ISB() (++barriers)
#define __DMB() (++barriers)
#define __WFI() (++waited)

#include "cortex_m_port.h"

static uint32_t now_us;
static volatile uint32_t previous_frame;
static bool preempt;

uint32_t board_now_us(void) {
    if (preempt)
        previous_frame = now_us + 1u;
    return now_us;
}

static void check_counter(void) {
    trace.CYCCNT = 1700;
    platform_counter_start();
    assert(trace.CYCCNT == 0 && (trace.CTRL & DWT_CTRL_CYCCNTENA_Msk));
    assert(debug.DEMCR & CoreDebug_DEMCR_TRCENA_Msk);
    trace.CYCCNT = 812;
    platform_counter_start();
    assert(platform_counter_read() == 812 && platform_counter_hz() == SystemCoreClock);
    const uint32_t first = platform_irq_save();
    const uint32_t nested = platform_irq_save();
    assert(first == 0 && nested == 1);
    platform_irq_restore(nested);
    assert(irq_mask);
    platform_irq_restore(first);
    assert(!irq_mask);
    platform_fence();
    platform_wait_for_interrupt();
    assert(waited == 1 && barriers == 5);
}

static void check_timing(void) {
    volatile uint32_t count = 0;
    assert(board_record_frame(&count) == 1 && count == 1);
    count = UINT32_MAX - 1u;
    assert(board_record_frame(&count) == UINT32_MAX);
    assert(board_record_frame(&count) == UINT32_MAX && count == UINT32_MAX);
    previous_frame = UINT32_MAX - 4u;
    now_us = 5u;
    assert(!board_frame_overdue(&previous_frame, 10u));
    now_us++;
    assert(board_frame_overdue(&previous_frame, 10u));
    preempt = true;
    assert(!board_frame_overdue(&previous_frame, 10u));
}

static void check_duty(void) {
    BoardConfig limits = {.duty_min = .05f, .duty_max = .98f};
    float pwm[3] = {limits.duty_min, .5f, limits.duty_max};
    assert(board_duty_limits_valid(&limits));
    assert(board_duty_valid(&limits, pwm));
    assert(!board_duty_valid(&limits, NULL));
    const float invalid[] = {
        NAN, INFINITY, -INFINITY, 0, 1, -1.e-12f, nextafterf(.05f, 0), nextafterf(.98f, 1)};
    for (unsigned i = 0; i < 3; ++i) {
        for (unsigned j = 0; j < sizeof(invalid) / sizeof(*invalid); ++j) {
            pwm[i] = invalid[j];
            assert(!board_duty_valid(&limits, pwm));
        }
        pwm[i] = .5f;
    }
    limits.duty_min = limits.duty_max;
    assert(!board_duty_limits_valid(&limits));
    limits.duty_min = NAN;
    assert(!board_duty_limits_valid(&limits));
    assert(!board_duty_valid(&limits, pwm));
}

static void check_adc_resync(void) {
    volatile uint8_t resync = 0u;
    assert(board_adc_resync_step(false, false, 64u, 16u, &resync, 1u) == BOARD_ADC_SAMPLE);
    assert(resync == 0u);

    assert(board_adc_resync_step(false, true, 50000u, 16u, &resync, 1u) == BOARD_ADC_RESYNC_RESET);
    assert(resync == 1u);

    assert(board_adc_resync_step(false, false, 2u, 16u, &resync, 1u) == BOARD_ADC_RESYNC_RESET);
    assert(resync == 1u);

    assert(board_adc_resync_step(false, false, 64u, 16u, &resync, 1u) == BOARD_ADC_RESYNC_WAIT);
    resync--;
    assert(resync == 0u);

    assert(board_adc_resync_step(false, false, 64u, 16u, &resync, 1u) == BOARD_ADC_SAMPLE);
    assert(resync == 0u);

    assert(board_adc_resync_step(true, true, 50000u, 16u, &resync, 1u) == BOARD_ADC_SAMPLE);
    assert(resync == 0u);

    resync = 1u;
    assert(board_adc_resync_step(true, false, 64u, 16u, &resync, 1u) == BOARD_ADC_RESYNC_FAULT);
    assert(resync == 0u);

    assert(board_adc_resync_step(false, true, 50000u, 0u, &resync, 1u) == BOARD_ADC_RESYNC_RESET);
    assert(resync == 1u);
    assert(board_adc_resync_step(false, false, 1u, 0u, &resync, 1u) == BOARD_ADC_RESYNC_WAIT);
}

int main(void) {
    check_counter();
    check_timing();
    check_duty();
    check_adc_resync();
    return 0;
}
