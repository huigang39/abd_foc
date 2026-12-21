#include "parameter_flash.h"
#include "flash_layout.h"
#include "stm32h7xx_hal.h"
#include "platform.h"
#include "platform_ram.h"
#include <string.h>

static void (*resume_control)(void);
#define PARK_REQUEST (*(volatile uint32_t *)0x38000610u)
#define PARK_ACK (*(volatile uint32_t *)0x38000614u)
static volatile bool reading, read_error;
static volatile uintptr_t resume_read;
static volatile uint32_t read_address;
static volatile int erase_result = 1;
static uint32_t park_started;

static bool sector_range(uint32_t address, uint32_t bytes) {
    const uint32_t bank_end = address < 0x08100000u ? 0x08100000u : 0x08200000u;
    return address >= 0x08000000u && address < bank_end && bytes && bytes <= bank_end - address &&
           address % PARAMETER_SECTOR_BYTES == 0 && bytes % PARAMETER_SECTOR_BYTES == 0;
}

static BackupFlashRegion region(unsigned index) {
    const BackupFlashRegion regions[] = {
        {FLASH_PARAMETERS_ADDRESS, FLASH_PARAMETERS_BYTES, 0},
        {FLASH_CALIBRATION_ADDRESS, FLASH_CALIBRATION_BYTES, 0},
        {FLASH_LOG_ADDRESS, FLASH_LOG_BYTES, 0},
    };
    return index < 3 ? regions[index] : (BackupFlashRegion){0};
}

static bool range(void *ctx, uint32_t offset, size_t size) {
    const BackupFlashRegion selected = region((unsigned)(uintptr_t)ctx);
    return sector_range(selected.address, selected.capacity_bytes) &&
           offset <= selected.capacity_bytes && size <= selected.capacity_bytes - offset;
}

static uint32_t read_status(void) {
    return read_address < 0x08100000u ? FLASH->SR1 : FLASH->SR2;
}

static void clear_read_error(uint32_t flags) {
    if (read_address < 0x08100000u)
        FLASH->CCR1 = flags;
    else
        FLASH->CCR2 = flags;
}

bool parameter_flash_nmi(void) {
    if (reading && (read_status() & FLASH_SR_DBECCERR)) {
        read_error = true;
        clear_read_error(FLASH_CCR_CLR_DBECCERR);
        __DSB();
        return true;
    }
    return false;
}

bool parameter_flash_fault(uint32_t *frame) {
    if (reading && (read_status() & FLASH_SR_DBECCERR) &&
        (SCB->CFSR & (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk)) ==
            (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk) &&
        SCB->BFAR == read_address && frame[6] < resume_read && frame[6] + 4 >= resume_read) {
        read_error = true;
        clear_read_error(FLASH_CCR_CLR_DBECCERR);
        SCB->CFSR = SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk;
        SCB->HFSR = SCB_HFSR_FORCED_Msk;
        frame[6] = (uint32_t)resume_read;
        __DSB();
        return true;
    }
    return false;
}

static bool read_flash_bytes(uint32_t start_address, void *destination, size_t size) {
    if (erase_result == 0)
        return false;
    uint8_t *out = destination;
    read_error = false;
    while (size) {
        const uint32_t address = start_address & ~3u;
        uint32_t word = 0, continuation;
        read_address = address;
        reading = true;
        __DMB();

        __asm volatile(
            "adr %[next], 1f\n str %[next], [%[resume]]\n dsb\n ldr %[value], [%[address]]\n 1:"
            : [value] "+&r"(word), [next] "=&r"(continuation)
            : [address] "r"(address), [resume] "r"(&resume_read)
            : "memory");
        __DMB();
        reading = false;
        if (read_error)
            return false;
        if (read_status() & FLASH_SR_SNECCERR)
            clear_read_error(FLASH_CCR_CLR_SNECCERR);
        const unsigned start = start_address & 3u;
        unsigned count = 4u - start;
        if (count > size)
            count = (unsigned)size;
        for (unsigned i = 0; i < count; ++i)
            out[i] = (uint8_t)(word >> (8u * (start + i)));
        out += count;
        start_address += count;
        size -= count;
    }
    return true;
}

static bool read_flash(void *ctx, uint32_t offset, void *destination, size_t size) {
    return range(ctx, offset, size) &&
           read_flash_bytes(region((unsigned)(uintptr_t)ctx).address + offset, destination, size);
}

static bool backup_region(void *ctx, unsigned index, BackupFlashRegion *usage) {
    (void)ctx;
    if (index >= 3 || !usage)
        return false;
    *usage = region(index);
    if (!usage->capacity_bytes)
        return true;
    if (index == 0 || !sector_range(usage->address, usage->capacity_bytes)) {
        usage->written_bytes = UINT32_MAX;
        return true;
    }
    for (uint32_t offset = 0; offset < usage->capacity_bytes; offset += 32) {
        uint8_t word[32];
        if (!read_flash_bytes(usage->address + offset, word, sizeof(word))) {
            usage->written_bytes = UINT32_MAX;
            return true;
        }
        for (unsigned i = 0; i < sizeof(word); ++i)
            if (word[i] != 255) {
                usage->written_bytes += sizeof(word);
                break;
            }
    }
    return true;
}

