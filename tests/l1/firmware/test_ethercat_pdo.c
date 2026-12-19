#include "ethercat_pdo.h"
#include <assert.h>
#include <string.h>

static void test_default_full_layout(void) {
    EthercatRxPdoAssign rx;
    EthercatTxPdoAssign tx;
    ethercat_pdo_assign_init_default(&rx, &tx);
    EthercatPdoPlan plan;
    assert(ethercat_pdo_compile(&rx, &tx, &plan) == ETHERCAT_PDO_COMPILE_OK);
    assert(plan.rx_bytes == sizeof(EthercatCommand));
    assert(plan.tx_bytes == sizeof(EthercatFeedback));
    assert(plan.rx_mask ==
           (ETHERCAT_RX_GROUP_CONTROL | ETHERCAT_RX_GROUP_TUNING | ETHERCAT_RX_GROUP_MONITOR));
    assert(plan.tx_mask == (ETHERCAT_TX_GROUP_FEEDBACK | ETHERCAT_TX_GROUP_ECHO |
                            ETHERCAT_TX_GROUP_DIAGNOSTICS | ETHERCAT_TX_GROUP_MONITOR));

    EthercatCommand expected_rx = {0};
    expected_rx.controlword = 0x000fu;
    expected_rx.mode = 9;
    expected_rx.flags = 4u;
    expected_rx.sequence = 1234u;
    expected_rx.position = 1.5f;
    expected_rx.torque_kv = 0.25f;
    expected_rx.tuning_mask = 0xffu;
    expected_rx.monitor.revision = 42u;

    EthercatCommand unpacked = {0};
    ethercat_pdo_unpack_rx(&plan, &expected_rx, &unpacked);
    assert(memcmp(&expected_rx, &unpacked, sizeof(expected_rx)) == 0);

    EthercatFeedback expected_tx = {0};
    expected_tx.feedback.statusword = 0x0027u;
    expected_tx.feedback.iq = 2.75f;
    expected_tx.command_echo.controlword = 0x000fu;
    expected_tx.diagnostics[0] = 0x31474444u;
    expected_tx.monitor.sequence = 88u;

    uint8_t wire[sizeof(EthercatFeedback)] = {0};
    ethercat_pdo_pack_tx(&plan, &expected_tx, wire);
    assert(memcmp(&expected_tx, wire, sizeof(expected_tx)) == 0);
}

