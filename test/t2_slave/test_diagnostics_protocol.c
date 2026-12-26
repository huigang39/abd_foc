#include "byte_order.h"
#include "canfd_internal.h"
#include "checksum.h"
#include "event_log.h"
#include "sdo_internal.h"
#include "platform.h"
#include "profiler.h"
#include <assert.h>
#include <string.h>

uint32_t test_platform_counter_ticks;
uint32_t test_platform_counter_hz = 100000000u;
uint32_t test_platform_counter_starts;

static uint8_t last_can_tx[64];
static uint8_t last_can_len;
static uint32_t can_tx_count;

void firmware_build_identity(uint8_t out[32]) {
    memset(out, 0, 32u);
}

bool canfd_port_init(uint32_t nominal_bps, uint32_t data_bps) {
    (void)nominal_bps;
    (void)data_bps;
    return true;
}

bool canfd_port_receive(CanFdRawFrame *out) {
    (void)out;
    return false;
}

bool canfd_port_send(uint16_t id, const uint8_t *data, uint8_t length, bool brs) {
    (void)id;
    (void)brs;
    assert(length <= sizeof(last_can_tx));
    memcpy(last_can_tx, data, length);
    last_can_len = length;
    ++can_tx_count;
    return true;
}

uint32_t canfd_port_uid(uint8_t output[16]) {
    memset(output, 0, 16u);
    return 0u;
}

static void send_diag_request(SdoService *sdo,
                              DriveState *drive,
                              const DriveConfig *limits,
                              volatile SdoMailbox *mailbox,
                              uint32_t seq,
                              uint32_t page,
                              uint32_t arg1) {
    uint32_t req[16] = {0};
    req[0] = seq;
    req[1] = 0x52544c4bu;
    req[2] = SDO_OP_DIAGNOSTICS;
    req[3] = page;
    req[4] = arg1;
    req[8] = sdo->boot;
    req[15] = checksum_crc32(req, 60u);
    for (unsigned i = 0u; i < 16u; ++i)
        mailbox->request[i] = req[i];
    sdo_service(sdo, drive, limits, mailbox, 0u, 0x52544c4bu, sdo->revision, true, true);
    assert(mailbox->response[0] == seq);
    assert(mailbox->response[1] == SDO_OK);
    assert(checksum_crc32((const void *)mailbox->response, 252u) == mailbox->response[63]);
}

