#include "station_alias.h"
#include <stddef.h>
#include <stdio.h>
#include <string.h>

#define SII_TRANSFER_TIMEOUT EC_TIMEOUTSAFE
#define SII_ATTEMPTS 3
#define SII_OWNER_TIMEOUT 100000u

static char last_error[384];

const char *ethercat_sii_error(void) {
    return last_error;
}

static int read_register_at(
    ecx_contextt *ctx, uint16 address, uint16 reg, uint16 length, void *data, int physical) {
    int wkc = EC_NOFRAME, attempts = 0;
    do {
        ++attempts;
        wkc = physical ? ecx_APRD(ctx->port, address, reg, length, data, SII_TRANSFER_TIMEOUT)
                       : ecx_FPRD(ctx->port, address, reg, length, data, SII_TRANSFER_TIMEOUT);
        if (wkc == 1)
            return 1;
        if (wkc > 1 || attempts == SII_ATTEMPTS)
            break;
        osal_usleep(200);
    } while (1);
    snprintf(last_error,
             sizeof(last_error),
             "%s addr=0x%04X reg=0x%04X: WKC=%d (expected 1), attempts=%d",
             physical ? "APRD" : "FPRD",
             address,
             reg,
             wkc,
             attempts);
    return 0;
}

static int read_register(ecx_contextt *ctx, uint16 address, uint16 reg, uint16 length, void *data) {
    return read_register_at(ctx, address, reg, length, data, 0);
}

static int write_register(
    ecx_contextt *ctx, uint16 address, uint16 reg, uint16 length, void *data, int retry) {
    int wkc = EC_NOFRAME, attempts = 0;
    do {
        ++attempts;
        wkc = ecx_FPWR(ctx->port, address, reg, length, data, SII_TRANSFER_TIMEOUT);
        if (wkc == 1)
            return 1;
        if (wkc > 1 || !retry || attempts == SII_ATTEMPTS)
            break;
        osal_usleep(200);
    } while (1);
    snprintf(last_error,
             sizeof(last_error),
             "FPWR addr=0x%04X reg=0x%04X: WKC=%d (expected 1), attempts=%d",
             address,
             reg,
             wkc,
             attempts);
    return 0;
}

static int ready(ecx_contextt *ctx, uint16 address, uint16 *status, uint32 timeout) {
    osal_timert timer;
    osal_timer_start(&timer, timeout);
    do {
        uint16 raw = 0;
        if (!read_register(ctx, address, ECT_REG_EEPSTAT, sizeof(raw), &raw))
            return 0;
        *status = etohs(raw);
        if (!(*status & EC_ESTAT_BUSY))
            return 1;
        osal_usleep(200);
    } while (!osal_timer_is_expired(&timer));
    snprintf(last_error,
             sizeof(last_error),
             "EEPROM busy timeout: addr=0x%04X reg=0x0502 value=0x%04X",
             address,
             *status);
    return 0;
}

static int assign(ecx_contextt *ctx, uint16 slave, uint8 owner) {
    const uint16 address = ctx->slavelist[slave].configadr;
    uint16 actual = 0;
    owner &= 1u;
    if (!write_register(ctx, address, ECT_REG_EEPCFG, 1, &owner, 1))
        return 0;
    osal_timert timer;
    osal_timer_start(&timer, SII_OWNER_TIMEOUT);
    do {
        if (!read_register(ctx, address, ECT_REG_EEPCFG, 2, &actual))
            return 0;
        actual = etohs(actual);

        if ((owner && (actual & 1u)) || (!owner && !(actual & 0x0101u))) {
            ctx->slavelist[slave].eep_pdi = owner;
            return 1;
        }
        osal_usleep(200);
    } while (!osal_timer_is_expired(&timer));
    snprintf(last_error,
             sizeof(last_error),
             "EEPROM ownership timeout: addr=0x%04X reg=0x0500..0x0501 "
             "value=0x%04X requested=%s",
             address,
             actual,
             owner ? "PDI" : "ECAT");
    return 0;
}

int ethercat_sii_end(ecx_contextt *ctx, uint16 slave, uint8 owner) {
    last_error[0] = 0;
    return assign(ctx, slave, owner);
}

static int restore_after_failure(ecx_contextt *ctx, uint16 slave, uint8 owner) {
    char primary[sizeof(last_error)];
    memcpy(primary, last_error, sizeof(primary));
    if (assign(ctx, slave, owner)) {
        memcpy(last_error, primary, sizeof(last_error));
        return 0;
    }
    char restore[sizeof(last_error)];
    memcpy(restore, last_error, sizeof(restore));
    snprintf(last_error, sizeof(last_error), "%.175s; restore failed: %.175s", primary, restore);
    return -1;
}