static void test_compact_and_reordered_assignments(void) {
    EthercatRxPdoAssign rx;
    EthercatTxPdoAssign tx;
    ethercat_pdo_assign_init_default(&rx, &tx);

    const uint8_t zero = 0u;
    const uint8_t one = 1u;
    const uint8_t two = 2u;
    const uint16_t rx_ctrl = ETHERCAT_RX_PDO_CONTROL;
    const uint16_t tx_fb = ETHERCAT_TX_PDO_FEEDBACK;
    const uint16_t tx_diag = ETHERCAT_TX_PDO_DIAGNOSTICS;

    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &zero, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_rx(&rx, 1u, 2u, &rx_ctrl, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &one, false, false) == ETHERCAT_PDO_OK);

    assert(ethercat_pdo_assign_write_tx(&tx, 0u, 1u, &zero, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_tx(&tx, 1u, 2u, &tx_fb, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_tx(&tx, 0u, 1u, &one, false, false) == ETHERCAT_PDO_OK);

    EthercatPdoPlan compact;
    assert(ethercat_pdo_compile(&rx, &tx, &compact) == ETHERCAT_PDO_COMPILE_OK);
    assert(compact.rx_bytes == 32u);
    assert(compact.tx_bytes == 60u);
    assert(compact.rx_mask == ETHERCAT_RX_GROUP_CONTROL);
    assert(compact.tx_mask == ETHERCAT_TX_GROUP_FEEDBACK);

    EthercatCommand src_rx = {0};
    src_rx.controlword = 0x000fu;
    src_rx.mode = 8;
    src_rx.sequence = 99u;
    src_rx.position = -3.25f;
    src_rx.velocity_kp = 9.0f;
    src_rx.monitor.revision = 7u;

    uint8_t compact_rx_wire[32];
    memcpy(compact_rx_wire, &src_rx, sizeof(compact_rx_wire));
    EthercatCommand unpacked = {0};
    unpacked.velocity_kp = 123.0f;
    unpacked.monitor.revision = 55u;
    ethercat_pdo_unpack_rx(&compact, compact_rx_wire, &unpacked);
    assert(unpacked.controlword == 0x000fu);
    assert(unpacked.mode == 8);
    assert(unpacked.sequence == 99u);
    assert(unpacked.position == -3.25f);
    assert(unpacked.velocity_kp == 0.0f);
    assert(unpacked.monitor.revision == 0u);

    /* Reordered TxPDO: [Diagnostics (148 B), Feedback (60 B)] = 208 B */
    assert(ethercat_pdo_assign_write_tx(&tx, 0u, 1u, &zero, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_tx(&tx, 1u, 2u, &tx_diag, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_tx(&tx, 2u, 2u, &tx_fb, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_tx(&tx, 0u, 1u, &two, false, false) == ETHERCAT_PDO_OK);

    EthercatPdoPlan reordered;
    assert(ethercat_pdo_compile(&rx, &tx, &reordered) == ETHERCAT_PDO_COMPILE_OK);
    assert(reordered.tx_bytes == 208u);
    assert(reordered.tx_mask == (ETHERCAT_TX_GROUP_FEEDBACK | ETHERCAT_TX_GROUP_DIAGNOSTICS));

    EthercatFeedback src_tx = {0};
    src_tx.feedback.statusword = 0x0027u;
    src_tx.feedback.velocity = 4.5f;
    src_tx.diagnostics[0] = 0x31474444u;
    src_tx.diagnostics[2] = 0x00000010u;

    uint8_t reordered_wire[208] = {0};
    ethercat_pdo_pack_tx(&reordered, &src_tx, reordered_wire);
    uint32_t diag0 = 0u, diag2 = 0u;
    uint16_t statusword = 0u;
    memcpy(&diag0, reordered_wire, sizeof(diag0));
    memcpy(&diag2, reordered_wire + 8u, sizeof(diag2));
    memcpy(&statusword, reordered_wire + 148u, sizeof(statusword));
    assert(diag0 == 0x31474444u);
    assert(diag2 == 0x00000010u);
    assert(statusword == 0x0027u);
}

static void test_validation_and_locking(void) {
    EthercatRxPdoAssign rx;
    EthercatTxPdoAssign tx;
    ethercat_pdo_assign_init_default(&rx, &tx);

    const uint8_t zero = 0u;
    const uint8_t one = 1u;
    const uint8_t two = 2u;
    const uint8_t overflow = 4u;
    const uint16_t rx_ctrl = ETHERCAT_RX_PDO_CONTROL;
    const uint16_t rx_tune = ETHERCAT_RX_PDO_TUNING;
    const uint16_t invalid = 0x1699u;

    /* Locked outside PreOP */
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &zero, false, true) == ETHERCAT_PDO_LOCKED);
    /* Complete access unsupported */
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &zero, true, false) ==
           ETHERCAT_PDO_UNSUPPORTED);
    /* Writing subindex > 0 while count != 0 must fail */
    assert(ethercat_pdo_assign_write_rx(&rx, 1u, 2u, &rx_ctrl, false, false) ==
           ETHERCAT_PDO_LOCKED);
    /* Bad length */
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 2u, &rx_ctrl, false, false) ==
           ETHERCAT_PDO_BAD_LENGTH);

    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &zero, false, false) == ETHERCAT_PDO_OK);
    /* Unknown PDO index */
    assert(ethercat_pdo_assign_write_rx(&rx, 1u, 2u, &invalid, false, false) ==
           ETHERCAT_PDO_BAD_VALUE);
    /* Out of bounds subindex */
    assert(ethercat_pdo_assign_write_rx(&rx, 4u, 2u, &rx_ctrl, false, false) ==
           ETHERCAT_PDO_UNSUPPORTED);
    /* Missing mandatory 0x1600 rejected */
    assert(ethercat_pdo_assign_write_rx(&rx, 1u, 2u, &rx_tune, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &one, false, false) == ETHERCAT_PDO_BAD_VALUE);
    /* Duplicate 0x1600 rejected */
    assert(ethercat_pdo_assign_write_rx(&rx, 1u, 2u, &rx_ctrl, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_rx(&rx, 2u, 2u, &rx_ctrl, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &two, false, false) == ETHERCAT_PDO_BAD_VALUE);
    /* Count overflow rejected */
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &overflow, false, false) ==
           ETHERCAT_PDO_BAD_VALUE);

    /* Compile rejects zero-count assignment */
    EthercatPdoPlan plan;
    assert(ethercat_pdo_compile(&rx, &tx, &plan) == ETHERCAT_PDO_COMPILE_BAD_RX);
    assert(ethercat_pdo_assign_write_rx(&rx, 0u, 1u, &one, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_assign_write_tx(&tx, 0u, 1u, &zero, false, false) == ETHERCAT_PDO_OK);
    assert(ethercat_pdo_compile(&rx, &tx, &plan) == ETHERCAT_PDO_COMPILE_BAD_TX);
}

int main(void) {
    test_default_full_layout();
    test_compact_and_reordered_assignments();
    test_validation_and_locking();
    return 0;
}
