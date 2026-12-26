#ifndef CANFD_TRANSPORT_H
#define CANFD_TRANSPORT_H

#include "host.h"
#include "sdo.h"
#include <stdbool.h>
#include <stdint.h>

#define CANFD_SESSION_MAGIC 0x43414E46u

typedef struct {
    HostState host;
    volatile HostMailbox mailbox;
    volatile SdoMailbox sdo_mailbox;
    uint8_t node_id;
    bool ready;
    bool use_brs;
    bool streaming_active;
    bool sdo_reply_pending;
    bool reboot_pending;
    uint8_t tx_seq;
    uint32_t sdo_req_seq;
    uint32_t sdo_req_us;
    uint32_t tx_period_us;
    uint32_t last_tx_us;
    uint32_t last_fault_tx_us;
    uint32_t last_master_rx_us;
    uint32_t reboot_at_us;
    uint32_t last_fault_words[FAULT_WORD_COUNT];
    uint32_t last_warning_words[FAULT_WORD_COUNT];
    bool have_fault_tx;
} CanFdTransport;

void canfd_transport_init(CanFdTransport *state,
                          SdoService *sdo,
                          uint8_t node_id,
                          uint32_t nominal_bps,
                          uint32_t data_bps);
void canfd_transport_poll(CanFdTransport *state,
                          SdoService *sdo,
                          const DriveConfig *config,
                          uint32_t now_us);
void canfd_transport_feedback(CanFdTransport *state,
                              const DriveFrame *frame,
                              const DriveConfig *config,
                              const DriveOutput *output,
                              uint32_t now_us);

#endif
