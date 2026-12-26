#include "async_context.h"
#include "ethercat_ssc_port.h"
#include "ethercat_application.h"
#include "ethercat_alias.h"
#include "ethercat_platform.h"
#include <stdatomic.h>

extern unsigned char aEepromData[2048];

static void update_image(uint16_t alias) {
    aEepromData[8] = (uint8_t)alias;
    aEepromData[9] = (uint8_t)(alias >> 8);
    aEepromData[14] = ethercat_sii_crc(aEepromData);
}

void ethercat_eeprom_init(void) {
    update_image((uint16_t)ETHERCAT_ALIAS->boot_alias);
}

static bool committed(void) {
    if (ETHERCAT_ALIAS->request != ETHERCAT_ALIAS->response)
        return false;
    atomic_thread_fence(memory_order_seq_cst);
    return !ETHERCAT_ALIAS->uncertain;
}

UINT16 ethercat_eeprom_read(UINT32 word) {
    if (!committed() || (EepromReadSize != 4 && EepromReadSize != 8) ||
        word > (sizeof(aEepromData) - EepromReadSize) / 2)
        return 1;
    update_image((uint16_t)ETHERCAT_ALIAS->saved);
    HW_EscWrite((MEM_ADDR *)(aEepromData + word * 2), ESC_EEPROM_DATA_OFFSET, EepromReadSize);
    return ethercat_port_ok() ? 0 : 1;
}

UINT16 ethercat_eeprom_write(UINT32 word) {

    const unsigned state = nAlStatus & 0x0fu;
    if ((state != 1 && state != 2) || (word != 4 && word != 7) || !committed())
        return 1;
    update_image((uint16_t)ETHERCAT_ALIAS->saved);
    uint8_t data[2];
    HW_EscRead((MEM_ADDR *)data, ESC_EEPROM_DATA_OFFSET, 2);
    if (!ethercat_port_ok())
        return 1;
    if (word == 7)
        return data[0] == aEepromData[14] && data[1] == aEepromData[15] ? 0 : 1;
    const uint16_t alias = (uint16_t)(data[0] | ((uint16_t)data[1] << 8));
    if (alias != ETHERCAT_ALIAS->saved) {
        uint32_t sequence = ETHERCAT_ALIAS->request + 1;
        if (!sequence)
            sequence = 1;
        ETHERCAT_ALIAS->value = alias;
        atomic_thread_fence(memory_order_seq_cst);
        ETHERCAT_ALIAS->request = sequence;
        const uint32_t started = ethercat_platform_now_ms();
        while (ETHERCAT_ALIAS->response != sequence) {
            ethercat_platform_flash_wait();
            async_context_yield();
            if ((uint32_t)(ethercat_platform_now_ms() - started) >= 10000u)
                return 1;
        }
        atomic_thread_fence(memory_order_seq_cst);
        if (ETHERCAT_ALIAS->status != 1 || ETHERCAT_ALIAS->saved != alias)
            return 1;
    }

    update_image(alias);
    return 0;
}
