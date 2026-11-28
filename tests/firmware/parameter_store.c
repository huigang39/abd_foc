#include "parameter_store.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    uint8_t bytes[PARAMETER_SECTOR_BYTES];
    bool written[PARAMETER_SECTOR_BYTES/32], bad[PARAMETER_SECTOR_BYTES/32];
    int cut, operations, waiting;
} Flash;
static Flash flash, backup;
static ParameterStore store, rebooted;
static bool read_bytes(void *ctx,uint32_t off,void *out,size_t n) {
    Flash *f=ctx; assert(off+n<=sizeof(f->bytes));
    if(n)for(uint32_t i=off/32;i<=(off+(uint32_t)n-1)/32;++i)if(f->bad[i])return false;
    memcpy(out,f->bytes+off,n); return true;
}
static bool program(void *ctx,uint32_t off,const uint8_t bytes[32]) {
    Flash *f=ctx; assert(off%32==0 && off+32<=sizeof(f->bytes));
    assert(!f->written[off/32]); f->written[off/32]=true;
    const bool fail=f->operations++==f->cut;
    memcpy(f->bytes+off,bytes,fail?16:32); f->bad[off/32]=fail; return !fail;
}
static bool erase(void *ctx,unsigned sector) {
    Flash *f=ctx; assert(sector==0);
    const bool fail=f->operations++==f->cut;
    const unsigned size=fail?PARAMETER_SECTOR_BYTES/2:PARAMETER_SECTOR_BYTES;
    memset(f->bytes+sector*PARAMETER_SECTOR_BYTES,255,size);
    memset(f->written+sector*PARAMETER_SECTOR_BYTES/32,0,size/32*sizeof(bool));
    memset(f->bad+sector*PARAMETER_SECTOR_BYTES/32,0,size/32*sizeof(bool));
    f->waiting=2; return !fail;
}
static int poll(void *ctx) {Flash *f=ctx;if(f->waiting){f->waiting--;return 0;}return 1;}
static ParameterStorage io(void) {return (ParameterStorage){.context=&flash,.read=read_bytes,.program=program,.erase=erase,.poll=poll};}
static int finish(void) {int result;unsigned ticks=0;do {result=parameter_store_poll(&store);assert(++ticks<1000);}while(!result);return result;}
static void field(uint8_t *data,uint32_t *size,uint32_t id,uint32_t value,uint64_t generation) {
    uint8_t bytes[4];parameter_put32(bytes,value);assert(parameter_record_set(data,size,id,0,1,bytes,4,generation));
}
static uint32_t get(const ParameterStore *s,uint32_t id) {const uint8_t *r=parameter_record(s->data,s->length,id,0);assert(r);return parameter_u32(r+24);}
int main(void) {
    memset(&flash,0,sizeof(flash));memset(flash.bytes,255,sizeof(flash.bytes));flash.cut=-1;
    parameter_store_init(&store,io());assert(store.available && store.length==0);
    uint8_t data[PARAMETER_DATA_MAX]={0};uint32_t size=0;
    field(data,&size,0x1001,100,1);
    const uint8_t future[]={9,8,7,6,5,4,3};
    assert(parameter_record_set(data,&size,0x998877,17,72,future,sizeof(future),1));
    assert(parameter_store_begin(&store,data,size));assert(finish()==1);
    parameter_store_init(&rebooted,io());assert(get(&rebooted,0x1001)==100);
    const int before=flash.operations;
    assert(parameter_store_begin(&store,data,size));assert(finish()==1 && flash.operations==before);
    backup=flash;
    /* Power cut in each header, payload and commit flashword: previous snapshot survives. */
    for(int cut=0;cut<6;++cut) {
        flash=backup;parameter_store_init(&store,io());flash.operations=0;flash.cut=cut;
        memcpy(data,store.data,store.length);size=store.length;field(data,&size,0x1001,200,2);
        assert(parameter_store_begin(&store,data,size));const int result=finish();
        parameter_store_init(&rebooted,io());
        assert(get(&rebooted,0x1001)==(result>0?200u:100u));
    }
    flash=backup;flash.cut=-1;parameter_store_init(&store,io());
    /* Older firmware edits a known key, saves through multiple garbage collections,
       and the newer firmware's type/instance/payload/revision survive byte-for-byte. */
    uint8_t unknown[31];memcpy(unknown,parameter_record(store.data,store.length,0x998877,17),sizeof(unknown));
    for(unsigned i=0;i<70;++i) {
        memcpy(data,store.data,store.length);size=store.length;field(data,&size,0x1001,300+i,store.generation+1);
        assert(parameter_store_begin(&store,data,size));assert(finish()==1);
        parameter_store_init(&store,io());assert(get(&store,0x1001)==300+i);
        assert(!memcmp(unknown,parameter_record(store.data,store.length,0x998877,17),sizeof(unknown)));
    }
    /* Fill the only sector. Losing power during erase/rewrite may lose the saved values. */
    while((unsigned)store.latest_slot%16!=15) {
        memcpy(data,store.data,store.length);size=store.length;field(data,&size,0x1001,999,store.generation+1);
        assert(parameter_store_begin(&store,data,size));assert(finish()==1);
    }
    backup=flash;const uint32_t latest=get(&store,0x1001);
    for(int cut=0;cut<6;++cut) {
        flash=backup;parameter_store_init(&store,io());flash.cut=cut;flash.operations=0;
        memcpy(data,store.data,store.length);size=store.length;field(data,&size,0x1001,1234,store.generation+1);
        assert(parameter_store_begin(&store,data,size));int result=finish();parameter_store_init(&rebooted,io());
        if(result>0) assert(get(&rebooted,0x1001)==1234u);
        else if(cut==0) assert(get(&rebooted,0x1001)==latest); /* simulated half erase */
        else assert(rebooted.length==0); /* interrupted rewrite: use defaults */
    }
    flash=backup;flash.cut=-1;parameter_store_init(&store,io());
    /* A future storage envelope is recognized and protected from all writes. */
    uint8_t *header=flash.bytes+(unsigned)store.latest_slot*PARAMETER_SLOT_BYTES;
    parameter_put32(header+4,2);parameter_put32(header+28,parameter_crc(header,28));
    parameter_store_init(&store,io());assert(store.readonly);assert(!parameter_store_begin(&store,data,size));
    uint8_t duplicate[56]={0};uint32_t n=0;field(duplicate,&n,1,3,1);memcpy(duplicate+28,duplicate,28);
    assert(!parameter_records_valid(duplicate,sizeof(duplicate)));
    puts("parameter store: power cuts, ECC read failures, single-sector reuse, unknown fields and downgrade protection passed");
}
