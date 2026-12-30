#include "high_frequency_injection.h"
#include "angle_math.h"
#include "platform.h"
#include <math.h>
#include <stdatomic.h>

#if defined(__HPM5E3Y__)
__attribute__((section(".ahb_sram"), aligned(4), used))
#endif
volatile SoundPcmStream sound_pcm_stream;

_Static_assert(sizeof(SoundPcmStream) == 64u + SOUND_PCM_RING_SIZE, "sound pcm stream layout");

static void sound_pcm_stream_init_locked(void) {
    sound_pcm_stream.flags = 0u;
    atomic_thread_fence(memory_order_release);
    sound_pcm_stream.version = SOUND_PCM_VERSION;
    sound_pcm_stream.capacity = SOUND_PCM_RING_SIZE;
    sound_pcm_stream.sample_rate_hz = 16000u;
    sound_pcm_stream.generation = 0u;
    sound_pcm_stream.write_pos = 0u;
    sound_pcm_stream.read_pos = 0u;
    sound_pcm_stream.amplitude_a = 0.0f;
    sound_pcm_stream.underruns = 0u;
    sound_pcm_stream.seek_pos = 0u;
    for (unsigned i = 0u; i < 5u; ++i)
        sound_pcm_stream.reserved[i] = 0u;
    atomic_thread_fence(memory_order_release);
    sound_pcm_stream.magic = SOUND_PCM_MAGIC;
}

void sound_pcm_stream_init(void) {
    const uint32_t irq = platform_irq_save();
    sound_pcm_stream_init_locked();
    platform_irq_restore(irq);
}

void sound_pcm_stop_pdo(void) {
    const uint32_t irq = platform_irq_save();
    if (sound_pcm_stream.magic == SOUND_PCM_MAGIC) {
        sound_pcm_stream.flags &= ~(uint32_t)SOUND_PCM_FLAG_ACTIVE;
        atomic_thread_fence(memory_order_release);
    }
    platform_irq_restore(irq);
}

void sound_pcm_push_pdo(uint32_t sample_rate_hz,
                        uint32_t flags,
                        uint32_t generation,
                        float amplitude_a,
                        const uint8_t *samples,
                        uint32_t count) {
    const uint32_t irq = platform_irq_save();
    if (sound_pcm_stream.magic != SOUND_PCM_MAGIC)
        sound_pcm_stream_init_locked();
    const bool active = (flags & SOUND_PCM_FLAG_ACTIVE) != 0u;
    if (!active) {
        sound_pcm_stream.flags = flags & (SOUND_PCM_FLAG_TORQUE_AXIS | SOUND_PCM_FLAG_SPLIT_AXIS);
        atomic_thread_fence(memory_order_release);
        platform_irq_restore(irq);
        return;
    }
    if (sample_rate_hz < 4000u || sample_rate_hz > 48000u || !isfinite(amplitude_a) ||
        amplitude_a < 0.0f) {
        platform_irq_restore(irq);
        return;
    }
    if (count > SOUND_PCM_PDO_MAX_BYTES)
        count = SOUND_PCM_PDO_MAX_BYTES;
    const uint32_t safe_gen = generation ? generation : 1u;
    const uint32_t safe_flags =
        flags & (SOUND_PCM_FLAG_ACTIVE | SOUND_PCM_FLAG_TORQUE_AXIS | SOUND_PCM_FLAG_SPLIT_AXIS);
    if (sound_pcm_stream.generation != safe_gen ||
        (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) == 0u) {
        sound_pcm_stream.flags = 0u;
        atomic_thread_fence(memory_order_release);
        sound_pcm_stream.sample_rate_hz = sample_rate_hz;
        sound_pcm_stream.amplitude_a = amplitude_a;
        sound_pcm_stream.seek_pos = 0u;
        sound_pcm_stream.read_pos = 0u;
        sound_pcm_stream.underruns = 0u;
        if (samples && count > 0u) {
            for (uint32_t i = 0u; i < count; ++i)
                sound_pcm_stream.data[i & SOUND_PCM_RING_MASK] = samples[i];
        }
        sound_pcm_stream.write_pos = count;
        sound_pcm_stream.generation = safe_gen;
        atomic_thread_fence(memory_order_release);
        sound_pcm_stream.flags = safe_flags;
        atomic_thread_fence(memory_order_release);
        platform_irq_restore(irq);
        return;
    }
    sound_pcm_stream.sample_rate_hz = sample_rate_hz;
    sound_pcm_stream.amplitude_a = amplitude_a;
    sound_pcm_stream.flags = safe_flags;
    if (!samples || count == 0u) {
        atomic_thread_fence(memory_order_release);
        platform_irq_restore(irq);
        return;
    }
    const uint32_t read_pos = sound_pcm_stream.read_pos;
    atomic_thread_fence(memory_order_acquire);
    uint32_t write_pos = sound_pcm_stream.write_pos;
    uint32_t buffered = write_pos - read_pos;
    if (buffered > SOUND_PCM_RING_SIZE) {
        write_pos = read_pos;
        buffered = 0u;
    }
    const uint32_t free_space =
        buffered < SOUND_PCM_RING_SIZE ? (SOUND_PCM_RING_SIZE - buffered - 1u) : 0u;
    const uint32_t to_write = count < free_space ? count : free_space;
    for (uint32_t i = 0u; i < to_write; ++i)
        sound_pcm_stream.data[(write_pos + i) & SOUND_PCM_RING_MASK] = samples[i];
    atomic_thread_fence(memory_order_release);
    sound_pcm_stream.write_pos = write_pos + to_write;
    platform_irq_restore(irq);
}

ALWAYS_INLINE float ulaw_decode(uint8_t u) {
    u = (uint8_t)(~u);
    const int sign = (u & 0x80u) ? -1 : 1;
    const uint32_t exponent = (uint32_t)((u >> 4) & 0x07u);
    const uint32_t mantissa = (uint32_t)(u & 0x0fu);
    const int32_t mag = (int32_t)((((mantissa << 3) + 0x84u) << exponent) - 0x84u);
    return (float)(sign * mag) * (1.0f / 32124.0f);
}

