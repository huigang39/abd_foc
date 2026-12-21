#include "core_exchange.h"
#include "platform.h"
#include <string.h>

_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "core exchange needs atomic word loads and stores");
_Static_assert(sizeof(atomic_uint_least32_t) == 4, "core exchange word ABI");

void core_exchange_init(CoreExchange *exchange) {
    atomic_init(&exchange->sequence, 0);
    atomic_init(&exchange->bytes, 0);
    for (unsigned i = 0; i < CORE_EXCHANGE_WORDS; ++i)
        atomic_init(&exchange->words[i], 0);
}

void core_exchange_recover(CoreExchange *exchange) {
    if (!exchange)
        return;
    const uint32_t previous = atomic_load_explicit(&exchange->sequence, memory_order_relaxed);
    atomic_store_explicit(&exchange->sequence, previous | 1u, memory_order_relaxed);
    atomic_thread_fence(memory_order_release);
    atomic_store_explicit(&exchange->bytes, 0, memory_order_relaxed);
    const uint32_t next = (previous | 1u) + 1u;
    atomic_store_explicit(&exchange->sequence, next ? next : 2u, memory_order_release);
}

PLATFORM_RAMFUNC bool
core_exchange_publish(CoreExchange *exchange, const void *source, size_t bytes) {
    if (!exchange || !source || !bytes || bytes > CORE_EXCHANGE_WORDS * sizeof(uint32_t))
        return false;
    const uint32_t previous = atomic_load_explicit(&exchange->sequence, memory_order_relaxed);
    if (previous & 1u)
        return false;
    atomic_store_explicit(&exchange->sequence, previous + 1u, memory_order_relaxed);
    atomic_thread_fence(memory_order_release);
    atomic_store_explicit(&exchange->bytes, (uint32_t)bytes, memory_order_relaxed);
    const unsigned char *input = source;
    const size_t words = bytes / sizeof(uint32_t);
    for (size_t i = 0; i < words; ++i) {
        uint32_t word;
        memcpy(&word, input + i * sizeof(word), sizeof(word));
        atomic_store_explicit(&exchange->words[i], word, memory_order_relaxed);
    }
    const size_t remainder = bytes % sizeof(uint32_t);
    if (remainder) {
        uint32_t word = 0;
        memcpy(&word, input + words * sizeof(word), remainder);
        atomic_store_explicit(&exchange->words[words], word, memory_order_relaxed);
    }
    uint32_t next = previous + 2u;
    if (!next)
        next = 2u;
    atomic_store_explicit(&exchange->sequence, next, memory_order_release);
    return true;
}

PLATFORM_RAMFUNC bool core_exchange_receive(const CoreExchange *exchange,
                                            void *destination,
                                            size_t bytes,
                                            uint32_t *sequence) {
    if (!exchange || !destination || !sequence || !bytes ||
        bytes > CORE_EXCHANGE_WORDS * sizeof(uint32_t))
        return false;
    uint32_t copy[CORE_EXCHANGE_WORDS];
    for (unsigned attempt = 0; attempt < 3; ++attempt) {
        const uint32_t before = atomic_load_explicit(&exchange->sequence, memory_order_acquire);
        if (!before || before == *sequence || (before & 1u))
            return false;
        if (atomic_load_explicit(&exchange->bytes, memory_order_relaxed) != bytes)
            return false;
        for (size_t i = 0; i < (bytes + sizeof(uint32_t) - 1u) / sizeof(uint32_t); ++i)
            copy[i] = atomic_load_explicit(&exchange->words[i], memory_order_relaxed);
        atomic_thread_fence(memory_order_acquire);
        if (atomic_load_explicit(&exchange->sequence, memory_order_relaxed) == before) {
            memcpy(destination, copy, bytes);
            *sequence = before;
            return true;
        }
    }
    return false;
}
