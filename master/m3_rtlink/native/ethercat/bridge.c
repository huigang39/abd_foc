#include "bus_health.h"
#include "capture_guard.h"
#include "ethercat.h"
#include "process_retry.h"
#include "station_alias.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef WIN32
#include <mmsystem.h>
#include <windows.h>
#endif

#define IO_CAPACITY (64u * 1024u)
static uint8_t *iomap;
static int opened, configured, expected_wkc, ownership_lost;
static EthercatProcessBatch process_batch;
static char scan_error[512];

static int valid(uint16_t slave) {
    return opened && !ownership_lost && slave > 0 && slave <= ec_slavecount;
}
#ifndef WIN32
int ethercat_available(void) {
    return 1;
}
#endif
typedef struct {
    char name[128], description[128];
} EthercatAdapterInfo;

typedef struct {
    uint32_t vendor, product, revision, serial, input_bits, output_bits;
    uint16_t position, alias, state, al_code, mailbox_protocols, reserved;
    char name[128];
} EthercatSlaveInfo;

int ethercat_adapters(EthercatAdapterInfo *items, int capacity) {
    if (!items || capacity <= 0)
        return 0;
    ec_adaptert *list = ec_find_adapters(), *p = list;
    int n = 0;
    while (p && n < capacity) {
        snprintf(items[n].name, 128, "%s", p->name);
        snprintf(items[n].description, 128, "%s", p->desc);
        n++;
        p = p->next;
    }
    ec_free_adapters(list);
    return n;
}

void ethercat_close(void);

static int open_socket(const char *interface_name) {
    scan_error[0] = 0;
    if (opened)
        return -1;
    if (!ec_init(interface_name))
        return -2;
    opened = 1;
    configured = 0;
    ownership_lost = 0;
    memset(&process_batch, 0, sizeof(process_batch));
#ifdef WIN32
    timeBeginPeriod(1);
#endif
    return 1;
}

static int detect(void) {
    uint16_t count = 0;
    int n = -1;
    for (int retry = 0; retry < 5; retry++) {
        n = ec_BRD(0, ECT_REG_TYPE, sizeof(count), &count, EC_TIMEOUTRET3);
        if (n > 0)
            break;
        osal_usleep(20000);
    }
    if (n <= 0) {
        snprintf(scan_error,
                 sizeof(scan_error),
                 "Discovery BRD WKC=%d after 5 attempts; %s",
                 n,
                 n == 0 ? "received frame without slave response" : "no returned EtherCAT frame");
        return -3;
    }
    if (n >= EC_MAXSLAVE) {
        snprintf(
            scan_error, sizeof(scan_error), "Detected %d slaves; maximum %d", n, EC_MAXSLAVE - 1);
        return -6;
    }
    return n;
}

int ethercat_probe(const char *interface_name, uint16_t *states, int capacity) {
    if (!interface_name || !states || capacity <= 0)
        return -1;
    int result = open_socket(interface_name);
    if (result <= 0)
        return result;
#ifdef WIN32
    result = ethercat_capture_check_primary(250, scan_error, sizeof(scan_error));
#else
    result = ethercat_capture_check_primary(40, scan_error, sizeof(scan_error));
#endif
    if (result <= 0) {
        ethercat_close();
        return result;
    }
    int n = detect();
    if (n <= 0) {
        ethercat_close();
        return n;
    }
    if (n > capacity) {
        ethercat_close();
        return -6;
    }
    for (int i = 0; i < n; i++) {
        uint16_t state = 0;
        int wkc = ec_APRD((uint16_t)(0 - i), ECT_REG_ALSTAT, 2, &state, EC_TIMEOUTRET3);
        if (wkc != 1) {
            snprintf(scan_error, sizeof(scan_error), "Slave %d AL state read WKC=%d", i + 1, wkc);
            ethercat_close();
            return -4;
        }
        states[i] = etohs(state);
    }
    return n;
}

