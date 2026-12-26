#ifndef SDO_FIXTURE_H
#define SDO_FIXTURE_H

#include "checksum.h"
#include "current_loop.h"
#include "drive_state.h"
#include "fault_bits.h"
#include "sdo_internal.h"
#include "torque_sensor.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static SdoService sdo;
static SdoMailbox box;
static DriveState drive;
static uint8_t memory[FLASH_STORAGE_SECTOR_BYTES];

static bool read_flash(void *ctx, uint32_t offset, void *dst, size_t n) {
    if (offset > sizeof(memory) || n > sizeof(memory) - offset)
        return false;
    memcpy(dst, (uint8_t *)ctx + offset, n);
    return true;
}

static bool program_flash(void *ctx, uint32_t offset, const uint8_t word[32]) {
    if (offset % 32 || offset > sizeof(memory) - 32)
        return false;
    for (unsigned i = 0; i < 32; ++i)
        ((uint8_t *)ctx)[offset + i] &= word[i];
    return true;
}

static bool erase_flash(void *ctx, unsigned sector) {
    if (sector)
        return false;
    memset(ctx, 0xff, sizeof(memory));
    return true;
}

static int poll_flash(void *ctx) {
    (void)ctx;
    return 1;
}

static void boot(uint32_t session) {
    const FlashStorage io = {.context = memory,
                             .capacity_bytes = sizeof(memory),
                             .read = read_flash,
                             .program = program_flash,
                             .erase = erase_flash,
                             .poll = poll_flash};
    drive = (DriveState){.config = project_config};
    assert(sdo_config_valid(&drive.config));
    sdo_init(&sdo, &drive, &project_config, io, session);
    sdo_mailbox_init(&sdo, &box);
    assert(sdo.count < SDO_MAX_ENTRIES);
    for (unsigned i = 0; i < sdo.count; ++i) {
        assert(!sdo.rejected[i]);
        if (i)
            assert(sdo.definitions[i - 1].id < sdo.definitions[i].id);
    }
}

static uint32_t request_sequence;

static uint32_t submit(uint32_t op, uint32_t index, float value, uint32_t option) {
    uint32_t words[16] = {++request_sequence,
                          7,
                          op,
                          index,
                          option,
                          SDO_TYPE_FLOAT32,
                          sdo_float_bits(value),
                          sdo.revision,
                          sdo.boot};
    words[15] = checksum_crc32(words, 60);
    memcpy(box.request, words, sizeof(words));
    return request_sequence;
}

static uint32_t
request_ext(uint32_t op, uint32_t index, float value, bool disabled, uint32_t option) {
    const uint32_t sequence = submit(op, index, value, option);
    for (unsigned i = 0; i < 4000 && box.response[0] != sequence; ++i)
        sdo_service(&sdo, &drive, &project_config, &box, 1, 7, sdo.revision, true, disabled);
    assert(box.response[0] == sequence);
    return box.response[1];
}

static uint32_t request(uint32_t op, uint32_t index, float value, bool disabled) {
    return request_ext(op, index, value, disabled, 0);
}

static uint32_t request_bool(uint32_t op, uint32_t index, bool value, bool disabled) {
    const uint32_t sequence = ++request_sequence;
    uint32_t words[16] = {
        sequence, 7, op, index, 0, SDO_TYPE_BOOLEAN, value ? 1u : 0u, sdo.revision, sdo.boot};
    words[15] = checksum_crc32(words, 60);
    memcpy(box.request, words, sizeof(words));
    for (unsigned i = 0; i < 4000 && box.response[0] != sequence; ++i)
        sdo_service(&sdo, &drive, &project_config, &box, 1, 7, sdo.revision, true, disabled);
    assert(box.response[0] == sequence);
    return box.response[1];
}

#endif
