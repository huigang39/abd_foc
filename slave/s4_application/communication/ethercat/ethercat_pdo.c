#include "ethercat_pdo.h"
#include <stddef.h>
#include <string.h>

typedef struct {
    uint16_t index;
    uint16_t offset;
    uint16_t size;
    uint8_t bit;
} PdoGroupSpec;

enum {
    RX_CONTROL_SIZE = 32u,
    RX_TUNING_OFFSET = 32u,
    RX_TUNING_SIZE = 36u,
    RX_MONITOR_OFFSET = 68u,
    RX_MONITOR_SIZE = 176u,

    TX_FEEDBACK_SIZE = 60u,
    TX_ECHO_OFFSET = 60u,
    TX_ECHO_SIZE = 72u,
    TX_DIAGNOSTICS_OFFSET = 132u,
    TX_DIAGNOSTICS_SIZE = 188u,
    TX_MONITOR_OFFSET = 320u,
    TX_MONITOR_SIZE = 148u
};

_Static_assert(offsetof(EthercatCommand, velocity_kp) == RX_CONTROL_SIZE, "RxPdoControl size");
_Static_assert(offsetof(EthercatCommand, monitor) == RX_MONITOR_OFFSET, "RxPdoTuning size");
_Static_assert(sizeof(((EthercatCommand *)0)->monitor) == RX_MONITOR_SIZE, "RxPdoMonitor size");
_Static_assert(RX_CONTROL_SIZE + RX_TUNING_SIZE + RX_MONITOR_SIZE == sizeof(EthercatCommand),
               "RxPDO total size");

_Static_assert(offsetof(HostFeedback, tuning_sequence) == TX_FEEDBACK_SIZE, "TxPdoFeedback size");
_Static_assert(offsetof(EthercatFeedback, diagnostics) == TX_DIAGNOSTICS_OFFSET, "TxPdoEcho size");
_Static_assert(sizeof(((EthercatFeedback *)0)->diagnostics) == TX_DIAGNOSTICS_SIZE,
               "TxPdoDiagnostics size");
_Static_assert(offsetof(EthercatFeedback, monitor) == TX_MONITOR_OFFSET, "TxPdoMonitor offset");
_Static_assert(sizeof(((EthercatFeedback *)0)->monitor) == TX_MONITOR_SIZE, "TxPdoMonitor size");
_Static_assert(TX_FEEDBACK_SIZE + TX_ECHO_SIZE + TX_DIAGNOSTICS_SIZE + TX_MONITOR_SIZE ==
                   sizeof(EthercatFeedback),
               "TxPDO total size");

static const PdoGroupSpec RX_GROUPS[ETHERCAT_RX_PDO_MAX] = {
    {ETHERCAT_RX_PDO_CONTROL, 0u, RX_CONTROL_SIZE, ETHERCAT_RX_GROUP_CONTROL},
    {ETHERCAT_RX_PDO_TUNING, RX_TUNING_OFFSET, RX_TUNING_SIZE, ETHERCAT_RX_GROUP_TUNING},
    {ETHERCAT_RX_PDO_MONITOR, RX_MONITOR_OFFSET, RX_MONITOR_SIZE, ETHERCAT_RX_GROUP_MONITOR},
};

static const PdoGroupSpec TX_GROUPS[ETHERCAT_TX_PDO_MAX] = {
    {ETHERCAT_TX_PDO_FEEDBACK, 0u, TX_FEEDBACK_SIZE, ETHERCAT_TX_GROUP_FEEDBACK},
    {ETHERCAT_TX_PDO_ECHO, TX_ECHO_OFFSET, TX_ECHO_SIZE, ETHERCAT_TX_GROUP_ECHO},
    {ETHERCAT_TX_PDO_DIAGNOSTICS,
     TX_DIAGNOSTICS_OFFSET,
     TX_DIAGNOSTICS_SIZE,
     ETHERCAT_TX_GROUP_DIAGNOSTICS},
    {ETHERCAT_TX_PDO_MONITOR, TX_MONITOR_OFFSET, TX_MONITOR_SIZE, ETHERCAT_TX_GROUP_MONITOR},
};

