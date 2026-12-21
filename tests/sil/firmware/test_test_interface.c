#include "ethercat_protocol.h"
#include "fault_selftest.h"
#include "host_test_probe.h"
#include "parameter_test_probe.h"
#include <assert.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

static void dump_contracts_json(const HostContractAbi *host_abi,
                                const ParameterStorageAbi *storage_abi) {
    printf("{\n");
    printf("  \"hostMailbox\": {\n");
    printf("    \"magic\": %u,\n", (unsigned)HOST_TEST_MAILBOX_MAGIC);
    printf("    \"version\": %u,\n", (unsigned)HOST_TEST_MAILBOX_VERSION);
    printf("    \"commandEchoMagic\": %u,\n", (unsigned)HOST_TEST_COMMAND_ECHO_MAGIC);
    printf("    \"mailboxBytes\": %u,\n", (unsigned)host_abi->mailbox_bytes);
    printf("    \"feedbackBytes\": %u,\n", (unsigned)host_abi->feedback_bytes);
    printf("    \"commandEchoBytes\": %u,\n", (unsigned)host_abi->command_echo_bytes);
    printf("    \"offsetCommit\": %u,\n", (unsigned)host_abi->offset_commit);
    printf("    \"offsetRequestCrc\": %u,\n", (unsigned)host_abi->offset_request_crc);
    printf("    \"offsetControlword\": %u,\n", (unsigned)host_abi->offset_controlword);
    printf("    \"offsetPublication\": %u,\n", (unsigned)host_abi->offset_publication);
    printf("    \"offsetFeedbackCrc\": %u,\n", (unsigned)host_abi->offset_feedback_crc);
    printf("    \"offsetFeedback\": %u,\n", (unsigned)host_abi->offset_feedback);
    printf("    \"offsetCommandEcho\": %u,\n", (unsigned)host_abi->offset_command_echo);
    printf("    \"tuningControlwordBit\": %u,\n", (unsigned)host_abi->tuning_controlword_bit);
    printf("    \"tuningSlotCount\": %u\n", (unsigned)host_abi->tuning_slot_count);
    printf("  },\n");
    printf("  \"ethercatProtocol\": {\n");
    printf("    \"magic\": %u,\n", (unsigned)ABD_PROTOCOL_MAGIC);
    printf("    \"rxBytes\": %u,\n", (unsigned)sizeof(EthercatCommand));
    printf("    \"txBytes\": %u,\n", (unsigned)sizeof(EthercatFeedback));
    printf("    \"offsetTxCommandEcho\": %u,\n",
           (unsigned)offsetof(EthercatFeedback, command_echo));
    printf("    \"offsetTxDiagnostics\": %u,\n", (unsigned)offsetof(EthercatFeedback, diagnostics));
    printf("    \"offsetTxMonitor\": %u\n", (unsigned)offsetof(EthercatFeedback, monitor));
    printf("  },\n");
    printf("  \"parameterStorage\": {\n");
    printf("    \"mailboxBytes\": %u,\n", (unsigned)storage_abi->parameter_mailbox_bytes);
    printf("    \"magic\": %u,\n", (unsigned)storage_abi->parameter_magic);
    printf("    \"maxEntries\": %u,\n", (unsigned)storage_abi->parameter_max_entries);
    printf("    \"dataMaxBytes\": %u,\n", (unsigned)storage_abi->parameter_data_max_bytes);
    printf("    \"recordHeaderBytes\": %u,\n",
           (unsigned)storage_abi->parameter_record_header_bytes);
    printf("    \"recordBuckets\": %u,\n", (unsigned)storage_abi->parameter_record_buckets);
    printf("    \"maxSlots\": %u,\n", (unsigned)storage_abi->parameter_max_slots);
    printf("    \"sectorBytes\": %u,\n", (unsigned)storage_abi->parameter_sector_bytes);
    printf("    \"slotBytes\": %u,\n", (unsigned)storage_abi->parameter_slot_bytes);
    printf("    \"snapshotStructBytes\": %u\n", (unsigned)storage_abi->parameter_snapshot_bytes);
    printf("  }\n");
    printf("}\n");
}

int main(int argc, char **argv) {
    HostContractAbi host_abi;
    host_test_contract_abi(&host_abi);
    ParameterStorageAbi storage_abi;
    parameter_test_storage_abi(&storage_abi);

    if (argc > 1 && strcmp(argv[1], "--dump-contracts") == 0) {
        dump_contracts_json(&host_abi, &storage_abi);
        return 0;
    }

    HostSelfTestReport host_report;
    assert(host_test_selftest(&host_report));
    assert(host_report.passed && host_report.checks_passed == host_report.checks_total);

    FaultSelfTestReport fault_report;
    assert(fault_test_selftest(&fault_report));
    assert(fault_report.passed && fault_report.checks_passed == fault_report.checks_total);

    static uint8_t scratch_flash[4096];
    ParameterStorageSelfTestReport storage_report;
    assert(parameter_test_storage_selftest(
        scratch_flash, sizeof(scratch_flash), 1024u, &storage_report));
    assert(storage_report.passed && storage_report.checks_passed == storage_report.checks_total);

    ParameterRamFlash flash;
    parameter_ram_flash_init(&flash, scratch_flash, sizeof(scratch_flash), 2048u, 1024u);
    ParameterStorage io = parameter_ram_flash_storage(&flash);
    uint8_t word[32];
    memset(word, 0xAA, sizeof(word));
    assert(io.program(io.context, 0u, word));
    assert(flash.program_ops == 1u);
    flash.fail_programs = true;
    assert(!io.program(io.context, 32u, word));
    flash.fail_programs = false;
    assert(io.erase(io.context, 0u));
    assert(flash.erase_ops == 1u && scratch_flash[0] == 0xFFu);

    assert(sizeof(EthercatCommand) == 244u);
    assert(sizeof(EthercatFeedback) == 460u);
    assert(host_abi.mailbox_bytes == 256u);
    assert(storage_abi.parameter_mailbox_bytes == 512u);
    assert(storage_abi.parameter_record_header_bytes == 24u);
    return 0;
}