static const float sine_table[257] = {
    0.000000000e+00f,  2.454122852e-02f,  4.906767433e-02f,  7.356456360e-02f,  9.801714033e-02f,
    1.224106752e-01f,  1.467304745e-01f,  1.709618888e-01f,  1.950903220e-01f,  2.191012402e-01f,
    2.429801799e-01f,  2.667127575e-01f,  2.902846773e-01f,  3.136817404e-01f,  3.368898534e-01f,
    3.598950365e-01f,  3.826834324e-01f,  4.052413140e-01f,  4.275550934e-01f,  4.496113297e-01f,
    4.713967368e-01f,  4.928981922e-01f,  5.141027442e-01f,  5.349976199e-01f,  5.555702330e-01f,
    5.758081914e-01f,  5.956993045e-01f,  6.152315906e-01f,  6.343932842e-01f,  6.531728430e-01f,
    6.715589548e-01f,  6.895405447e-01f,  7.071067812e-01f,  7.242470830e-01f,  7.409511254e-01f,
    7.572088465e-01f,  7.730104534e-01f,  7.883464276e-01f,  8.032075315e-01f,  8.175848132e-01f,
    8.314696123e-01f,  8.448535652e-01f,  8.577286100e-01f,  8.700869911e-01f,  8.819212643e-01f,
    8.932243012e-01f,  9.039892931e-01f,  9.142097557e-01f,  9.238795325e-01f,  9.329927988e-01f,
    9.415440652e-01f,  9.495281806e-01f,  9.569403357e-01f,  9.637760658e-01f,  9.700312532e-01f,
    9.757021300e-01f,  9.807852804e-01f,  9.852776424e-01f,  9.891765100e-01f,  9.924795346e-01f,
    9.951847267e-01f,  9.972904567e-01f,  9.987954562e-01f,  9.996988187e-01f,  1.000000000e+00f,
    9.996988187e-01f,  9.987954562e-01f,  9.972904567e-01f,  9.951847267e-01f,  9.924795346e-01f,
    9.891765100e-01f,  9.852776424e-01f,  9.807852804e-01f,  9.757021300e-01f,  9.700312532e-01f,
    9.637760658e-01f,  9.569403357e-01f,  9.495281806e-01f,  9.415440652e-01f,  9.329927988e-01f,
    9.238795325e-01f,  9.142097557e-01f,  9.039892931e-01f,  8.932243012e-01f,  8.819212643e-01f,
    8.700869911e-01f,  8.577286100e-01f,  8.448535652e-01f,  8.314696123e-01f,  8.175848132e-01f,
    8.032075315e-01f,  7.883464276e-01f,  7.730104534e-01f,  7.572088465e-01f,  7.409511254e-01f,
    7.242470830e-01f,  7.071067812e-01f,  6.895405447e-01f,  6.715589548e-01f,  6.531728430e-01f,
    6.343932842e-01f,  6.152315906e-01f,  5.956993045e-01f,  5.758081914e-01f,  5.555702330e-01f,
    5.349976199e-01f,  5.141027442e-01f,  4.928981922e-01f,  4.713967368e-01f,  4.496113297e-01f,
    4.275550934e-01f,  4.052413140e-01f,  3.826834324e-01f,  3.598950365e-01f,  3.368898534e-01f,
    3.136817404e-01f,  2.902846773e-01f,  2.667127575e-01f,  2.429801799e-01f,  2.191012402e-01f,
    1.950903220e-01f,  1.709618888e-01f,  1.467304745e-01f,  1.224106752e-01f,  9.801714033e-02f,
    7.356456360e-02f,  4.906767433e-02f,  2.454122852e-02f,  1.224646799e-16f,  -2.454122852e-02f,
    -4.906767433e-02f, -7.356456360e-02f, -9.801714033e-02f, -1.224106752e-01f, -1.467304745e-01f,
    -1.709618888e-01f, -1.950903220e-01f, -2.191012402e-01f, -2.429801799e-01f, -2.667127575e-01f,
    -2.902846773e-01f, -3.136817404e-01f, -3.368898534e-01f, -3.598950365e-01f, -3.826834324e-01f,
    -4.052413140e-01f, -4.275550934e-01f, -4.496113297e-01f, -4.713967368e-01f, -4.928981922e-01f,
    -5.141027442e-01f, -5.349976199e-01f, -5.555702330e-01f, -5.758081914e-01f, -5.956993045e-01f,
    -6.152315906e-01f, -6.343932842e-01f, -6.531728430e-01f, -6.715589548e-01f, -6.895405447e-01f,
    -7.071067812e-01f, -7.242470830e-01f, -7.409511254e-01f, -7.572088465e-01f, -7.730104534e-01f,
    -7.883464276e-01f, -8.032075315e-01f, -8.175848132e-01f, -8.314696123e-01f, -8.448535652e-01f,
    -8.577286100e-01f, -8.700869911e-01f, -8.819212643e-01f, -8.932243012e-01f, -9.039892931e-01f,
    -9.142097557e-01f, -9.238795325e-01f, -9.329927988e-01f, -9.415440652e-01f, -9.495281806e-01f,
    -9.569403357e-01f, -9.637760658e-01f, -9.700312532e-01f, -9.757021300e-01f, -9.807852804e-01f,
    -9.852776424e-01f, -9.891765100e-01f, -9.924795346e-01f, -9.951847267e-01f, -9.972904567e-01f,
    -9.987954562e-01f, -9.996988187e-01f, -1.000000000e+00f, -9.996988187e-01f, -9.987954562e-01f,
    -9.972904567e-01f, -9.951847267e-01f, -9.924795346e-01f, -9.891765100e-01f, -9.852776424e-01f,
    -9.807852804e-01f, -9.757021300e-01f, -9.700312532e-01f, -9.637760658e-01f, -9.569403357e-01f,
    -9.495281806e-01f, -9.415440652e-01f, -9.329927988e-01f, -9.238795325e-01f, -9.142097557e-01f,
    -9.039892931e-01f, -8.932243012e-01f, -8.819212643e-01f, -8.700869911e-01f, -8.577286100e-01f,
    -8.448535652e-01f, -8.314696123e-01f, -8.175848132e-01f, -8.032075315e-01f, -7.883464276e-01f,
    -7.730104534e-01f, -7.572088465e-01f, -7.409511254e-01f, -7.242470830e-01f, -7.071067812e-01f,
    -6.895405447e-01f, -6.715589548e-01f, -6.531728430e-01f, -6.343932842e-01f, -6.152315906e-01f,
    -5.956993045e-01f, -5.758081914e-01f, -5.555702330e-01f, -5.349976199e-01f, -5.141027442e-01f,
    -4.928981922e-01f, -4.713967368e-01f, -4.496113297e-01f, -4.275550934e-01f, -4.052413140e-01f,
    -3.826834324e-01f, -3.598950365e-01f, -3.368898534e-01f, -3.136817404e-01f, -2.902846773e-01f,
    -2.667127575e-01f, -2.429801799e-01f, -2.191012402e-01f, -1.950903220e-01f, -1.709618888e-01f,
    -1.467304745e-01f, -1.224106752e-01f, -9.801714033e-02f, -7.356456360e-02f, -4.906767433e-02f,
    -2.454122852e-02f, -2.449293598e-16f};

