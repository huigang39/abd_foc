#include "parameter_store.h"
#include <string.h>

#define SNAPSHOT_MAGIC 0x31564e50u
#define COMMIT_MAGIC 0x54494d43u
#define SLOTS (PARAMETER_SECTOR_BYTES / PARAMETER_SLOT_BYTES)
#define COMMIT_OFFSET (PARAMETER_SLOT_BYTES - 32u)
uint32_t parameter_u32(const uint8_t *p) {
    return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}
void parameter_put32(uint8_t *p, uint32_t v) {
    for (unsigned i = 0; i < 4; ++i) p[i] = (uint8_t)(v >> (8u * i));
}
uint64_t parameter_u64(const uint8_t *p) { return parameter_u32(p) | (uint64_t)parameter_u32(p+4) << 32; }
void parameter_put64(uint8_t *p, uint64_t v) { parameter_put32(p, (uint32_t)v); parameter_put32(p+4, (uint32_t)(v >> 32)); }
uint32_t parameter_crc(const void *data, size_t size) {
    const uint8_t *p = data;
    uint32_t crc = UINT32_MAX;
    while (size--) {
        crc ^= *p++;
        for (unsigned i = 0; i < 8; ++i) crc = (crc >> 1) ^ (0xedb88320u & (0u - (crc & 1u)));
    }
    return ~crc;
}
static uint32_t record_bytes(const uint8_t *p) { return PARAMETER_RECORD_HEADER + parameter_u32(p+12); }
bool parameter_records_valid(const uint8_t *data, uint32_t size) {
    if (size > PARAMETER_DATA_MAX) return false;
    for (uint32_t pos = 0; pos < size;) {
        if (size-pos < PARAMETER_RECORD_HEADER || parameter_u32(data+pos+12) > size-pos-PARAMETER_RECORD_HEADER)
            return false;
        for (uint32_t prior = 0; prior < pos; prior += record_bytes(data+prior))
            if (!memcmp(data+prior, data+pos, 8)) return false;
        pos += record_bytes(data+pos);
    }
    return true;
}
const uint8_t *parameter_record(const uint8_t *data, uint32_t size, uint32_t id, uint32_t instance) {
    for (uint32_t pos = 0; pos < size; pos += record_bytes(data+pos))
        if (parameter_u32(data+pos) == id && parameter_u32(data+pos+4) == instance) return data+pos;
    return NULL;
}
bool parameter_record_set(uint8_t *data, uint32_t *size, uint32_t id, uint32_t instance,
                          uint16_t type, const void *value, uint32_t bytes, uint64_t generation) {
    if (!parameter_records_valid(data, *size) || bytes > PARAMETER_DATA_MAX-PARAMETER_RECORD_HEADER) return false;
    const uint8_t *old = parameter_record(data, *size, id, instance);
    const uint32_t pos = old ? (uint32_t)(old-data) : *size;
    const uint32_t old_size = old ? record_bytes(old) : 0, new_size = PARAMETER_RECORD_HEADER+bytes;
    if (*size-old_size+new_size > PARAMETER_DATA_MAX) return false;
    memmove(data+pos+new_size, data+pos+old_size, *size-pos-old_size);
    memset(data+pos, 0, PARAMETER_RECORD_HEADER);
    parameter_put32(data+pos, id); parameter_put32(data+pos+4, instance);
    parameter_put32(data+pos+8, type); parameter_put32(data+pos+12, bytes);
    parameter_put64(data+pos+16, generation);
    memcpy(data+pos+PARAMETER_RECORD_HEADER, value, bytes);
    *size = *size-old_size+new_size;
    return true;
}
static bool erased(const uint8_t *p, unsigned n) {
    for (unsigned i = 0; i < n; ++i) if (p[i] != 255) return false;
    return true;
}
void parameter_store_init(ParameterStore *s, ParameterStorage io) {
    memset(s, 0, sizeof(*s)); s->io = io; s->latest_slot = -1;
    s->available = io.read && io.program && io.erase && io.poll;
    if (!s->available) return;
    /* Inspect all flashwords, not just headers: a torn first write is not an empty slot. */
    for (unsigned slot = 0; slot < SLOTS; ++slot) {
        uint8_t word[32], header[32], commit[32];
        const uint32_t base = slot * PARAMETER_SLOT_BYTES;
        bool blank = true;
        for (uint32_t off = 0; off < PARAMETER_SLOT_BYTES; off += 32) {
            if (!io.read(io.context, base+off, word, sizeof(word)) || !erased(word, sizeof(word))) blank = false;
        }
        if (blank) continue;
        s->occupied |= 1u << slot;
        if (!io.read(io.context, base+COMMIT_OFFSET, commit, 32) || parameter_u32(commit) != COMMIT_MAGIC ||
            parameter_crc(commit, 28) != parameter_u32(commit+28)) continue;
        if (!io.read(io.context, base, header, 32) || parameter_u32(header) != SNAPSHOT_MAGIC ||
            parameter_crc(header, 28) != parameter_u32(header+28)) continue;
        /* Recognizable but newer formats may never be overwritten by an older reader. */
        if (parameter_u32(header+4) != 1 || parameter_u32(commit+4) != 1) { s->readonly = true; continue; }
        const uint32_t size = parameter_u32(header+16);
        const uint64_t generation = parameter_u64(header+8);
        if (size > PARAMETER_DATA_MAX || !generation || generation == UINT64_MAX ||
            parameter_u64(commit+8) != generation || parameter_u32(commit+16) != parameter_u32(header+20) ||
            !io.read(io.context, base+32, s->pending, size) ||
            parameter_crc(s->pending, size) != parameter_u32(header+20) ||
            !parameter_records_valid(s->pending, size)) continue;
        if (generation > s->generation) {
            memcpy(s->data, s->pending, size); s->length = size;
            s->generation = generation; s->latest_slot = (int32_t)slot;
        }
    }
}
bool parameter_store_begin(ParameterStore *s, const uint8_t *data, uint32_t size) {
    if (!s->available || s->readonly || s->failed || s->phase || s->generation == UINT64_MAX-1 ||
        !parameter_records_valid(data, size)) return false;
    s->failed = false;
    if (size == s->length && !memcmp(data, s->data, size)) return true;
    memcpy(s->pending, data, size); s->pending_length = size; s->crc = parameter_crc(data, size);
    for (unsigned i = 0; i < SLOTS; ++i) {
        if (!(s->occupied & (1u << i))) { s->slot = i; s->phase = 4; s->cursor = 0; s->erase_needed=false; return true; }
    }
    s->slot = 0; s->cursor = 0; s->phase = 4; s->erase_needed=true;
    return true;
}
static int fail(ParameterStore *s) {
    s->phase = 0; s->failed = true;
    if (s->io.release) s->io.release(s->io.context);
    return -1;
}
int parameter_store_poll(ParameterStore *s) {
    if (!s->phase) return s->failed ? -1 : 1;
    if (s->phase==4) {
        const int acquired=s->io.acquire ? s->io.acquire(s->io.context) : 1;
        if (!acquired) return 0;
        if (acquired < 0) return fail(s);
        if (s->erase_needed) {
            if (!s->io.erase(s->io.context,0)) return fail(s);
            s->phase=1; return 0;
        }
        s->phase=2;
    }
    const int ready = s->io.poll(s->io.context);
    if (ready < 0) return fail(s);
    if (!ready) return 0;
    if (s->phase == 1) {
        s->occupied = 0;
        s->phase = 2;
    }
    uint8_t word[32], verify[32]; memset(word, 255, sizeof(word));
    const uint32_t base = s->slot*PARAMETER_SLOT_BYTES;
    if (s->phase == 2) {
        if (!s->cursor) {
            parameter_put32(word, SNAPSHOT_MAGIC); parameter_put32(word+4, 1);
            parameter_put64(word+8, s->generation+1); parameter_put32(word+16, s->pending_length);
            parameter_put32(word+20, s->crc); parameter_put32(word+28, parameter_crc(word, 28));
        } else {
            const uint32_t left = s->pending_length-(s->cursor-32);
            memcpy(word, s->pending+s->cursor-32, left < 32 ? left : 32);
        }
        s->occupied |= 1u << s->slot;
        if (!s->io.program(s->io.context, base+s->cursor, word)) return fail(s);
        /* Program() returns after completion; poll() is used only for asynchronous erase. */
        if (!s->io.read(s->io.context, base+s->cursor, verify, 32) || memcmp(word, verify, 32)) return fail(s);
        s->cursor += 32;
        if (s->cursor >= 32+s->pending_length) s->phase = 3;
        return 0;
    }
    if (s->phase == 3) {
        for (uint32_t off=0; off<s->pending_length; off+=32) {
            const uint32_t count=s->pending_length-off < 32 ? s->pending_length-off : 32;
            if (!s->io.read(s->io.context,base+32+off,verify,count) || memcmp(verify,s->pending+off,count)) return fail(s);
        }
        parameter_put32(word, COMMIT_MAGIC); parameter_put32(word+4, 1);
        parameter_put64(word+8, s->generation+1); parameter_put32(word+16, s->crc);
        parameter_put32(word+28, parameter_crc(word, 28));
        if (!s->io.program(s->io.context, base+COMMIT_OFFSET, word) ||
            !s->io.read(s->io.context, base+COMMIT_OFFSET, verify, 32) || memcmp(word, verify, 32)) {
            return fail(s);
        }
        s->generation++; s->latest_slot = (int32_t)s->slot; s->length = s->pending_length;
        memcpy(s->data, s->pending, s->length); s->phase = 0;
        if (s->io.release) s->io.release(s->io.context);
        return 1;
    }
    return fail(s);
}
