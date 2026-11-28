#ifndef ECAT_BRIDGE_H
#define ECAT_BRIDGE_H
#include "protocol.h"
#include <stddef.h>
#include <stdatomic.h>
#include <string.h>

_Static_assert(offsetof(HostMailbox, command_echo) - offsetof(HostMailbox, feedback)
    == offsetof(AbdFeedback, command_echo), "EtherCAT feedback layout");
_Static_assert(offsetof(HostMailbox, feedback) + sizeof(AbdFeedback)
    == sizeof(HostMailbox), "EtherCAT feedback size");

static inline bool ecat_read_feedback(volatile HostMailbox *m, AbdFeedback *out) {
    for (unsigned attempt = 0; attempt < 3; ++attempt) {
        const uint32_t before = m->publication;
        if (before & 1u) continue;
        AbdFeedback sample;
        atomic_thread_fence(memory_order_seq_cst);
        const volatile uint8_t *src = (const volatile uint8_t *)m + offsetof(HostMailbox, feedback);
        for (unsigned i = 0; i < sizeof(sample); ++i) ((uint8_t *)&sample)[i] = src[i];
        atomic_thread_fence(memory_order_seq_cst);
        if (before == m->publication) { *out = sample; return true; }
    }
    return false;
}

static inline void ecat_publish(volatile HostMailbox *m,uint32_t session,const AbdCommand *command,uint32_t request){
    uint32_t commit=m->commit+2u;if(!commit)commit=2u;
    m->commit=commit-1u;atomic_thread_fence(memory_order_seq_cst);
    m->session=session;m->lease_us=HOST_LEGACY_LEASE_US;m->request=request;
    m->controlword=command?command->controlword:0;m->mode=command?command->mode:-10;
    m->flags=command?command->flags:0;m->sequence=command?command->sequence:0;
    float values[15]={0};if(command)memcpy(values,&command->position,sizeof(values));
    for(unsigned i=0;i<15;i++)m->values[i]=values[i];
    atomic_thread_fence(memory_order_seq_cst);m->commit=commit;atomic_thread_fence(memory_order_seq_cst);
}
#endif