FAST_FUNC static float sine_lookup(uint32_t phase) {
    const uint32_t index = phase >> 24;
    const float fraction = (float)(phase & 0xffffffu) * (1.0f / 16777216.0f);
    return sine_table[index] + fraction * (sine_table[index + 1] - sine_table[index]);
}

FAST_FUNC static float oscillator_sample(uint32_t phase,
                                         const SoundOscillatorReference *reference,
                                         float *derivative_out) {
    const float s = sine_lookup(phase);
    const float c = sine_lookup(phase + 0x40000000u);
    if (reference->second == 0 && reference->third == 0 && reference->fifth == 0) {
        *derivative_out = c;
        return s;
    }
    const float s2 = s * s;
    const float c2 = c * c;
    float value = s;
    float deriv = c;
    if (reference->second != 0) {
        value += reference->second * (2.0f * s * c);
        deriv += reference->second * 2.0f * (2.0f * c2 - 1.0f);
    }
    if (reference->third != 0) {
        value += reference->third * s * (3.0f - 4.0f * s2);
        deriv += reference->third * 3.0f * c * (4.0f * c2 - 3.0f);
    }
    if (reference->fifth != 0) {
        value += reference->fifth * s * (5.0f - 20.0f * s2 + 16.0f * s2 * s2);
        deriv += reference->fifth * 5.0f * c * (16.0f * c2 * c2 - 20.0f * c2 + 5.0f);
    }
    *derivative_out = deriv;
    return value;
}

ALWAYS_INLINE float soft_limit(float x, float limit) {
    if (limit <= 0.0f)
        return 0.0f;
    const float ax = fabsf(x);
    const float knee = 0.80f * limit;
    if (ax <= knee)
        return x;
    const float head = limit - knee;
    const float over = ax - knee;
    const float mag = knee + head * (over / (over + head));
    return x < 0.0f ? -mag : mag;
}

FAST_FUNC static float drum_noise(SoundDrumState *d) {
    uint32_t x = d->prng ? d->prng : 0x2468ace1u;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    d->prng = x;
    const float white = (float)(int32_t)x * (1.0f / 2147483648.0f);
    const float hp = white - d->hp_prev;
    d->hp_prev = d->hp_prev * 0.72f + white * 0.28f;
    return fmaxf(-1.0f, fminf(1.0f, hp * 0.75f));
}

static void drum_trigger(SoundDrumState *d,
                         const SoundDrumReference *ref,
                         uint32_t now_us,
                         float current_limit_a) {
    if (d->duck_gain <= 0.0f)
        d->duck_gain = 1.0f;
    if (!ref->sequence || ref->sequence == d->sequence)
        return;
    d->sequence = ref->sequence;
    if (now_us - ref->received_us >= 100000u || !isfinite(ref->peak_a) || ref->peak_a <= 0.0f)
        return;
    const float peak = fminf(current_limit_a, ref->peak_a);
    if (ref->kick_kind == SOUND_DRUM_KICK && ref->kick_amp6 > 0u) {
        const float frac = (float)ref->kick_amp6 * (1.0f / 63.0f);
        d->kick_amp = peak * frac;
        d->kick_hz = 175.0f;
        d->kick_env = 1.0f;
        d->kick_click = 1.0f;
        d->kick_phase = 0u;
        const float duck = fminf(0.60f, (float)ref->duck_pct * 0.01f) * frac;
        d->duck_gain = fminf(d->duck_gain, 1.0f - duck);
    }
    if (ref->snare_kind > 0u && ref->snare_amp6 > 0u) {
        const float frac = (float)ref->snare_amp6 * (1.0f / 63.0f);
        d->snare_amp = peak * frac;
        d->snare_kind = ref->snare_kind;
        d->snare_hz = 215.0f;
        d->snare_env = ref->snare_kind == SOUND_DRUM_SNARE ? 1.0f : 0.0f;
        d->snare_noise_env = 1.0f;
        d->clap_age_s = 0.0f;
        d->snare_phase = 0u;
    }
    if (ref->hat_kind > 0u && ref->hat_amp6 > 0u) {
        const float frac = (float)ref->hat_amp6 * (1.0f / 63.0f);
        d->hat_amp = peak * frac;
        d->hat_env = 1.0f;
        d->hat_decay = ref->hat_kind == SOUND_DRUM_HAT_OPEN ? 9.5f : 48.0f;
    }
    if (ref->tom_kind > 0u && ref->tom_amp6 > 0u) {
        const float frac = (float)ref->tom_amp6 * (1.0f / 63.0f);
        d->tom_amp = peak * frac;
        d->tom_kind = ref->tom_kind;
        d->tom_env = 1.0f;
        d->tom_phase = 0u;
        if (ref->tom_kind == SOUND_DRUM_TOM_LOW) {
            d->tom_hz = 155.0f;
            d->tom_end_hz = 72.0f;
            d->tom_decay = 18.0f;
            d->tom_noise = 0.0f;
        } else if (ref->tom_kind == SOUND_DRUM_TOM_HIGH) {
            d->tom_hz = 250.0f;
            d->tom_end_hz = 115.0f;
            d->tom_decay = 22.0f;
            d->tom_noise = 0.0f;
        } else {
            d->tom_hz = 960.0f;
            d->tom_end_hz = 680.0f;
            d->tom_decay = 65.0f;
            d->tom_noise = 0.30f;
        }
    }
}