int ethercat_open(const char *interface_name) {
    uint16_t states[EC_MAXSLAVE];
    int n = ethercat_probe(interface_name, states, EC_MAXSLAVE);
    if (n <= 0)
        return n;
    for (int i = 0; i < n; i++) {
        if ((states[i] & 0x0f) == EC_STATE_OPERATIONAL) {
            ethercat_close();
            return -5;
        }
    }
    configured = 1;
    ecx_context.manualstatechange = 0;
    int found = ec_config_init(FALSE);
    for (int i = 1; i <= found; ++i) {
        if ((ec_slave[i].eep_man == 0x46494946u && ec_slave[i].eep_id == 0x41434341u) ||
            ec_slave[i].eep_man == 0x00075500u)
            ec_slave[i].CoEdetails &= (uint8_t)~ECT_COEDET_SDOCA;
    }
    if (found > 0)
        ec_statecheck(0, EC_STATE_PRE_OP, EC_TIMEOUTSTATE);
    int check = ethercat_capture_check_primary(0, scan_error, sizeof(scan_error));
    if (check <= 0) {
        ownership_lost = 1;
        ethercat_close();
        return check;
    }
    if (found <= 0) {
        snprintf(scan_error,
                 sizeof(scan_error),
                 "BRD detected %d slaves, ec_config_init returned %d",
                 n,
                 found);
        configured = 0;
        ethercat_close();
        return -3;
    }
    return found;
}

void ethercat_close(void) {
    if (opened) {
        ownership_lost |= ethercat_capture_conflict();
        if (iomap)
            memset(iomap, 0, IO_CAPACITY);
        if (iomap && !ownership_lost) {
            ec_send_processdata();
            ec_receive_processdata(EC_TIMEOUTRET);
        }
        if (configured && !ownership_lost) {
            ec_slave[0].state = EC_STATE_INIT;
            ec_writestate(0);
            ec_statecheck(0, EC_STATE_INIT, EC_TIMEOUTSTATE);
        }
        ec_close();
        opened = 0;
#ifdef WIN32
        timeEndPeriod(1);
#endif
    }
    free(iomap);
    iomap = NULL;
    expected_wkc = 0;
    configured = 0;
}

int ethercat_health(uint16_t expected_state) {
    if (!opened || !configured)
        return ETHERCAT_BUS_NO_RESPONSE;
    int result = ethercat_capture_check_primary(0, scan_error, sizeof(scan_error));
    if (result > 0)
        result = ethercat_bus_health(&ecx_context, expected_state, scan_error, sizeof(scan_error));
    if (ethercat_capture_conflict())
        result = ethercat_capture_check_primary(0, scan_error, sizeof(scan_error));
    if (result <= 0 && result != ETHERCAT_BUS_STATE)
        ownership_lost = 1;
    return result;
}

int ethercat_slave(uint16_t index, EthercatSlaveInfo *out) {
    if (!out || !valid(index))
        return 0;
    ec_readstate();
    ec_slavet *s = &ec_slave[index];
    memset(out, 0, sizeof(*out));
    out->vendor = s->eep_man;
    out->product = s->eep_id;
    out->revision = s->eep_rev;
    uint8_t owner = s->eep_pdi;
    out->serial = (uint32_t)ec_readeeprom(index, 0x000e, EC_TIMEOUTEEP);
    if (owner)
        ec_eeprom2pdi(index);
    out->input_bits = s->Ibits;
    out->output_bits = s->Obits;
    out->position = index;
    out->alias = s->aliasadr;
    out->state = s->state;
    out->al_code = s->ALstatuscode;
    out->mailbox_protocols = s->mbx_proto;
    snprintf(out->name, 128, "%s", s->name);
    return 1;
}

int ethercat_alias_begin(uint16_t slave, uint8_t *owner) {
    return valid(slave) && owner ? ethercat_sii_begin(&ecx_context, slave, owner) : 0;
}

void ethercat_alias_error(char *data, int capacity) {
    if (data && capacity > 0)
        snprintf(data, (size_t)capacity, "%s", ethercat_sii_error());
}

int ethercat_alias_end(uint16_t slave, uint8_t owner) {
    return valid(slave) ? ethercat_sii_end(&ecx_context, slave, owner) : 0;
}

int ethercat_alias_header(uint16_t slave, uint8_t *data) {
    return valid(slave) && data ? ethercat_sii_header(&ecx_context, slave, data) : 0;
}

int ethercat_alias_word(uint16_t slave, uint16_t word, uint16_t value) {
    return valid(slave) ? ethercat_sii_write(&ecx_context, slave, word, value) : 0;
}

int ethercat_alias_active(uint16_t slave, uint16_t *value) {
    return valid(slave) && value ? ethercat_sii_active_alias(&ecx_context, slave, value) : 0;
}

