#ifndef ABD_BOOTLOADER_BOOTLOADER_H
#define ABD_BOOTLOADER_BOOTLOADER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum {
    BOOT_VERSION = 1,
    BOOT_HEADER_BYTES = 512,
    BOOT_MAX_IMAGES = 2,
    BOOT_DATA_KINDS = 3,
    BOOT_NO_SLOT = UINT32_MAX
};

typedef enum {
    BOOT_OK,
    BOOT_INVALID_LAYOUT,
    BOOT_INVALID_IMAGE,
    BOOT_WRONG_TARGET,
    BOOT_DATA_INCOMPATIBLE,
    BOOT_STORAGE_ERROR,
    BOOT_RECOVERY,
    BOOT_READ_ONLY,
    BOOT_INVALID_STATE,
    BOOT_INVALID_SEQUENCE
} BootResult;

typedef enum {
    BOOT_CONFIRMED,
    BOOT_INSTALLING,
    BOOT_TRIAL,
    BOOT_ROLLBACK
} BootPhase;

typedef struct {
    uint32_t address, bytes, erase_bytes, program_bytes;
} BootRegion;

typedef struct {
    uint32_t core;
    BootRegion region;
} BootApplication;

typedef struct {
    uint8_t target[32], layout[32];
    uint32_t core, image_count, data_versions[BOOT_DATA_KINDS];
    BootRegion loader, journal[2], package[2], data[BOOT_DATA_KINDS];
    BootApplication applications[BOOT_MAX_IMAGES];
} BootConfiguration;

typedef struct {
    void *context;
    bool (*quiesce)(void *);
    bool (*read)(void *, uint32_t, void *, size_t);
    bool (*erase)(void *, uint32_t, uint32_t);
    bool (*program)(void *, uint32_t, const void *, size_t);
    void (*service)(void *);
    bool (*read_corrupt)(void *, uint32_t, size_t);
} BootStorage;

typedef struct {
    uint32_t core, address, bytes, offset;
    uint8_t digest[32];
} BootImage;

typedef struct {
    uint32_t bytes, release, image_count;
    BootImage images[BOOT_MAX_IMAGES];
} BootManifest;

typedef struct {
    uint64_t generation;
    uint32_t confirmed, pending, attempts;
    BootPhase phase;
    uint8_t confirmed_digest[32], pending_digest[32];
} BootRecord;

typedef struct {
    BootConfiguration configuration;
    BootStorage storage;
    BootRecord record;
    BootManifest manifest;
    uint8_t header[BOOT_HEADER_BYTES], page[BOOT_HEADER_BYTES];
    uint32_t received, persisted, buffered, receiving_slot;
    unsigned journal_index;
    BootResult result;
    bool receiving, ready;
} Bootloader;

uint32_t boot_read_u32(const uint8_t *data);
void boot_write_u32(uint8_t *data, uint32_t value);
uint32_t boot_crc32(const void *data, size_t bytes);
bool boot_configuration_valid(const BootConfiguration *configuration);
BootResult boot_manifest_read(const BootConfiguration *configuration,
                              const uint8_t header[BOOT_HEADER_BYTES],
                              BootManifest *manifest);
BootResult
boot_initialize(Bootloader *loader, const BootConfiguration *configuration, BootStorage storage);
BootResult boot_receive_begin(Bootloader *loader);
BootResult boot_receive_data(Bootloader *loader, uint32_t offset, const void *data, size_t bytes);
BootResult boot_receive_finish(Bootloader *loader);
void boot_receive_abort(Bootloader *loader);
BootResult boot_resume(Bootloader *loader);
BootResult boot_prepare_start(Bootloader *loader, BootManifest *manifest);
BootResult boot_reject_start(Bootloader *loader);
BootResult boot_confirm(Bootloader *loader, uint32_t release);

#endif
