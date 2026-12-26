#ifndef COGGING_H
#define COGGING_H

#include <stdbool.h>
#include <stdint.h>

#define COGGING_MAP_SIZE 512u
#define COGGING_COMPLETED_BIT 0x1000u

enum {
    COGGING_DOMAIN_NONE = 0u,
    COGGING_DOMAIN_MECHANICAL = 1u,
    COGGING_DOMAIN_ELECTRICAL = 2u
};

typedef struct {
    float gain, limit_a, scale_a;
    uint8_t domain;
    bool valid;
    int16_t map_q15[COGGING_MAP_SIZE];
} CoggingConfig;

bool cogging_validate(const CoggingConfig *config);
void cogging_quantize_map(CoggingConfig *config,
                          uint8_t domain,
                          const float map_a[COGGING_MAP_SIZE]);
bool cogging_step(const CoggingConfig *config,
                  float phase_rad,
                  uint8_t active_domain,
                  float *output_a);
void cogging_pack_q15(const CoggingConfig *config,
                      uint8_t out_bytes[COGGING_MAP_SIZE * 2u],
                      float *out_scale_a);
bool cogging_unpack_q15(CoggingConfig *config,
                        uint8_t domain,
                        float scale_a,
                        const uint8_t in_bytes[COGGING_MAP_SIZE * 2u]);

#endif