static int target_has_error(uint16_t slave) {
    if (slave > 0)
        return (ec_slave[slave].state & EC_STATE_ERROR) != 0;
    if (ec_slave[0].state & EC_STATE_ERROR)
        return 1;
    for (int i = 1; i <= ec_slavecount; i++) {
        if (ec_slave[i].state & EC_STATE_ERROR)
            return 1;
    }
    return 0;
}

static int target_in_state(uint16_t slave, uint16_t state) {
    if (slave > 0)
        return (ec_slave[slave].state & 0x0f) == state && !(ec_slave[slave].state & EC_STATE_ERROR);
    for (int i = 1; i <= ec_slavecount; i++) {
        if ((ec_slave[i].state & 0x0f) != state || (ec_slave[i].state & EC_STATE_ERROR))
            return 0;
    }
    return ec_slavecount > 0;
}

static int target_any_in_op(uint16_t slave) {
    if (slave > 0)
        return (ec_slave[slave].state & 0x0f) == EC_STATE_OPERATIONAL;
    for (int i = 1; i <= ec_slavecount; i++) {
        if ((ec_slave[i].state & 0x0f) == EC_STATE_OPERATIONAL)
            return 1;
    }
    return 0;
}

static void record_state_failure(uint16_t slave, uint16_t state) {
    ec_readstate();
    uint16_t report_slave = slave;
    uint16_t report_state = ec_slave[slave].state;
    uint16_t al_code = ec_slave[slave].ALstatuscode;
    if (slave == 0) {
        for (int i = 1; i <= ec_slavecount; i++) {
            if ((ec_slave[i].state & 0x0f) != state || (ec_slave[i].state & EC_STATE_ERROR) ||
                ec_slave[i].ALstatuscode) {
                report_slave = (uint16_t)i;
                report_state = ec_slave[i].state;
                al_code = ec_slave[i].ALstatuscode;
                break;
            }
        }
    }
    if (al_code) {
        snprintf(scan_error,
                 sizeof(scan_error),
                 "Slave %u state transition to 0x%02X remained at 0x%02X (AL 0x%04X: %s)",
                 (unsigned)report_slave,
                 (unsigned)state,
                 (unsigned)report_state,
                 (unsigned)al_code,
                 ec_ALstatuscode2string(al_code));
    } else {
        snprintf(scan_error,
                 sizeof(scan_error),
                 "Slave %u state transition to 0x%02X remained at 0x%02X",
                 (unsigned)report_slave,
                 (unsigned)state,
                 (unsigned)report_state);
    }
}

int ethercat_state(uint16_t slave, uint16_t state) {
    if (!opened || ownership_lost || (!valid(slave) && slave != 0))
        return 0;
    ec_readstate();
    int downward = (state == EC_STATE_INIT || state == EC_STATE_PRE_OP);
    if (downward) {
        if (target_any_in_op(slave)) {
            ec_slave[slave].state = EC_STATE_SAFE_OP;
            if (ec_writestate(slave) > 0)
                (void)ec_statecheck(slave, EC_STATE_SAFE_OP, EC_TIMEOUTSTATE / 4);
            ec_readstate();
        }
        ec_slave[slave].state = state;
        if (ec_writestate(slave) <= 0)
            return 0;
        uint16_t actual = ec_statecheck(slave, state, EC_TIMEOUTSTATE);
        ec_readstate();
        if (actual != state || !target_in_state(slave, state)) {
            if (slave == 0) {
                for (int i = 1; i <= ec_slavecount; i++) {
                    if ((ec_slave[i].state & EC_STATE_ERROR) ||
                        (ec_slave[i].state & 0x0f) != state) {
                        ec_slave[i].state = (uint16_t)(state | EC_STATE_ACK);
                        (void)ec_writestate((uint16_t)i);
                    }
                }
            }
            ec_slave[slave].state = (uint16_t)(state | EC_STATE_ACK);
            if (ec_writestate(slave) <= 0)
                return 0;
            actual = ec_statecheck(slave, state, EC_TIMEOUTSTATE);
            ec_readstate();
        }
        if (actual != state || !target_in_state(slave, state)) {
            record_state_failure(slave, state);
            return 0;
        }
        return 1;
    }

    if (target_has_error(slave)) {
        uint16_t base = (uint16_t)(ec_slave[slave].state & 0x0f);
        if (base == 0)
            base = EC_STATE_PRE_OP;
        if (slave == 0) {
            for (int i = 1; i <= ec_slavecount; i++) {
                if (ec_slave[i].state & EC_STATE_ERROR) {
                    uint16_t sbase = (uint16_t)(ec_slave[i].state & 0x0f);
                    if (sbase == 0)
                        sbase = EC_STATE_PRE_OP;
                    ec_slave[i].state = (uint16_t)(sbase | EC_STATE_ACK);
                    (void)ec_writestate((uint16_t)i);
                }
            }
        } else {
            ec_slave[slave].state = (uint16_t)(base | EC_STATE_ACK);
            (void)ec_writestate(slave);
        }
        (void)ec_statecheck(slave, base, EC_TIMEOUTSTATE / 4);
        ec_readstate();
    }

    ec_slave[slave].state = state;
    if (ec_writestate(slave) <= 0)
        return 0;
    const int slice_us = 20000;
    const int steps = EC_TIMEOUTSTATE / slice_us;
    uint16_t actual = 0;
    for (int step = 0; step < steps; step++) {
        actual = ec_statecheck(slave, state, slice_us);
        if (actual == state) {
            ec_readstate();
            if (target_in_state(slave, state))
                return 1;
        }
        if (ec_slave[slave].state & EC_STATE_ERROR)
            break;
        ec_readstate();
        if (target_has_error(slave))
            break;
    }
    record_state_failure(slave, state);
    return 0;
}

