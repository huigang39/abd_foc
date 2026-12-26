#ifndef CORE_EXCHANGE_H
#define CORE_EXCHANGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdatomic.h>

#define CORE_EXCHANGE_WORDS 256u

typedef struct {
    atomic_uint_least32_t sequence, bytes;
    atomic_uint_least32_t words[CORE_EXCHANGE_WORDS];
} CoreExchange;

void core_exchange_init(CoreExchange *exchange);
void core_exchange_recover(CoreExchange *exchange);
bool core_exchange_publish(CoreExchange *exchange, const void *source, size_t bytes);
bool core_exchange_receive_scratch(const CoreExchange *exchange,
                                   void *scratch,
                                   size_t bytes,
                                   uint32_t *sequence);
bool core_exchange_receive(const CoreExchange *exchange,
                           void *destination,
                           size_t bytes,
                           uint32_t *sequence);
bool core_exchange_receive_upto(const CoreExchange *exchange,
                                void *destination,
                                size_t max_bytes,
                                size_t *actual_bytes,
                                uint32_t *sequence);

#endif
