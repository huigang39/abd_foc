#include "boot_hash.h"
#include <string.h>

static const uint32_t constants[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u,
    0xab1c5ed5u, 0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu,
    0x9bdc06a7u, 0xc19bf174u, 0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu,
    0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau, 0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u,
    0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u, 0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu,
    0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u, 0xa2bfe8a1u, 0xa81a664bu,
    0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u, 0x19a4c116u,
    0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u,
    0xc67178f2u};

static uint32_t rotate(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

static void compress(BootHash *hash) {
    uint32_t words[64];
    for (unsigned i = 0; i < 16; ++i) {
        const uint8_t *p = hash->block + i * 4;
        words[i] = (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[2] << 8 | p[3];
    }
    for (unsigned i = 16; i < 64; ++i) {
        const uint32_t a = words[i - 15], b = words[i - 2];
        words[i] = words[i - 16] + (rotate(a, 7) ^ rotate(a, 18) ^ (a >> 3)) + words[i - 7] +
                   (rotate(b, 17) ^ rotate(b, 19) ^ (b >> 10));
    }
    uint32_t a = hash->state[0], b = hash->state[1], c = hash->state[2], d = hash->state[3];
    uint32_t e = hash->state[4], f = hash->state[5], g = hash->state[6], h = hash->state[7];
    for (unsigned i = 0; i < 64; ++i) {
        const uint32_t first = h + (rotate(e, 6) ^ rotate(e, 11) ^ rotate(e, 25)) +
                               ((e & f) ^ (~e & g)) + constants[i] + words[i];
        const uint32_t second =
            (rotate(a, 2) ^ rotate(a, 13) ^ rotate(a, 22)) + ((a & b) ^ (a & c) ^ (b & c));
        h = g;
        g = f;
        f = e;
        e = d + first;
        d = c;
        c = b;
        b = a;
        a = first + second;
    }
    const uint32_t values[8] = {a, b, c, d, e, f, g, h};
    for (unsigned i = 0; i < 8; ++i)
        hash->state[i] += values[i];
}

void boot_hash_init(BootHash *hash) {
    *hash = (BootHash){.state = {0x6a09e667u,
                                 0xbb67ae85u,
                                 0x3c6ef372u,
                                 0xa54ff53au,
                                 0x510e527fu,
                                 0x9b05688cu,
                                 0x1f83d9abu,
                                 0x5be0cd19u}};
}

void boot_hash_update(BootHash *hash, const void *data, size_t bytes) {
    const uint8_t *source = data;
    hash->bytes += bytes;
    while (bytes) {
        size_t count = sizeof(hash->block) - hash->buffered;
        if (count > bytes)
            count = bytes;
        memcpy(hash->block + hash->buffered, source, count);
        hash->buffered += count;
        source += count;
        bytes -= count;
        if (hash->buffered == sizeof(hash->block)) {
            compress(hash);
            hash->buffered = 0;
        }
    }
}

void boot_hash_finish(BootHash *hash, uint8_t digest[32]) {
    const uint64_t bits = hash->bytes * 8u;
    const uint8_t marker = 0x80, zero = 0;
    boot_hash_update(hash, &marker, 1);
    while (hash->buffered != 56)
        boot_hash_update(hash, &zero, 1);
    uint8_t length[8];
    for (unsigned i = 0; i < 8; ++i)
        length[i] = (uint8_t)(bits >> (56u - 8u * i));
    boot_hash_update(hash, length, sizeof(length));
    for (unsigned i = 0; i < 32; ++i)
        digest[i] = (uint8_t)(hash->state[i / 4] >> (24u - 8u * (i % 4)));
}

void boot_hash(const void *data, size_t bytes, uint8_t digest[32]) {
    BootHash hash;
    boot_hash_init(&hash);
    boot_hash_update(&hash, data, bytes);
    boot_hash_finish(&hash, digest);
}
