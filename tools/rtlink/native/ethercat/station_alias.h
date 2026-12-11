#ifndef FOC_STATION_ALIAS_H
#define FOC_STATION_ALIAS_H

#include "ethercat.h"
const char *ethercat_sii_error(void);
int ethercat_sii_begin(ecx_contextt *ctx, uint16 slave, uint8 *owner);
int ethercat_sii_end(ecx_contextt *ctx, uint16 slave, uint8 owner);
int ethercat_sii_header(ecx_contextt *ctx, uint16 slave, uint8 data[32]);
int ethercat_sii_write(ecx_contextt *ctx, uint16 slave, uint16 word, uint16 value);
int ethercat_sii_active_alias(ecx_contextt *ctx, uint16 slave, uint16 *value);

#endif
