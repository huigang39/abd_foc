#include "parameters.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
static Parameters service;
static ParameterMailbox mailbox;
static DriveState drive;
static uint8_t flash[PARAMETER_SECTOR_BYTES];
static unsigned programs;
static bool read_flash(void *ctx,uint32_t off,void *out,size_t n) {(void)ctx;assert(off+n<=sizeof(flash));memcpy(out,flash+off,n);return true;}
static bool program_flash(void *ctx,uint32_t off,const uint8_t word[32]) {
    (void)ctx;for(unsigned i=0;i<32;++i)assert(flash[off+i]==255);
    memcpy(flash+off,word,32);programs++;return true;
}
static bool erase_flash(void *ctx,unsigned sector) {(void)ctx;assert(sector==0);memset(flash+sector*PARAMETER_SECTOR_BYTES,255,PARAMETER_SECTOR_BYTES);return true;}
static int poll_flash(void *ctx) {(void)ctx;return 1;}
static DriveConfig config(void) {
    return (DriveConfig){.calibration_enabled=true,.sample_period_us=50,.current_divider=1,.task_period_us={2000,5000,2500,1000},
        .current={.kp_d=0.5f,.kp_q=0.5f,.ki=10,.current_limit_a=2,.inductance_d_h=.001f,
            .inductance_q_h=.001f,.resistance_ohm=.1f,.flux_wb=.01f},
        .modulation={.duty_min=.04f,.duty_max=.96f},.calibration_current_a=1,
#if ABD_ENABLE_SPEED
        .speed_observer={.bandwidth_hz=50,.max_sample_interval_s=.002f,.direction=1},
        .speed={.kp=.5f,.ki=1,.current_limit_a=2,.speed_limit_rad_s=10}
#endif
    };
}
static uint32_t bits(float v) {uint32_t b;memcpy(&b,&v,4);return b;}
static void request(uint32_t seq,uint32_t op,uint32_t id,uint32_t type,uint32_t v,uint32_t rev,uint32_t boot) {
    memset(mailbox.request,0,sizeof(mailbox.request));
    uint32_t *q=mailbox.request;q[0]=seq;q[1]=3;q[2]=op;q[3]=id;q[5]=type;q[6]=v;q[7]=rev;q[8]=boot;
    q[15]=parameter_crc(q,60);
}
static void tick(uint32_t applied,bool disabled) {
    const DriveConfig limits=config();
    parameters_service(&service,&drive,&limits,&mailbox,0,3,applied,true,disabled);
}
static void batch_request(uint32_t seq, uint32_t rev, uint32_t second_id, uint32_t second_type, uint32_t second_value) {
    const uint32_t entries[]={0x1001,0,1,bits(234.5f), second_id,0,second_type,second_value};
    memcpy(mailbox.reserved,entries,sizeof(entries));
    request(seq,7,2,0,0,rev,77);
    mailbox.request[4]=parameter_crc(entries,sizeof(entries));
    mailbox.request[15]=parameter_crc(mailbox.request,60);
}
static void batches(void) {
    const DriveConfig limits=config();
    const ParameterStorage storage={.read=read_flash,.program=program_flash,.erase=erase_flash,.poll=poll_flash};
    memset(flash,255,sizeof(flash));programs=0;
    drive=(DriveState){.config=limits,.configured=true};
    parameters_init(&service,&drive,&limits,storage,77);parameters_mailbox_init(&service,&mailbox);
    /* A bad second value cannot leave the first edit or its derived PI gains applied. */
    batch_request(1,1,0x2001,1,bits(NAN));tick(1,false);
    assert(mailbox.response[1]==3 && service.revision==1 && drive.config.current.kp_d==limits.current.kp_d);
    batch_request(2,1,0x1002,2,1);tick(1,false);
    assert(mailbox.response[1]==4 && service.revision==1 && !drive.config.current.feedforward);
    batch_request(3,1,0x1001,1,bits(300));tick(1,true);assert(mailbox.response[1]==3 && service.revision==1);
    batch_request(4,1,0x2001,1,bits(.8f));mailbox.reserved[3]^=1;tick(1,false);
    assert(mailbox.response[1]==3 && service.revision==1);
    batch_request(5,1,0x2001,1,bits(.8f));tick(1,false);
    assert(service.revision==2 && mailbox.response[0]!=5 && drive.config.modulation.duty_max==.8f);
    assert(fabsf(drive.config.current.kp_d-6.28318530717958647692f*234.5f*limits.current.inductance_d_h)<1e-6f);
    assert(fabsf(drive.config.current.kp_q-6.28318530717958647692f*234.5f*limits.current.inductance_q_h)<1e-6f);
    assert(fabsf(drive.config.current.ki-6.28318530717958647692f*234.5f*limits.current.resistance_ohm)<1e-5f);
    tick(1,false);assert(mailbox.response[0]!=5);
    tick(2,false);assert(mailbox.response[1]==1 && mailbox.response[0]==5);
    tick(2,false);assert(service.revision==2); /* retry never applies twice */
    batch_request(6,1,0x2001,1,bits(.7f));tick(2,false);assert(mailbox.response[1]==5 && service.revision==2);
#if ABD_ENABLE_SPEED
    batch_request(7,2,0x3001,1,bits(80));tick(2,true);tick(3,true);
    assert(mailbox.response[1]==1 && fabsf(drive.observer.pole_rad_s-6.28318530717958647692f*80)<1e-4f);
#endif
    assert(programs==0);
    static Parameters restarted;
    DriveState fresh={.config=limits,.configured=true};
    parameters_init(&restarted,&fresh,&limits,storage,78);
    assert(fresh.config.current.kp_d==limits.current.kp_d); /* applying RAM does not persist */
    const uint32_t revision=service.revision;
    request(8,3,0,0,0,revision,77);tick(revision,false);
    assert(mailbox.response[1]==4 && programs==0);
    request(9,3,0,0,0,revision,77);tick(revision,true);
    for(unsigned i=0;parameters_saving(&service);++i){assert(i<1000);tick(revision,true);}
    assert(mailbox.response[1]==1 && programs>0);
    parameters_init(&restarted,&fresh,&limits,storage,79);
    assert(fresh.config.current.kp_d==drive.config.current.kp_d && fresh.config.current.ki==drive.config.current.ki);
    assert(fresh.config.modulation.duty_max==.8f && !fresh.command.enable);
    programs=0;
    puts("parameter batches: atomic validation, RAM-only apply, derived PI/observer coefficients and cycle confirmation passed");
}
static int compatibility(const char *mode,const char *path) {
    const DriveConfig limits=config();
    const ParameterStorage storage={.read=read_flash,.program=program_flash,.erase=erase_flash,.poll=poll_flash};
    memset(flash,255,sizeof(flash));
    if(strcmp(mode,"write-new")) {
        FILE *file=fopen(path,"rb");assert(file);assert(fread(flash,1,sizeof(flash),file)==sizeof(flash));assert(!fclose(file));
    }
    drive=(DriveState){.config=limits,.configured=true};
    parameters_init(&service,&drive,&limits,storage,77);parameters_mailbox_init(&service,&mailbox);
    if(!strcmp(mode,"read-new")) {
#if ABD_ENABLE_SPEED
        assert(drive.config.speed.kp==.8f);
        assert(service.values[0]==123.125f);
        assert(!drive.command.enable);
        puts("new -> old edit/save -> new: compiled-out speed gain retained and old-version edit restored");
#else
        assert(!"read-new requires the speed-enabled binary");
#endif
        return 0;
    }
    const bool newer=!strcmp(mode,"write-new");
    assert(newer==(ABD_ENABLE_SPEED!=0));
    request(1,2,newer?0x4001:0x1001,1,bits(newer?.8f:123.125f),1,77);tick(1,true);tick(2,true);
    assert(mailbox.response[1]==1);
    request(2,3,0,0,0,2,77);tick(2,true);
    for(unsigned i=0;parameters_saving(&service);++i){assert(i<1000);tick(2,true);}
    assert(mailbox.response[1]==1);
    FILE *file=fopen(path,"wb");assert(file);assert(fwrite(flash,1,sizeof(flash),file)==sizeof(flash));assert(!fclose(file));
    return 0;
}
int main(int argc,char **argv) {
    if(argc==3)return compatibility(argv[1],argv[2]);
    batches();
    const DriveConfig limits=config();drive.config=limits;drive.configured=true;
    parameters_init(&service,&drive,&limits,(ParameterStorage){0},77);parameters_mailbox_init(&service,&mailbox);
    assert(service.count==(ABD_ENABLE_SPEED?9u:5u));assert(!service.store.available);
    request(1,1,0,0,0,0,77);tick(1,true);
    assert(mailbox.response[1]==1 && mailbox.response[7]==0x1001 && mailbox.response[44]==3);
    const float original=drive.config.current.kp_d;
    request(2,2,0x1001,1,bits(NAN),1,77);tick(1,true);assert(mailbox.response[1]==3 && drive.config.current.kp_d==original);
    request(3,2,0x1001,1,bits(200),1,77);tick(1,false);
    assert(service.revision==2 && drive.config.current.kp_d>original && mailbox.response[0]!=3);
    tick(1,false);assert(mailbox.response[0]!=3); /* no success before ISR boundary */
    tick(2,false);assert(mailbox.response[0]==3 && mailbox.response[1]==1);
    tick(2,false);assert(service.revision==2); /* same transaction is idempotent */
    request(4,2,0x1001,1,bits(300),1,77);tick(2,true);assert(mailbox.response[1]==5 && service.revision==2);
    request(5,2,0x1003,1,bits(1),2,77);tick(2,false);assert(mailbox.response[1]==4);
    request(6,2,0x1002,2,2,2,77);tick(2,true);assert(mailbox.response[1]==3);
    request(7,2,0x1001,1,bits(300),2,76);tick(2,true);assert(mailbox.response[1]==8);
    request(8,3,0,0,0,2,77);tick(2,false);assert(mailbox.response[1]==4);
    request(9,3,0,0,0,2,77);tick(2,true);assert(mailbox.response[1]==2);
    request(10,5,0,0,0,2,77);tick(2,true);tick(3,true);assert(mailbox.response[1]==1 && service.revision==3);
    assert(fabsf(drive.config.current.kp_d-original)<1e-6f);
#if !ABD_ENABLE_SPEED
    request(11,2,0x4001,1,bits(1),3,77);tick(3,true);assert(mailbox.response[1]==3);
#endif
    /* Gain changes keep PI output continuous when unsaturated. */
    CurrentConfig c=limits.current;c.ki=0.000001f;
    CurrentState s={0};CurrentOutput a,b;const float phase[3]={0,0,0};
    assert(current_step(&c,&s,phase,0,0,1,24,.00005f,&a));
    c.kp_d*=2;c.kp_q*=2;
    assert(current_step(&c,&s,phase,0,0,1,24,.00005f,&b));assert(fabsf(a.beta_v-b.beta_v)<1e-5f);
#if ABD_ENABLE_SPEED
    SpeedConfig speed_config=limits.speed;speed_config.ki=0;
    SpeedState speed_state;float before,after;
    assert(speed_init(&speed_config,&speed_state));
    assert(speed_step(&speed_config,&speed_state,1,0,.001f,true,&before));
    speed_config.kp*=2;
    assert(speed_step(&speed_config,&speed_state,1,0,.001f,true,&after));
    assert(fabsf(before-after)<1e-6f);
#endif
    memset(flash,255,sizeof(flash));
    const ParameterStorage storage={.read=read_flash,.program=program_flash,.erase=erase_flash,.poll=poll_flash};
    drive=(DriveState){.config=limits,.configured=true};
    parameters_init(&service,&drive,&limits,storage,77);parameters_mailbox_init(&service,&mailbox);
    request(1,2,0x1001,1,bits(200),1,77);tick(1,true);tick(2,true);
    assert(programs==0); /* RAM edit never saves automatically */
    static Parameters restarted;DriveState fresh={.config=limits,.configured=true};
    parameters_init(&restarted,&fresh,&limits,storage,78);
    assert(fresh.config.current.kp_d==limits.current.kp_d);
    request(2,3,0,0,0,2,77);tick(2,true);assert(parameters_saving(&service));
    for(unsigned i=0;parameters_saving(&service);++i){assert(i<1000);tick(2,true);}
    assert(mailbox.response[1]==1 && !(mailbox.response[6]&4));
    parameters_init(&restarted,&fresh,&limits,storage,78);
    assert(fabsf(fresh.config.current.kp_d-6.28318530717958647692f*200*.001f)<1e-5f);
    assert(!fresh.command.enable && !fresh.previous_output.gate_enabled);
    unsigned saved_programs=programs;
    request(3,5,0,0,0,2,77);tick(2,true);tick(3,true);
    assert(programs==saved_programs && mailbox.response[6]&4);
    parameters_init(&restarted,&fresh,&limits,storage,79);
    assert(fabsf(fresh.config.current.kp_d-6.28318530717958647692f*200*.001f)<1e-5f);
    request(4,4,0,0,0,3,77);tick(3,true);tick(4,true);
    assert(programs==saved_programs && !(mailbox.response[6]&4));
    request(5,5,0,0,0,4,77);tick(4,true);tick(5,true);
    request(6,3,0,0,0,5,77);tick(5,true);
    for(unsigned i=0;parameters_saving(&service);++i){assert(i<1000);tick(5,true);}
    parameters_init(&restarted,&fresh,&limits,storage,80);
    assert(fresh.config.current.kp_d==limits.current.kp_d && fresh.config.current.ki==limits.current.ki);
    const uint8_t *reset=parameter_record(restarted.store.data,restarted.store.length,0x1001,0);
    assert(reset && parameter_u32(reset+8)==0 && parameter_u32(reset+12)==0);
    puts("parameter service: capabilities, typed validation, revision conflicts, cycle acknowledgement and bumpless gains passed");
}
