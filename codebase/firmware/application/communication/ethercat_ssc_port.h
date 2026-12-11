#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_SSC_PORT_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_SSC_PORT_H

#include <stdbool.h>
#include "ecat_def.h"
void HW_EscRead(MEM_ADDR *data, UINT16 address, UINT16 length);
void HW_EscWrite(MEM_ADDR *data, UINT16 address, UINT16 length);
UINT16 HW_GetALEventRegister(void);
UINT16 HW_EepromReload(void);
bool ethercat_port_init(void);
bool ethercat_port_ok(void);
#define HW_GetALEventRegister_Isr HW_GetALEventRegister
#define HW_EscReadIsr HW_EscRead
#define HW_EscWriteIsr HW_EscWrite
#define HW_EscReadMbxMem HW_EscRead
#define HW_EscWriteMbxMem HW_EscWrite
#define HW_EscReadByte(v, a) HW_EscRead((MEM_ADDR *)&(v), (a), 1)
#define HW_EscReadWord(v, a) HW_EscRead((MEM_ADDR *)&(v), (a), 2)
#define HW_EscReadDWord(v, a) HW_EscRead((MEM_ADDR *)&(v), (a), 4)
#define HW_EscWriteByte(v, a)                                                                      \
    do {                                                                                           \
        UINT8 tmp = (v);                                                                           \
        HW_EscWrite((MEM_ADDR *)&tmp, (a), 1);                                                     \
    } while (0)
#define HW_EscWriteWord(v, a)                                                                      \
    do {                                                                                           \
        UINT16 tmp = (v);                                                                          \
        HW_EscWrite((MEM_ADDR *)&tmp, (a), 2);                                                     \
    } while (0)
#define HW_EscWriteDWord(v, a)                                                                     \
    do {                                                                                           \
        UINT32 tmp = (v);                                                                          \
        HW_EscWrite((MEM_ADDR *)&tmp, (a), 4);                                                     \
    } while (0)
#define HW_EscReadByteIsr HW_EscReadByte
#define HW_EscReadWordIsr HW_EscReadWord
#define HW_EscReadDWordIsr HW_EscReadDWord
#define HW_EscWriteByteIsr HW_EscWriteByte
#define HW_EscWriteWordIsr HW_EscWriteWord
#define HW_EscWriteDWordIsr HW_EscWriteDWord

#define DISABLE_ESC_INT() ((void)0)
#define ENABLE_ESC_INT() ((void)0)
#define HW_SetLed(run, error) ((void)0)

#endif