FAST_FUNC static void drum_step_split(SoundDrumState *d,
                                      float dt,
                                      float *out_low_q,
                                      float *out_high_d,
                                      float *di_dt_low_q,
                                      float *di_dt_high_d,
                                      float *peak_out) {
    *out_low_q = 0.0f;
    *out_high_d = 0.0f;
    if (d->duck_gain <= 0.0f)
        d->duck_gain = 1.0f;
    else if (d->duck_gain < 1.0f)
        d->duck_gain = fminf(1.0f, d->duck_gain + dt * 16.0f);

    if (dt <= 0.0f || dt > 0.002f)
        return;
    const bool any_active = d->kick_env > 1e-4f || d->snare_env > 1e-4f ||
                            d->snare_noise_env > 1e-4f || d->hat_env > 1e-4f || d->tom_env > 1e-4f;
    if (!any_active)
        return;

    const float noise = drum_noise(d);
    float low_out = 0.0f, high_out = 0.0f;
    float low_di_dt = 0.0f, high_di_dt = 0.0f;
    float peak = 0.0f;

    if (d->kick_env > 1e-4f) {
        d->kick_hz = 52.0f + (d->kick_hz - 52.0f) * fmaxf(0.0f, 1.0f - dt * 55.0f);
        const float cycles = d->kick_hz * dt;
        d->kick_phase += (uint32_t)((cycles - floorf(cycles)) * 4294967296.0f);
        const float s = sine_lookup(d->kick_phase);
        const float c = sine_lookup(d->kick_phase + 0x40000000u);
        const float a = d->kick_amp * d->kick_env;
        low_out +=
            a * (0.72f * s + 0.28f * (2.0f * s * c)) + d->kick_amp * 0.25f * d->kick_click * noise;
        low_di_dt += a * (MATH_TAU * d->kick_hz) * (0.72f * c + 0.56f * (2.0f * c * c - 1.0f));
        peak += a;
        d->kick_env *= fmaxf(0.0f, 1.0f - dt * 21.0f);
        d->kick_click *= fmaxf(0.0f, 1.0f - dt * 400.0f);
        if (d->kick_env <= 1e-4f)
            d->kick_env = 0.0f;
    }

    if (d->snare_env > 1e-4f || d->snare_noise_env > 1e-4f) {
        if (d->snare_kind == SOUND_DRUM_CLAP) {
            d->clap_age_s += dt;
            float env = d->snare_noise_env;
            if (d->clap_age_s < 0.024f) {
                const float local = d->clap_age_s - 0.008f * floorf(d->clap_age_s * 125.0f);
                env = fmaxf(0.15f, 1.0f - local * 110.0f);
            } else {
                d->snare_noise_env *= fmaxf(0.0f, 1.0f - dt * 15.0f);
                env = d->snare_noise_env;
            }
            const float a = d->snare_amp * 0.78f * env;
            high_out += a * noise;
            peak += a;
            if (d->snare_noise_env <= 1e-4f)
                d->snare_noise_env = 0.0f;
        } else {
            float a_body = 0.0f;
            if (d->snare_env > 1e-4f) {
                d->snare_hz = 135.0f + (d->snare_hz - 135.0f) * fmaxf(0.0f, 1.0f - dt * 38.0f);
                d->snare_phase += (uint32_t)(d->snare_hz * dt * 4294967296.0f);
                const float s = sine_lookup(d->snare_phase);
                const float c = sine_lookup(d->snare_phase + 0x40000000u);
                a_body = d->snare_amp * 0.45f * d->snare_env;
                high_out += a_body * s;
                high_di_dt += a_body * (MATH_TAU * d->snare_hz) * c;
                d->snare_env *= fmaxf(0.0f, 1.0f - dt * 30.0f);
                if (d->snare_env <= 1e-4f)
                    d->snare_env = 0.0f;
            }
            const float a_noise = d->snare_amp * 0.68f * d->snare_noise_env;
            high_out += a_noise * noise;
            peak += a_body + a_noise;
            d->snare_noise_env *= fmaxf(0.0f, 1.0f - dt * 16.0f);
            if (d->snare_noise_env <= 1e-4f)
                d->snare_noise_env = 0.0f;
        }
    }

    if (d->hat_env > 1e-4f) {
        const float f1 = fminf(3120.0f, 0.36f / dt);
        const float f2 = fminf(4670.0f, 0.39f / dt);
        d->hat_phase1 += (uint32_t)(f1 * dt * 4294967296.0f);
        d->hat_phase2 += (uint32_t)(f2 * dt * 4294967296.0f);
        const float metal = sine_lookup(d->hat_phase1) * sine_lookup(d->hat_phase2);
        const float a = d->hat_amp * 0.65f * d->hat_env;
        high_out += a * (0.72f * noise + 0.28f * metal);
        peak += a;
        d->hat_env *= fmaxf(0.0f, 1.0f - dt * d->hat_decay);
        if (d->hat_env <= 1e-4f)
            d->hat_env = 0.0f;
    }

    if (d->tom_env > 1e-4f) {
        d->tom_hz = d->tom_end_hz + (d->tom_hz - d->tom_end_hz) * fmaxf(0.0f, 1.0f - dt * 35.0f);
        d->tom_phase += (uint32_t)(d->tom_hz * dt * 4294967296.0f);
        const float s = sine_lookup(d->tom_phase);
        const float c = sine_lookup(d->tom_phase + 0x40000000u);
        const float a = d->tom_amp * d->tom_env;
        const float tom_out = a * (0.80f * s + 0.20f * (2.0f * s * c) + d->tom_noise * noise);
        const float tom_di_dt =
            a * (MATH_TAU * d->tom_hz) * (0.80f * c + 0.40f * (2.0f * c * c - 1.0f));
        if (d->tom_kind == SOUND_DRUM_TOM_LOW) {
            low_out += tom_out;
            low_di_dt += tom_di_dt;
        } else {
            high_out += tom_out;
            high_di_dt += tom_di_dt;
        }
        peak += a;
        d->tom_env *= fmaxf(0.0f, 1.0f - dt * d->tom_decay);
        if (d->tom_env <= 1e-4f)
            d->tom_env = 0.0f;
    }

    *out_low_q = low_out;
    *out_high_d = high_out;
    *di_dt_low_q += low_di_dt;
    *di_dt_high_d += high_di_dt;
    *peak_out += peak;
}

