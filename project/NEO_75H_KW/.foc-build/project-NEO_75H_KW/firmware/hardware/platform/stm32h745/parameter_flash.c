#include "parameter_flash.h"
#include "flash_layout.h"
#include "stm32h7xx_hal.h"
#include "features.h"
#include <string.h>

/* Use the project's parameter sector. Bank 2 erases asynchronously; Bank 1
 * writes execute from RAM with IRQs masked while the drive is disabled. */
#if FLASH_PARAMETERS_ADDRESS < 0x08100000u
#define NV_SR (FLASH->SR1)
#define NV_CCR (FLASH->CCR1)
#else
#define NV_SR (FLASH->SR2)
#define NV_CCR (FLASH->CCR2)
#endif
static void (*resume_control)(void);
#define PARK_REQUEST (*(volatile uint32_t *)0x38000610u)
#define PARK_ACK (*(volatile uint32_t *)0x38000614u)
static volatile bool reading, read_error;
static volatile uintptr_t resume_read;
static volatile uint32_t read_address;
static volatile int erase_result=1;
static uint32_t erase_started, park_started;
static bool range(uint32_t offset, size_t size) {
    return FLASH_PARAMETERS_ADDRESS >= 0x08000000u && FLASH_PARAMETERS_ADDRESS <= 0x081e0000u &&
           FLASH_PARAMETERS_ADDRESS % PARAMETER_SECTOR_BYTES == 0 && FLASH_PARAMETERS_BYTES == PARAMETER_SECTOR_BYTES &&
           offset <= FLASH_PARAMETERS_BYTES && size <= FLASH_PARAMETERS_BYTES-offset;
}
bool parameter_flash_nmi(void) {
    if (reading && (NV_SR & FLASH_SR_DBECCERR)) {
        read_error=true; NV_CCR=FLASH_CCR_CLR_DBECCERR; __DSB(); return true;
    }
    return false;
}
bool parameter_flash_fault(uint32_t *frame) {
    if (reading && (NV_SR & FLASH_SR_DBECCERR) &&
        (SCB->CFSR & (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk)) ==
        (SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk) && SCB->BFAR==read_address &&
        frame[6] < resume_read && frame[6]+4 >= resume_read) {
        read_error=true; NV_CCR=FLASH_CCR_CLR_DBECCERR;
        SCB->CFSR=SCB_CFSR_PRECISERR_Msk | SCB_CFSR_BFARVALID_Msk;
        SCB->HFSR=SCB_HFSR_FORCED_Msk;
        frame[6]=(uint32_t)resume_read; __DSB(); return true;
    }
    return false;
}
static bool read_flash(void *ctx, uint32_t offset, void *destination, size_t size) {
    (void)ctx;
    if (!range(offset,size) || erase_result==0) return false;
    uint8_t *out=destination; read_error=false;
    while (size) {
        const uint32_t address=(FLASH_PARAMETERS_ADDRESS+offset)&~3u;
        uint32_t word=0, continuation;
        read_address=address;
        reading=true; __DMB();
        /* The continuation must be in the same assembly block as the faulting
         * load. C label addresses can be hoisted by GCC to the loop header. */
        __asm volatile("adr %[next], 1f\n str %[next], [%[resume]]\n dsb\n ldr %[value], [%[address]]\n 1:"
            : [value] "+&r" (word), [next] "=&r" (continuation)
            : [address] "r" (address), [resume] "r" (&resume_read) : "memory");
        __DMB(); reading=false;
        if (read_error) return false;
        if (NV_SR & FLASH_SR_SNECCERR) NV_CCR=FLASH_CCR_CLR_SNECCERR;
        const unsigned start=offset&3u;
        unsigned count=4u-start; if (count>size) count=(unsigned)size;
        for (unsigned i=0;i<count;++i) out[i]=(uint8_t)(word >> (8u*(start+i)));
        out+=count; offset+=count; size-=count;
    }
    return true;
}
static int acquire(void *ctx) {
    (void)ctx;
#if ABD_ENABLE_ETHERCAT
    if (!PARK_REQUEST) { park_started=HAL_GetTick(); PARK_REQUEST=1; __DMB(); }
    if (PARK_ACK==1) return 1;
    return (uint32_t)(HAL_GetTick()-park_started)>100u ? -1 : 0;
#else
    (void)park_started;
    return true;
#endif
}
static void release(void *ctx) { (void)ctx; __DMB(); PARK_REQUEST=0; }
#if FLASH_PARAMETERS_ADDRESS < 0x08100000u
/* No flash-resident callees or constants while Bank 1 is busy. Four seconds of
 * bounded maintenance watchdog refresh; a stuck peripheral then resets normally. */
