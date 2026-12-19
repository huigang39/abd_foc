#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_APPLICATION_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_APPLICATION_H

#include <stdbool.h>
#include "ecat_def.h"
#include "ecatappl.h"
#include "ecatslv.h"
#include "objdef.h"
#include "ethercat_pdo.h"
#include "ethercat_protocol.h"
extern TOBJECT ApplicationObjDic[];
extern EthercatCommand ethercat_rx_command;
extern EthercatFeedback ethercat_tx_feedback;
extern EthercatRxPdoAssign ethercat_rx_pdo_assign;
extern EthercatTxPdoAssign ethercat_tx_pdo_assign;
void APPL_Application(void);
void APPL_AckErrorInd(UINT16 transition);
UINT16 APPL_StartMailboxHandler(void);
UINT16 APPL_StopMailboxHandler(void);
UINT16 APPL_StartInputHandler(UINT16 *mask);
UINT16 APPL_StopInputHandler(void);
UINT16 APPL_StartOutputHandler(void);
UINT16 APPL_StopOutputHandler(void);
UINT16 APPL_GenerateMapping(UINT16 *input_size, UINT16 *output_size);
UINT8 ethercat_pdo_assign_write(UINT16 index, UINT8 subindex, UINT32 size,
                                UINT16 MBXMEM *data, UINT8 complete);
UINT8 ethercat_restart_write(UINT16 index, UINT8 subindex, UINT32 size,
                             UINT16 MBXMEM *data, UINT8 complete);
void APPL_InputMapping(UINT16 *data);
void APPL_OutputMapping(UINT16 *data);
void ethercat_eeprom_init(void);
UINT16 ethercat_eeprom_write(UINT32 word);
UINT16 ethercat_eeprom_read(UINT32 word);
_Noreturn void ethercat_application_fault(void);

#endif