int ethercat_unmap(void) {
    if (!opened)
        return 0;
    int state_ok = ethercat_state(0, EC_STATE_PRE_OP);
    free(iomap);
    iomap = NULL;
    expected_wkc = 0;
    memset(&ec_group[0], 0, sizeof(ec_group[0]));
    int fmmu_ok = 1;
    for (int i = 0; i <= ec_slavecount; i++) {
        uint8_t used = ec_slave[i].FMMUunused;
        if (used > EC_MAXFMMU)
            used = EC_MAXFMMU;
        ec_slave[i].outputs = NULL;
        ec_slave[i].inputs = NULL;
        ec_slave[i].Ostartbit = 0;
        ec_slave[i].Istartbit = 0;
        ec_slave[i].Obits = 0;
        ec_slave[i].Ibits = 0;
        ec_slave[i].Obytes = 0;
        ec_slave[i].Ibytes = 0;
        ec_slave[i].FMMUunused = 0;
        memset(ec_slave[i].FMMU, 0, sizeof(ec_slave[i].FMMU));
        if (i && !ownership_lost) {
            if (ec_slave[i].hasdc)
                ec_dcsync0((uint16_t)i, FALSE, 0, 0);
            if (state_ok) {
                for (uint8_t f = 0; f < used; f++) {
                    if (ec_FPWR(ec_slave[i].configadr,
                                (uint16_t)(ECT_REG_FMMU0 + sizeof(ec_fmmut) * f),
                                sizeof(ec_fmmut),
                                &ec_slave[i].FMMU[f],
                                EC_TIMEOUTRET3) <= 0) {
                        if (fmmu_ok && !scan_error[0]) {
                            snprintf(scan_error,
                                     sizeof(scan_error),
                                     "Slave %d FMMU%u unmap FPWR failed",
                                     i,
                                     (unsigned)f);
                        }
                        fmmu_ok = 0;
                    }
                }
            }
        }
    }
    return state_ok && fmmu_ok;
}

int ethercat_map(void) {
    if (!opened || iomap)
        return 0;
    iomap = (uint8_t *)calloc(1, IO_CAPACITY);
    if (!iomap)
        return 0;
    ecx_context.manualstatechange = 1;
    int bytes = ec_config_map(iomap);
    if (bytes <= 0 || (uint32_t)bytes > IO_CAPACITY) {
        if (!scan_error[0] && !EcatError) {
            snprintf(scan_error, sizeof(scan_error), "SOEM ec_config_map returned %d bytes", bytes);
        }
        free(iomap);
        iomap = NULL;
        return 0;
    }
    uint32_t covered = 0;
    for (unsigned i = 0; i < ec_group[0].nsegments; i++) {
        if (ec_group[0].IOsegment[i] > EC_MAXLRWDATA - EC_FIRSTDCDATAGRAM) {
            free(iomap);
            iomap = NULL;
            return 0;
        }
        covered += ec_group[0].IOsegment[i];
    }
    if (covered != (uint32_t)bytes) {
        free(iomap);
        iomap = NULL;
        return 0;
    }
    expected_wkc = ec_group[0].outputsWKC * 2 + ec_group[0].inputsWKC;
    return expected_wkc;
}

