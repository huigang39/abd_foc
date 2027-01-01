#include "flash_storage.h"
#include "flash_layout.h"
#include "stm32h7xx_hal.h"
#include "platform.h"
#include "platform_ram.h"
#include "shared_memory.h"
#include <string.h>

static void (*resume_control)(void);
#define PARK_REQUEST (*(volatile uint32_t *)STM32_PARK_REQUEST_ADDR)
#define PARK_ACK (*(volatile uint32_t *)STM32_PARK_ACK_ADDR)
static volatile bool reading, read_error;
static volatile uintptr_t probe_start, resume_read;
static volatile uint32_t read_address;

enum {
    FLASH_REGION_COUNT = 3u,
    FLASH_CACHE_LINE_WORDS = 8u
};

static volatile int erase_result[FLASH_REGION_COUNT] = {1, 1, 1};
static uint32_t park_started;

static bool sector_range(uint32_t address, uint32_t bytes) {
    const uint32_t bank_end = address < 0x08100000u ? 0x08100000u : 0x08200000u;
    return address >= 0x08000000u && address < bank_end && bytes && bytes <= bank_end - address &&
           address % FLASH_STORAGE_SECTOR_BYTES == 0 && bytes % FLASH_STORAGE_SECTOR_BYTES == 0;
}

