#ifndef HOST_TEST_PROBE_H
#define HOST_TEST_PROBE_H

#include "host.h"
#include "host_mailbox.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define HOST_TEST_MAILBOX_MAGIC 0x4A4C4E4Bu
#define HOST_TEST_MAILBOX_VERSION HOST_MAILBOX_VERSION
#define HOST_TEST_COMMAND_ECHO_MAGIC 0x31444D43u

typedef struct {
    uint32_t mailbox_bytes;
    uint32_t feedback_bytes;
    uint32_t command_echo_bytes;
    uint32_t offset_commit;
    uint32_t offset_request_crc;
    uint32_t offset_controlword;
    uint32_t offset_publication;
    uint32_t offset_feedback_crc;
    uint32_t offset_feedback;
    uint32_t offset_command_echo;
    uint32_t tuning_controlword_bit;
    uint32_t tuning_slot_count;
} HostContractAbi;

typedef struct {
    bool passed;
    uint32_t checks_passed;
    uint32_t checks_total;
    uint32_t failed_mask;
} HostSelfTestReport;

void host_test_contract_abi(HostContractAbi *out);
void host_test_prepare_request(volatile HostMailbox *mailbox,
                               uint32_t session,
                               uint32_t commit,
                               uint32_t lease_us,
                               uint32_t request,
                               uint16_t controlword,
                               int8_t mode,
                               uint8_t flags,
                               uint32_t sequence);
bool host_test_verify_feedback(const volatile HostMailbox *mailbox);
bool host_test_selftest(HostSelfTestReport *report);

#endif
