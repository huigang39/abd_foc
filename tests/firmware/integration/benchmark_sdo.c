/* Native CPU timings for a generated dictionary. No hardware I/O. */
#include "sdo_fixture.h"
#include <time.h>

static volatile uint32_t sink;

/* Stop at the handoff to Flash. Replaying this first call leaves the stored
 * snapshot intact and excludes the target-dependent erase/program time. */
static void stage_save(void) {
    submit(PARAMETER_SAVE, 0, 0, 0);
    parameters_service(&params, &drive, &project_config, &box, 1, 7, params.revision, true, true);
    assert(params.save_client == 1);
    params.save_client = -1;
    params.requests[1][0] = 0;
    params.store.phase = 0;
    sink = params.store.crc;
}

static void validate(void) {
    assert(parameter_records_valid(params.store.data, params.store.length));
}

static void feedback_crc(void) {
    sink = checksum_crc32(params.store.data, 148);
}

static void sensor_crc(void) {
    static uint8_t frame[15] = {1, 3, 12};
    ++frame[14];
    sink = checksum_crc16_modbus(frame, sizeof(frame));
}

static void measure(const char *label, void (*step)(void)) {
    double times[5];
    step();
    for (unsigned run = 0; run < 5; ++run) {
        const clock_t start = clock();
        clock_t elapsed;
        unsigned n = 0;
        do {
            for (unsigned i = 0; i < 128; ++i) step();
            n += 128;
            elapsed = clock() - start;
        } while (elapsed < CLOCKS_PER_SEC / 10);
        const double ns = 1e9 * elapsed / CLOCKS_PER_SEC / n;
        unsigned i = run;
        while (i && times[i - 1] > ns) {
            times[i] = times[i - 1];
            --i;
        }
        times[i] = ns;
    }
    printf("%-32s %10.1f ns/op (median of 5)\n", label, times[2]);
}

int main(void) {
    memset(memory, 0xff, sizeof(memory));
    boot(1);
    assert(!params.store.length);
    measure("SDO stage first save", stage_save);
    const uint32_t size = params.store.pending_length;
    assert(size >= 148 && size <= PARAMETER_DATA_MAX);
    uint8_t staged[PARAMETER_DATA_MAX];
    memcpy(staged, params.store.pending, size);
    assert(request(PARAMETER_SAVE, 0, 0, true) == PARAMETER_OK);
    assert(size == params.store.length && !memcmp(staged, params.store.data, size));
    printf("%u SDO entries, %u bytes, CRC32 %08x\n", params.count, (unsigned)size,
           (unsigned)checksum_crc32(staged, size));
    measure("SDO stage unchanged save", stage_save);
    measure("Validate snapshot", validate);
    measure("CRC32 / 148 bytes", feedback_crc);
    measure("CRC16 Modbus / 15 bytes", sensor_crc);
    return 0;
}