int ethercat_sii_begin(ecx_contextt *ctx, uint16 slave, uint8 *owner) {
    last_error[0] = 0;
    const uint16 address = ctx->slavelist[slave].configadr;
    uint16 actual_address = 0;
    if (!read_register_at(ctx, (uint16)(1 - slave), ECT_REG_STADR, 2, &actual_address, 1))
        return 0;
    actual_address = etohs(actual_address);
    if (actual_address != address) {
        snprintf(last_error,
                 sizeof(last_error),
                 "Station address changed: slave=%u reg=0x0010 expected=0x%04X "
                 "actual=0x%04X",
                 slave,
                 address,
                 actual_address);
        return 0;
    }
    uint16 state = 0, control = 0;
    if (!read_register(ctx, address, ECT_REG_ALSTAT, 2, &state))
        return 0;
    state = etohs(state);
    if ((state & 0x0fu) != EC_STATE_INIT && (state & 0x0fu) != EC_STATE_PRE_OP) {
        snprintf(last_error,
                 sizeof(last_error),
                 "AL state: addr=0x%04X reg=0x0130 value=0x%04X; "
                 "requires INIT (1) or PREOP (2)",
                 address,
                 state);
        return 0;
    }
    if (!read_register(ctx, address, ECT_REG_EEPCFG, 2, &control))
        return 0;
    control = etohs(control);
    *owner = (control & 0x0101u) != 0;
    if (*owner) {
        uint8 force = 2;
        if (!write_register(ctx, address, ECT_REG_EEPCFG, 1, &force, 1))
            return restore_after_failure(ctx, slave, *owner);
    }
    if (control && !assign(ctx, slave, 0))
        return restore_after_failure(ctx, slave, *owner);
    ctx->slavelist[slave].eep_pdi = 0;
    return 1;
}

static int
command(ecx_contextt *ctx, uint16 address, uint16 word, uint16 operation, const uint16 *value) {
    uint16 status = 0;

    const uint32 timeout = value ? 12000000u : EC_TIMEOUTEEP;
    if (!ready(ctx, address, &status, timeout))
        return 0;
    if (status & EC_ESTAT_EMASK) {
        uint16 nop = htoes(EC_ECMD_NOP);
        if (!write_register(ctx, address, ECT_REG_EEPCTL, 2, &nop, 1))
            return 0;
    }
    if (value) {
        uint16 data = htoes(*value);
        if (!write_register(ctx, address, ECT_REG_EEPDAT, 2, &data, 1))
            return 0;
    }
    uint8 request[6] = {
        (uint8)operation, (uint8)(operation >> 8), (uint8)word, (uint8)(word >> 8), 0, 0};
    if (!write_register(ctx, address, ECT_REG_EEPCTL, sizeof(request), request, !value))
        return 0;
    osal_usleep(value ? 400 : 200);
    if (!ready(ctx, address, &status, timeout))
        return 0;
    if (status & EC_ESTAT_EMASK) {
        snprintf(last_error,
                 sizeof(last_error),
                 "EEPROM command 0x%04X word=0x%04X rejected: "
                 "addr=0x%04X reg=0x0502 value=0x%04X",
                 operation,
                 word,
                 address,
                 status);
        return 0;
    }
    return 1;
}

int ethercat_sii_header(ecx_contextt *ctx, uint16 slave, uint8 data[32]) {
    last_error[0] = 0;
    const uint16 address = ctx->slavelist[slave].configadr;
    for (uint16 word = 0; word < 16; word += 2) {
        if (!command(ctx, address, word, EC_ECMD_READ, NULL) ||
            !read_register(ctx, address, ECT_REG_EEPDAT, 4, data + word * 2))
            return 0;
    }
    return 1;
}

int ethercat_sii_write(ecx_contextt *ctx, uint16 slave, uint16 word, uint16 value) {
    last_error[0] = 0;
    if (word != 4 && word != 7) {
        snprintf(last_error, sizeof(last_error), "SII word 0x%04X is not an alias/CRC word", word);
        return 0;
    }
    return command(ctx, ctx->slavelist[slave].configadr, word, EC_ECMD_WRITE, &value);
}

int ethercat_sii_active_alias(ecx_contextt *ctx, uint16 slave, uint16 *value) {
    last_error[0] = 0;
    uint16 raw = 0;
    if (!read_register(ctx, ctx->slavelist[slave].configadr, ECT_REG_ALIAS, 2, &raw))
        return 0;
    *value = etohs(raw);
    return 1;
}
