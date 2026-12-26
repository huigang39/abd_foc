#ifndef ETHERCAT_ALIAS_STORE_H
#define ETHERCAT_ALIAS_STORE_H

#include "ethercat_alias.h"
#include "sdo.h"

#define ETHERCAT_ALIAS_SDO 0x6001u

typedef struct {
    uint32_t sequence, value;
    bool pending;
} EthercatAliasStore;

void ethercat_alias_init(EthercatAliasStore *, SdoService *, volatile EthercatAliasMailbox *);
void ethercat_alias_service(EthercatAliasStore *,
                            SdoService *,
                            volatile EthercatAliasMailbox *,
                            bool disabled);

#endif
