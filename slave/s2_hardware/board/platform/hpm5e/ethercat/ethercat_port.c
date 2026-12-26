#include "async_context.h"
#include "ethercat_platform.h"
#include "ethercat_ssc_port.h"
#include "hpm_clock_drv.h"
#include "hpm_esc_drv.h"
#include "hpm_gpio_drv.h"
#include "hpm_gpiom_drv.h"
#include "hpm_iomux.h"
#include "hpm_soc.h"
#include "platform.h"
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

extern unsigned char aEepromData[2048];

static bool failed;

bool ethercat_port_ok(void) {
    return !failed;
}

void HW_EscRead(MEM_ADDR *data, UINT16 address, UINT16 length) {
    if (failed || !data || !length) {
        if (data && length)
            memset(data, 0, length);
        return;
    }
    uintptr_t base = (uintptr_t)HPM_ESC_BASE + (uintptr_t)address;
    platform_fence();
    if (length == 2u && (address & 1u) == 0u) {
        const uint16_t value = *(const volatile uint16_t *)base;
        memcpy(data, &value, sizeof(value));
    } else if (length == 4u && (address & 3u) == 0u) {
        const uint32_t value = *(const volatile uint32_t *)base;
        memcpy(data, &value, sizeof(value));
    } else {
        uint8_t *dst = (uint8_t *)data;
        UINT16 rem = length;
        while (rem > 0u && (base & 3u) != 0u) {
            *dst++ = *(const volatile uint8_t *)base++;
            --rem;
        }
        while (rem >= 4u) {
            const uint32_t word_val = *(const volatile uint32_t *)base;
            memcpy(dst, &word_val, sizeof(word_val));
            dst += 4u;
            base += 4u;
            rem -= 4u;
        }
        while (rem > 0u) {
            *dst++ = *(const volatile uint8_t *)base++;
            --rem;
        }
    }
    platform_fence();
}

void HW_EscWrite(MEM_ADDR *data, UINT16 address, UINT16 length) {
    if (failed || !data || !length)
        return;
    uintptr_t base = (uintptr_t)HPM_ESC_BASE + (uintptr_t)address;
    platform_fence();
    if (length == 2u && (address & 1u) == 0u) {
        uint16_t value = 0u;
        memcpy(&value, data, sizeof(value));
        *(volatile uint16_t *)base = value;
    } else if (length == 4u && (address & 3u) == 0u) {
        uint32_t value = 0u;
        memcpy(&value, data, sizeof(value));
        *(volatile uint32_t *)base = value;
    } else {
        const uint8_t *src = (const uint8_t *)data;
        UINT16 rem = length;
        while (rem > 0u && (base & 3u) != 0u) {
            *(volatile uint8_t *)base++ = *src++;
            --rem;
        }
        while (rem >= 4u) {
            uint32_t word_val = 0u;
            memcpy(&word_val, src, sizeof(word_val));
            *(volatile uint32_t *)base = word_val;
            src += 4u;
            base += 4u;
            rem -= 4u;
        }
        while (rem > 0u) {
            *(volatile uint8_t *)base++ = *src++;
            --rem;
        }
    }
    platform_fence();
}

UINT16 HW_GetALEventRegister(void) {
    UINT16 event = 0u;
    HW_EscReadWord(event, 0x0220u);
    return event;
}

static bool serve_eeprom_reload_window(uint32_t byte_addr) {
    if (byte_addr > sizeof(aEepromData) - 8u)
        return false;
    uint64_t chunk = 0u;
    memcpy(&chunk, aEepromData + byte_addr, sizeof(chunk));
    esc_write_eeprom_data(HPM_ESC, chunk);
    return true;
}

UINT16 HW_EepromReload(void) {
    if (failed)
        return 1u;
    const uint32_t byte_addr = esc_get_eeprom_byte_address(HPM_ESC);
    return serve_eeprom_reload_window(byte_addr) ? 0u : 1u;
}

