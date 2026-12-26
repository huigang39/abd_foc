#ifndef ETHERCAT_PDO_H
#define ETHERCAT_PDO_H

#include "ethercat_protocol.h"
#include <stdbool.h>
#include <stdint.h>

enum {
    ETHERCAT_RX_PDO_CONTROL = 0x1600u,
    ETHERCAT_RX_PDO_TUNING = 0x1601u,
    ETHERCAT_RX_PDO_MONITOR = 0x1602u,
    ETHERCAT_RX_PDO_MAX = 3u,

    ETHERCAT_TX_PDO_FEEDBACK = 0x1a00u,
    ETHERCAT_TX_PDO_ECHO = 0x1a01u,
    ETHERCAT_TX_PDO_DIAGNOSTICS = 0x1a02u,
    ETHERCAT_TX_PDO_MONITOR = 0x1a03u,
    ETHERCAT_TX_PDO_MAX = 4u,

    ETHERCAT_RX_GROUP_CONTROL = 1u << 0,
    ETHERCAT_RX_GROUP_TUNING = 1u << 1,
    ETHERCAT_RX_GROUP_MONITOR = 1u << 2,

    ETHERCAT_TX_GROUP_FEEDBACK = 1u << 0,
    ETHERCAT_TX_GROUP_ECHO = 1u << 1,
    ETHERCAT_TX_GROUP_DIAGNOSTICS = 1u << 2,
    ETHERCAT_TX_GROUP_MONITOR = 1u << 3
};

typedef enum {
    ETHERCAT_PDO_OK = 0,
    ETHERCAT_PDO_UNSUPPORTED,
    ETHERCAT_PDO_BAD_LENGTH,
    ETHERCAT_PDO_BAD_VALUE,
    ETHERCAT_PDO_LOCKED
} EthercatPdoStatus;

typedef enum {
    ETHERCAT_PDO_COMPILE_OK = 0,
    ETHERCAT_PDO_COMPILE_BAD_RX,
    ETHERCAT_PDO_COMPILE_BAD_TX
} EthercatPdoCompileStatus;

typedef struct {
    uint16_t count;
    uint16_t values[ETHERCAT_RX_PDO_MAX];
} EthercatRxPdoAssign;

typedef struct {
    uint16_t count;
    uint16_t values[ETHERCAT_TX_PDO_MAX];
} EthercatTxPdoAssign;

typedef struct {
    uint16_t offset;
    uint16_t size;
} EthercatPdoSlice;

typedef struct {
    EthercatPdoSlice rx_slices[ETHERCAT_RX_PDO_MAX];
    EthercatPdoSlice tx_slices[ETHERCAT_TX_PDO_MAX];
    uint8_t rx_count;
    uint8_t tx_count;
    uint16_t rx_bytes;
    uint16_t tx_bytes;
    uint8_t rx_mask;
    uint8_t tx_mask;
} EthercatPdoPlan;

void ethercat_pdo_assign_init_default(EthercatRxPdoAssign *rx, EthercatTxPdoAssign *tx);
void ethercat_pdo_plan_init_default(EthercatPdoPlan *plan);

EthercatPdoStatus ethercat_pdo_assign_write_rx(EthercatRxPdoAssign *assign,
                                               uint8_t subindex,
                                               uint32_t size,
                                               const void *data,
                                               bool complete,
                                               bool locked);

EthercatPdoStatus ethercat_pdo_assign_write_tx(EthercatTxPdoAssign *assign,
                                               uint8_t subindex,
                                               uint32_t size,
                                               const void *data,
                                               bool complete,
                                               bool locked);

EthercatPdoCompileStatus ethercat_pdo_compile(const EthercatRxPdoAssign *rx,
                                              const EthercatTxPdoAssign *tx,
                                              EthercatPdoPlan *plan);

void ethercat_pdo_unpack_rx(const EthercatPdoPlan *plan, const void *wire, EthercatCommand *out);
void ethercat_pdo_pack_tx(const EthercatPdoPlan *plan, const EthercatFeedback *in, void *wire);

#endif
