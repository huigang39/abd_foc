#ifndef ABD_ECAT_H
#define ABD_ECAT_H
#include <stdbool.h>
#include "ecat_def.h"
#include "ecatappl.h"
#include "objdef.h"
#include "protocol.h"
extern TOBJECT ApplicationObjDic[];
extern AbdCommand abd_rx;
extern AbdFeedback abd_tx;
void APPL_Application(void);
void APPL_AckErrorInd(UINT16 transition);
UINT16 APPL_StartMailboxHandler(void);
UINT16 APPL_StopMailboxHandler(void);
UINT16 APPL_StartInputHandler(UINT16 *mask);
UINT16 APPL_StopInputHandler(void);
UINT16 APPL_StartOutputHandler(void);
UINT16 APPL_StopOutputHandler(void);
UINT16 APPL_GenerateMapping(UINT16 *input_size,UINT16 *output_size);
void APPL_InputMapping(UINT16 *data);
void APPL_OutputMapping(UINT16 *data);
#endif
