#include "drv8353.h"
#include "gate_driver.h"
#include "gpio.h"
#include "platform.h"

typedef enum {
    DRIVER_SLEEP,
    DRIVER_WAKE,
    DRIVER_WRITE,
    DRIVER_VERIFY,
    DRIVER_IDLE,
    DRIVER_CONTROL_WRITE,
    DRIVER_CONTROL_VERIFY,
    DRIVER_STATUS_FIRST,
    DRIVER_STATUS_SECOND,
    DRIVER_FAILED
} DriverPhase;

static GateDriverConfig configuration;
static DriverPhase phase;
static volatile bool requested, enabled, configured, failed;
static bool started, waiting;
static uint8_t cursor;
static uint16_t transmit, receive, control, faults[2];
static uint32_t changed_us, polled_us;
static const uint8_t registers[] = {3, 2, 4, 5, 6, 7};

static uint16_t setting(uint8_t address) {
    switch (address) {
    case 2:
        return drv8353_config.control | 5u;
    case 3:
        return (drv8353_config.high_side & 0xffu) | 0x300u;
    case 4:
        return drv8353_config.low_side;
    case 5:
        return drv8353_config.overcurrent;
    case 6:
        return drv8353_config.amplifier;
    default:
        return 0;
    }
}

static uint16_t mask(uint8_t address) {
    return address == 2u ? 0x7feu : address == 7u ? 1u : 0x7ffu;
}

static void fail(uint32_t now_us) {
    gpio_write(configuration.port, configuration.pin, false);
    spi_cancel();
    enabled = configured = waiting = false;
    failed = true;
    phase = DRIVER_FAILED;
    changed_us = now_us;
}

static bool submit(uint8_t address, bool read, uint16_t value, uint32_t now_us) {
    transmit = (uint16_t)((read ? 0x8000u : 0u) | ((uint16_t)address << 11u) | (value & 0x7ffu));
    receive = 0;
    waiting = spi_submit(&transmit, &receive, 1, now_us, 5000u);
    if (!waiting)
        fail(now_us);
    return waiting;
}

bool gate_driver_start(const GateDriverConfig *config) {
    started = configured = enabled = failed = requested = waiting = false;
    if (!config || !config->enable_high || !gpio_output_start(config->port, config->pin, false) ||
        (drv8353_config.control & ~0x7feu) || (drv8353_config.high_side & ~0xffu) ||
        (drv8353_config.low_side & ~0x7ffu) || (drv8353_config.overcurrent & ~0x7ffu) ||
        (drv8353_config.amplifier & ~0x7ffu))
        return false;
    configuration = *config;
    phase = DRIVER_SLEEP;
    changed_us = polled_us = 0;
    faults[0] = faults[1] = 0;
    started = true;
    return true;
}

PLATFORM_RAMFUNC bool gate_driver_set_enabled(bool value) {
    requested = value;
    return value && configured && enabled && !failed;
}

bool gate_driver_ready(void) {
    return configured && !failed;
}

PLATFORM_RAMFUNC bool gate_driver_fault(void) {
    return failed;
}

void gate_driver_service(uint32_t now_us) {
    if (!started)
        return;
    spi_service(now_us);
    if (phase == DRIVER_FAILED) {
        if (requested || now_us - changed_us < 100000u)
            return;
        phase = DRIVER_SLEEP;
    }
    if (phase == DRIVER_SLEEP) {
        if (!spi_open(&drv8353_config.spi)) {
            fail(now_us);
            return;
        }
        gpio_write(configuration.port, configuration.pin, true);
        changed_us = now_us;
        phase = DRIVER_WAKE;
        return;
    }
    if (phase == DRIVER_WAKE) {
        if (now_us - changed_us < 2000u)
            return;
        cursor = 0;
        phase = DRIVER_WRITE;
    }
    if (waiting) {
        const IoTransfer *transfer = spi_transfer();
        if (transfer->status == IO_PENDING)
            return;
        waiting = false;
        if (transfer->status != IO_COMPLETE) {
            fail(now_us);
            return;
        }
        switch (phase) {
        case DRIVER_WRITE:
            if (++cursor == sizeof(registers)) {
                cursor = 0;
                phase = DRIVER_VERIFY;
            }
            break;
        case DRIVER_VERIFY: {
            const uint8_t address = registers[cursor];
            if (((receive ^ setting(address)) & mask(address)) != 0u) {
                fail(now_us);
                return;
            }
            if (++cursor == sizeof(registers)) {
                configured = true;
                failed = false;
                enabled = false;
                phase = DRIVER_IDLE;
                polled_us = now_us;
            }
            break;
        }
        case DRIVER_CONTROL_WRITE:
            phase = DRIVER_CONTROL_VERIFY;
            break;
        case DRIVER_CONTROL_VERIFY:
            if (((receive ^ control) & 0x7feu) != 0u) {
                fail(now_us);
                return;
            }
            enabled = (control & 4u) == 0;
            phase = DRIVER_IDLE;
            break;
        case DRIVER_STATUS_FIRST:
            faults[0] = receive & 0x7ffu;
            phase = DRIVER_STATUS_SECOND;
            break;
        case DRIVER_STATUS_SECOND:
            faults[1] = receive & 0x7ffu;
            if (faults[0] & 0x400u) {
                fail(now_us);
                return;
            }
            phase = DRIVER_IDLE;
            polled_us = now_us;
            break;
        default:
            fail(now_us);
            return;
        }
        return;
    }
    if (phase == DRIVER_IDLE) {
        if (requested != enabled) {
            control = drv8353_config.control | (requested ? 0u : 5u);
            phase = DRIVER_CONTROL_WRITE;
        } else if (now_us - polled_us >= 10000u)
            phase = DRIVER_STATUS_FIRST;
        else
            return;
    }
    switch (phase) {
    case DRIVER_WRITE:
        submit(registers[cursor], false, setting(registers[cursor]), now_us);
        break;
    case DRIVER_VERIFY:
        submit(registers[cursor], true, 0, now_us);
        break;
    case DRIVER_CONTROL_WRITE:
        submit(2, false, control, now_us);
        break;
    case DRIVER_CONTROL_VERIFY:
        submit(2, true, 0, now_us);
        break;
    case DRIVER_STATUS_FIRST:
        submit(0, true, 0, now_us);
        break;
    case DRIVER_STATUS_SECOND:
        submit(1, true, 0, now_us);
        break;
    default:
        break;
    }
}
