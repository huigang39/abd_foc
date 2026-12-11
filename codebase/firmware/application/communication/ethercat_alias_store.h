#ifndef ABD_APPLICATION_COMMUNICATION_ETHERCAT_ALIAS_STORE_H
#define ABD_APPLICATION_COMMUNICATION_ETHERCAT_ALIAS_STORE_H

#include "ethercat_alias.h"
#include "parameters.h"

#define ETHERCAT_ALIAS_PARAMETER 0x6001u

typedef struct {
    uint32_t sequence, value;
    bool pending;
} EthercatAliasStore;

void ethercat_alias_init(EthercatAliasStore *, Parameters *, volatile EthercatAliasMailbox *);
void ethercat_alias_service(EthercatAliasStore *,
                            Parameters *,
                            volatile EthercatAliasMailbox *,
                            bool disabled);

#endif
