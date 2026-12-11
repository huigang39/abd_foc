#include "ethercat_alias_store.h"
#include <stdatomic.h>
#include <string.h>

static bool valid_record(const uint8_t *record) {
    return !record ||
           (parameter_read_u32(record + 8) == 3 && parameter_read_u32(record + 12) == 4 &&
            parameter_read_u32(record + 24) <= UINT16_MAX);
}

void ethercat_alias_init(EthercatAliasStore *alias_store,
                         Parameters *parameters,
                         volatile EthercatAliasMailbox *mailbox) {
    *alias_store = (EthercatAliasStore){0};
    const uint8_t *record = parameter_record(
        parameters->store.data, parameters->store.length, ETHERCAT_ALIAS_PARAMETER, 0);
    const uint32_t alias = record && valid_record(record) ? parameter_read_u32(record + 24) : 0;
    *mailbox = (EthercatAliasMailbox){.boot_alias = alias, .saved = alias};
    atomic_thread_fence(memory_order_release);
}

static void
respond(EthercatAliasStore *alias_store, volatile EthercatAliasMailbox *mailbox, bool ok) {
    if (ok)
        mailbox->saved = alias_store->value;
    mailbox->status = ok ? 1u : 2u;
    atomic_thread_fence(memory_order_release);
    mailbox->response = alias_store->sequence;
}

void ethercat_alias_service(EthercatAliasStore *alias_store,
                            Parameters *parameters,
                            volatile EthercatAliasMailbox *mailbox,
                            bool disabled) {
    if (alias_store->pending) {
        const int result = parameter_store_poll(&parameters->store);
        if (!result)
            return;
        alias_store->pending = false;
        parameters->external_save = false;
        mailbox->uncertain = result < 0;
        respond(alias_store, mailbox, result > 0);
        return;
    }
    const uint32_t request = mailbox->request;
    atomic_thread_fence(memory_order_acquire);
    const uint32_t value = mailbox->value;
    if (!request || request == mailbox->response || request != mailbox->request)
        return;
    alias_store->sequence = request;
    alias_store->value = value;
    const uint8_t *record = parameter_record(
        parameters->store.data, parameters->store.length, ETHERCAT_ALIAS_PARAMETER, 0);
    if (!disabled || parameters_saving(parameters) || parameters->store.failed ||
        value > UINT16_MAX || !valid_record(record)) {
        respond(alias_store, mailbox, false);
        return;
    }
    if (value == mailbox->saved) {
        respond(alias_store, mailbox, true);
        return;
    }

    memcpy(parameters->buffer, parameters->store.data, parameters->store.length);
    uint32_t length = parameters->store.length;
    uint8_t bytes[4];
    parameter_write_u32(bytes, value);
    if (!parameter_record_set(parameters->buffer,
                              &length,
                              ETHERCAT_ALIAS_PARAMETER,
                              0,
                              3,
                              bytes,
                              4,
                              parameters->store.generation + 1) ||
        !parameter_store_begin(&parameters->store, parameters->buffer, length)) {
        respond(alias_store, mailbox, false);
        return;
    }
    parameters->external_save = true;
    alias_store->pending = true;
}
