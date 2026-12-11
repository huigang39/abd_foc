#ifndef ABD_BOOTLOADER_BOOT_HASH_H
#define ABD_BOOTLOADER_BOOT_HASH_H

#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint32_t state[8];
    uint64_t bytes;
    uint8_t block[64];
    size_t buffered;
} BootHash;

void boot_hash_init(BootHash *hash);
void boot_hash_update(BootHash *hash, const void *data, size_t bytes);
void boot_hash_finish(BootHash *hash, uint8_t digest[32]);
void boot_hash(const void *data, size_t bytes, uint8_t digest[32]);

#endif