static float split_axis_q_power(float omega_rad_s) {
    const float lo = 785.3982f;
    const float hi = 1225.2211f;
    if (omega_rad_s <= lo)
        return 1.0f;
    if (omega_rad_s >= hi)
        return 0.0f;
    const float t = (omega_rad_s - lo) * (1.0f / (hi - lo));
    return 1.0f - t * t * (3.0f - 2.0f * t);
}

static void reset_hfi_synth(HighFrequencyInjection *state) {
    if (!state)
        return;
    const SoundPcmPlayerState pcm = state->pcm;
    *state = (HighFrequencyInjection){.pcm = pcm};
}

FAST_FUNC void high_frequency_injection_step_axes(HighFrequencyInjection *state,
                                                  const SoundFrame *frame,
                                                  uint32_t now_us,
                                                  float current_limit_a,
                                                  float inductance_d_h,
                                                  float inductance_q_h,
                                                  float voltage_limit_v,
                                                  float *out_d_a,
                                                  float *out_q_a,
                                                  float *ff_d_v,
                                                  float *ff_q_v) {
    if (out_d_a)
        *out_d_a = 0.0f;
    if (out_q_a)
        *out_q_a = 0.0f;
    if (ff_d_v)
        *ff_d_v = 0.0f;
    if (ff_q_v)
        *ff_q_v = 0.0f;
    if (!state || !frame || !isfinite(current_limit_a) || current_limit_a <= 0 ||
        !frame->duration_us) {
        reset_hfi_synth(state);
        return;
    }
    const bool expired = now_us - frame->received_us >= frame->duration_us;
    if (state->sequence != frame->sequence || expired != state->expired) {
        if (!frame->ramp_samples || frame->ramp_samples > 10000u || !isfinite(frame->ramp_step) ||
            frame->ramp_step <= 0 || frame->ramp_step > 1 || frame->duration_us > 30000u ||
            frame->injection > 7u) {
            reset_hfi_synth(state);
            return;
        }
        uint32_t prev_main_phase[SOUND_VOICE_COUNT];
        for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i)
            prev_main_phase[i] = state->phase[i];
        for (unsigned i = 0; i < SOUND_OSCILLATOR_COUNT; ++i) {
            const SoundOscillatorReference *voice = &frame->voices[i];
            if (voice->note_id != state->note_id[i]) {
                if (i >= SOUND_VOICE_COUNT && voice->handoff_source < SOUND_VOICE_COUNT)
                    state->phase[i] = prev_main_phase[voice->handoff_source];
                if (i < SOUND_VOICE_COUNT)
                    state->body_phase[i] = state->phase[i] >> 1;
                state->note_id[i] = voice->note_id;
            }
            if ((state->injection ^ frame->injection) &
                (SOUND_INJ_TORQUE_AXIS | SOUND_INJ_SPLIT_AXIS))
                state->amplitude[i] = 0;
            const float target = expired ? 0 : voice->amplitude_a;
            state->amplitude_step[i] = (target - state->amplitude[i]) * frame->ramp_step;
            if (voice->split_d > 0.0f || voice->split_q > 0.0f) {
                state->split_d[i] = voice->split_d;
                state->split_q[i] = voice->split_q;
            } else {
                const float qp = split_axis_q_power(voice->omega_rad_s);
                state->split_q[i] = qp >= 1.0f ? 1.0f : (qp <= 0.0f ? 0.0f : sqrtf(qp));
                state->split_d[i] = qp <= 0.0f ? 1.0f : (qp >= 1.0f ? 0.0f : sqrtf(1.0f - qp));
            }
        }
        if (!expired)
            drum_trigger(&state->drum, &frame->drum, now_us, current_limit_a);
        state->sequence = frame->sequence;
        state->injection = frame->injection;
        state->expired = expired;
        state->remaining_samples = frame->ramp_samples;
    }
    const bool split_axis = (frame->injection & SOUND_INJ_SPLIT_AXIS) != 0u;
    const bool torque_axis = (frame->injection & SOUND_INJ_TORQUE_AXIS) != 0u;
    float peak = 0, peak_sq = 0;
    float output_d = 0, output_q = 0, di_dt_d = 0, di_dt_q = 0;
    for (unsigned i = 0; i < SOUND_OSCILLATOR_COUNT; ++i) {
        const SoundOscillatorReference *voice = &frame->voices[i];
        if (state->remaining_samples)
            state->amplitude[i] = fmaxf(0, state->amplitude[i] + state->amplitude_step[i]);
        state->phase[i] += voice->phase_step;
        const float amplitude = state->amplitude[i];
        if (amplitude <= 0)
            continue;
        const float voice_peak = amplitude * (1.0f + voice->second + voice->third + voice->fifth);
        peak += voice_peak;
        peak_sq += voice_peak * voice_peak;
        float deriv = 0.0f;
        const float sample = oscillator_sample(state->phase[i], voice, &deriv);
        const float val = amplitude * sample;
        const float dv = amplitude * voice->omega_rad_s * deriv;
        if (split_axis) {
            const float qw = state->split_q[i];
            const float dw = state->split_d[i];
            output_q += val * qw;
            output_d += val * dw;
            di_dt_q += dv * qw;
            di_dt_d += dv * dw;
        } else if (torque_axis) {
            output_q += val;
            di_dt_q += dv;
        } else {
            output_d += val;
            di_dt_d += dv;
        }
        if (i < SOUND_VOICE_COUNT && voice->omega_rad_s > 4712.0f) {
            state->body_phase[i] += voice->phase_step >> 1;
            const float hi_body = fminf(1.0f, (voice->omega_rad_s - 4712.0f) * (1.0f / 6283.0f));
            const float ba = amplitude * (0.16f * hi_body);
            const float bs = sine_lookup(state->body_phase[i]);
            const float bc = sine_lookup(state->body_phase[i] + 0x40000000u);
            const float bval = ba * bs;
            const float bdv = ba * (voice->omega_rad_s * 0.5f) * bc;
            if (!split_axis && torque_axis) {
                output_q += bval;
                di_dt_q += bdv;
            } else {
                output_d += bval;
                di_dt_d += bdv;
            }
            peak += ba;
            peak_sq += ba * ba;
        }
    }
    if (state->remaining_samples) {
        --state->remaining_samples;
        if (!state->remaining_samples) {
            for (unsigned i = 0; i < SOUND_OSCILLATOR_COUNT; ++i)
                state->amplitude[i] = expired ? 0 : frame->voices[i].amplitude_a;
        }
    }
    float drum_low_q = 0.0f, drum_high_d = 0.0f;
    float drum_di_dt_low_q = 0.0f, drum_di_dt_high_d = 0.0f, drum_peak = 0.0f;
    if (!expired) {
        drum_step_split(&state->drum,
                        frame->sample_dt_s,
                        &drum_low_q,
                        &drum_high_d,
                        &drum_di_dt_low_q,
                        &drum_di_dt_high_d,
                        &drum_peak);
    }
    const float duck = state->drum.duck_gain > 0.0f ? state->drum.duck_gain : 1.0f;
    output_d *= duck;
    output_q *= duck;
    di_dt_d *= duck;
    di_dt_q *= duck;
    peak *= duck;
    peak_sq *= duck * duck;

    if (split_axis) {
        output_q += drum_low_q;
        di_dt_q += drum_di_dt_low_q;
        output_d += drum_high_d;
        di_dt_d += drum_di_dt_high_d;
    } else if (torque_axis) {
        output_q += drum_low_q + drum_high_d;
        di_dt_q += drum_di_dt_low_q + drum_di_dt_high_d;
    } else {
        output_d += drum_low_q + drum_high_d;
        di_dt_d += drum_di_dt_low_q + drum_di_dt_high_d;
    }

    if (!isfinite(peak) || !isfinite(peak_sq) || !isfinite(output_d) || !isfinite(output_q) ||
        !isfinite(di_dt_d) || !isfinite(di_dt_q)) {
        reset_hfi_synth(state);
        return;
    }
    const float rms_peak = sqrtf(peak_sq) * 1.41421356f;
    const float effective_peak = fminf(peak, fmaxf(rms_peak, peak * 0.65f));
    const float total_peak = effective_peak + drum_peak;
    const float gain = total_peak > current_limit_a ? current_limit_a / total_peak : 1.0f;
    state->gain = gain < state->gain ? gain : fminf(gain, state->gain + frame->ramp_step * 0.2f);
    state->output_amplitude_a = fminf(current_limit_a, total_peak * state->gain);

    const float raw_d = output_d * state->gain;
    const float raw_q = output_q * state->gain;
    const float lim_d = soft_limit(raw_d, current_limit_a);
    const float lim_q = soft_limit(raw_q, current_limit_a);

    float v_d = 0.0f, v_q = 0.0f;
    if (isfinite(voltage_limit_v) && voltage_limit_v > 0.0f) {
        if (isfinite(inductance_d_h) && inductance_d_h > 0.0f && fabsf(raw_d) > 1e-6f) {
            const float comp_d = fminf(1.0f, fabsf(lim_d) / fabsf(raw_d));
            v_d = soft_limit(0.88f * inductance_d_h * di_dt_d * state->gain * comp_d,
                             0.45f * voltage_limit_v);
        } else if (isfinite(inductance_d_h) && inductance_d_h > 0.0f && fabsf(di_dt_d) > 1e-6f) {
            v_d =
                soft_limit(0.88f * inductance_d_h * di_dt_d * state->gain, 0.45f * voltage_limit_v);
        }
        if (isfinite(inductance_q_h) && inductance_q_h > 0.0f && fabsf(raw_q) > 1e-6f) {
            const float comp_q = fminf(1.0f, fabsf(lim_q) / fabsf(raw_q));
            v_q = soft_limit(0.88f * inductance_q_h * di_dt_q * state->gain * comp_q,
                             0.45f * voltage_limit_v);
        } else if (isfinite(inductance_q_h) && inductance_q_h > 0.0f && fabsf(di_dt_q) > 1e-6f) {
            v_q =
                soft_limit(0.88f * inductance_q_h * di_dt_q * state->gain, 0.45f * voltage_limit_v);
        }
    }
    state->output_feedforward_v = fabsf(v_d) >= fabsf(v_q) ? v_d : v_q;
    if (out_d_a)
        *out_d_a = lim_d;
    if (out_q_a)
        *out_q_a = lim_q;
    if (ff_d_v)
        *ff_d_v = v_d;
    if (ff_q_v)
        *ff_q_v = v_q;
}