static void init_esc_pins(void) {
    HPM_IOC->PAD[IOC_PAD_PA30].FUNC_CTL = IOC_PA30_FUNC_CTL_ESC0_MDIO;
    HPM_IOC->PAD[IOC_PAD_PA31].FUNC_CTL = IOC_PA31_FUNC_CTL_ESC0_MDC;

    HPM_IOC->PAD[IOC_PAD_PB30].FUNC_CTL = IOC_PB30_FUNC_CTL_ESC0_CTR_7;
    HPM_IOC->PAD[IOC_PAD_PB31].FUNC_CTL = IOC_PB31_FUNC_CTL_ESC0_CTR_8;

    HPM_IOC->PAD[IOC_PAD_PV00].FUNC_CTL = IOC_PV00_FUNC_CTL_ESC0_P0_RXDV;
    HPM_IOC->PAD[IOC_PAD_PV01].FUNC_CTL = IOC_PV01_FUNC_CTL_ESC0_P0_RXD_0;
    HPM_IOC->PAD[IOC_PAD_PV02].FUNC_CTL = IOC_PV02_FUNC_CTL_ESC0_P0_RXD_1;
    HPM_IOC->PAD[IOC_PAD_PV03].FUNC_CTL = IOC_PV03_FUNC_CTL_ESC0_P0_RXD_2;
    HPM_IOC->PAD[IOC_PAD_PV04].FUNC_CTL = IOC_PV04_FUNC_CTL_ESC0_P0_RXD_3;
    HPM_IOC->PAD[IOC_PAD_PV05].FUNC_CTL = IOC_PV05_FUNC_CTL_ESC0_P0_RXCK;
    HPM_IOC->PAD[IOC_PAD_PV06].FUNC_CTL = IOC_PV06_FUNC_CTL_ESC0_P0_TXCK;
    HPM_IOC->PAD[IOC_PAD_PV07].FUNC_CTL = IOC_PV07_FUNC_CTL_ESC0_P0_TXD_0;
    HPM_IOC->PAD[IOC_PAD_PV08].FUNC_CTL = IOC_PV08_FUNC_CTL_ESC0_P0_TXD_1;
    HPM_IOC->PAD[IOC_PAD_PV09].FUNC_CTL = IOC_PV09_FUNC_CTL_ESC0_P0_TXD_2;
    HPM_IOC->PAD[IOC_PAD_PV10].FUNC_CTL = IOC_PV10_FUNC_CTL_ESC0_P0_TXD_3;
    HPM_IOC->PAD[IOC_PAD_PV11].FUNC_CTL = IOC_PV11_FUNC_CTL_ESC0_P0_TXEN;
    HPM_IOC->PAD[IOC_PAD_PV15].FUNC_CTL = IOC_PV15_FUNC_CTL_ESC0_P0_RXER;

    HPM_IOC->PAD[IOC_PAD_PW00].FUNC_CTL = IOC_PW00_FUNC_CTL_ESC0_P1_RXDV;
    HPM_IOC->PAD[IOC_PAD_PW01].FUNC_CTL = IOC_PW01_FUNC_CTL_ESC0_P1_RXD_0;
    HPM_IOC->PAD[IOC_PAD_PW02].FUNC_CTL = IOC_PW02_FUNC_CTL_ESC0_P1_RXD_1;
    HPM_IOC->PAD[IOC_PAD_PW03].FUNC_CTL = IOC_PW03_FUNC_CTL_ESC0_P1_RXD_2;
    HPM_IOC->PAD[IOC_PAD_PW04].FUNC_CTL = IOC_PW04_FUNC_CTL_ESC0_P1_RXD_3;
    HPM_IOC->PAD[IOC_PAD_PW05].FUNC_CTL = IOC_PW05_FUNC_CTL_ESC0_P1_RXCK;
    HPM_IOC->PAD[IOC_PAD_PW06].FUNC_CTL = IOC_PW06_FUNC_CTL_ESC0_P1_TXCK;
    HPM_IOC->PAD[IOC_PAD_PW07].FUNC_CTL = IOC_PW07_FUNC_CTL_ESC0_P1_TXD_0;
    HPM_IOC->PAD[IOC_PAD_PW08].FUNC_CTL = IOC_PW08_FUNC_CTL_ESC0_P1_TXD_1;
    HPM_IOC->PAD[IOC_PAD_PW09].FUNC_CTL = IOC_PW09_FUNC_CTL_ESC0_P1_TXD_2;
    HPM_IOC->PAD[IOC_PAD_PW10].FUNC_CTL = IOC_PW10_FUNC_CTL_ESC0_P1_TXD_3;
    HPM_IOC->PAD[IOC_PAD_PW11].FUNC_CTL = IOC_PW11_FUNC_CTL_ESC0_P1_TXEN;
    HPM_IOC->PAD[IOC_PAD_PW15].FUNC_CTL = IOC_PW15_FUNC_CTL_ESC0_P1_RXER;

    HPM_IOC->PAD[IOC_PAD_PW20].FUNC_CTL = IOC_PW20_FUNC_CTL_ESC0_REFCK;
    HPM_IOC->PAD[IOC_PAD_PW21].FUNC_CTL = IOC_PW21_FUNC_CTL_ESC0_REFCK;

    gpiom_set_pin_controller(HPM_GPIOM, GPIOM_ASSIGN_GPIOV, 12u, gpiom_soc_gpio0);
    gpiom_set_pin_controller(HPM_GPIOM, GPIOM_ASSIGN_GPIOW, 12u, gpiom_soc_gpio0);
    gpio_write_pin(HPM_GPIO0, GPIO_DO_GPIOV, 12u, 0u);
    gpio_write_pin(HPM_GPIO0, GPIO_DO_GPIOW, 12u, 0u);
    HPM_IOC->PAD[IOC_PAD_PV12].FUNC_CTL = IOC_PV12_FUNC_CTL_GPIO_V_12;
    HPM_IOC->PAD[IOC_PAD_PW12].FUNC_CTL = IOC_PW12_FUNC_CTL_GPIO_W_12;
    gpio_set_pin_output(HPM_GPIO0, GPIO_OE_GPIOV, 12u);
    gpio_set_pin_output(HPM_GPIO0, GPIO_OE_GPIOW, 12u);
}

