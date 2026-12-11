#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "parameter_store.h"

typedef struct {
    uint8_t flash[PARAMETER_SECTOR_BYTES];
    uint32_t capacity;
    uint32_t erase_calls;
} FakeFlash;

static bool fake_read(void *ctx, uint32_t offset, void *dst, size_t size) {
    FakeFlash *f = ctx;
    if (offset > f->capacity || size > f->capacity - offset)
        return false;
    memcpy(dst, f->flash + offset, size);
    return true;
}

static bool fake_program(void *ctx, uint32_t offset, const uint8_t word[32]) {
    FakeFlash *f = ctx;
    if (offset > f->capacity || 32u > f->capacity - offset || (offset % 32u) != 0u)
        return false;
    for (unsigned i = 0; i < 32u; ++i)
        f->flash[offset + i] &= word[i];
    return true;
}

static bool fake_erase(void *ctx, unsigned sector) {
    FakeFlash *f = ctx;
    if (sector != 0u)
        return false;
    memset(f->flash, 0xFF, f->capacity);
    f->erase_calls++;
    return true;
}

static int fake_poll(void *ctx) {
    (void)ctx;
    return 1;
}

static void run_geometry_case(uint32_t capacity_bytes, uint32_t slot_bytes, uint32_t expected_slots) {
    static FakeFlash flash;
    memset(flash.flash, 0xFF, sizeof(flash.flash));
    flash.capacity = capacity_bytes;
    flash.erase_calls = 0;

    ParameterStorage io = {
        .context = &flash,
        .capacity_bytes = capacity_bytes,
        .slot_bytes = slot_bytes,
        .read = fake_read,
        .program = fake_program,
        .erase = fake_erase,
        .poll = fake_poll,
    };

    static ParameterStore store;
    parameter_store_init(&store, io);
    assert(store.available);
    assert(store.capacity_bytes == capacity_bytes);
    assert(store.slot_bytes == (slot_bytes ? slot_bytes : (capacity_bytes >= 8192u ? 8192u : capacity_bytes)));
    assert(store.slot_count == expected_slots);

    uint8_t records[512];
    for (unsigned round = 1; round <= expected_slots + 2u; ++round) {
        uint32_t size = 0;
        float v1 = (float)round * 1.25f;
        float v2 = -(float)round * 0.5f;
        assert(parameter_record_set(records, &size, 0x6202u, 0u, 1u, &v1, sizeof(v1), round));
        assert(parameter_record_set(records, &size, 0x6203u, 0u, 1u, &v2, sizeof(v2), round));
        assert(parameter_store_begin_tagged(&store, records, size, 0x324c4143u, 0x12345678u, 3u));
        int status = 0;
        for (unsigned step = 0; step < 256u && status == 0; ++step)
            status = parameter_store_poll(&store);
        assert(status == 1);
        assert(store.generation == round);
    }
    assert(flash.erase_calls >= 1u);

    static ParameterStore reopened;
    parameter_store_init(&reopened, io);
    assert(reopened.available);
    assert(reopened.generation == expected_slots + 2u);
    assert(reopened.tag == 0x324c4143u);
    assert(reopened.context == 0x12345678u);
    assert(reopened.flags == 3u);
    assert(parameter_store_snapshot_info(&reopened, expected_slots) == NULL);

    ParameterFlashUsage usage = {0};
    assert(parameter_store_usage(&reopened, &usage));
    assert(usage.capacity_bytes == capacity_bytes);
}

int main(void) {
    run_geometry_case(4096u, 4096u, 1u);
    run_geometry_case(8192u, 4096u, 2u);
    run_geometry_case(131072u, 0u, 16u);
    printf("test_parameter_store_geometry: PASS\n");
    return 0;
}
