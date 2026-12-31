#include "byte_order.h"
#include "checksum.h"
#include "cia402.h"
#include "drive.h"
#include "drive_state.h"
#include "sdo_internal.h"
#include "sdo.h"
#include "sound.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(cond)                                                                                \
    do {                                                                                           \
        if (!(cond)) {                                                                             \
            fprintf(stderr, "CHECK failed at line %d: %s\n", __LINE__, #cond);                     \
            exit(1);                                                                               \
        }                                                                                          \
    } while (0)

typedef struct {
    uint8_t flash[FLASH_STORAGE_SECTOR_BYTES];
    uint32_t capacity;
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
    return true;
}

static int fake_poll(void *ctx) {
    (void)ctx;
    return 1;
}

static DriveConfig make_config(void) {
    DriveConfig cfg = {0};
    cfg.current.current_limit_a = 10.0f;
    cfg.current.kp_d = 1.0f;
    cfg.current.kp_q = 1.0f;
    cfg.current.ki = 10.0f;
    cfg.current.inductance_d_h = 0.0002f;
    cfg.current.inductance_q_h = 0.0002f;
    cfg.modulation.duty_min = 0.05f;
    cfg.modulation.duty_max = 0.95f;
    cfg.pole_pairs = 14.0f;
    cfg.ratio = 10.0f;
    cfg.calibration_current_a = 2.0f;
    cfg.adc_rail = 0.05f;
    cfg.adc_offset_tolerance = 0.1f;
    cfg.offset_samples = 64u;
    cfg.sample_period_us = 50u;
    cfg.current_divider = 1u;
    cfg.bus_min_v = 12.0f;
    cfg.bus_max_v = 60.0f;
    cfg.angle_source = ANGLE_ENCODER;
    cfg.supported_modes = CONTROL_MODE_ALL;
    cfg.default_mode = CONTROL_MODE_CSV;
    cfg.control_interval_limit_us = 1000u;
    cfg.control_budget_us = 40u;
    for (unsigned i = 0; i < 3; ++i)
        cfg.adc_current_scale_a[i] = 20.0f;
    for (unsigned i = 0; i < TASK_COUNT; ++i) {
        cfg.task_period_us[i] = 1000u;
        cfg.task_priority[i] = (uint8_t)(i + 1u);
    }
    return cfg;
}

static uint32_t
build_chime_blob(uint8_t *out, bool enabled, const char *name, unsigned note_count) {
    memset(out, 0, STARTUP_SOUND_MAX_BYTES);
    byte_order_write_u32_le(out, STARTUP_SOUND_MAGIC);
    out[4] = STARTUP_SOUND_VERSION;
    out[5] = (uint8_t)((enabled ? STARTUP_SOUND_FLAG_ENABLED : 0u) | STARTUP_SOUND_FLAG_HARMONICS);
    out[6] = 8u;
    out[7] = 40u;
    byte_order_write_u16_le(out + 8, 800u);
    byte_order_write_u16_le(out + 10, (uint16_t)(note_count * 120u));
    byte_order_write_u16_le(out + 12, (uint16_t)note_count);
    out[14] = 30u;
    out[15] = 200u;
    strncpy((char *)(out + 16), name, STARTUP_SOUND_NAME_BYTES);
    for (unsigned i = 0; i < note_count; ++i) {
        uint8_t *n = out + STARTUP_SOUND_HEADER_BYTES + i * STARTUP_SOUND_NOTE_BYTES;
        byte_order_write_u16_le(n, (uint16_t)(i * 120u));
        byte_order_write_u16_le(n + 2, 100u);
        n[4] = (uint8_t)(60u + (i % 12u));
        n[5] = 100u;
    }
    return STARTUP_SOUND_HEADER_BYTES + note_count * STARTUP_SOUND_NOTE_BYTES;
}

static uint32_t send_sdo_req(SdoService *sdo,
                             DriveState *drive,
                             const DriveConfig *limits,
                             volatile SdoMailbox *mbox,
                             uint32_t seq,
                             uint32_t owner,
                             uint32_t op,
                             uint32_t w3,
                             uint32_t w4,
                             uint32_t w5,
                             uint32_t w6,
                             bool disabled) {
    uint32_t req[16] = {0};
    req[0] = seq;
    req[1] = owner;
    req[2] = op;
    req[3] = w3;
    req[4] = w4;
    req[5] = w5;
    req[6] = w6;
    req[7] = sdo->revision;
    req[8] = sdo->boot;
    req[15] = checksum_crc32(req, 60u);
    for (unsigned i = 1; i < 16u; ++i)
        mbox->request[i] = req[i];
    mbox->request[0] = req[0];
    for (unsigned step = 0; step < 512u; ++step) {
        sdo_service(sdo, drive, limits, mbox, 0u, owner, sdo->revision, true, disabled);
        if (mbox->response[0] == seq)
            return mbox->response[1];
    }
    assert(!"parameter mailbox request timed out");
    return 0u;
}

static void init_sdo_for_test(
    SdoService *sdo, DriveState *drive, const DriveConfig *limits, FlashStorage io, uint32_t boot) {
    memset(sdo, 0, sizeof(*sdo));
    sdo->boot = boot;
    sdo->revision = 1u;
    sdo->saved_revision = 1u;
    sdo->save_client = -1;
    memset(drive, 0, sizeof(*drive));
    drive->config = *limits;
    sdo_store_init(&sdo->store, io);
    sdo_startup_sound_load(&sdo->store, drive, true);
}

static void test_upload_toggle_persist_and_clear(void) {
    static FakeFlash flash;
    static SdoService sdo;
    static DriveState drive;
    static SdoMailbox mbox;
    memset(flash.flash, 0xFF, sizeof(flash.flash));
    flash.capacity = sizeof(flash.flash);
    FlashStorage io = {
        .context = &flash,
        .capacity_bytes = flash.capacity,
        .slot_bytes = FLASH_STORAGE_SLOT_BYTES,
        .read = fake_read,
        .program = fake_program,
        .erase = fake_erase,
        .poll = fake_poll,
    };
    const DriveConfig limits = make_config();
    init_sdo_for_test(&sdo, &drive, &limits, io, 77u);
    sdo_mailbox_init(&sdo, &mbox);
    CHECK(!drive.startup_sound.data.stored);
    CHECK(!drive.startup_sound.pending);

    uint32_t seq = 1u;
    const uint32_t owner = 42u;
    CHECK(send_sdo_req(&sdo,
                       &drive,
                       &limits,
                       &mbox,
                       ++seq,
                       owner,
                       SDO_OP_STARTUP_SOUND,
                       STARTUP_SOUND_OP_INFO,
                       0,
                       0,
                       0,
                       true) == SDO_OK);
    CHECK(mbox.response[7] == STARTUP_SOUND_EMPTY_MAGIC);

    uint8_t blob[STARTUP_SOUND_MAX_BYTES];
    const uint32_t len = build_chime_blob(blob, true, "BootChime", 40u);
    CHECK(len == 280u);
    for (uint32_t off = 0; off < len; off += 176u) {
        const uint32_t chunk = (len - off) > 176u ? 176u : (len - off);
        uint32_t words[44] = {0};
        memcpy(words, blob + off, chunk);
        for (unsigned i = 0; i < 44u; ++i)
            mbox.reserved[i] = words[i];
        CHECK(send_sdo_req(&sdo,
                           &drive,
                           &limits,
                           &mbox,
                           ++seq,
                           owner,
                           SDO_OP_STARTUP_SOUND,
                           STARTUP_SOUND_OP_STAGE,
                           off,
                           chunk,
                           checksum_crc32(blob + off, chunk),
                           true) == SDO_OK);
    }
    CHECK(send_sdo_req(&sdo,
                       &drive,
                       &limits,
                       &mbox,
                       ++seq,
                       owner,
                       SDO_OP_STARTUP_SOUND,
                       STARTUP_SOUND_OP_COMMIT,
                       len,
                       checksum_crc32(blob, len),
                       0,
                       true) == SDO_OK);
    CHECK(mbox.response[7] == STARTUP_SOUND_MAGIC);
    CHECK((mbox.response[8] & 0xffu) ==
          (STARTUP_SOUND_FLAG_ENABLED | STARTUP_SOUND_FLAG_HARMONICS));
    CHECK((mbox.response[8] >> 16) == 40u);
    CHECK(drive.startup_sound.data.stored && drive.startup_sound.data.enabled);
    CHECK(!drive.startup_sound.pending);

    static SdoService reboot_sdo;
    static DriveState reboot_drive;
    init_sdo_for_test(&reboot_sdo, &reboot_drive, &limits, io, 78u);
    CHECK(reboot_drive.startup_sound.data.stored);
    CHECK(reboot_drive.startup_sound.data.enabled);
    CHECK(reboot_drive.startup_sound.data.note_count == 40u);
    CHECK(strcmp(reboot_drive.startup_sound.data.name, "BootChime") == 0);
    CHECK(reboot_drive.startup_sound.pending);

    sdo_mailbox_init(&reboot_sdo, &mbox);
    CHECK(send_sdo_req(&reboot_sdo,
                       &reboot_drive,
                       &limits,
                       &mbox,
                       ++seq,
                       owner,
                       SDO_OP_STARTUP_SOUND,
                       STARTUP_SOUND_OP_SET_ENABLED,
                       0,
                       0,
                       0,
                       true) == SDO_OK);
    CHECK(mbox.response[7] == STARTUP_SOUND_MAGIC);
    CHECK((mbox.response[8] & STARTUP_SOUND_FLAG_ENABLED) == 0u);

    init_sdo_for_test(&reboot_sdo, &reboot_drive, &limits, io, 79u);
    CHECK(reboot_drive.startup_sound.data.stored);
    CHECK(!reboot_drive.startup_sound.data.enabled);
    CHECK(!reboot_drive.startup_sound.pending);

    sdo_mailbox_init(&reboot_sdo, &mbox);
    CHECK(send_sdo_req(&reboot_sdo,
                       &reboot_drive,
                       &limits,
                       &mbox,
                       ++seq,
                       owner,
                       SDO_OP_STARTUP_SOUND,
                       STARTUP_SOUND_OP_PREVIEW,
                       1,
                       0,
                       0,
                       true) == SDO_OK);
    CHECK(reboot_drive.startup_sound.pending && !reboot_drive.startup_sound.done);

    CHECK(send_sdo_req(&reboot_sdo,
                       &reboot_drive,
                       &limits,
                       &mbox,
                       ++seq,
                       owner,
                       SDO_OP_STARTUP_SOUND,
                       STARTUP_SOUND_OP_CLEAR,
                       0,
                       0,
                       0,
                       true) == SDO_OK);
    CHECK(mbox.response[7] == STARTUP_SOUND_EMPTY_MAGIC);
    CHECK(!reboot_drive.startup_sound.data.stored);
}

static void test_boot_playback_aligned_unaligned_and_interruption(void) {
    static DriveState drive;
    const DriveConfig limits = make_config();
    uint8_t blob[STARTUP_SOUND_MAX_BYTES];
    const uint32_t len = build_chime_blob(blob, true, "Tiny", 2u);

    memset(&drive, 0, sizeof(drive));
    drive.config = limits;
    drive.policy_faults = FAULT_ELECTRICAL_OFFSET;
    drive.sample.output.offset_ready = true;
    assert(startup_sound_parse(blob, len, checksum_crc32(blob, len), &drive.startup_sound.data));
    drive.startup_sound.pending = true;
    for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s)
        drive.startup_sound.voice_slots[s] = -1;

    bool saw_active = false;
    bool saw_nonzero_osc = false;
    for (uint32_t ms = 1u; ms <= 600u; ++ms) {
        sound_step(&drive, ms * 1000u);
        DriveSetpoint ref;
        drive_state_setpoint(&drive, &ref);
        if (drive.startup_sound.active) {
            saw_active = true;
            assert(ref.enabled);
            assert(ref.forced && ref.sound_only);
            assert((ref.sound.injection & 1u) == 0u);
            for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
                if (ref.sound.voices[i].amplitude_a > 0.01f)
                    saw_nonzero_osc = true;
        }
    }
    assert(saw_active && saw_nonzero_osc);
    assert(!drive.startup_sound.active && drive.startup_sound.done);
    DriveSetpoint after;
    drive_state_setpoint(&drive, &after);
    assert(!after.enabled);

    memset(&drive, 0, sizeof(drive));
    drive.config = limits;
    drive.aligned = true;
    drive.sample.output.offset_ready = true;
    drive.sample.frame.motor_valid = true;
    drive.sample.frame.motor_angle_rad = 1.23f;
    assert(startup_sound_parse(blob, len, checksum_crc32(blob, len), &drive.startup_sound.data));
    drive.startup_sound.pending = true;
    for (unsigned s = 0; s < SOUND_VOICE_COUNT; ++s)
        drive.startup_sound.voice_slots[s] = -1;

    for (uint32_t ms = 1u; ms <= 120u; ++ms)
        sound_step(&drive, ms * 1000u);
    assert(drive.startup_sound.active);
    DriveSetpoint aligned_ref;
    drive_state_setpoint(&drive, &aligned_ref);
    assert(aligned_ref.enabled && !aligned_ref.forced && !aligned_ref.sound_only);

    drive.command.valid = true;
    drive.command.enable = true;
    drive.command.mode = CONTROL_MODE_CST;
    sound_step(&drive, 121000u);
    assert(!drive.startup_sound.active && !drive.startup_sound.pending && drive.startup_sound.done);

    memset(&drive, 0, sizeof(drive));
    drive.config = limits;
    drive.faults = FAULT_OVERVOLTAGE;
    drive.sample.output.offset_ready = true;
    assert(startup_sound_parse(blob, len, checksum_crc32(blob, len), &drive.startup_sound.data));
    drive.startup_sound.pending = true;
    sound_step(&drive, 1000u);
    assert(!drive.startup_sound.active && !drive.startup_sound.pending && drive.startup_sound.done);
    DriveSetpoint fault_ref;
    drive_state_setpoint(&drive, &fault_ref);
    assert(!fault_ref.enabled);
}

