#include "stm32h7xx_hal.h"

#include <stdbool.h>
#include "async_context.h"
#include "ethercat_platform.h"
#include "qspi.h"
#include "ethercat_ssc_port.h"
#include "ethercat_protocol.h"
#include "esc.h"
#include <string.h>
static bool failed;

bool ethercat_port_ok(void) {
    return !failed;
}

static bool transfer(uint16_t address, uint8_t *data, unsigned length, bool write) {
    if (failed)
        return false;
    while (length) {
        unsigned count = length > 64 ? 64 : length;
        unsigned padding = write ? 0u : (address & 3u);
        uint8_t buffer[67];

        uint16_t bus_address = (uint16_t)(address | 0x4000u);
        QspiCommand command = {.instruction = write ? 2u : 0x0bu,
                               .address_bytes = write ? 2u : 3u,
                               .address =
                                   write ? bus_address : ((uint32_t)bus_address << 8) | count,
                               .dummy_cycles = write ? 0u : 8u,
                               .write = write};
        const uint32_t started = ethercat_platform_now_us();
        while (!qspi_submit(
            &command, write ? data : buffer, count + padding, ethercat_platform_now_us(), 2000u)) {
            if ((uint32_t)(ethercat_platform_now_us() - started) >= 2000u) {
                failed = true;
                break;
            }
            async_context_yield();
        }
        if (!failed) {
            async_context_wait(qspi_transfer());
            failed = qspi_transfer()->status != IO_COMPLETE;
        }
        if (failed) {
            qspi_cancel();
            ETHERCAT_SHARED_STATUS->operational = 0;
            ETHERCAT_SHARED_STATUS->transport_fault = 1;
            async_context_fail();
        }
        if (!write)
            memcpy(data, buffer + padding, count);
        data += count;
        address = (uint16_t)(address + count);
        length -= count;
    }
    return true;
}

void HW_EscRead(MEM_ADDR *data, UINT16 address, UINT16 length) {
    if (!transfer(address, (uint8_t *)data, length, false))
        memset(data, 0, length);
}

void HW_EscWrite(MEM_ADDR *data, UINT16 address, UINT16 length) {
    (void)transfer(address, (uint8_t *)data, length, true);
}

UINT16 HW_GetALEventRegister(void) {
    UINT16 event = 0;
    HW_EscReadWord(event, 0x220);
    return event;
}

UINT16 HW_EepromReload(void) {
    return 1;
}

static void pins(GPIO_TypeDef *port, uint32_t mask, uint32_t af) {
    GPIO_InitTypeDef config = {.Pin = mask,
                               .Mode = GPIO_MODE_AF_PP,
                               .Pull = GPIO_PULLUP,
                               .Speed = GPIO_SPEED_FREQ_VERY_HIGH,
                               .Alternate = af};
    HAL_GPIO_Init(port, &config);
}

bool ethercat_port_init(void) {
    __HAL_RCC_GPIOB_CLK_ENABLE();
    __HAL_RCC_GPIOC_CLK_ENABLE();
    __HAL_RCC_GPIOE_CLK_ENABLE();
    __HAL_RCC_GPIOH_CLK_ENABLE();
    GPIO_InitTypeDef reset = {.Pin = GPIO_PIN_0,
                              .Mode = GPIO_MODE_OUTPUT_PP,
                              .Pull = GPIO_NOPULL,
                              .Speed = GPIO_SPEED_FREQ_LOW};
    HAL_GPIO_WritePin(GPIOE, GPIO_PIN_0, GPIO_PIN_RESET);
    HAL_GPIO_Init(GPIOE, &reset);

    GPIO_InitTypeDef eeprom = {.Pin = GPIO_PIN_8,
                               .Mode = GPIO_MODE_OUTPUT_PP,
                               .Pull = GPIO_NOPULL,
                               .Speed = GPIO_SPEED_FREQ_LOW};
    HAL_GPIO_WritePin(GPIOH, GPIO_PIN_8, GPIO_PIN_RESET);
    HAL_GPIO_Init(GPIOH, &eeprom);
    pins(GPIOC, GPIO_PIN_9, GPIO_AF0_MCO);
    HAL_RCC_MCOConfig(RCC_MCO2, RCC_MCO2SOURCE_HSE, RCC_MCODIV_1);
    pins(GPIOC, GPIO_PIN_11, GPIO_AF9_QUADSPI);
    pins(GPIOB, GPIO_PIN_2, GPIO_AF9_QUADSPI);
    pins(GPIOE, GPIO_PIN_7 | GPIO_PIN_8 | GPIO_PIN_9 | GPIO_PIN_10, GPIO_AF10_QUADSPI);
    RCC_PeriphCLKInitTypeDef clock = {.PeriphClockSelection = RCC_PERIPHCLK_QSPI,
                                      .QspiClockSelection = RCC_QSPICLKSOURCE_D1HCLK};
    if (HAL_RCCEx_PeriphCLKConfig(&clock) != HAL_OK)
        return false;
    failed = false;
    if (!qspi_open(19u))
        return false;
    async_context_delay(ethercat_platform_now_us(), 20000u);
    HAL_GPIO_WritePin(GPIOE, GPIO_PIN_0, GPIO_PIN_SET);
    async_context_delay(ethercat_platform_now_us(), 100000u);

    uint32_t started = ethercat_platform_now_us();
    for (;;) {
        uint32_t pattern = 0;
        HW_EscReadDWord(pattern, 0x3064);
        if (failed)
            return false;
        if (pattern == 0x87654321u)
            break;
        if ((uint32_t)(ethercat_platform_now_us() - started) >= 200000u)
            return false;
        async_context_delay(ethercat_platform_now_us(), 1000u);
    }

    uint16_t eeprom_control = 0;
    HW_EscReadWord(eeprom_control, ESC_EEPROM_CONTROL_OFFSET);
    if (failed || (eeprom_control & 0x0060u) != 0x0060u)
        return false;
    return true;
}