int ethercat_start(void) {
    if (!iomap)
        return 0;
    if (ec_statecheck(0, EC_STATE_SAFE_OP, EC_TIMEOUTSTATE) != EC_STATE_SAFE_OP) {
        record_state_failure(0, EC_STATE_SAFE_OP);
        return 0;
    }
    for (int w = 0; w < 5; w++) {
        ec_send_processdata();
        ec_receive_processdata(EC_TIMEOUTRET);
        osal_usleep(1000);
    }
    ec_slave[0].state = EC_STATE_OPERATIONAL;
    if (ec_writestate(0) <= 0)
        return 0;
    for (int i = 0; i < 300; i++) {
        ec_send_processdata();
        ec_receive_processdata(EC_TIMEOUTRET);
        if (ec_statecheck(0, EC_STATE_OPERATIONAL, 1000) == EC_STATE_OPERATIONAL) {
            ec_send_processdata();
            ec_receive_processdata(EC_TIMEOUTRET);
            return 1;
        }
        if (ec_slave[0].state & EC_STATE_ERROR)
            break;
        osal_usleep(1000);
    }
    record_state_failure(0, EC_STATE_OPERATIONAL);
    return 0;
}

int ethercat_watchdog(uint16_t slave, uint32_t timeout_ms) {
    if (!valid(slave) || timeout_ms == 0u)
        return 0;
    const uint16_t cfg = ec_slave[slave].configadr;
    uint16_t raw_div = 0;
    int wkc = ec_FPRD(cfg, 0x0400, sizeof(raw_div), &raw_div, EC_TIMEOUTRET);
    uint16_t div = wkc > 0 ? etohs(raw_div) : 0u;
    if (div == 0u) {
        div = 2498u;
        uint16_t wdiv = htoes(div);
        if (ec_FPWR(cfg, 0x0400, sizeof(wdiv), &wdiv, EC_TIMEOUTRET) <= 0)
            return 0;
    }
    const uint64_t tick_ns = ((uint64_t)div + 2u) * 40u;
    uint64_t ticks = ((uint64_t)timeout_ms * 1000000u + tick_ns / 2u) / tick_ns;
    if (ticks < 100u)
        ticks = 100u;
    if (ticks > 65000u)
        ticks = 65000u;
    uint16_t wd = htoes((uint16_t)ticks);
    return ec_FPWR(cfg, 0x0420, sizeof(wd), &wd, EC_TIMEOUTRET) > 0;
}

int ethercat_dc(uint16_t slave, uint32_t period_ns, int enable) {
    if (!valid(slave) || !iomap)
        return 0;
    if (enable) {
        if (!ec_configdc() || !ec_slave[slave].hasdc)
            return 0;
        ec_dcsync0(slave, TRUE, period_ns, 0);
    } else if (ec_slave[slave].hasdc) {
        ec_dcsync0(slave, FALSE, 0, 0);
    }
    return 1;
}

int ethercat_exchange(int timeout_us, int retry) {
    if (!iomap)
        return -2;
    if (ethercat_capture_conflict())
        return ETHERCAT_BUS_FOREIGN;
    int wkc = ethercat_process_attempt(&ecx_context, &process_batch, timeout_us, retry);
    if (ethercat_capture_conflict())
        return ETHERCAT_BUS_FOREIGN;
    int failure = ethercat_capture_failure();
    if (failure)
        return failure == 2 ? -3 : -4;
    return wkc;
}

void ethercat_transport_details(char *data, int capacity) {
    if (!data || capacity <= 0)
        return;
    data[0] = 0;
    if (opened)
        ethercat_capture_details_primary(data, capacity);
}

void ethercat_backend(char *data, int capacity) {
    if (!data || capacity <= 0)
        return;
    snprintf(data, (size_t)capacity, "%s", ethercat_backend_label());
}

