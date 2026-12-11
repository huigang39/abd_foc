#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_POLL_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_POLL_H

#include "ethercat_ssc_port.h"
#include "applInterface.h"

static inline void ethercat_poll(void) {

    UINT16 allowed = PROCESS_OUTPUT_EVENT | SYNC0_EVENT | SYNC1_EVENT;
    if (!nPdOutputSize && nPdInputSize)
        allowed |= PROCESS_INPUT_EVENT;
    UINT16 configured = 0;
    HW_EscReadWord(configured, ESC_AL_EVENTMASK_OFFSET);
    configured = SWAPWORD(configured);
    UINT16 events = HW_GetALEventRegister();
    events = SWAPWORD(events);
    if (events & configured & allowed)
        PDI_Isr();

    MainLoop();
}

#endif