FAST_FUNC float high_frequency_injection_step_with_feedforward(HighFrequencyInjection *state,
                                                               const SoundFrame *frame,
                                                               uint32_t now_us,
                                                               float current_limit_a,
                                                               float inductance_h,
                                                               float voltage_limit_v,
                                                               float *feedforward_v) {
    float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
    high_frequency_injection_step_axes(state,
                                       frame,
                                       now_us,
                                       current_limit_a,
                                       inductance_h,
                                       inductance_h,
                                       voltage_limit_v,
                                       &out_d,
                                       &out_q,
                                       &ff_d,
                                       &ff_q);
    if (feedforward_v)
        *feedforward_v = ff_d + ff_q;
    return out_d + out_q;
}

FAST_FUNC void sound_pcm_step_axes(HighFrequencyInjection *state,
                                   float dt_s,
                                   float current_limit_a,
                                   float inductance_d_h,
                                   float inductance_q_h,
                                   float voltage_limit_v,
                                   float *out_d_a,
                                   float *out_q_a,
                                   float *ff_d_v,
                                   float *ff_q_v) {
    if (out_d_a)
        *out_d_a = 0.0f;
    if (out_q_a)
        *out_q_a = 0.0f;
    if (ff_d_v)
        *ff_d_v = 0.0f;
    if (ff_q_v)
        *ff_q_v = 0.0f;
    if (!state || !isfinite(dt_s) || dt_s <= 0.0f || dt_s > 0.01f || !isfinite(current_limit_a) ||
        current_limit_a <= 0.0f) {
        return;
    }
    if (sound_pcm_stream.magic != SOUND_PCM_MAGIC)
        sound_pcm_stream_init();

    SoundPcmPlayerState *p = &state->pcm;
    const uint32_t flags = sound_pcm_stream.flags;
    atomic_thread_fence(memory_order_acquire);
    const uint32_t generation = sound_pcm_stream.generation;
    const uint32_t write_pos = sound_pcm_stream.write_pos;
    const uint32_t sample_rate_hz = sound_pcm_stream.sample_rate_hz;
    const float amplitude_a = sound_pcm_stream.amplitude_a;
    const uint32_t seek_pos = sound_pcm_stream.seek_pos;
    const uint32_t stream_read_pos = sound_pcm_stream.read_pos;

    const bool want_active = (flags & SOUND_PCM_FLAG_ACTIVE) != 0u && sample_rate_hz >= 4000u &&
                             sample_rate_hz <= 48000u && isfinite(amplitude_a) &&
                             amplitude_a > 0.0f;

    if (!want_active) {
        p->stream_active = false;
        if (p->fade_gain <= 1e-4f) {
            p->generation = 0u;
            p->fade_gain = 0.0f;
            p->prev_out_a = 0.0f;
            p->deriv_lpf = 0.0f;
            p->xover_lp1 = 0.0f;
            p->xover_lp2 = 0.0f;
            p->prev_d_a = 0.0f;
            p->prev_q_a = 0.0f;
            p->deriv_d_lpf = 0.0f;
            p->deriv_q_lpf = 0.0f;
            state->output_amplitude_a = 0.0f;
            state->output_feedforward_v = 0.0f;
            return;
        }
    } else if (!p->stream_active || generation != p->generation ||
               (stream_read_pos == 0u && p->read_pos != 0u)) {
        p->generation = generation;
        p->stream_active = true;
        p->read_pos = seek_pos;
        if (sound_pcm_stream.generation == generation &&
            (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u)
            sound_pcm_stream.read_pos = seek_pos;
        p->frac_q16 = 0u;
        p->prev_sample = 0.0f;
        p->curr_sample = 0.0f;
        p->dc_est = 0.0f;
        p->smooth_out = 0.0f;
        p->prev_out_a = 0.0f;
        p->deriv_lpf = 0.0f;
        p->xover_lp1 = 0.0f;
        p->xover_lp2 = 0.0f;
        p->prev_d_a = 0.0f;
        p->prev_q_a = 0.0f;
        p->deriv_d_lpf = 0.0f;
        p->deriv_q_lpf = 0.0f;
        p->fade_gain = 0.0f;
        p->underrun_latched = false;
    }

    float raw = p->curr_sample;
    if (want_active) {
        uint32_t avail = write_pos - p->read_pos;
        if (avail > SOUND_PCM_RING_SIZE) {
            p->read_pos = write_pos;
            if (sound_pcm_stream.generation == p->generation &&
                (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u)
                sound_pcm_stream.read_pos = write_pos;
            avail = 0u;
        }
        if (avail > 0u) {
            p->underrun_latched = false;
            p->fade_gain = fminf(1.0f, p->fade_gain + dt_s * 180.0f);
            const float t = (float)p->frac_q16 * (1.0f / 65536.0f);
            raw = p->prev_sample + (p->curr_sample - p->prev_sample) * t;

            uint32_t step_q16 = (uint32_t)((float)sample_rate_hz * dt_s * 65536.0f + 0.5f);
            if (step_q16 < 1u)
                step_q16 = 1u;
            if (step_q16 > 262144u)
                step_q16 = 262144u;
            p->frac_q16 += step_q16;
            while (p->frac_q16 >= 65536u) {
                p->frac_q16 -= 65536u;
                if ((uint32_t)(write_pos - p->read_pos) > 0u) {
                    p->prev_sample = p->curr_sample;
                    p->curr_sample =
                        ulaw_decode(sound_pcm_stream.data[p->read_pos & SOUND_PCM_RING_MASK]);
                    p->read_pos += 1u;
                } else {
                    p->prev_sample = p->curr_sample;
                    p->curr_sample *= 0.85f;
                    if (!p->underrun_latched) {
                        p->underrun_latched = true;
                        if (sound_pcm_stream.generation == p->generation &&
                            (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u)
                            sound_pcm_stream.underruns += 1u;
                    }
                    break;
                }
            }
            if (sound_pcm_stream.generation == p->generation &&
                (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u) {
                atomic_thread_fence(memory_order_release);
                sound_pcm_stream.read_pos = p->read_pos;
            }
        } else {
            if (!p->underrun_latched) {
                p->underrun_latched = true;
                if (sound_pcm_stream.generation == p->generation &&
                    (sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u)
                    sound_pcm_stream.underruns += 1u;
            }
            p->fade_gain = fmaxf(0.0f, p->fade_gain - dt_s * 140.0f);
        }
    } else {
        p->fade_gain = fmaxf(0.0f, p->fade_gain - dt_s * 140.0f);
    }

    const float svf_k = 1.41421356f;
    if (dt_s != p->cached_dt_s) {
        p->cached_dt_s = dt_s;
        p->inv_dt_s = 1.0f / dt_s;
        p->dc_alpha = fminf(0.5f, dt_s * 345.0f);
        const float w_dt = dt_s * 40840.0f;
        p->lpf_alpha = w_dt / (1.0f + w_dt);
        const float svf_g = fminf(0.45f, dt_s * 565.4867f);
        p->svf_a1 = 1.0f / (1.0f + svf_g * (svf_g + svf_k));
        p->svf_a2 = svf_g * p->svf_a1;
        p->svf_a3 = svf_g * p->svf_a2;
    }
    p->dc_est += (raw - p->dc_est) * p->dc_alpha;
    const float ac = raw - p->dc_est;
    p->smooth_out += (ac - p->smooth_out) * p->lpf_alpha;

    const float svf_v3 = p->smooth_out - p->xover_lp2;
    const float svf_v1 = p->svf_a1 * p->xover_lp1 + p->svf_a2 * svf_v3;
    const float svf_v2 = p->xover_lp2 + p->svf_a2 * p->xover_lp1 + p->svf_a3 * svf_v3;
    p->xover_lp1 = 2.0f * svf_v1 - p->xover_lp1;
    p->xover_lp2 = 2.0f * svf_v2 - p->xover_lp2;

    const float amp =
        fminf(current_limit_a, fmaxf(0.0f, isfinite(amplitude_a) ? amplitude_a : 0.0f));
    const float gain_a = amp * p->fade_gain;
    const bool split_axis = (flags & SOUND_PCM_FLAG_SPLIT_AXIS) != 0u;
    const bool torque_axis = (flags & SOUND_PCM_FLAG_TORQUE_AXIS) != 0u;

    if (split_axis) {
        const float low_sig = svf_v2;
        const float high_sig = -(p->smooth_out - svf_k * svf_v1 - svf_v2);
        const float d_a = soft_limit(high_sig * gain_a, current_limit_a);
        const float q_a = soft_limit(low_sig * gain_a, current_limit_a);

        const float raw_dd = (d_a - p->prev_d_a) * p->inv_dt_s;
        const float raw_dq = (q_a - p->prev_q_a) * p->inv_dt_s;
        p->prev_d_a = d_a;
        p->prev_q_a = q_a;
        p->deriv_d_lpf += (raw_dd - p->deriv_d_lpf) * 0.62f;
        p->deriv_q_lpf += (raw_dq - p->deriv_q_lpf) * 0.62f;

        float vd = 0.0f, vq = 0.0f;
        if (isfinite(voltage_limit_v) && voltage_limit_v > 0.0f) {
            if (isfinite(inductance_d_h) && inductance_d_h > 0.0f)
                vd = soft_limit(0.85f * inductance_d_h * p->deriv_d_lpf, 0.50f * voltage_limit_v);
            if (isfinite(inductance_q_h) && inductance_q_h > 0.0f)
                vq = soft_limit(0.85f * inductance_q_h * p->deriv_q_lpf, 0.50f * voltage_limit_v);
        }
        state->output_amplitude_a = gain_a;
        state->output_feedforward_v = fabsf(vd) >= fabsf(vq) ? vd : vq;
        if (out_d_a)
            *out_d_a = d_a;
        if (out_q_a)
            *out_q_a = q_a;
        if (ff_d_v)
            *ff_d_v = vd;
        if (ff_q_v)
            *ff_q_v = vq;
    } else {
        const float out_a = soft_limit(p->smooth_out * gain_a, current_limit_a);
        const float raw_di_dt = (out_a - p->prev_out_a) * p->inv_dt_s;
        p->prev_out_a = out_a;
        p->deriv_lpf += (raw_di_dt - p->deriv_lpf) * 0.62f;
        p->prev_d_a = torque_axis ? 0.0f : out_a;
        p->prev_q_a = torque_axis ? out_a : 0.0f;
        p->deriv_d_lpf = torque_axis ? 0.0f : p->deriv_lpf;
        p->deriv_q_lpf = torque_axis ? p->deriv_lpf : 0.0f;

        const float ind = torque_axis ? inductance_q_h : inductance_d_h;
        float ff_v = 0.0f;
        if (isfinite(ind) && ind > 0.0f && isfinite(voltage_limit_v) && voltage_limit_v > 0.0f) {
            ff_v = soft_limit(0.85f * ind * p->deriv_lpf, 0.50f * voltage_limit_v);
        }
        state->output_amplitude_a = gain_a;
        state->output_feedforward_v = ff_v;
        if (torque_axis) {
            if (out_q_a)
                *out_q_a = out_a;
            if (ff_q_v)
                *ff_q_v = ff_v;
        } else {
            if (out_d_a)
                *out_d_a = out_a;
            if (ff_d_v)
                *ff_d_v = ff_v;
        }
    }
}

FAST_FUNC float sound_pcm_step(HighFrequencyInjection *state,
                               float dt_s,
                               float current_limit_a,
                               float inductance_h,
                               float voltage_limit_v,
                               float *feedforward_v) {
    float out_d = 0.0f, out_q = 0.0f, ff_d = 0.0f, ff_q = 0.0f;
    sound_pcm_step_axes(state,
                        dt_s,
                        current_limit_a,
                        inductance_h,
                        inductance_h,
                        voltage_limit_v,
                        &out_d,
                        &out_q,
                        &ff_d,
                        &ff_q);
    if (feedforward_v)
        *feedforward_v = ff_d + ff_q;
    return out_d + out_q;
}