int ethercat_inputs(uint16_t slave, uint8_t *data, int capacity) {
    if (!valid(slave) || !iomap || capacity < 0)
        return -1;
    const uint32_t bits = ec_slave[slave].Ibits;
    if (bits == 0u)
        return 0;
    if (!data || !ec_slave[slave].inputs)
        return -1;
    const uint32_t size_u = bits / 8u + ((bits % 8u) != 0u ? 1u : 0u);
    if (size_u > (uint32_t)capacity)
        return -1;
    if (ec_slave[slave].Istartbit == 0u) {
        memcpy(data, ec_slave[slave].inputs, size_u);
        const unsigned rem = bits & 7u;
        if (rem)
            data[size_u - 1u] &= (uint8_t)((1u << rem) - 1u);
        return (int)size_u;
    }
    memset(data, 0, size_u);
    for (uint32_t i = 0; i < bits; i++) {
        const uint32_t bit = ec_slave[slave].Istartbit + i;
        data[i / 8u] |= ((ec_slave[slave].inputs[bit / 8u] >> (bit % 8u)) & 1u) << (i % 8u);
    }
    return (int)size_u;
}

int ethercat_outputs(uint16_t slave, const uint8_t *data, int size) {
    if (!valid(slave) || !iomap || size < 0)
        return 0;
    const uint32_t bits = ec_slave[slave].Obits;
    const uint32_t size_u = bits / 8u + ((bits % 8u) != 0u ? 1u : 0u);
    if ((uint32_t)size != size_u)
        return 0;
    if (bits == 0u)
        return 1;
    if (!data || !ec_slave[slave].outputs)
        return 0;
    if (ec_slave[slave].Ostartbit == 0u) {
        const uint32_t full_bytes = bits / 8u;
        if (full_bytes)
            memcpy(ec_slave[slave].outputs, data, full_bytes);
        const unsigned rem = bits & 7u;
        if (rem) {
            const uint8_t mask = (uint8_t)((1u << rem) - 1u);
            ec_slave[slave].outputs[full_bytes] =
                (uint8_t)((ec_slave[slave].outputs[full_bytes] & ~mask) |
                          (data[full_bytes] & mask));
        }
        return 1;
    }
    for (uint32_t i = 0; i < bits; i++) {
        const uint32_t bit = ec_slave[slave].Ostartbit + i;
        const uint8_t mask = (uint8_t)(1u << (bit % 8u));
        uint8_t *dst = ec_slave[slave].outputs + bit / 8u;
        *dst = (*dst & ~mask) | ((data[i / 8u] & (1u << (i % 8u))) ? mask : 0);
    }
    return 1;
}

int ethercat_sdo_read_timeout(
    uint16_t slave, uint16_t index, uint8_t sub, uint8_t *data, int capacity, int timeout_us) {
    if (!valid(slave))
        return -1;
    int size = capacity;
    int timeout = timeout_us > 0 ? timeout_us : EC_TIMEOUTRXM;
    int wkc = ec_SDOread(slave, index, sub, FALSE, &size, data, timeout);
    return wkc > 0 && size >= 0 && size <= capacity ? size : -1;
}

int ethercat_sdo_read(uint16_t slave, uint16_t index, uint8_t sub, uint8_t *data, int capacity) {
    return ethercat_sdo_read_timeout(slave, index, sub, data, capacity, EC_TIMEOUTRXM);
}

int ethercat_sdo_write_timeout(
    uint16_t slave, uint16_t index, uint8_t sub, const uint8_t *data, int size, int timeout_us) {
    if (!valid(slave))
        return 0;
    int timeout = timeout_us > 0 ? timeout_us : EC_TIMEOUTRXM;
    return ec_SDOwrite(slave, index, sub, FALSE, size, (void *)data, timeout) > 0;
}

int ethercat_sdo_write(uint16_t slave, uint16_t index, uint8_t sub, const uint8_t *data, int size) {
    return ethercat_sdo_write_timeout(slave, index, sub, data, size, EC_TIMEOUTRXM);
}

void ethercat_error(char *buffer, int capacity) {
    if (capacity <= 0)
        return;
    buffer[0] = 0;
    if (opened && ethercat_capture_conflict()) {
        ethercat_capture_check_primary(0, buffer, capacity);
        return;
    }
    if (scan_error[0]) {
        snprintf(buffer, capacity, "%s", scan_error);
        scan_error[0] = 0;
    } else if (EcatError)
        snprintf(buffer, capacity, "%s", ec_elist2string());
    else if (configured) {
        ec_readstate();
        for (int i = 1; i <= ec_slavecount; i++)
            if (ec_slave[i].ALstatuscode) {
                snprintf(buffer,
                         capacity,
                         "Slave %d: AL 0x%04X (%s)",
                         i,
                         ec_slave[i].ALstatuscode,
                         ec_ALstatuscode2string(ec_slave[i].ALstatuscode));
                break;
            }
    }
}

