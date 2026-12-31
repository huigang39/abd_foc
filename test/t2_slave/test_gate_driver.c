#include "drv8353.h"
#include "gate_driver.h"
#include "gpio.h"
#include <assert.h>
#include <stddef.h>
#include <string.h>

const Drv8353Config drv8353_config = {
    .spi =
        {
            .instance = 2u,
            .mode = 1u,
            .alternate = 5u,
            .clock_port = 1u,
            .clock_pin = 12u,
            .input_port = 2u,
            .input_pin = 14u,
            .output_port = 2u,
            .output_pin = 15u,
            .select_port = 1u,
            .select_pin = 11u,
            .divider = 32u,
        },
    .control = 0x000u,
    .high_side = 0x33u,
    .low_side = 0x733u,
    .overcurrent = 0x159u,
    .amplifier = 0x243u,
};

const GateDriverOps *const gate_driver_drivers[] = {
    [GATE_DRIVER_DISCRETE] = &gpio_gate_driver_ops,
    [GATE_DRIVER_DRV8353] = &drv8353_gate_driver_ops,
};
const size_t gate_driver_driver_count =
    sizeof(gate_driver_drivers) / sizeof(gate_driver_drivers[0]);

static uint8_t gpio_port, gpio_pin;
static bool gpio_level;
static uint32_t gpio_starts, gpio_writes;
static SpiConfig opened_spi;
static uint32_t spi_opens;
static uint16_t regs[8];
static IoTransfer transfer;

bool gpio_output_start(uint8_t port, uint8_t pin, bool high) {
    if (port < 1u || port > 8u || pin > 15u)
        return false;
    gpio_port = port;
    gpio_pin = pin;
    gpio_level = high;
    ++gpio_starts;
    return true;
}

void gpio_write(uint8_t port, uint8_t pin, bool high) {
    assert(port == gpio_port && pin == gpio_pin);
    gpio_level = high;
    ++gpio_writes;
}

bool spi_open(const SpiConfig *config) {
    if (!config || config->instance != 2u)
        return false;
    opened_spi = *config;
    ++spi_opens;
    return true;
}

bool spi_submit(
    const uint16_t *tx, uint16_t *rx, size_t words, uint32_t now_us, uint32_t timeout_us) {
    (void)now_us;
    (void)timeout_us;
    assert(words == 1u && tx && rx);
    const uint16_t word = tx[0];
    const bool read = (word & 0x8000u) != 0u;
    const uint8_t addr = (uint8_t)((word >> 11u) & 0x0fu);
    const uint16_t value = word & 0x7ffu;
    assert(addr < 8u);
    if (read) {
        rx[0] = regs[addr];
    } else {
        regs[addr] = value;
        rx[0] = value;
    }
    transfer.status = IO_COMPLETE;
    return true;
}

const IoTransfer *spi_transfer(void) {
    return &transfer;
}

void spi_service(uint32_t now_us) {
    (void)now_us;
}

void spi_cancel(void) {
    transfer.status = IO_IDLE;
}

static void test_discrete_driver(void) {
    const GateDriverConfig low_cfg = {
        .model = GATE_DRIVER_DISCRETE,
        .port = 5u,
        .pin = 1u,
        .enable_high = false,
    };
    assert(gate_driver_start(&low_cfg));
    assert(gate_driver_ready());
    assert(!gate_driver_fault());
    assert(gpio_port == 5u && gpio_pin == 1u && gpio_level);
    assert(gate_driver_set_enabled(true));
    assert(!gpio_level);
    assert(!gate_driver_set_enabled(false));
    assert(gpio_level);

    const GateDriverConfig high_cfg = {
        .model = GATE_DRIVER_DISCRETE,
        .port = 4u,
        .pin = 7u,
        .enable_high = true,
    };
    assert(gate_driver_start(&high_cfg));
    assert(gpio_port == 4u && gpio_pin == 7u && !gpio_level);
    assert(gate_driver_set_enabled(true));
    assert(gpio_level);
}

static void test_drv8353_runtime_switch_and_overrides(void) {
    memset(regs, 0, sizeof(regs));
    spi_opens = 0;
    const GateDriverConfig invalid_level = {
        .model = GATE_DRIVER_DRV8353,
        .port = 5u,
        .pin = 1u,
        .enable_high = false,
    };
    assert(!gate_driver_start(&invalid_level));
    assert(gate_driver_fault());

    const GateDriverConfig invalid_source = {
        .model = GATE_DRIVER_DRV8353,
        .port = 5u,
        .pin = 1u,
        .enable_high = true,
        .source_high_ma = 75u,
    };
    assert(!gate_driver_start(&invalid_source));
    assert(gate_driver_fault());

    const GateDriverConfig cfg = {
        .model = GATE_DRIVER_DRV8353,
        .port = 5u,
        .pin = 2u,
        .enable_high = true,
        .spi_instance = 2u,
        .spi_sck_port = 2u,
        .spi_sck_pin = 13u,
        .spi_nss_port = 2u,
        .spi_nss_pin = 12u,
        .spi_mosi_port = 3u,
        .spi_mosi_pin = 3u,
        .spi_miso_port = 3u,
        .spi_miso_pin = 2u,
        .amp_gain = 20.0f,
        .source_high_ma = 450u,
        .sink_high_ma = 900u,
        .source_low_ma = 300u,
        .sink_low_ma = 600u,
        .deadtime_ns = 200u,
        .vds_mv = 800u,
        .deglitch_us = 4u,
    };
    assert(gate_driver_start(&cfg));
    assert(!gate_driver_ready());
    assert(!gate_driver_fault());
    assert(gpio_port == 5u && gpio_pin == 2u && !gpio_level);

    uint32_t now = 1000u;
    gate_driver_service(now);
    assert(spi_opens == 1u);
    assert(gpio_level);
    assert(opened_spi.clock_port == 2u && opened_spi.clock_pin == 13u);
    assert(opened_spi.select_port == 2u && opened_spi.select_pin == 12u);
    assert(opened_spi.output_port == 3u && opened_spi.output_pin == 3u);
    assert(opened_spi.input_port == 3u && opened_spi.input_pin == 2u);

    now += 2000u;
    for (unsigned step = 0; step < 30u && !gate_driver_ready(); ++step) {
        gate_driver_service(now);
        now += 100u;
    }
    assert(gate_driver_ready());
    assert(!gate_driver_fault());
    assert(regs[3] == 0x377u);
    assert(regs[4] == 0x744u);
    assert(regs[5] == 0x26bu);
    assert((regs[6] & 0xc0u) == (2u << 6u));

    assert(!gate_driver_set_enabled(true));
    for (unsigned step = 0; step < 6u; ++step) {
        gate_driver_service(now);
        now += 100u;
    }
    assert(gate_driver_set_enabled(true));
    assert((regs[2] & 5u) == 0u);

    const GateDriverConfig back_to_discrete = {
        .model = GATE_DRIVER_DISCRETE,
        .port = 5u,
        .pin = 1u,
        .enable_high = false,
    };
    assert(gate_driver_start(&back_to_discrete));
    assert(gate_driver_ready());
    assert(gate_driver_set_enabled(true));
    assert(gpio_port == 5u && gpio_pin == 1u && !gpio_level);
}

int main(void) {
    test_discrete_driver();
    test_drv8353_runtime_switch_and_overrides();
    return 0;
}