static uint8_t ulaw_encode_test(float sample) {
    float x = fmaxf(-1.0f, fminf(1.0f, sample));
    int sign = x < 0.0f ? 0x80 : 0x00;
    int mag = (int)(fabsf(x) * 32124.0f + 0.5f) + 0x84;
    if (mag > 0x7fff)
        mag = 0x7fff;
    int exp = 7;
    for (int mask = 0x4000; (mag & mask) == 0 && exp > 0; mask >>= 1)
        --exp;
    int mant = (mag >> (exp + 3)) & 0x0f;
    return (uint8_t)~(sign | (exp << 4) | mant);
}

static void test_pcm_audio_stream_playback(void) {
    sound_pcm_stream_init();
    assert(sound_pcm_stream.magic == SOUND_PCM_MAGIC);
    assert(sound_pcm_stream.version == SOUND_PCM_VERSION);
    assert(sound_pcm_stream.capacity == SOUND_PCM_RING_SIZE);

    for (uint32_t i = 0; i < 3200u; ++i) {
        const float s = 0.75f * sinf(6.283185307f * 1000.0f * (float)i / 16000.0f) + 0.12f;
        sound_pcm_stream.data[i & SOUND_PCM_RING_MASK] = ulaw_encode_test(s);
    }
    sound_pcm_stream.sample_rate_hz = 16000u;
    sound_pcm_stream.amplitude_a = 2.0f;
    sound_pcm_stream.seek_pos = 0u;
    sound_pcm_stream.write_pos = 3200u;
    sound_pcm_stream.generation = 1u;
    sound_pcm_stream.flags = SOUND_PCM_FLAG_ACTIVE;

    HighFrequencyInjection hfi;
    memset(&hfi, 0, sizeof(hfi));
    float max_a = 0.0f, max_ff = 0.0f, sum_a = 0.0f;
    for (unsigned n = 0; n < 2000u; ++n) {
        float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
        sound_pcm_step_axes(
            &hfi, 50e-6f, 10.0f, 0.0005f, 0.0005f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
        const float out = out_d + out_q;
        const float ff_v = ff_d + ff_q;
        if (fabsf(out) > max_a)
            max_a = fabsf(out);
        if (fabsf(ff_v) > max_ff)
            max_ff = fabsf(ff_v);
        if (n >= 1000u)
            sum_a += out;
    }
    assert(sound_pcm_stream.read_pos >= 1580u && sound_pcm_stream.read_pos <= 1620u);
    assert(max_a > 0.8f && max_a <= 2.1f);
    assert(max_ff > 0.5f && max_ff <= 12.1f);
    assert(fabsf(sum_a / 1000.0f) < 0.05f);

    sound_pcm_stream.flags = 0u;
    float last_out = 1.0f;
    for (unsigned n = 0; n < 220u; ++n) {
        float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
        sound_pcm_step_axes(
            &hfi, 50e-6f, 10.0f, 0.0005f, 0.0005f, 24.0f, &out_d, &out_q, &ff_d, &ff_q);
        last_out = out_d + out_q;
    }
    assert(fabsf(last_out) < 1e-5f);
    assert(hfi.pcm.fade_gain == 0.0f);

    sound_pcm_stream.flags = SOUND_PCM_FLAG_ACTIVE;
    sound_pcm_stream.amplitude_a = 2.5f;
    sound_pcm_stream.write_pos = 1280u;
    sound_pcm_stream.read_pos = 128u;
    sound_pcm_stream.generation = 7u;
    sound_pcm_stream_init();
    assert(sound_pcm_stream.magic == SOUND_PCM_MAGIC);
    assert(sound_pcm_stream.version == SOUND_PCM_VERSION);
    assert(sound_pcm_stream.capacity == SOUND_PCM_RING_SIZE);
    assert(sound_pcm_stream.flags == 0u);
    assert(sound_pcm_stream.amplitude_a == 0.0f);
    assert(sound_pcm_stream.write_pos == 0u);
    assert(sound_pcm_stream.read_pos == 0u);
    assert(sound_pcm_stream.generation == 0u);
}

static void test_sensorless_runtime_sound_and_pcm(void) {
    static DriveState drive;
    memset(&drive, 0, sizeof(drive));
    drive.config = make_config();
    drive.config.angle_source = ANGLE_SENSORLESS;
    drive.config.sensorless.source = 1u;
    drive.config.sensorless.startup = 1u;
    drive.config.sensorless.current_a = 2.0f;
    drive.config.sensorless.switch_rad_s = 120.0f;
    drive.policy_faults = FAULT_ELECTRICAL_OFFSET;
    drive.sample.output.offset_ready = true;
    drive.command = (DriveCommand){
        .valid = true,
        .enable = true,
        .sensorless = true,
        .mode = CONTROL_MODE_CST,
        .sound =
            {
                .polyphonic = true,
                .attack_s = 0.004f,
                .decay_s = 0.04f,
                .sustain = 0.8f,
                .release_s = 0.04f,
                .peak_a = 1.5f,
                .voices = {[0] = {.frequency_hz = 440.0f,
                                  .amplitude_a = 1.2f,
                                  .received_us = 1000u,
                                  .duration_us = 100000u,
                                  .note_id = 1u,
                                  .role = SOUND_ROLE_MELODY}},
            },
    };
    sound_step(&drive, 2000u);
    assert(drive.sound.duration_us > 0u);
    assert(drive.sound.voices[0].amplitude_a > 0.01f);

    DriveSetpoint ref;
    drive_state_setpoint(&drive, &ref);
    assert(ref.enabled && ref.forced && ref.sound_only && !ref.sensorless);
    assert(ref.sound.duration_us > 0u);

    drive.command.sound = (SoundReference){0};
    sound_pcm_stream_init();
    sound_pcm_stream.flags = SOUND_PCM_FLAG_ACTIVE;
    sound_pcm_stream.amplitude_a = 1.5f;
    sound_step(&drive, 3000u);
    assert(drive.sound_pcm_active);
    assert((sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u);
    drive_state_setpoint(&drive, &ref);
    assert(ref.enabled && ref.forced && ref.sound_only && !ref.sensorless);

    drive.command.iq_a = 2.5f;
    drive.command.effort = 2.5f;
    drive_state_setpoint(&drive, &ref);
    assert(ref.enabled && ref.sensorless && !ref.sound_only && !ref.forced);

    drive.command.iq_a = 0.0f;
    drive.command.effort = 0.0f;
    drive.config.sensorless.startup = 0u;
    drive.config.sensorless.hfi = (HfiObserverConfig){.frequency_hz = 10000.0f,
                                                      .voltage_v = 1.5f,
                                                      .bandwidth_hz = 25.0f,
                                                      .signal_floor_a = 0.003f,
                                                      .polarity_current_a = 3.0f,
                                                      .polarity_contrast = 0.02f,
                                                      .lock_us = 50000u,
                                                      .timeout_us = 2000000u};
    drive.sample.sensorless = (SensorlessOutput){0};
    drive_state_setpoint(&drive, &ref);
    assert(ref.enabled && ref.sensorless && ref.sensorless_config.startup == 1u && !ref.sound_only);

    drive.sample.sensorless.angle_rad = 1.234f;
    drive.sample.sensorless.hfi.axis_valid = true;
    drive_state_setpoint(&drive, &ref);
    assert(ref.enabled && ref.forced && ref.sound_only && !ref.sensorless);
    assert(fabsf(ref.angle_rad - 1.234f) < 1e-5f);
    sound_pcm_stream_init();
}

static void test_cia402_no_auto_reenable(void) {
    assert(cia402_transition(0x40u, 6u, false) == 0x21u);
    assert(cia402_transition(0x21u, 7u, false) == 0x23u);
    assert(cia402_transition(0x23u, 15u, false) == 0x23u);
    assert(cia402_transition(0x23u, 15u, true) == 0x27u);
    assert(cia402_transition(0x27u, 15u, false) == 0x40u);
    assert(cia402_transition(0x40u, 15u, true) == 0x40u);
    assert(cia402_transition(0x40u, 6u, true) == 0x21u);
}

int main(void) {
    test_upload_toggle_persist_and_clear();
    test_boot_playback_aligned_unaligned_and_interruption();
    test_sensorless_runtime_sound_and_pcm();
    test_pcm_audio_stream_playback();
    test_cia402_no_auto_reenable();
    puts("startup_sound ok");
    return 0;
}
