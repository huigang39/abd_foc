#include "host_test_probe.h"
#include <stddef.h>
#include <string.h>

void host_test_contract_abi(HostContractAbi *out) {
    if (!out)
        return;
    out->mailbox_bytes = (uint32_t)sizeof(HostMailbox);
    out->feedback_bytes = (uint32_t)sizeof(HostFeedback);
    out->command_echo_bytes = (uint32_t)sizeof(HostCommandEcho);
    out->offset_commit = (uint32_t)offsetof(HostMailbox, commit);
    out->offset_request_crc = (uint32_t)offsetof(HostMailbox, reserved);
    out->offset_controlword = (uint32_t)offsetof(HostMailbox, controlword);
    out->offset_publication = (uint32_t)offsetof(HostMailbox, publication);
    out->offset_feedback_crc = (uint32_t)offsetof(HostMailbox, reserved_out);
    out->offset_feedback = (uint32_t)offsetof(HostMailbox, feedback);
    out->offset_command_echo = (uint32_t)offsetof(HostMailbox, command_echo);
    out->tuning_controlword_bit = HOST_CONTROLWORD_TUNING_WRITE;
    out->tuning_slot_count = HOST_TUNING_SLOT_COUNT;
}

void host_test_prepare_request(volatile HostMailbox *mailbox,
                               uint32_t session,
                               uint32_t commit,
                               uint32_t lease_us,
                               uint32_t request,
                               uint16_t controlword,
                               int8_t mode,
                               uint8_t flags,
                               uint32_t sequence) {
    if (!mailbox)
        return;
    mailbox->magic = HOST_TEST_MAILBOX_MAGIC;
    mailbox->version = HOST_TEST_MAILBOX_VERSION;
    mailbox->size = (uint32_t)sizeof(HostMailbox);
    mailbox->session = session;
    mailbox->lease_us = lease_us;
    mailbox->request = request;
    mailbox->controlword = controlword;
    mailbox->mode = mode;
    mailbox->flags = flags;
    mailbox->sequence = sequence;
    mailbox->commit = commit;
    mailbox->reserved = host_request_checksum(mailbox);
}

bool host_test_verify_feedback(const volatile HostMailbox *mailbox) {
    if (!mailbox)
        return false;
    if (mailbox->magic != HOST_TEST_MAILBOX_MAGIC)
        return false;
    if (mailbox->version != HOST_TEST_MAILBOX_VERSION)
        return false;
    if (mailbox->size != (uint32_t)sizeof(HostMailbox))
        return false;
    if ((mailbox->publication & 1u) != 0u)
        return false;
    if (mailbox->reserved_out != host_feedback_checksum(mailbox))
        return false;
    return true;
}

bool host_test_selftest(HostSelfTestReport *report) {
    HostSelfTestReport local = {0};
    local.checks_total = 4u;

    HostContractAbi abi;
    host_test_contract_abi(&abi);
    if (abi.mailbox_bytes == 256u && abi.offset_commit == 12u && abi.offset_request_crc == 28u &&
        abi.offset_controlword == 32u && abi.offset_publication == 100u &&
        abi.offset_feedback_crc == 120u && abi.offset_feedback == 124u &&
        abi.offset_command_echo == 224u) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 0;
    }

    if (host_commit_newer(2u, 0u) && host_commit_newer(4u, 2u) &&
        host_commit_newer(2u, 0xFFFFFFFEu) && !host_commit_newer(0u, 2u) &&
        !host_commit_newer(3u, 2u) && !host_commit_newer(2u, 2u)) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 1;
    }

    HostMailbox box;
    memset(&box, 0, sizeof(box));
    host_test_prepare_request(&box, 0x52544C4Bu, 2u, 500000u, 1u, 6u, 9, 0u, 1u);
    const uint32_t good_req_crc = box.reserved;
    box.values[0] = 1.25f;
    const uint32_t changed_req_crc = host_request_checksum(&box);
    if (good_req_crc != 0u && good_req_crc != changed_req_crc) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 2;
    }

    box.publication = 2u;
    box.status = 1u;
    box.accepted_commit = 2u;
    box.accepted_session = 0x52544C4Bu;
    box.feedback.statusword = 0x0021u;
    box.command_echo.magic = HOST_TEST_COMMAND_ECHO_MAGIC;
    box.command_echo.commit = 2u;
    box.command_echo.session = 0x52544C4Bu;
    box.command_echo.flags = 3u;
    box.reserved_out = host_feedback_checksum(&box);
    const bool valid_ok = host_test_verify_feedback(&box);
    box.feedback.statusword = 0x0027u;
    const bool tampered_rejected = !host_test_verify_feedback(&box);
    if (valid_ok && tampered_rejected) {
        local.checks_passed++;
    } else {
        local.failed_mask |= 1u << 3;
    }

    local.passed = (local.checks_passed == local.checks_total);
    if (report)
        *report = local;
    return local.passed;
}
