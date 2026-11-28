
#include <stdbool.h>
#include "abd_ssc_port.h"
#include "protocol.h"
#include "esc.h"
#include <string.h>
static QSPI_HandleTypeDef qspi;
static bool failed;
static bool transfer(uint16_t address,uint8_t *data,unsigned length,bool write) {
    if(failed)return false;
    while(length) {
        unsigned count=length>64?64:length;
        unsigned padding=write?0u:(address&3u);uint8_t buffer[67];

        uint16_t bus_address=(uint16_t)(address|0x4000u);
        QSPI_CommandTypeDef command={.Instruction=write?2u:0x0bu,.InstructionMode=QSPI_INSTRUCTION_1_LINE,
            .AddressMode=QSPI_ADDRESS_1_LINE,.AddressSize=write?QSPI_ADDRESS_16_BITS:QSPI_ADDRESS_24_BITS,
            .Address=write?bus_address:((uint32_t)bus_address<<8)|count,.AlternateByteMode=QSPI_ALTERNATE_BYTES_NONE,
            .DataMode=QSPI_DATA_1_LINE,.NbData=count+padding,.DummyCycles=write?0u:8u,.DdrMode=QSPI_DDR_MODE_DISABLE,.DdrHoldHalfCycle=QSPI_DDR_HHC_ANALOG_DELAY,.SIOOMode=QSPI_SIOO_INST_EVERY_CMD};
        HAL_StatusTypeDef status=HAL_QSPI_Command(&qspi,&command,2);
        if(status==HAL_OK)status=write?HAL_QSPI_Transmit(&qspi,data,2):HAL_QSPI_Receive(&qspi,buffer,2);
        if(status!=HAL_OK) {failed=true;ABD_SHARED->operational=0;ABD_SHARED->transport_fault=1;return false;}
        if(!write)memcpy(data,buffer+padding,count);
        data+=count;address=(uint16_t)(address+count);length-=count;
    }
    return true;
}
void HW_EscRead(MEM_ADDR *data,UINT16 address,UINT16 length) {if(!transfer(address,(uint8_t *)data,length,false))memset(data,0,length);}
void HW_EscWrite(MEM_ADDR *data,UINT16 address,UINT16 length) {(void)transfer(address,(uint8_t *)data,length,true);}
UINT16 HW_GetALEventRegister(void) {UINT16 event=0;HW_EscReadWord(event,0x220);return event;}

UINT16 HW_EepromReload(void) {return 1;}
static void pins(GPIO_TypeDef *port,uint32_t mask,uint32_t af) {
    GPIO_InitTypeDef config={.Pin=mask,.Mode=GPIO_MODE_AF_PP,.Pull=GPIO_PULLUP,.Speed=GPIO_SPEED_FREQ_VERY_HIGH,.Alternate=af};HAL_GPIO_Init(port,&config);
}
bool ethercat_port_init(void) {
    __HAL_RCC_GPIOB_CLK_ENABLE();__HAL_RCC_GPIOC_CLK_ENABLE();__HAL_RCC_GPIOE_CLK_ENABLE();__HAL_RCC_GPIOH_CLK_ENABLE();
    GPIO_InitTypeDef reset={.Pin=GPIO_PIN_0,.Mode=GPIO_MODE_OUTPUT_PP,.Pull=GPIO_NOPULL,.Speed=GPIO_SPEED_FREQ_LOW};
    HAL_GPIO_WritePin(GPIOE,GPIO_PIN_0,GPIO_PIN_RESET);HAL_GPIO_Init(GPIOE,&reset);

    GPIO_InitTypeDef eeprom={.Pin=GPIO_PIN_8,.Mode=GPIO_MODE_OUTPUT_PP,.Pull=GPIO_NOPULL,.Speed=GPIO_SPEED_FREQ_LOW};
    HAL_GPIO_WritePin(GPIOH,GPIO_PIN_8,GPIO_PIN_RESET);HAL_GPIO_Init(GPIOH,&eeprom);
    pins(GPIOC,GPIO_PIN_9,GPIO_AF0_MCO);HAL_RCC_MCOConfig(RCC_MCO2,RCC_MCO2SOURCE_HSE,RCC_MCODIV_1);
    pins(GPIOC,GPIO_PIN_11,GPIO_AF9_QUADSPI);pins(GPIOB,GPIO_PIN_2,GPIO_AF9_QUADSPI);
    pins(GPIOE,GPIO_PIN_7|GPIO_PIN_8|GPIO_PIN_9|GPIO_PIN_10,GPIO_AF10_QUADSPI);
    RCC_PeriphCLKInitTypeDef clock={.PeriphClockSelection=RCC_PERIPHCLK_QSPI,.QspiClockSelection=RCC_QSPICLKSOURCE_D1HCLK};
    if(HAL_RCCEx_PeriphCLKConfig(&clock)!=HAL_OK)return false;
    __HAL_RCC_QSPI_CLK_ENABLE();qspi.Instance=QUADSPI;
    qspi.Init.ClockPrescaler=19;qspi.Init.FifoThreshold=1;qspi.Init.SampleShifting=QSPI_SAMPLE_SHIFTING_NONE;

    qspi.Init.FlashSize=23;qspi.Init.ChipSelectHighTime=QSPI_CS_HIGH_TIME_4_CYCLE;qspi.Init.ClockMode=QSPI_CLOCK_MODE_0;
    qspi.Init.FlashID=QSPI_FLASH_ID_2;qspi.Init.DualFlash=QSPI_DUALFLASH_DISABLE;
    if(HAL_QSPI_Init(&qspi)!=HAL_OK)return false;
    HAL_Delay(20);HAL_GPIO_WritePin(GPIOE,GPIO_PIN_0,GPIO_PIN_SET);HAL_Delay(100);

    uint32_t started=HAL_GetTick();
    for(;;) {
        uint32_t pattern=0;HW_EscReadDWord(pattern,0x3064);
        if(failed)return false;
        if(pattern==0x87654321u)break;
        if((uint32_t)(HAL_GetTick()-started)>=200u)return false;
        HAL_Delay(1);
    }

    uint16_t eeprom_control=0;HW_EscReadWord(eeprom_control,ESC_EEPROM_CONTROL_OFFSET);
    if(failed||(eeprom_control&0x0060u)!=0x0060u)return false;
    return true;
}