int ethercat_boot(uint16_t slave) {
    if (!valid(slave) || !(ec_slave[slave].mbx_proto & ECT_MBXPROT_FOE))
        return 0;
    if (!ethercat_state(slave, EC_STATE_INIT))
        return 0;
    uint8_t owner = ec_slave[slave].eep_pdi;
    uint32_t rx = (uint32_t)ec_readeeprom(slave, ECT_SII_BOOTRXMBX, EC_TIMEOUTEEP);
    uint32_t tx = (uint32_t)ec_readeeprom(slave, ECT_SII_BOOTTXMBX, EC_TIMEOUTEEP);
    if (owner)
        ec_eeprom2pdi(slave);
    uint16_t ra = (uint16_t)rx, rl = (uint16_t)(rx >> 16), ta = (uint16_t)tx,
             tl = (uint16_t)(tx >> 16);
    if (ra < 0x1000 || ta < 0x1000 || rl < 16 || tl < 16 || rl > EC_MAXMBX || tl > EC_MAXMBX ||
        (uint32_t)ra + rl > 0x10000u || (uint32_t)ta + tl > 0x10000u ||
        (ra < ta + tl && ta < ra + rl))
        return 0;
    ec_slavet *s = &ec_slave[slave];
    s->mbx_wo = ra;
    s->mbx_l = rl;
    s->mbx_ro = ta;
    s->mbx_rl = tl;
    s->SM[0].StartAddr = htoes(ra);
    s->SM[0].SMlength = htoes(rl);
    s->SM[1].StartAddr = htoes(ta);
    s->SM[1].SMlength = htoes(tl);
    if (ec_FPWR(s->configadr, ECT_REG_SM0, sizeof(ec_smt), &s->SM[0], EC_TIMEOUTRET) <= 0 ||
        ec_FPWR(s->configadr, ECT_REG_SM1, sizeof(ec_smt), &s->SM[1], EC_TIMEOUTRET) <= 0)
        return 0;
    return ethercat_state(slave, EC_STATE_BOOT);
}

int ethercat_foe_capacity(uint16_t slave) {
    return valid(slave) ? ec_slave[slave].mbx_l - 12 : 0;
}

int ethercat_foe_drain(uint16_t slave) {
    if (!valid(slave))
        return 0;
    for (unsigned i = 0; i < 64; ++i) {
        ec_mbxbuft buffer;
        memset(buffer, 0, sizeof(buffer));
        if (ec_mbxreceive(slave, &buffer, 0) <= 0)
            return 1;
    }
    return 0;
}

int ethercat_foe_send(
    uint16_t slave, uint8_t opcode, uint32_t number, const uint8_t *data, int size) {
    if (!valid(slave) || size < 0 || size > ethercat_foe_capacity(slave) || size > EC_MAXMBX - 12)
        return 0;
    ec_mbxbuft buffer;
    memset(buffer, 0, sizeof(buffer));
    uint8_t *b = (uint8_t *)&buffer;
    uint16_t length = (uint16_t)(6 + size);
    b[0] = (uint8_t)length;
    b[1] = (uint8_t)(length >> 8);
    ec_slave[slave].mbx_cnt = ec_nextmbxcnt(ec_slave[slave].mbx_cnt);
    b[5] = (uint8_t)(ECT_MBXT_FOE | (ec_slave[slave].mbx_cnt << 4));
    b[6] = opcode;
    for (unsigned i = 0; i < 4; i++)
        b[8 + i] = (uint8_t)(number >> (i * 8));
    if (size)
        memcpy(b + 12, data, size);
    return ec_mbxsend(slave, &buffer, EC_TIMEOUTTXM) > 0;
}

int ethercat_foe_receive(uint16_t slave, uint8_t *data, int capacity) {
    if (!valid(slave))
        return -1;
    ec_mbxbuft buffer;
    memset(buffer, 0, sizeof(buffer));
    int result = ec_mbxreceive(slave, &buffer, 50000);
    if (result <= 0)
        return 0;
    uint8_t *b = (uint8_t *)&buffer;
    int length = b[0] + (b[1] << 8);
    if ((b[5] & 15) != ECT_MBXT_FOE)
        return 0;
    if (length < 6 || length > EC_MAXMBX - 6 || length > capacity)
        return -1;
    memcpy(data, b + 6, length);
    return length;
}
