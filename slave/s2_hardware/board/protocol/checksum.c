#include "checksum.h"

static const uint32_t crc32_nibbles[8][16] = {{0x00000000u,
                                               0x1db71064u,
                                               0x3b6e20c8u,
                                               0x26d930acu,
                                               0x76dc4190u,
                                               0x6b6b51f4u,
                                               0x4db26158u,
                                               0x5005713cu,
                                               0xedb88320u,
                                               0xf00f9344u,
                                               0xd6d6a3e8u,
                                               0xcb61b38cu,
                                               0x9b64c2b0u,
                                               0x86d3d2d4u,
                                               0xa00ae278u,
                                               0xbdbdf21cu},
                                              {0x00000000u,
                                               0x77073096u,
                                               0xee0e612cu,
                                               0x990951bau,
                                               0x076dc419u,
                                               0x706af48fu,
                                               0xe963a535u,
                                               0x9e6495a3u,
                                               0x0edb8832u,
                                               0x79dcb8a4u,
                                               0xe0d5e91eu,
                                               0x97d2d988u,
                                               0x09b64c2bu,
                                               0x7eb17cbdu,
                                               0xe7b82d07u,
                                               0x90bf1d91u},
                                              {0x00000000u,
                                               0x4ac21251u,
                                               0x958424a2u,
                                               0xdf4636f3u,
                                               0xf0794f05u,
                                               0xbabb5d54u,
                                               0x65fd6ba7u,
                                               0x2f3f79f6u,
                                               0x3b83984bu,
                                               0x71418a1au,
                                               0xae07bce9u,
                                               0xe4c5aeb8u,
                                               0xcbfad74eu,
                                               0x8138c51fu,
                                               0x5e7ef3ecu,
                                               0x14bce1bdu},
                                              {0x00000000u,
                                               0x191b3141u,
                                               0x32366282u,
                                               0x2b2d53c3u,
                                               0x646cc504u,
                                               0x7d77f445u,
                                               0x565aa786u,
                                               0x4f4196c7u,
                                               0xc8d98a08u,
                                               0xd1c2bb49u,
                                               0xfaefe88au,
                                               0xe3f4d9cbu,
                                               0xacb54f0cu,
                                               0xb5ae7e4du,
                                               0x9e832d8eu,
                                               0x87981ccfu},
                                              {0x00000000u,
                                               0x1c26a370u,
                                               0x384d46e0u,
                                               0x246be590u,
                                               0x709a8dc0u,
                                               0x6cbc2eb0u,
                                               0x48d7cb20u,
                                               0x54f16850u,
                                               0xe1351b80u,
                                               0xfd13b8f0u,
                                               0xd9785d60u,
                                               0xc55efe10u,
                                               0x91af9640u,
                                               0x8d893530u,
                                               0xa9e2d0a0u,
                                               0xb5c473d0u},
                                              {0x00000000u,
                                               0x01c26a37u,
                                               0x0384d46eu,
                                               0x0246be59u,
                                               0x0709a8dcu,
                                               0x06cbc2ebu,
                                               0x048d7cb2u,
                                               0x054f1685u,
                                               0x0e1351b8u,
                                               0x0fd13b8fu,
                                               0x0d9785d6u,
                                               0x0c55efe1u,
                                               0x091af964u,
                                               0x08d89353u,
                                               0x0a9e2d0au,
                                               0x0b5c473du},
                                              {0x00000000u,
                                               0x5019579fu,
                                               0xa032af3eu,
                                               0xf02bf8a1u,
                                               0x9b14583du,
                                               0xcb0d0fa2u,
                                               0x3b26f703u,
                                               0x6b3fa09cu,
                                               0xed59b63bu,
                                               0xbd40e1a4u,
                                               0x4d6b1905u,
                                               0x1d724e9au,
                                               0x764dee06u,
                                               0x2654b999u,
                                               0xd67f4138u,
                                               0x866616a7u},
                                              {0x00000000u,
                                               0xb8bc6765u,
                                               0xaa09c88bu,
                                               0x12b5afeeu,
                                               0x8f629757u,
                                               0x37def032u,
                                               0x256b5fdcu,
                                               0x9dd738b9u,
                                               0xc5b428efu,
                                               0x7d084f8au,
                                               0x6fbde064u,
                                               0xd7018701u,
                                               0x4ad6bfb8u,
                                               0xf26ad8ddu,
                                               0xe0df7733u,
                                               0x58631056u}};

