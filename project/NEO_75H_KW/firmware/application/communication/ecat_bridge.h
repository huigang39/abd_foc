#ifndef ECAT_BRIDGE_H
#define ECAT_BRIDGE_H
#include "protocol.h"
#include <stdatomic.h>
#include <string.h>

static inline void ecat_publish(volatile HostMailbox *m,uint32_t session,const AbdCommand *command,uint32_t request){
    uint32_t commit=m->commit+2u;if(!commit)commit=2u;
    m->commit=commit-1u;atomic_thread_fence(memory_order_seq_cst);
    m->session=session;m->lease_us=100000u;m->request=request;
    m->controlword=command?command->controlword:0;m->mode=command?command->mode:-10;
    m->flags=command?command->flags:0;m->sequence=command?command->sequence:0;
    float values[15]={0};if(command)memcpy(values,&command->position,sizeof(values));
    for(unsigned i=0;i<15;i++)m->values[i]=values[i];
    atomic_thread_fence(memory_order_seq_cst);m->commit=commit;atomic_thread_fence(memory_order_seq_cst);
}
#endif