static const PdoGroupSpec *find_group(const PdoGroupSpec *groups, unsigned count, uint16_t index) {
    for (unsigned i = 0u; i < count; ++i) {
        if (groups[i].index == index)
            return &groups[i];
    }
    return NULL;
}

static bool compile_direction(const uint16_t *values,
                              uint16_t count,
                              const PdoGroupSpec *groups,
                              unsigned max_groups,
                              uint8_t mandatory_bit,
                              EthercatPdoSlice *slices,
                              uint8_t *out_count,
                              uint16_t *out_bytes,
                              uint8_t *out_mask) {
    if (!count || count > max_groups)
        return false;
    uint8_t mask = 0u;
    uint16_t bytes = 0u;
    uint8_t slice_count = 0u;
    for (unsigned i = 0u; i < count; ++i) {
        const PdoGroupSpec *spec = find_group(groups, max_groups, values[i]);
        if (!spec || (mask & spec->bit))
            return false;
        mask |= spec->bit;
        if (slices) {
            if (slice_count > 0u &&
                (uint32_t)slices[slice_count - 1u].offset + slices[slice_count - 1u].size ==
                    spec->offset) {
                slices[slice_count - 1u].size =
                    (uint16_t)(slices[slice_count - 1u].size + spec->size);
            } else {
                slices[slice_count].offset = spec->offset;
                slices[slice_count].size = spec->size;
                ++slice_count;
            }
        } else {
            ++slice_count;
        }
        bytes = (uint16_t)(bytes + spec->size);
    }
    if (!(mask & mandatory_bit))
        return false;
    if (out_count)
        *out_count = slice_count;
    if (out_bytes)
        *out_bytes = bytes;
    if (out_mask)
        *out_mask = mask;
    return true;
}

static EthercatPdoStatus assign_write(uint16_t *count,
                                      uint16_t *values,
                                      const PdoGroupSpec *groups,
                                      unsigned max_groups,
                                      uint8_t mandatory_bit,
                                      uint8_t subindex,
                                      uint32_t size,
                                      const void *data,
                                      bool complete,
                                      bool locked) {
    if (complete || !data)
        return ETHERCAT_PDO_UNSUPPORTED;
    if (locked)
        return ETHERCAT_PDO_LOCKED;
    if (subindex == 0u) {
        if (size != sizeof(uint8_t))
            return ETHERCAT_PDO_BAD_LENGTH;
        uint8_t next = 0u;
        memcpy(&next, data, sizeof(next));
        if (next == 0u) {
            *count = 0u;
            return ETHERCAT_PDO_OK;
        }
        if (!compile_direction(
                values, next, groups, max_groups, mandatory_bit, NULL, NULL, NULL, NULL))
            return ETHERCAT_PDO_BAD_VALUE;
        *count = next;
        return ETHERCAT_PDO_OK;
    }
    if (subindex > max_groups)
        return ETHERCAT_PDO_UNSUPPORTED;
    if (*count != 0u)
        return ETHERCAT_PDO_LOCKED;
    if (size != sizeof(uint16_t))
        return ETHERCAT_PDO_BAD_LENGTH;
    uint16_t pdo = 0u;
    memcpy(&pdo, data, sizeof(pdo));
    if (!find_group(groups, max_groups, pdo))
        return ETHERCAT_PDO_BAD_VALUE;
    values[subindex - 1u] = pdo;
    return ETHERCAT_PDO_OK;
}

void ethercat_pdo_assign_init_default(EthercatRxPdoAssign *rx, EthercatTxPdoAssign *tx) {
    if (rx) {
        rx->count = ETHERCAT_RX_PDO_MAX;
        rx->values[0] = ETHERCAT_RX_PDO_CONTROL;
        rx->values[1] = ETHERCAT_RX_PDO_TUNING;
        rx->values[2] = ETHERCAT_RX_PDO_MONITOR;
    }
    if (tx) {
        tx->count = ETHERCAT_TX_PDO_MAX;
        tx->values[0] = ETHERCAT_TX_PDO_FEEDBACK;
        tx->values[1] = ETHERCAT_TX_PDO_ECHO;
        tx->values[2] = ETHERCAT_TX_PDO_DIAGNOSTICS;
        tx->values[3] = ETHERCAT_TX_PDO_MONITOR;
    }
}