static inline uint32_t byte_contribution(uint8_t value, unsigned bytes_after) {
    return crc32_nibbles[2u * bytes_after][value >> 4] ^
           crc32_nibbles[2u * bytes_after + 1u][value & 15u];
}

#if (defined(__GNUC__) || defined(__clang__)) && defined(__BYTE_ORDER__) &&                        \
    (__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__)
typedef uint32_t __attribute__((__may_alias__)) ChecksumWord;
#endif

uint32_t checksum_crc32_update(uint32_t crc, const volatile void *data, size_t size) {
    const volatile uint8_t *bytes = data;
#if (defined(__GNUC__) || defined(__clang__)) && defined(__BYTE_ORDER__) &&                        \
    (__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__)
    if (((uintptr_t)bytes & 3u) == 0u) {
        const volatile ChecksumWord *words = data;
        while (size >= 4u) {
            const uint32_t x = *words++ ^ crc;
            crc = byte_contribution((uint8_t)x, 3) ^ byte_contribution((uint8_t)(x >> 8), 2) ^
                  byte_contribution((uint8_t)(x >> 16), 1) ^
                  byte_contribution((uint8_t)(x >> 24), 0);
            size -= 4u;
        }
        bytes = (const volatile uint8_t *)words;
    }
#endif
    while (size >= 4u) {
        const uint8_t a = (uint8_t)(bytes[0] ^ crc);
        const uint8_t b = (uint8_t)(bytes[1] ^ (crc >> 8));
        const uint8_t c = (uint8_t)(bytes[2] ^ (crc >> 16));
        const uint8_t d = (uint8_t)(bytes[3] ^ (crc >> 24));
        crc = byte_contribution(a, 3) ^ byte_contribution(b, 2) ^ byte_contribution(c, 1) ^
              byte_contribution(d, 0);
        bytes += 4;
        size -= 4;
    }
    for (size_t i = 0; i < size; ++i)
        crc = (crc >> 8) ^ byte_contribution((uint8_t)(crc ^ bytes[i]), 0);
    return crc;
}

uint32_t checksum_crc32(const volatile void *data, size_t size) {
    return ~checksum_crc32_update(UINT32_MAX, data, size);
}

uint16_t checksum_crc16_modbus(const uint8_t *data, size_t size) {
    static const uint16_t low[16] = {0x0000u,
                                     0xc0c1u,
                                     0xc181u,
                                     0x0140u,
                                     0xc301u,
                                     0x03c0u,
                                     0x0280u,
                                     0xc241u,
                                     0xc601u,
                                     0x06c0u,
                                     0x0780u,
                                     0xc741u,
                                     0x0500u,
                                     0xc5c1u,
                                     0xc481u,
                                     0x0440u};
    static const uint16_t high[16] = {0x0000u,
                                      0xcc01u,
                                      0xd801u,
                                      0x1400u,
                                      0xf001u,
                                      0x3c00u,
                                      0x2800u,
                                      0xe401u,
                                      0xa001u,
                                      0x6c00u,
                                      0x7800u,
                                      0xb401u,
                                      0x5000u,
                                      0x9c01u,
                                      0x8801u,
                                      0x4400u};
    uint16_t crc = 0xffffU;
    for (size_t i = 0; i < size; ++i) {
        const uint8_t index = (uint8_t)(crc ^ data[i]);
        crc = (uint16_t)((crc >> 8) ^ low[index & 15u] ^ high[index >> 4]);
    }
    return crc;
}

uint8_t checksum_xor8(const uint8_t *data, size_t size) {
    uint8_t value = 0;
    for (size_t i = 0; i < size; ++i)
        value ^= data[i];
    return value;
}