static BackupFlashRegion region(unsigned index) {
    const BackupFlashRegion regions[] = {
        {FLASH_SDO_ADDRESS, FLASH_SDO_BYTES, 0},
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

bool flash_storage_nmi(void) {
    if (reading && (read_status() & FLASH_SR_DBECCERR)) {
        read_error = true;
        clear_read_error(FLASH_CCR_CLR_DBECCERR);
        __DSB();
        return true;
    }
    return false;
}

static void invalidate(uint32_t address, uint32_t bytes) {
#if __CORTEX_M == 7U
    if (!bytes)
        return;
    const uint32_t start = address & ~31u;
    const uint32_t end = (address + bytes + 31u) & ~31u;
    SCB_InvalidateDCache_by_Addr((uint32_t *)(uintptr_t)start, (int32_t)(end - start));
#else
    (void)address;
    (void)bytes;
#endif
}

bool flash_storage_fault(uint32_t *frame) {
    const uint32_t cfsr = SCB->CFSR;
    const bool bus_err = (cfsr & (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_IMPRECISERR_Msk)) != 0u;
    const bool addr_ok =
        !(cfsr & SCB_CFSR_BFARVALID_Msk) || ((SCB->BFAR & ~31u) == (read_address & ~31u));
    const bool ecc_err = (read_status() & FLASH_SR_DBECCERR) != 0u || read_error;
    if (reading && bus_err && addr_ok && ecc_err) {
        read_error = true;
#ifdef FLASH_CCR_CLR_DBECCERR
        clear_read_error(FLASH_CCR_CLR_DBECCERR);
#endif
        SCB->CFSR = SCB_CFSR_PRECISERR_Msk | SCB_CFSR_IMPRECISERR_Msk | SCB_CFSR_BFARVALID_Msk;
        SCB->HFSR = SCB_HFSR_FORCED_Msk;
        invalidate(read_address & ~31u, 32u);
        if (frame && frame[6] >= probe_start && frame[6] <= resume_read)
            frame[6] = (uint32_t)resume_read;
        __DSB();
        return true;
    }
    return false;
}

static bool read_flash_bytes(uint32_t start_address, void *destination, size_t size) {
    invalidate(start_address, (uint32_t)size);
    uint8_t *out = destination;
    while (size) {
        const uint32_t first_word = start_address & ~3u;
        const uint32_t last_word = (start_address + (uint32_t)size - 1u) & ~3u;
        const uint32_t line_end = (first_word | 31u) & ~3u;
        const uint32_t batch_end = last_word < line_end ? last_word : line_end;
        const unsigned word_count = ((batch_end - first_word) >> 2) + 1u;
        uint32_t words[FLASH_CACHE_LINE_WORDS];
        uintptr_t begin_pc = 0u, continuation = 0u;
        const uint32_t irq = platform_irq_save();
        read_error = false;
        read_address = first_word;
        reading = true;
        __DMB();
        for (unsigned i = 0u; i < word_count && !read_error; ++i) {
            const uint32_t address = first_word + 4u * i;
            uint32_t word = 0u;
            read_address = address;
            __asm volatile(
                "adr %[begin], 0f\n"
                "str %[begin], [%[pstart]]\n"
                "adr %[next], 1f\n"
                "str %[next], [%[resume]]\n"
                "dsb\n"
                "0:\n"
                "ldr %[value], [%[address]]\n"
                "dsb\n"
                "isb\n"
                "1:"
                : [value] "+&r"(word), [begin] "=&r"(begin_pc), [next] "=&r"(continuation)
                : [address] "r"(address), [pstart] "r"(&probe_start), [resume] "r"(&resume_read)
                : "memory");
            words[i] = word;
        }
        __DMB();
        reading = false;
        const bool failed = read_error;
        if (!failed && (read_status() & FLASH_SR_SNECCERR))
            clear_read_error(FLASH_CCR_CLR_SNECCERR);
        platform_irq_restore(irq);
        if (failed) {
            invalidate(first_word & ~31u, 32u);
            return false;
        }
        const unsigned byte_offset = start_address & 3u;
        const size_t avail = (size_t)(word_count * 4u - byte_offset);
        const size_t chunk = size < avail ? size : avail;
        memcpy(out, (const uint8_t *)words + byte_offset, chunk);
        out += chunk;
        start_address += (uint32_t)chunk;
        size -= chunk;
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
    for (uint32_t offset = 0; offset < usage->capacity_bytes; offset += 32u) {
        uint32_t word[8];
        if (!read_flash_bytes(usage->address + offset, word, sizeof(word))) {
            usage->written_bytes = UINT32_MAX;
            return true;
        }
        if ((word[0] & word[1] & word[2] & word[3] & word[4] & word[5] & word[6] & word[7]) !=
            UINT32_MAX)
            usage->written_bytes += sizeof(word);
    }
    return true;
}

static int acquire(void *ctx) {
    (void)ctx;
#include "composition/flash_storage_park_core.inc"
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
        (*control) &= ~FLASH_CR_PSIZE;
        (*control) |= FLASH_VOLTAGE_RANGE_3 | FLASH_CR_PG;
        __ISB();
        __DSB();
        volatile uint32_t *destination = (volatile uint32_t *)(uintptr_t)address;
        for (unsigned i = 0; i < 8; ++i)
            destination[i] = words[i];
    } else {
        (*control) &= ~(FLASH_CR_PSIZE | FLASH_CR_SNB);
        (*control) |= FLASH_CR_SER | FLASH_VOLTAGE_RANGE_3 |
                      (((address - base) / FLASH_STORAGE_SECTOR_BYTES) << FLASH_CR_SNB_Pos) |
                      FLASH_CR_START;
    }
    __ISB();
    __DSB();
    const uint32_t started = DWT->CYCCNT;
    bool timeout = false;
    while ((*status) & (FLASH_SR_QW | FLASH_SR_BSY)) {
        if ((uint32_t)(DWT->CYCCNT - started) < timeout_cycles) {
            IWDG1->KR = 0xaaaau;
        } else {
            timeout = true;
            break;
        }
    }
    (*control) &= ~(FLASH_CR_PG | FLASH_CR_SER | FLASH_CR_SNB);
    __DSB();
    __ISB();
    if (timeout)
        NVIC_SystemReset();
    return !((*status) & errors);
}

static bool flash_write(uint32_t address, const uint32_t *words) {
    if (HAL_FLASH_Unlock() != HAL_OK)
        return false;
    platform_counter_start();
    const uint32_t primask = __get_PRIMASK();
    __disable_irq();
    const bool result = flash_operation(address, words, SystemCoreClock * 4u);
    (void)HAL_FLASH_Lock();
    invalidate(address, words ? 32 : FLASH_STORAGE_SECTOR_BYTES);
    if (resume_control)
        resume_control();
    __set_PRIMASK(primask);
    return result;
}

static bool program(void *ctx, uint32_t offset, const uint8_t word[32]) {
    if (!range(ctx, offset, 32) || offset % 32)
        return false;
    uint32_t aligned[8];
    memcpy(aligned, word, 32);
    return flash_write(region((unsigned)(uintptr_t)ctx).address + offset, aligned);
}

static bool erase(void *ctx, unsigned sector) {
    const unsigned idx = (unsigned)(uintptr_t)ctx;
    if (sector != 0 || idx >= FLASH_REGION_COUNT || !range(ctx, 0, FLASH_STORAGE_SECTOR_BYTES))
        return false;
    const BackupFlashRegion selected = region(idx);
    for (uint32_t off = 0; off < selected.capacity_bytes; off += FLASH_STORAGE_SECTOR_BYTES) {
        if (!flash_write(selected.address + off, NULL)) {
            erase_result[idx] = -1;
            return false;
        }
    }
    erase_result[idx] = 1;
    return true;
}

static int poll(void *ctx) {
    const unsigned idx = (unsigned)(uintptr_t)ctx;
    return idx < FLASH_REGION_COUNT ? erase_result[idx] : -1;
}

static bool select_region(void *ctx, unsigned index, FlashStorage *storage) {
    (void)ctx;
    if (!storage || index >= 3 || !range((void *)(uintptr_t)index, 0, FLASH_STORAGE_SECTOR_BYTES))
        return false;
    *storage = (FlashStorage){.context = (void *)(uintptr_t)index,
                              .capacity_bytes = region(index).capacity_bytes,
                              .slot_bytes = FLASH_STORAGE_SLOT_BYTES,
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

FlashStorage flash_storage_open(void (*resume)(void)) {
    resume_control = resume;
    for (unsigned i = 0u; i < FLASH_REGION_COUNT; ++i)
        erase_result[i] = 1;
    platform_ram_init();
    PARK_REQUEST = 0;
    PARK_ACK = 0;
    FlashStorage storage = {.backup_region = backup_region, .select_region = select_region};
    (void)select_region(NULL, 0, &storage);
    return storage;
}