__attribute__((section(".ramfunc"), noinline))
static bool bank1_operation(uint32_t address, const uint32_t *words, uint32_t timeout_cycles) {
    if (FLASH->SR1 & (FLASH_SR_QW | FLASH_SR_BSY)) return false;
    FLASH->CCR1=FLASH_FLAG_ALL_ERRORS_BANK1 | FLASH_FLAG_EOP_BANK1;
    if (words) {
        FLASH->CR1 |= FLASH_CR_PG;
        __ISB(); __DSB();
        volatile uint32_t *destination=(volatile uint32_t *)(uintptr_t)address;
        for (unsigned i=0; i<8; ++i) destination[i]=words[i];
    } else {
        FLASH->CR1 &= ~(FLASH_CR_PSIZE | FLASH_CR_SNB);
        FLASH->CR1 |= FLASH_CR_SER | FLASH_VOLTAGE_RANGE_3 |
            (((address-0x08000000u)/PARAMETER_SECTOR_BYTES)<<FLASH_CR_SNB_Pos) | FLASH_CR_START;
    }
    __ISB(); __DSB();
    const uint32_t started=DWT->CYCCNT;
    bool timeout=false;
    while (FLASH->SR1 & (FLASH_SR_QW | FLASH_SR_BSY)) {
        if ((uint32_t)(DWT->CYCCNT-started) < timeout_cycles) IWDG1->KR=0xaaaau;
        else timeout=true; /* Remain in RAM; stop feeding until hardware/reset completes. */
    }
    FLASH->CR1 &= ~(FLASH_CR_PG | FLASH_CR_SER | FLASH_CR_SNB);
    __DSB(); __ISB();
    return !timeout && !(FLASH->SR1 & FLASH_FLAG_ALL_ERRORS_BANK1);
}
static bool bank1_write(uint32_t address, const uint32_t *words) {
    if (HAL_FLASH_Unlock()!=HAL_OK) return false;
    CoreDebug->DEMCR |= CoreDebug_DEMCR_TRCENA_Msk;
    DWT->CTRL |= DWT_CTRL_CYCCNTENA_Msk;
    const uint32_t primask=__get_PRIMASK(); __disable_irq();
    const bool result=bank1_operation(address,words,SystemCoreClock*4u);
    (void)HAL_FLASH_Lock();
    SCB_InvalidateDCache_by_Addr((uint32_t *)(uintptr_t)address,words ? 32 : PARAMETER_SECTOR_BYTES);
    if (resume_control) resume_control();
    __set_PRIMASK(primask);
    return result;
}
#endif
static bool program(void *ctx, uint32_t offset, const uint8_t word[32]) {
    (void)ctx;
    if (!range(offset,32) || offset%32 || erase_result==0) return false;
    uint32_t aligned[8]; memcpy(aligned,word,32);
#if FLASH_PARAMETERS_ADDRESS < 0x08100000u
    return bank1_write(FLASH_PARAMETERS_ADDRESS+offset,aligned);
#else
    if (HAL_FLASH_Unlock()!=HAL_OK) return false;
    __HAL_FLASH_CLEAR_FLAG(FLASH_FLAG_ALL_ERRORS_BANK2 | FLASH_FLAG_EOP_BANK2);
    const HAL_StatusTypeDef result=HAL_FLASH_Program(FLASH_TYPEPROGRAM_FLASHWORD,
        FLASH_PARAMETERS_ADDRESS+offset,(uint32_t)(uintptr_t)aligned);
    (void)HAL_FLASH_Lock();
    SCB_InvalidateDCache_by_Addr((uint32_t *)(uintptr_t)(FLASH_PARAMETERS_ADDRESS+offset),32);
    return result==HAL_OK;
#endif
}
static bool erase(void *ctx, unsigned sector) {
    (void)ctx;
    if (sector!=0 || !range(0,PARAMETER_SECTOR_BYTES) || erase_result==0) return false;
#if FLASH_PARAMETERS_ADDRESS < 0x08100000u
    erase_result=bank1_write(FLASH_PARAMETERS_ADDRESS,NULL) ? 1 : -1;
    return erase_result==1;
#else
    FLASH_EraseInitTypeDef setup={.TypeErase=FLASH_TYPEERASE_SECTORS,.Banks=FLASH_BANK_2,
        .Sector=(FLASH_PARAMETERS_ADDRESS-0x08100000u)/PARAMETER_SECTOR_BYTES,.NbSectors=1,.VoltageRange=FLASH_VOLTAGE_RANGE_3};
    if (HAL_FLASH_Unlock()!=HAL_OK) return false;
    __HAL_FLASH_CLEAR_FLAG(FLASH_FLAG_ALL_ERRORS_BANK2 | FLASH_FLAG_EOP_BANK2);
    HAL_NVIC_SetPriority(FLASH_IRQn,15,0); HAL_NVIC_EnableIRQ(FLASH_IRQn);
    erase_result=0; erase_started=HAL_GetTick();
    if (HAL_FLASHEx_Erase_IT(&setup)!=HAL_OK) { erase_result=-1; (void)HAL_FLASH_Lock(); return false; }
    return true;
#endif
}
void FLASH_IRQHandler(void) { HAL_FLASH_IRQHandler(); }
void HAL_FLASH_EndOfOperationCallback(uint32_t address) { if (address==UINT32_MAX) erase_result=1; }
void HAL_FLASH_OperationErrorCallback(uint32_t address) { (void)address; erase_result=-1; }
static int poll(void *ctx) {
    (void)ctx;
    /* Do not release the bank/CM4 on timeout while hardware is still busy. The
     * existing watchdog/fault policy remains active; no forced success. */
    if (!erase_result && (uint32_t)(HAL_GetTick()-erase_started)>10000u && !(NV_SR & FLASH_SR_QW)) erase_result=-1;
    if (erase_result) {
        (void)HAL_FLASH_Lock();
        SCB_InvalidateDCache_by_Addr((uint32_t *)(uintptr_t)FLASH_PARAMETERS_ADDRESS,FLASH_PARAMETERS_BYTES);
    }
    return erase_result;
}
ParameterStorage parameter_flash_storage(void (*resume)(void)) {
    resume_control=resume;
#if FLASH_PARAMETERS_ADDRESS < 0x08100000u
    /* GCC startup copies .data only. Arm scatter loading copies RW_ITCM. */
    SCB->ITCMCR |= SCB_ITCMCR_EN_Msk | SCB_ITCMCR_RMW_Msk;
#if !defined(__ARMCC_VERSION)
    extern uint8_t _siramfunc[], _sramfunc[], _eramfunc[];
    memcpy(_sramfunc,_siramfunc,(size_t)(_eramfunc-_sramfunc));
#endif
    __DSB(); __ISB();
#endif
    PARK_REQUEST=0; PARK_ACK=0;
    if (!range(0,FLASH_PARAMETERS_BYTES)) return (ParameterStorage){0};
    return (ParameterStorage){NULL,read_flash,program,erase,poll,acquire,release};
}