bool ethercat_port_init(void) {
    failed = false;

    clock_set_source_divider(clock_esc0, clk_src_pll1_clk0, 4u);
    clock_add_to_group(clock_esc0, 0u);
    init_esc_pins();

    esc_eeprom_clock_config_t cfg = {
        .eeprom_emulation = true,
        .eeprom_size_over_16kbit = false,
        .core_clock_en = true,
        .phy_refclk_en = true,
    };
    esc_config_eeprom_and_clock(HPM_ESC, &cfg);
    HPM_ESC->GPR_CFG0 |= ESC_GPR_CFG0_PORT2_DIS_MASK;
    HPM_ESC->PHY_CFG0 =
        (HPM_ESC->PHY_CFG0 & ~(ESC_PHY_CFG0_PORT0_RMII_EN_MASK | ESC_PHY_CFG0_PORT1_RMII_EN_MASK |
                               ESC_PHY_CFG0_PORT2_RMII_EN_MASK)) |
        ESC_PHY_CFG0_MAC_SPEED_MASK;
    esc_set_phy_offset(HPM_ESC, 1u);
    esc_config_nmii_link_source(HPM_ESC, false, false, false);
    esc_config_ctrl_signal_function(
        HPM_ESC, ESC_IO_CFG_CTR7, esc_ctrl_signal_func_alt_led_err, false);
    esc_config_ctrl_signal_function(
        HPM_ESC, ESC_IO_CFG_CTR8, esc_ctrl_signal_func_alt_led_run, false);

    async_context_delay(ethercat_platform_now_us(), 20000u);
    gpio_write_pin(HPM_GPIO0, GPIO_DO_GPIOV, 12u, 1u);
    gpio_write_pin(HPM_GPIO0, GPIO_DO_GPIOW, 12u, 1u);
    async_context_delay(ethercat_platform_now_us(), 50000u);

    const uint32_t started = ethercat_platform_now_us();
    while ((HPM_ESC->ESC_DL_STAT & ESC_ESC_DL_STAT_EPLC_MASK) == 0u) {
        const uint8_t cmd = esc_get_eeprom_cmd(HPM_ESC);
        if (cmd == esc_eeprom_read_cmd || cmd == esc_eeprom_reload_cmd) {
            const bool ok = serve_eeprom_reload_window(esc_get_eeprom_byte_address(HPM_ESC));
            esc_eeprom_emulation_ack(HPM_ESC, (esc_eeprom_cmd_t)cmd, !ok, false);
        } else if (cmd == esc_eeprom_write_cmd) {
            esc_eeprom_emulation_ack(HPM_ESC, esc_eeprom_write_cmd, true, false);
        }
        if ((uint32_t)(ethercat_platform_now_us() - started) >= 250000u) {
            failed = true;
            return false;
        }
        async_context_delay(ethercat_platform_now_us(), 100u);
    }

    const uint8_t esc_type = HPM_ESC->TYPE;
    if (esc_type == 0u || esc_type == 0xffu) {
        failed = true;
        return false;
    }
    return true;
}
