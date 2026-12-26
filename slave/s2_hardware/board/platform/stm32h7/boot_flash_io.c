#include "boot_flash.h"
#include "boot_flash_io.h"
#include "stm32h7xx_hal.h"
#include <string.h>

typedef struct {
    volatile uint32_t *status, *control, *clear, *key;
    unsigned sector;
} FlashBank;

static uint16_t flash_kib;
static volatile bool reading, read_error;
static volatile uint32_t *read_status, *read_clear;
static volatile uint32_t read_address;
static volatile uintptr_t resume_read;
static uint32_t corrupt_address;
static size_t corrupt_bytes;

unsigned boot_flash_io_core(void) {
    return __CORTEX_M == 7U ? 1u : 2u;
}

bool boot_flash_io_contains(uint32_t address, size_t bytes) {
    BootFlashAddress location;
    return boot_flash_resolve(
        flash_kib, (FLASH->OPTCR & FLASH_OPTCR_SWAP_BANK) != 0, address, bytes, &location);
}

static bool bank_for(uint32_t address, size_t bytes, FlashBank *bank) {
    BootFlashAddress location;
    if (!boot_flash_resolve(
            flash_kib, (FLASH->OPTCR & FLASH_OPTCR_SWAP_BANK) != 0, address, bytes, &location))
        return false;
    *bank =
        location.register_bank == 1
            ? (FlashBank){&FLASH->SR1, &FLASH->CR1, &FLASH->CCR1, &FLASH->KEYR1, location.sector}
            : (FlashBank){&FLASH->SR2, &FLASH->CR2, &FLASH->CCR2, &FLASH->KEYR2, location.sector};
    return true;
}

bool boot_flash_io_initialize(void) {
    flash_kib = *(const volatile uint16_t *)FLASHSIZE_BASE;
    if ((flash_kib != 1024 && flash_kib != 2048) || !SystemCoreClock ||
        SystemCoreClock > 480000000u)
        return false;
#if __CORTEX_M == 7U
    SCB->ITCMCR |= SCB_ITCMCR_EN_Msk | SCB_ITCMCR_RMW_Msk;
#endif
#if !defined(__ARMCC_VERSION)
    extern uint8_t _siramfunc[], _sramfunc[], _eramfunc[];
    memcpy(_sramfunc, _siramfunc, (size_t)(_eramfunc - _sramfunc));
#endif
#if __CORTEX_M == 7U
    SCB_InvalidateICache();
#endif
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
#if __CORTEX_M == 7U
    DWT->LAR = 0xC5ACCE55u;
#endif
    DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
    __DSB();
    __ISB();
    return true;
}

static void invalidate(uint32_t address, size_t bytes) {
#if __CORTEX_M == 7U
    const uint32_t start = address & ~31u;
    const size_t length = (bytes + (address - start) + 31u) & ~(size_t)31u;
    SCB_InvalidateDCache_by_Addr((uint32_t *)(uintptr_t)start, (int32_t)length);
#else
    (void)address;
    (void)bytes;
#endif
}

bool boot_flash_nmi(void) {
    if (reading && (*read_status & FLASH_SR_DBECCERR)) {
        read_error = true;
        *read_clear = FLASH_CCR_CLR_DBECCERR;
        __DSB();
        return true;
    }
    return false;
}

bool boot_flash_fault(uint32_t *frame) {
    if (frame && reading && (*read_status & FLASH_SR_DBECCERR) &&
        (SCB->CFSR & (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk)) ==
            (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk) &&
        SCB->BFAR == read_address && frame[6] < resume_read && frame[6] + 4 >= resume_read) {
        read_error = true;
        *read_clear = FLASH_CCR_CLR_DBECCERR;
        SCB->CFSR = SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk;
        SCB->HFSR = SCB_HFSR_FORCED_Msk;
        frame[6] = (uint32_t)resume_read;
        __DSB();
        return true;
    }
    return false;
}

bool boot_flash_io_read(uint32_t address, void *destination, size_t bytes) {
    FlashBank bank;
    corrupt_bytes = 0;
    if (!destination || reading || !bank_for(address, bytes, &bank) ||
        (*bank.status & (FLASH_SR_QW | FLASH_SR_BSY)))
        return false;
    invalidate(address, bytes);
    read_status = bank.status;
    read_clear = bank.clear;
    read_error = false;
    const uint32_t start_address = address;
    const size_t total_bytes = bytes;
    uint8_t *out = destination;
    while (bytes) {
        const uint32_t aligned = address & ~3u;
        uint32_t word = 0, continuation;
        read_address = aligned;
        reading = true;
        __DMB();
        __asm volatile(
            "adr %[next], 1f\n str %[next], [%[resume]]\n dsb\n ldr %[value], [%[address]]\n 1:"
            : [value] "+&r"(word), [next] "=&r"(continuation)
            : [address] "r"(aligned), [resume] "r"(&resume_read)
            : "memory");
        __DMB();
        reading = false;
        if (read_error) {
            corrupt_address = start_address;
            corrupt_bytes = total_bytes;
            return false;
        }
        if (*bank.status & FLASH_SR_SNECCERR)
            *bank.clear = FLASH_CCR_CLR_SNECCERR;
        const unsigned start = address & 3u;
        unsigned count = 4u - start;
        if (count > bytes)
            count = (unsigned)bytes;
        for (unsigned i = 0; i < count; ++i)
            out[i] = (uint8_t)(word >> (8u * (start + i)));
        out += count;
        address += count;
        bytes -= count;
    }
    return true;
}

