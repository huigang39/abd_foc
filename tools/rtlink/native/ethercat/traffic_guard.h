#ifndef FOC_TRAFFIC_GUARD_H
#define FOC_TRAFFIC_GUARD_H

#include <stddef.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    uint8_t own_source[6], source[6], command, index;
    uint16_t address, reg;
    int own_source_set, conflict;
} EthercatTrafficGuard;

static uint16_t ethercat_frame_read_u16(const uint8_t *p) {
    return (uint16_t)(p[0] | ((uint16_t)p[1] << 8));
}

static int ethercat_frame_is_valid(const uint8_t *data, size_t size) {
    if (!data || size < 28 || data[12] != 0x88 || data[13] != 0xa4)
        return 0;
    uint16_t header = ethercat_frame_read_u16(data + 14);
    size_t end = 16u + (header & 0x07ffu), offset = 16;
    if ((header & 0xf800u) != 0x1000u || end > size)
        return 0;
    while (offset + 12 <= end) {
        uint16_t length = ethercat_frame_read_u16(data + offset + 6);
        if (!data[offset] || data[offset] > 14)
            return 0;
        offset += 12u + (length & 0x07ffu);
        if (offset > end)
            return 0;
        if (!(length & 0x8000u))
            return offset == end;
    }
    return 0;
}

static void
ethercat_traffic_record_sent(EthercatTrafficGuard *guard, const uint8_t *data, size_t size) {
    if (!guard->own_source_set && ethercat_frame_is_valid(data, size)) {
        memcpy(guard->own_source, data + 6, 6);
        guard->own_source_set = 1;
    }
}

static int
ethercat_traffic_record_received(EthercatTrafficGuard *guard, const uint8_t *data, size_t size) {
    if (!ethercat_frame_is_valid(data, size) ||
        (guard->own_source_set &&
         (data[6] == guard->own_source[0] || data[6] == (uint8_t)(guard->own_source[0] | 2u)) &&
         !memcmp(guard->own_source + 1, data + 7, 5)))
        return 0;
    if (!guard->conflict) {
        memcpy(guard->source, data + 6, 6);
        guard->command = data[16];
        guard->index = data[17];
        guard->address = ethercat_frame_read_u16(data + 18);
        guard->reg = ethercat_frame_read_u16(data + 20);
        guard->conflict = 1;
    }
    return 1;
}

#endif
