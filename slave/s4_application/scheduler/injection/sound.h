#ifndef SOUND_H
#define SOUND_H

#include <stdint.h>
#include "high_frequency_injection.h"

typedef struct {
    uint32_t note_id, transition_id;
    float frequency_hz, amplitude_a, envelope, age_s, release_start;
    uint8_t role;
    bool gated, releasing;
} SoundVoice;

typedef struct {
    uint32_t transition_id;
    float frequency_hz, amplitude_a, age_s, duration_s;
    uint8_t source_voice, role;
    bool active;
} SoundTail;

typedef struct {
    SoundVoice voices[SOUND_VOICE_COUNT];
    SoundTail tails[SOUND_TAIL_COUNT];
    uint32_t next_tail_id;
    float transition_gain, release_s, peak_a;
    uint32_t updated_us, injection;
    bool initialized;
} SoundSynthesis;

#define STARTUP_SOUND_RECORD_ID 0xDF02u
#define STARTUP_SOUND_RECORD_TYPE 5u
#define STARTUP_SOUND_MAGIC 0x314d4353u
#define STARTUP_SOUND_EMPTY_MAGIC 0x304d4353u
#define STARTUP_SOUND_VERSION 1u
#define STARTUP_SOUND_NAME_BYTES 24u
#define STARTUP_SOUND_HEADER_BYTES 40u
#define STARTUP_SOUND_NOTE_BYTES 6u
#define STARTUP_SOUND_MAX_NOTES 120u
#define STARTUP_SOUND_MAX_BYTES                                                                    \
    (STARTUP_SOUND_HEADER_BYTES + STARTUP_SOUND_MAX_NOTES * STARTUP_SOUND_NOTE_BYTES)
#define STARTUP_SOUND_MAX_DURATION_MS 15000u
#define STARTUP_SOUND_MAX_AMPLITUDE_MA 20000u

enum {
    STARTUP_SOUND_FLAG_ENABLED = 1u << 0,
    STARTUP_SOUND_FLAG_HARMONICS = 1u << 1
};

typedef struct {
    uint16_t start_ms;
    uint16_t duration_ms;
    uint8_t pitch;
    uint8_t velocity;
} StartupSoundNote;

typedef struct {
    bool stored;
    bool enabled;
    bool harmonics;
    uint8_t attack_ms;
    uint8_t decay_ms;
    uint8_t release_ms;
    uint8_t sustain_u8;
    uint16_t amplitude_ma;
    uint16_t duration_ms;
    uint16_t note_count;
    uint32_t total_bytes;
    uint32_t crc32;
    char name[STARTUP_SOUND_NAME_BYTES];
    StartupSoundNote notes[STARTUP_SOUND_MAX_NOTES];
} StartupSoundData;

typedef struct {
    StartupSoundData data;
    bool pending;
    bool active;
    bool capturing_offset;
    bool done;
    bool started;
    bool settled;
    uint32_t wait_start_us;
    uint32_t last_step_us;
    uint32_t elapsed_us;
    uint32_t release_elapsed_us;
    int16_t voice_slots[SOUND_VOICE_COUNT];
    uint32_t voice_note_ids[SOUND_VOICE_COUNT];
    uint32_t next_note_id;
} StartupSoundState;

bool startup_sound_parse(const uint8_t *blob, uint32_t size, uint32_t crc32, StartupSoundData *out);

void sound_prepare(SoundSynthesis *state,
                   SoundFrame *frame,
                   const SoundReference *reference,
                   uint32_t now_us,
                   uint32_t task_period_us,
                   uint32_t sample_period_us,
                   float current_limit_a);

struct DriveState;
void sound_step(struct DriveState *state, uint32_t now_us);

#endif
