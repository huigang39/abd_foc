#include "abd_ecat.h"
#include "ecat_bridge.h"
#include "abd_ssc_port.h"
#include "applInterface.h"
#include "ethercat_poll.h"
#include <string.h>
#include <math.h>

static bool outputs, have_sequence;
static uint32_t session, sequence;
uint32_t SystemCoreClock=200000000u, SystemD2Clock=200000000u;
const uint8_t D1CorePrescTable[16]={0,0,0,0,1,2,3,4,1,2,3,4,6,7,8,9};
void SystemCoreClockUpdate(void){SystemCoreClock=200000000u;}
void ExitRun0Mode(void){RCC->AHB2ENR|=RCC_AHB2ENR_SRAM1EN|RCC_AHB2ENR_SRAM2EN|RCC_AHB2ENR_SRAM3EN;}
void SystemInit(void){SCB->CPACR|=0xfu<<20;SCB->VTOR=0x08100000u;}
void SysTick_Handler(void){HAL_IncTick();}
static void publish(const AbdCommand *command, uint32_t request){
    ecat_publish(ECAT_MAILBOX,session,command,request);
}
static void disable(void){outputs=false;ABD_SHARED->operational=0;publish(NULL,0);}
static void stop(void){disable();ABD_SHARED->transport_fault=1;__disable_irq();for(;;)__WFI();}
void HardFault_Handler(void){stop();}
void APPL_AckErrorInd(UINT16 transition){(void)transition;}
UINT16 APPL_StartMailboxHandler(void){return 0;}
UINT16 APPL_StopMailboxHandler(void){disable();return 0;}
UINT16 APPL_StartInputHandler(UINT16 *mask){(void)mask;return 0;}
UINT16 APPL_StopInputHandler(void){disable();return 0;}
UINT16 APPL_StartOutputHandler(void){
    if(++session==0){session=1;}
    have_sequence=false;
    outputs=true;
    ABD_SHARED->operational=1;
    return 0;
}
UINT16 APPL_StopOutputHandler(void){disable();return 0;}
UINT16 APPL_GenerateMapping(UINT16 *input,UINT16 *output){*input=sizeof(AbdFeedback);*output=sizeof(AbdCommand);return 0;}
void APPL_OutputMapping(UINT16 *data){
    AbdCommand candidate;memcpy(&candidate,data,sizeof(candidate));
    if(!outputs)return;
    if(have_sequence && (int32_t)(candidate.sequence-sequence)<=0)return;
    sequence=candidate.sequence;have_sequence=true;

    abd_rx=candidate;publish(&candidate,1);
}
void APPL_InputMapping(UINT16 *data){
    (void)ecat_read_feedback(ECAT_MAILBOX, &abd_tx);
    memcpy(data,&abd_tx,sizeof(abd_tx));
}
void APPL_Application(void){}
__attribute__((section(".ramfunc"), noinline)) static void parameter_flash_park(void) {
    volatile uint32_t *request=(volatile uint32_t *)0x38000610u;
    volatile uint32_t *ack=(volatile uint32_t *)0x38000614u;
    if (!*request) return;
    const uint32_t interrupts=__get_PRIMASK(); __disable_irq();
    *ack=1; __DMB();
    while (*request) __NOP();
    __DMB(); *ack=0; __set_PRIMASK(interrupts);
}
int main(void){
    while((RCC->CFGR&RCC_CFGR_SWS)!=RCC_CFGR_SWS_PLL1 || !ABD_SHARED->ready || ECAT_MAILBOX->magic!=0x4a4c4e4bu){}
    HAL_Init();if(!ethercat_port_init()||MainInit()!=0)stop();
    uint32_t last=HAL_GetTick();for(;;){parameter_flash_park();uint32_t now=HAL_GetTick();if(now!=last){last=now;ECAT_CheckTimer();}ethercat_poll();if(ABD_SHARED->transport_fault)stop();}
}
