#ifndef TEST_SDO_FIXTURE_H
#define TEST_SDO_FIXTURE_H

#include "checksum.h"
#include "current_loop.h"
#include "drive_state.h"
#include "fault_flags.h"
#include "parameter_internal.h"
#include "torque_sensor.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static Parameters params;
static ParameterMailbox box;
static DriveState drive;
static uint8_t memory[PARAMETER_SECTOR_BYTES];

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
    const ParameterStorage io = {.context = memory,
                                 .capacity_bytes = sizeof(memory),
                                 .read = read_flash,
                                 .program = program_flash,
                                 .erase = erase_flash,
                                 .poll = poll_flash};
    drive = (DriveState){.config = project_config};
    assert(parameter_config_valid(&drive.config));
    parameters_init(&params, &drive, &project_config, io, session);
    parameters_mailbox_init(&params, &box);
    assert(params.count < PARAMETER_MAX);
    for (unsigned i = 0; i < params.count; ++i) {
        assert(!params.rejected[i]);
        if (i)
            assert(params.definitions[i - 1].index < params.definitions[i].index);
    }
}

static uint32_t submit(uint32_t op, uint32_t index, float value, uint32_t option) {
    static uint32_t sequence;
    uint32_t words[16] = {++sequence,
                          7,
                          op,
                          index,
                          option,
                          PARAMETER_FLOAT32,
                          parameter_float_bits(value),
                          params.revision,
                          params.boot};
    words[15] = checksum_crc32(words, 60);
    memcpy(box.request, words, sizeof(words));
    return sequence;
}

static uint32_t
request_ext(uint32_t op, uint32_t index, float value, bool disabled, uint32_t option) {
    const uint32_t sequence = submit(op, index, value, option);
    for (unsigned i = 0; i < 4000 && box.response[0] != sequence; ++i)
        parameters_service(
            &params, &drive, &project_config, &box, 1, 7, params.revision, true, disabled);
    assert(box.response[0] == sequence);
    return box.response[1];
}

static uint32_t request(uint32_t op, uint32_t index, float value, bool disabled) {
    return request_ext(op, index, value, disabled, 0);
}

#endif
