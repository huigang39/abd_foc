#include "encoder.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static bool pending, reject, uart_error;
static unsigned sent;
static uint8_t response[32];
static size_t available;
const EncoderDriver encoder_driver = {.vendor="test", .dual_axis=true};
bool uart_start(const UartConfig *c, uint32_t hz) { return c && hz; }
bool uart_failed(uint8_t instance) { (void)instance; return uart_error; }
void uart_recover(uint8_t instance) { (void)instance; uart_error=false;available=0; }
bool uart_busy(uint8_t instance) { (void)instance; return pending; }
bool uart_send(uint8_t instance, const uint8_t *bytes, size_t size) {
    assert(instance==2 && size==1 && bytes[0]==0x3b);
    if (reject) return false;
    pending=true;
    return true;
}
void uart_service(uint8_t instance) {
    assert(instance==2);
    if (pending) {
        pending=false; sent++;
        uint8_t frame[]={0x3b,1,0,0,2,0,0,0,0x38};
        memcpy(response,frame,sizeof frame); available=sizeof frame;
    }
}
size_t uart_read(uint8_t instance, uint8_t *bytes, size_t capacity) {
    assert(instance==2);
    size_t size=available<capacity?available:capacity;
    memcpy(bytes,response,size); available-=size;
    memmove(response,response+size,available);
    return size;
}
static EncoderConfig configuration(void) {
    return (EncoderConfig){.request_byte=0x3b,.header_byte=0x3b,.frame_bytes=9,
        .motor_offset=1,.output_offset=4,.status_offset=7,
        .status_mask=1,
        .motor_counts_per_rev=131072,.output_counts_per_rev=524288,
        .motor_scale_rad=0.0000479369f,.output_scale_rad=0.0000119842f,
        .request_period_us=50,.response_timeout_us=250,.motor_fresh_timeout_us=250,.output_fresh_timeout_us=500};
}

static void receive(EncoderState *state, const uint8_t *frame, uint32_t now) {
    for(unsigned i=0;i<9;i++) encoder_receive(state,frame[i],now);
}

static void recompute_checksum(uint8_t *frame) {
    frame[8]=0;
    for(unsigned i=0;i<8;i++) frame[8]^=frame[i];
}

static void frame_errors(void) {
    EncoderConfig c=configuration();
    for(unsigned error=0;error<4;error++) {
        EncoderState state;
        uint8_t request;
        assert(encoder_init(&state,&c,0));
        assert(encoder_poll(&state,0,&request));
        uint8_t frame[]={0x3b,1,0,0,2,0,0,0,0x38};
        if(error==0) frame[8]^=1;
        if(error==1) {frame[0]=0x4a;recompute_checksum(frame);}
        if(error==2) {frame[7]=1;recompute_checksum(frame);}
        if(error==3) {frame[3]=2;recompute_checksum(frame);}
        receive(&state,frame,20);
        EncoderSnapshot sample=encoder_snapshot(&state,20);
        assert(!sample.motor_valid && !sample.output_valid);
        assert(sample.motor_errors==ENCODER_CHECKSUM && sample.output_errors==ENCODER_CHECKSUM);
        assert(encoder_poll(&state,251,&request));
        assert(encoder_snapshot(&state,251).motor_errors==ENCODER_CHECKSUM);
        assert(encoder_poll(&state,502,&request));
        assert(encoder_snapshot(&state,502).motor_errors==ENCODER_TIMEOUT);
        uint8_t valid[]={0x3b,1,0,0,2,0,0,0,0x38};
        receive(&state,valid,520);
        sample=encoder_snapshot(&state,520);
        assert(sample.motor_valid && sample.output_valid);
        assert(!sample.motor_errors && !sample.output_errors);
    }
    EncoderState state;
    uint8_t request;
    const uint32_t start=UINT32_MAX-10u;
    assert(encoder_init(&state,&c,start));
    assert(encoder_poll(&state,start,&request));
    uint8_t valid[]={0x3b,1,0,0,2,0,0,0,0x38};
    receive(&state,valid,5);
    assert(encoder_snapshot(&state,5).motor_valid);
    assert(encoder_snapshot(&state,start+251u).motor_errors==ENCODER_TIMEOUT);
    assert(encoder_poll(&state,start+251u,&request));
    encoder_receive(&state,0x3b,start+260u);
    assert(encoder_poll(&state,start+502u,&request));
    assert(encoder_snapshot(&state,start+502u).motor_errors==ENCODER_TIMEOUT);
}

int main(void) {
    EncoderConfig c=configuration();
    UartConfig uart={.instance=2,.baud=6250000};
    assert(encoder_start(&c,&uart,100000000,0));
    encoder_service(0);
    assert(sent==1 && !pending);
    encoder_service(20);
    EncoderSnapshot sample=encoder_sample(20);
    assert(sample.motor_valid && sample.output_valid);
    assert(sample.motor_count==1 && sample.output_count==2);
    assert(!encoder_sample(251).motor_valid);
    assert(encoder_sample(251).motor_errors==ENCODER_TIMEOUT);
    assert(encoder_sample(251).output_valid);
    assert(!encoder_sample(251).output_errors);
    assert(!encoder_sample(501).output_valid);
    assert(encoder_sample(501).output_errors==ENCODER_TIMEOUT);
    reject=true;
    encoder_service(300);
    assert(!encoder_sample(300).motor_valid);
    assert(encoder_sample(300).motor_errors==ENCODER_TIMEOUT);
    reject=false;
    assert(encoder_start(&c,&uart,100000000,0));
    encoder_service(0);
    memcpy(response+9,response,9);
    response[8]^=1;
    available=18;
    encoder_service(20);
    sample=encoder_sample(20);
    assert(sample.motor_valid && sample.output_valid);
    assert(sample.motor_errors==ENCODER_CHECKSUM && sample.output_errors==ENCODER_CHECKSUM);
    sample=encoder_sample(20);
    assert(!sample.motor_errors && !sample.output_errors);
    uart_error=true;
    assert(encoder_sample(25).motor_errors==ENCODER_CHECKSUM);
    encoder_service(25);
    assert(!uart_error);
    encoder_service(50);
    encoder_service(70);
    sample=encoder_sample(70);
    assert(sample.motor_valid && sample.motor_errors==ENCODER_CHECKSUM);
    assert(!encoder_sample(70).motor_errors);
    frame_errors();
    puts("encoder timeout, checksum, UART errors, recovery, transient events and timer wrap: PASS");
}
