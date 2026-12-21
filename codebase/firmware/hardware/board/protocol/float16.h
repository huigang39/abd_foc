#ifndef ABD_HARDWARE_BOARD_PROTOCOL_FLOAT16_H
#define ABD_HARDWARE_BOARD_PROTOCOL_FLOAT16_H

#include <stdint.h>
#include <string.h>

static inline float float16_decode(uint16_t value) {
    uint32_t sign = (uint32_t)(value & 0x8000u) << 16;
    uint32_t exponent = (value >> 10) & 31u, fraction = value & 1023u;
    uint32_t bits;
    if (!exponent) {
        if (!fraction)
            bits = sign;
        else {
            exponent = 113;
            while (!(fraction & 1024u)) {
                fraction <<= 1;
                --exponent;
            }
            bits = sign | (exponent << 23) | ((fraction & 1023u) << 13);
        }
    } else
        bits = sign | ((exponent == 31u ? 255u : exponent + 112u) << 23) | (fraction << 13);
    float result;
    memcpy(&result, &bits, sizeof(result));
    return result;
}

static inline uint16_t float16_encode(float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof(bits));
    const uint32_t sign = (bits >> 16) & 0x8000u;
    const uint32_t exponent = (bits >> 23) & 255u, fraction = bits & 0x7fffffu;
    if (exponent == 255u)
        return (uint16_t)(sign | 0x7c00u | (fraction ? 0x200u | (fraction >> 13) : 0u));
    if (exponent >= 143u)
        return (uint16_t)(sign | 0x7c00u);
    if (exponent < 102u)
        return (uint16_t)sign;
    if (exponent < 113u) {
        const uint32_t shift = 126u - exponent;
        const uint32_t significand = fraction | 0x800000u;
        return (uint16_t)(sign | ((significand + ((1u << (shift - 1u)) - 1u) +
                                   ((significand >> shift) & 1u)) >>
                                  shift));
    }
    const uint32_t rounded = fraction + 0xfffu + ((fraction >> 13) & 1u);
    return (uint16_t)(sign | (((exponent - 112u) << 10) + (rounded >> 13)));
}

#endif