static int acquire(void *ctx) {
    (void)ctx;
#include "composition/parameter_flash_park_core.inc"
}

static void release(void *ctx) {
    (void)ctx;
    __DMB();
    PARK_REQUEST = 0;
}

__attribute__((section(".ramfunc"), noinline)) static bool
flash_operation(uint32_t address, const uint32_t *words, uint32_t timeout_cycles) {
    volatile uint32_t *status = address < 0x08100000u ? &FLASH->SR1 : &FLASH->SR2;
    volatile uint32_t *control = address < 0x08100000u ? &FLASH->CR1 : &FLASH->CR2;
    volatile uint32_t *clear = address < 0x08100000u ? &FLASH->CCR1 : &FLASH->CCR2;
    const uint32_t errors = address < 0x08100000u ? FLASH_FLAG_ALL_ERRORS_BANK1
                                                  : FLASH_FLAG_ALL_ERRORS_BANK2 & 0x7fffffffu;
    const uint32_t base = address < 0x08100000u ? 0x08000000u : 0x08100000u;
    if (*status & (FLASH_SR_QW | FLASH_SR_BSY))
        return false;
    (*clear) = errors | FLASH_SR_EOP;
    if (words) {
        (*control) |= FLASH_CR_PG;
        __ISB();
        __DSB();
        volatile uint32_t *destination = (volatile uint32_t *)(uintptr_t)address;
        for (unsigned i = 0; i < 8; ++i)
            destination[i] = words[i];
    } else {
        (*control) &= ~(FLASH_CR_PSIZE | FLASH_CR_SNB);
        (*control) |= FLASH_CR_SER | FLASH_VOLTAGE_RANGE_3 |
                      (((address - base) / PARAMETER_SECTOR_BYTES) << FLASH_CR_SNB_Pos) |
                      FLASH_CR_START;
    }
    __ISB();
    __DSB();
    const uint32_t started = DWT->CYCCNT;
    bool timeout = false;
    while ((*status) & (FLASH_SR_QW | FLASH_SR_BSY)) {
        if ((uint32_t)(DWT->CYCCNT - started) < timeout_cycles)
            IWDG1->KR = 0xaaaau;
        else
            timeout = true;
    }
    (*control) &= ~(FLASH_CR_PG | FLASH_CR_SER | FLASH_CR_SNB);
    __DSB();
    __ISB();
    return !timeout && !((*status) & errors);
}

static void invalidate(uint32_t address, uint32_t bytes) {
#if __CORTEX_M == 7U
    SCB_InvalidateDCache_by_Addr((uint32_t *)(uintptr_t)address, (int32_t)bytes);
#else
    (void)address;
    (void)bytes;
#endif
}

static bool flash_write(uint32_t address, const uint32_t *words) {
    if (HAL_FLASH_Unlock() != HAL_OK)
        return false;
    platform_counter_start();
    const uint32_t primask = __get_PRIMASK();
    __disable_irq();
    const bool result = flash_operation(address, words, SystemCoreClock * 4u);
    (void)HAL_FLASH_Lock();
    invalidate(address, words ? 32 : PARAMETER_SECTOR_BYTES);
    if (resume_control)
        resume_control();
    __set_PRIMASK(primask);
    return result;
}

static bool program(void *ctx, uint32_t offset, const uint8_t word[32]) {
    if (!range(ctx, offset, 32) || offset % 32 || erase_result == 0)
        return false;
    uint32_t aligned[8];
    memcpy(aligned, word, 32);
    return flash_write(region((unsigned)(uintptr_t)ctx).address + offset, aligned);
}

static bool erase(void *ctx, unsigned sector) {
    if (sector != 0 || !range(ctx, 0, PARAMETER_SECTOR_BYTES) || erase_result == 0)
        return false;
    const BackupFlashRegion selected = region((unsigned)(uintptr_t)ctx);
    for (uint32_t off = 0; off < selected.capacity_bytes; off += PARAMETER_SECTOR_BYTES) {
        if (!flash_write(selected.address + off, NULL)) {
            erase_result = -1;
            return false;
        }
    }
    erase_result = 1;
    return true;
}

static int poll(void *ctx) {
    (void)ctx;

    return erase_result;
}

static bool select_region(void *ctx, unsigned index, ParameterStorage *storage) {
    (void)ctx;
    if (!storage || index >= 3 || !range((void *)(uintptr_t)index, 0, PARAMETER_SECTOR_BYTES))
        return false;
    *storage = (ParameterStorage){.context = (void *)(uintptr_t)index,
                                  .capacity_bytes = region(index).capacity_bytes,
                                  .slot_bytes = PARAMETER_SLOT_BYTES,
                                  .read = read_flash,
                                  .program = program,
                                  .erase = erase,
                                  .poll = poll,
                                  .acquire = acquire,
                                  .release = release,
                                  .backup_region = index == 0 ? backup_region : NULL,
                                  .select_region = select_region};
    return true;
}

ParameterStorage parameter_flash_storage(void (*resume)(void)) {
    resume_control = resume;
    platform_ram_init();
    PARK_REQUEST = 0;
    PARK_ACK = 0;
    ParameterStorage storage = {.backup_region = backup_region, .select_region = select_region};
    (void)select_region(NULL, 0, &storage);
    return storage;
}
