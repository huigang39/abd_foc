#include "boot_foe.h"
#include "boot_hash.h"
#include <string.h>

bool boot_foe_init(
    BootFoe *foe, Bootloader *loader, size_t block_bytes, uint32_t timeout_us, uint32_t password) {
    if (!foe || !loader || !block_bytes || block_bytes > 2048 || !timeout_us ||
        timeout_us > INT32_MAX)
        return false;
    *foe = (BootFoe){.loader = loader,
                     .block_bytes = block_bytes,
                     .timeout_us = timeout_us,
                     .password = password};
    return true;
}

static size_t reply(uint8_t response[6], uint8_t opcode, uint32_t value) {
    response[0] = opcode;
    response[1] = 0;
    boot_write_u32(response + 2, value);
    return 6;
}

static size_t reject(BootFoe *foe, uint8_t response[6], uint32_t error) {
    boot_receive_abort(foe->loader);
    foe->active = foe->complete = false;
    return reply(response, 5, error);
}

void boot_foe_poll(BootFoe *foe, uint32_t now_us) {
    if (foe && (foe->active || foe->complete) &&
        (uint32_t)(now_us - foe->updated_us) >= foe->timeout_us) {
        boot_receive_abort(foe->loader);
        foe->active = foe->complete = false;
    }
}

size_t boot_foe_receive(BootFoe *foe,
                        bool bootstrap,
                        uint32_t now_us,
                        const void *packet,
                        size_t bytes,
                        uint8_t response[6]) {
    if (!foe || !foe->loader || !packet || !response)
        return 0;
    boot_foe_poll(foe, now_us);
    const uint8_t *data = packet;
    if (!bootstrap || bytes < 6 || data[1])
        return reject(foe, response, 0x8001);
    const uint32_t value = boot_read_u32(data + 2);
    if (data[0] == 2) {
        static const char filename[] = "abd_firmware.bin";
        if (value != foe->password || bytes != sizeof(filename) - 1 + 6 ||
            memcmp(data + 6, filename, sizeof(filename) - 1))
            return reject(foe, response, 0x8002);
        if (foe->active && foe->sequence == 0) {
            foe->updated_us = now_us;
            return reply(response, 4, 0);
        }
        if (foe->active || foe->complete || boot_receive_begin(foe->loader) != BOOT_OK)
            return reject(foe, response, 0x8007);
        foe->active = true;
        foe->sequence = foe->received = 0;
        foe->updated_us = now_us;
        return reply(response, 4, 0);
    }
    if (data[0] != 3 || bytes - 6 > foe->block_bytes || (!foe->active && !foe->complete))
        return reject(foe, response, 0x8004);
    uint8_t digest[32];
    boot_hash(data + 6, bytes - 6, digest);
    if (foe->sequence && value == foe->sequence && bytes - 6 == foe->previous_bytes &&
        !memcmp(digest, foe->previous_digest, sizeof(digest))) {
        foe->updated_us = now_us;
        return reply(response, 4, value);
    }
    if (!foe->active || foe->sequence == UINT32_MAX || value != foe->sequence + 1)
        return reject(foe, response, 0x8005);
    BootResult result = BOOT_OK;
    if (bytes > 6)
        result = boot_receive_data(foe->loader, foe->received, data + 6, bytes - 6);
    if (result == BOOT_OK && bytes - 6 < foe->block_bytes) {
        result = boot_receive_finish(foe->loader);
        foe->active = false;
        foe->complete = result == BOOT_OK;
    }
    if (result != BOOT_OK)
        return reject(foe, response, 0x9000u + result);
    foe->sequence = value;
    foe->received += (uint32_t)(bytes - 6);
    foe->previous_bytes = bytes - 6;
    memcpy(foe->previous_digest, digest, sizeof(digest));
    foe->updated_us = now_us;
    return reply(response, 4, value);
}