void ethercat_pdo_plan_init_default(EthercatPdoPlan *plan) {
    EthercatRxPdoAssign rx;
    EthercatTxPdoAssign tx;
    ethercat_pdo_assign_init_default(&rx, &tx);
    (void)ethercat_pdo_compile(&rx, &tx, plan);
}

EthercatPdoStatus ethercat_pdo_assign_write_rx(EthercatRxPdoAssign *assign,
                                               uint8_t subindex,
                                               uint32_t size,
                                               const void *data,
                                               bool complete,
                                               bool locked) {
    if (!assign)
        return ETHERCAT_PDO_UNSUPPORTED;
    return assign_write(&assign->count,
                        assign->values,
                        RX_GROUPS,
                        ETHERCAT_RX_PDO_MAX,
                        ETHERCAT_RX_GROUP_CONTROL,
                        subindex,
                        size,
                        data,
                        complete,
                        locked);
}

EthercatPdoStatus ethercat_pdo_assign_write_tx(EthercatTxPdoAssign *assign,
                                               uint8_t subindex,
                                               uint32_t size,
                                               const void *data,
                                               bool complete,
                                               bool locked) {
    if (!assign)
        return ETHERCAT_PDO_UNSUPPORTED;
    return assign_write(&assign->count,
                        assign->values,
                        TX_GROUPS,
                        ETHERCAT_TX_PDO_MAX,
                        ETHERCAT_TX_GROUP_FEEDBACK,
                        subindex,
                        size,
                        data,
                        complete,
                        locked);
}

EthercatPdoCompileStatus ethercat_pdo_compile(const EthercatRxPdoAssign *rx,
                                              const EthercatTxPdoAssign *tx,
                                              EthercatPdoPlan *plan) {
    EthercatPdoPlan next = {0};
    if (!rx || !plan ||
        !compile_direction(rx->values,
                           rx->count,
                           RX_GROUPS,
                           ETHERCAT_RX_PDO_MAX,
                           ETHERCAT_RX_GROUP_CONTROL,
                           next.rx_slices,
                           &next.rx_count,
                           &next.rx_bytes,
                           &next.rx_mask))
        return ETHERCAT_PDO_COMPILE_BAD_RX;
    if (!tx || !compile_direction(tx->values,
                                  tx->count,
                                  TX_GROUPS,
                                  ETHERCAT_TX_PDO_MAX,
                                  ETHERCAT_TX_GROUP_FEEDBACK,
                                  next.tx_slices,
                                  &next.tx_count,
                                  &next.tx_bytes,
                                  &next.tx_mask))
        return ETHERCAT_PDO_COMPILE_BAD_TX;
    *plan = next;
    return ETHERCAT_PDO_COMPILE_OK;
}

void ethercat_pdo_unpack_rx(const EthercatPdoPlan *plan, const void *wire, EthercatCommand *out) {
    if (!out)
        return;
    if (!plan || !wire) {
        memset(out, 0, sizeof(*out));
        return;
    }
    if (plan->rx_bytes != sizeof(*out))
        memset(out, 0, sizeof(*out));
    const uint8_t *src = (const uint8_t *)wire;
    uint8_t *dst = (uint8_t *)out;
    uint16_t pos = 0u;
    for (unsigned i = 0u; i < plan->rx_count; ++i) {
        const EthercatPdoSlice s = plan->rx_slices[i];
        memcpy(dst + s.offset, src + pos, s.size);
        pos = (uint16_t)(pos + s.size);
    }
}

void ethercat_pdo_pack_tx(const EthercatPdoPlan *plan, const EthercatFeedback *in, void *wire) {
    if (!plan || !in || !wire)
        return;
    const uint8_t *src = (const uint8_t *)in;
    uint8_t *dst = (uint8_t *)wire;
    uint16_t pos = 0u;
    for (unsigned i = 0u; i < plan->tx_count; ++i) {
        const EthercatPdoSlice s = plan->tx_slices[i];
        memcpy(dst + pos, src + s.offset, s.size);
        pos = (uint16_t)(pos + s.size);
    }
}