bool boot_flash_io_read_corrupt(uint32_t address, size_t bytes) {
    return bytes && corrupt_bytes == bytes && corrupt_address == address;
}

__attribute__((section(".ramfunc"), noinline)) static bool operate(FlashBank *bank,
                                                                   uint32_t address,
                                                                   const uint32_t *words,
                                                                   uint32_t voltage,
                                                                   uint32_t timeout_cycles) {
    if (*bank->status & (FLASH_SR_QW | FLASH_SR_BSY))
        return false;
    if (*bank->control & FLASH_CR_LOCK) {
        *bank->key = FLASH_KEY1;
        *bank->key = FLASH_KEY2;
    }
    if (*bank->control & FLASH_CR_LOCK)
        return false;
    *bank->clear = FLASH_FLAG_ALL_ERRORS_BANK1 | FLASH_SR_EOP;
    *bank->control &= ~(FLASH_CR_PSIZE | FLASH_CR_SNB | FLASH_CR_SER | FLASH_CR_PG);
    *bank->control |= voltage;
    if (words) {
        *bank->control |= FLASH_CR_PG;
        __DSB();
        __ISB();
        volatile uint32_t *destination = (volatile uint32_t *)(uintptr_t)address;
        for (unsigned i = 0; i < 8; ++i)
            destination[i] = words[i];
    } else {
        *bank->control |= FLASH_CR_SER | (bank->sector << FLASH_CR_SNB_Pos) | FLASH_CR_START;
    }
    __DSB();
    __ISB();
    const uint32_t started = DWT->CYCCNT;
    while (*bank->status & (FLASH_SR_QW | FLASH_SR_BSY)) {
        if ((uint32_t)(DWT->CYCCNT - started) >= timeout_cycles) {
            __DSB();
            SCB->AIRCR = (0x5fau << SCB_AIRCR_VECTKEY_Pos) | (SCB->AIRCR & SCB_AIRCR_PRIGROUP_Msk) |
                         SCB_AIRCR_SYSRESETREQ_Msk;
            __DSB();
            for (;;)
                __NOP();
        }
        IWDG1->KR = 0xaaaau;
        IWDG2->KR = 0xaaaau;
    }
    const bool ok = !(*bank->status & FLASH_FLAG_ALL_ERRORS_BANK1);
    *bank->control &= ~(FLASH_CR_PG | FLASH_CR_SER | FLASH_CR_SNB);
    *bank->control |= FLASH_CR_LOCK;
    __DSB();
    __ISB();
    return ok;
}

static bool write_flash(uint32_t address, const uint32_t *words, uint32_t supply_mv) {
    FlashBank bank;
    const size_t bytes = words ? BOOT_FLASH_WORD_BYTES : BOOT_FLASH_SECTOR_BYTES;
    if (reading || !SystemCoreClock || SystemCoreClock > 480000000u || supply_mv < 1800 ||
        supply_mv > 3600 || address % bytes || !bank_for(address, bytes, &bank))
        return false;
    const uint32_t voltage = supply_mv < 2100   ? FLASH_VOLTAGE_RANGE_1
                             : supply_mv < 2700 ? FLASH_VOLTAGE_RANGE_2
                                                : FLASH_VOLTAGE_RANGE_3;
    const uint32_t mask = __get_PRIMASK();
    __disable_irq();
    const bool result = operate(&bank, address, words, voltage, SystemCoreClock * 4u);
    invalidate(address, bytes);
#if __CORTEX_M == 7U
    SCB_InvalidateICache();
#endif
    __set_PRIMASK(mask);
    return result;
}

bool boot_flash_io_program(uint32_t address, const void *word, uint32_t supply_mv) {
    uint32_t existing[8], aligned[8];
    if (!word || address % BOOT_FLASH_WORD_BYTES ||
        !boot_flash_io_read(address, existing, sizeof(existing)))
        return false;
    for (unsigned i = 0; i < 8; ++i)
        if (existing[i] != UINT32_MAX)
            return false;
    memcpy(aligned, word, sizeof(aligned));
    if (!write_flash(address, aligned, supply_mv) ||
        !boot_flash_io_read(address, existing, sizeof(existing)))
        return false;
    return memcmp(existing, aligned, sizeof(aligned)) == 0;
}

bool boot_flash_io_erase(uint32_t address, uint32_t supply_mv) {
    return write_flash(address, NULL, supply_mv);
}