int main(void) {
    static SdoService sdo;
    static DriveState drive;
    static DriveConfig limits;
    static volatile SdoMailbox mailbox;
    static CanFdTransport canfd;

    memset(&sdo, 0, sizeof(sdo));
    memset(&drive, 0, sizeof(drive));
    memset(&limits, 0, sizeof(limits));
    memset((void *)&mailbox, 0, sizeof(mailbox));
    memset(&canfd, 0, sizeof(canfd));

    sdo.boot = 5u;
    sdo.save_client = -1;
    sdo.diagnostics[0] = 0x31474444u;
    sdo.cpu_load = (SdoCpuLoad){.background_busy_bp = 2400u,
                                .background_peak_us = 45u,
                                .communication_hz = 1000u,
                                .valid = true};
    sdo_mailbox_init(&sdo, &mailbox);

    const uint32_t periods[6] = {1000u, 1000u, 1000u, 2000u, 10000u, 1000u};
    profiler_init(100000000u, 40u, periods, 6u);
    event_log_init();

    const uint32_t s = profiler_isr_begin();
    test_platform_counter_ticks += 250u;
    profiler_isr_end(PROFILER_ISR_CURRENT, s);

    const ProfilerSpan bg = profiler_task_begin();
    test_platform_counter_ticks += 900u;
    profiler_task_end(PROFILER_TASK_CONTROL, bg);

    event_log_record_isr(
        (uint8_t)EVENT_KIND_TIMING_OVERRUN, (uint8_t)EVENT_LEVEL_ERROR, 0u, 100u, 4500u, 4000u);
    event_log_record_fg((uint8_t)EVENT_KIND_BOOT, (uint8_t)EVENT_LEVEL_INFO, 0u, 50u, 1u, sdo.boot);
    event_log_record_fg(
        (uint8_t)EVENT_KIND_COMM_SOURCE, (uint8_t)EVENT_LEVEL_INFO, 1u, 120u, 1u, 0x52544c4bu);

    send_diag_request(&sdo, &drive, &limits, &mailbox, 1u, 1u, 0u);
    assert(mailbox.response[7] == SDO_EXT_FAULTS_MAGIC);
    assert(mailbox.response[18] == SDO_CPU_LOAD_MAGIC);
    assert(mailbox.response[24] == SDO_TELEMETRY_MAGIC);
    const uint32_t packed = mailbox.response[25];
    assert((packed & 0xffu) == 3u);
    assert(((packed >> 8) & 0xffu) == PROFILER_MODULE_COUNT);
    assert(((packed >> 16) & 0xffu) == 1u);
    assert(((packed >> 24) & 0xffu) == 2u);
    assert(mailbox.response[26] == 100000000u);
    assert(mailbox.response[27] == 1u);
    assert(mailbox.response[28] == 2u);

    send_diag_request(&sdo, &drive, &limits, &mailbox, 2u, SDO_DIAG_PAGE_PROF_BASE + 1u, 0u);
    assert(mailbox.response[7] == SDO_PROFILER_MAGIC);
    assert((mailbox.response[8] & 0xffu) == 4u);
    assert(((mailbox.response[8] >> 8) & 0xffu) == 4u);
    assert((mailbox.response[10] & 0xffu) == PROFILER_ISR_CURRENT);
    assert(mailbox.response[11] == 1u);
    assert(mailbox.response[12] == 250u);

    send_diag_request(&sdo, &drive, &limits, &mailbox, 3u, SDO_DIAG_PAGE_ISR_LOG_BASE, 0u);
    assert(mailbox.response[7] == SDO_EVENT_LOG_MAGIC);
    assert((mailbox.response[8] & 0xffu) == EVENT_DOMAIN_ISR);
    assert(((mailbox.response[8] >> 8) & 0xffu) == 1u);
    assert(mailbox.response[11] == 1u && mailbox.response[12] == 100u &&
           mailbox.response[14] == 4500u);

    send_diag_request(&sdo, &drive, &limits, &mailbox, 4u, SDO_DIAG_PAGE_FG_LOG_BASE, 0u);
    assert(mailbox.response[7] == SDO_EVENT_LOG_MAGIC);
    assert((mailbox.response[8] & 0xffu) == EVENT_DOMAIN_FOREGROUND);
    assert(((mailbox.response[8] >> 8) & 0xffu) == 2u);
    assert(mailbox.response[11] == 1u && mailbox.response[16] == 2u);

    canfd.node_id = 1u;
    CanFdRawFrame rx = {.id = 0x601u, .length = 8u, .data = {0x11u, 0u, 0u, 0u}};
    canfd_sdo_receive(&canfd, &sdo, &rx, 200u);
    assert(can_tx_count == 1u && last_can_tx[0] == 0x91u && last_can_tx[1] == 0u);
    assert(byte_order_read_u32_le(last_can_tx + 4u) == SDO_TELEMETRY_MAGIC);

    rx.data[1] = 1u;
    rx.data[2] = (uint8_t)PROFILER_ISR_CURRENT;
    canfd_sdo_receive(&canfd, &sdo, &rx, 210u);
    assert(byte_order_read_u32_le(last_can_tx + 4u) == SDO_PROFILER_MAGIC);
    assert(byte_order_read_u32_le(last_can_tx + 16u) == 1u);
    assert(byte_order_read_u32_le(last_can_tx + 20u) == 250u);

    rx.data[1] = 2u;
    rx.data[2] = 1u;
    rx.data[3] = 0u;
    canfd_sdo_receive(&canfd, &sdo, &rx, 220u);
    assert(byte_order_read_u32_le(last_can_tx + 4u) == SDO_EVENT_LOG_MAGIC);
    assert(((byte_order_read_u32_le(last_can_tx + 8u) >> 8) & 0xffu) == 2u);

    send_diag_request(&sdo, &drive, &limits, &mailbox, 5u, SDO_DIAG_PAGE_RESET, 3u);
    send_diag_request(&sdo, &drive, &limits, &mailbox, 6u, 1u, 0u);
    assert(((mailbox.response[25] >> 16) & 0xffu) == 0u);
    assert(((mailbox.response[25] >> 24) & 0xffu) == 0u);
    ProfilerRecord rec;
    assert(profiler_read(PROFILER_ISR_CURRENT, &rec) && rec.calls == 0u);
    return 0;
}
