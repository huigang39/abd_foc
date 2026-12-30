#ifndef FAULT_BITS_H
#define FAULT_BITS_H

#include <stdint.h>
#include <stdbool.h>
#include <math.h>

#define FAULT_WORD_COUNT 6u
#define FAULT_SLOT_COUNT (FAULT_WORD_COUNT * 32u)
#define FAULT_CANONICAL_COUNT 78u
#define CAL_REASON_COUNT 55u

#define FAULT_PHASE_LOSS (1u << 0)
#define FAULT_MOTOR_TEMPERATURE (1u << 1)
#define FAULT_ENCODER_TIMEOUT (1u << 2)
#define FAULT_ENCODER_CHECKSUM (1u << 3)
#define FAULT_TORQUE_TIMEOUT (1u << 4)
#define FAULT_TORQUE_CHECKSUM (1u << 5)
#define FAULT_TORQUE_COMMUNICATION (FAULT_TORQUE_TIMEOUT | FAULT_TORQUE_CHECKSUM)
#define FAULT_GW_OVERVELOCITY (1u << 6)
#define FAULT_GW_AIRGAP (1u << 7)
#define FAULT_GW_OVERTEMPERATURE (1u << 8)
#define FAULT_ENCODER_DEVICE (FAULT_GW_OVERVELOCITY | FAULT_GW_AIRGAP | FAULT_GW_OVERTEMPERATURE)

#define FAULT_CURRENT_OFFSET (1u << 9)
#define FAULT_CURRENT (1u << 10)
#define FAULT_OVERVOLTAGE (1u << 11)
#define FAULT_UNDERVOLTAGE (1u << 12)
#define FAULT_INVERTER_TEMPERATURE (1u << 13)
#define FAULT_ADC (1u << 14)
#define FAULT_HARDWARE (1u << 15)

#define FAULT_NUMERIC (1u << 16)
#define FAULT_TIMING (1u << 17)
#define FAULT_ELECTRICAL_OFFSET (1u << 18)
#define FAULT_COMMAND (1u << 19)
#define FAULT_OVERVELOCITY (1u << 20)
#define FAULT_CONTROL_OSCILLATION (1u << 21)
#define FAULT_STALL (1u << 22)

#define FAULT_CORE_MASK ((1u << 23) - 1u)
#define FAULT_SENSORLESS_CONTROL (1u << 23)
#define FAULT_CALIBRATION (1u << 24)
#define FAULT_TORQUE_ZERO (1u << 25)
#define FAULT_ALL ((1u << 26) - 1u)

#define FAULT_CANONICAL_ELECTRICAL_OFFSET 18u
#define FAULT_SLOT_ELECTRICAL_OFFSET 66u

#define FAULT_WORD_MAP 6
#define CAL_POLICY_ENABLED 1u
#define CAL_POLICY_WARNING 2u
#define CAL_POLICY_BRAKE 4u
#define CAL_POLICY_RESTART 8u
#define CAL_POLICY_SILENT 16u

#define SENSORLESS_LOCK_TIMEOUT 0x01u
#define SENSORLESS_LOCK_LOST 0x02u
#define SENSORLESS_CONFIG_INVALID 0x03u
#define SENSORLESS_INPUT_INVALID 0x04u
#define SENSORLESS_HFI_POLARITY 0x05u

#define CAL_REASON_GW_E1 0x06u
#define CAL_REASON_GW_E7 0x0cu
#define CAL_REASON_ENCODER_QUERY_TIMEOUT 0x0du
#define CAL_REASON_ENCODER_COMM_LOST 0x0eu
#define CAL_REASON_ENCODER_CHECKSUM 0x0fu
#define CAL_ENCODER_INVALID_REPLY 0x10u
#define CAL_REASON_ENCODER_UNAVAILABLE 0x11u
#define CAL_ENCODER_FLOW_TIMEOUT 0x12u

#define CAL_REASON_ALIGN_TRAVEL 0x13u
#define CAL_REASON_ALIGN_DIRECTION 0x14u
#define CAL_REASON_ALIGN_ANGLE 0x15u
#define CAL_REASON_ALIGN_OUTPUT 0x16u
#define CAL_REASON_ALIGN_COHERENCE 0x17u
#define CAL_REASON_ALIGN_FEEDBACK 0x18u

#define CAL_REASON_TORQUE_ZERO_MOVING 0x19u
#define CAL_REASON_TORQUE_ZERO_PRECONDITION 0x1au
#define CAL_REASON_TORQUE_ZERO_TIMEOUT 0x1bu
#define CAL_REASON_TORQUE_ZERO_POSITION 0x1cu
#define CAL_REASON_TORQUE_ZERO_FEEDBACK 0x1du
#define CAL_REASON_TORQUE_ZERO_STD 0x1eu
#define CAL_REASON_TORQUE_ZERO_DRIFT 0x1fu
#define CAL_REASON_TORQUE_ZERO_GAP 0x20u
#define CAL_REASON_TORQUE_ZERO_REPEAT 0x21u
#define CAL_REASON_TORQUE_ZERO_POWERED 0x22u
#define CAL_REASON_TORQUE_ZERO_RECOIL 0x23u

#define CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID 0x24u
#define CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_STEP 0x25u
#define CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_TIMEOUT 0x26u
#define CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY 0x27u
#define CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_COVERAGE 0x28u
#define CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_RESIDUAL 0x29u

#define CAL_REASON_FRICTION_PRECONDITION 0x2au
#define CAL_REASON_FRICTION_TIMEOUT 0x2bu
#define CAL_REASON_FRICTION_LIMIT 0x2cu
#define CAL_REASON_FRICTION_FEEDBACK 0x2du
#define CAL_REASON_FRICTION_STABILITY 0x2eu
#define CAL_REASON_FRICTION_FIT 0x2fu
#define CAL_REASON_FRICTION_RESIDUAL 0x30u
#define CAL_REASON_FRICTION_STATIC_TIMEOUT 0x31u
#define CAL_REASON_FRICTION_STATIC_SPREAD 0x32u
#define CAL_REASON_FRICTION_HEAT 0x33u
#define CAL_REASON_FRICTION_THERMAL_CONFIG 0x34u
#define CAL_REASON_FRICTION_LUGRE 0x35u
#define CAL_REASON_FRICTION_SOAK 0x36u
#define CAL_REASON_FRICTION_HOT 0x37u

static inline uint8_t sensorless_failure_reason(uint32_t error) {
    if (error == 1u || error == 11u)
        return SENSORLESS_LOCK_TIMEOUT;
    if (error == 3u || error == 13u)
        return SENSORLESS_LOCK_LOST;
    if (error == 4u)
        return SENSORLESS_CONFIG_INVALID;
    if (error == 2u || error == 10u)
        return SENSORLESS_INPUT_INVALID;
    if (error == 12u)
        return SENSORLESS_HFI_POLARITY;
    return 0;
}

static inline bool sensorless_reason(uint32_t reason) {
    return reason >= SENSORLESS_LOCK_TIMEOUT && reason <= SENSORLESS_HFI_POLARITY;
}

static inline uint32_t sensorless_policy_mask(uint32_t mask, uint8_t flags, uint8_t option) {
    if (!(flags & CAL_POLICY_ENABLED))
        return mask;
    return (mask & ~(uint32_t)FAULT_SENSORLESS_CONTROL) |
           ((flags & option) ? FAULT_SENSORLESS_CONTROL : 0u);
}

static inline unsigned fault_canonical_slot(unsigned index) {
    if (index < 9u)
        return index;
    if (index < 16u)
        return 32u + (index - 9u);
    if (index < 28u)
        return 64u + (index - 16u);
    if (index < 47u)
        return 96u + (index - 28u);
    if (index < 64u)
        return 128u + (index - 47u);
    if (index < FAULT_CANONICAL_COUNT)
        return 160u + (index - 64u);
    return FAULT_SLOT_COUNT;
}

static inline unsigned fault_reason_index(uint8_t reason) {
    return (reason >= 1u && reason <= CAL_REASON_COUNT) ? (22u + (unsigned)reason)
                                                        : FAULT_CANONICAL_COUNT;
}

static inline uint16_t fault_canonical_code(unsigned index) {
    if (index >= FAULT_CANONICAL_COUNT)
        return 0u;
    const unsigned slot = fault_canonical_slot(index);
    return (uint16_t)((((slot >> 5) + 1u) << 8) | ((slot & 31u) + 1u));
}

static inline uint16_t fault_default_reason_code(uint8_t reason) {
    if (!reason)
        return 0u;
    const unsigned idx = fault_reason_index(reason);
    if (idx < FAULT_CANONICAL_COUNT)
        return fault_canonical_code(idx);
    return (uint16_t)(0xf100u | reason);
}

static inline bool fault_words_any(const uint32_t words[FAULT_WORD_COUNT]) {
    uint32_t acc = 0u;
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        acc |= words[i];
    return acc != 0u;
}

static inline bool fault_words_equal(const uint32_t a[FAULT_WORD_COUNT],
                                     const uint32_t b[FAULT_WORD_COUNT]) {
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        if (a[i] != b[i])
            return false;
    return true;
}

static inline bool fault_words_subset(const uint32_t active[FAULT_WORD_COUNT],
                                      const uint32_t allowed[FAULT_WORD_COUNT]) {
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        if ((active[i] & ~allowed[i]) != 0u)
            return false;
    return true;
}

static inline void fault_words_set_slot(uint32_t words[FAULT_WORD_COUNT], unsigned slot) {
    if (slot < FAULT_SLOT_COUNT)
        words[slot >> 5] |= 1u << (slot & 31u);
}

static inline void fault_words_clear_slot(uint32_t words[FAULT_WORD_COUNT], unsigned slot) {
    if (slot < FAULT_SLOT_COUNT)
        words[slot >> 5] &= ~(1u << (slot & 31u));
}

static inline bool fault_words_has_slot(const uint32_t words[FAULT_WORD_COUNT], unsigned slot) {
    return slot < FAULT_SLOT_COUNT && ((words[slot >> 5] & (1u << (slot & 31u))) != 0u);
}

static inline void fault_words_from_core(uint32_t core_mask,
                                         const uint32_t extra[FAULT_WORD_COUNT],
                                         uint32_t out[FAULT_WORD_COUNT]) {
    out[0] = (core_mask & 0x1ffu) | (extra ? extra[0] : 0u);
    out[1] = ((core_mask >> 9) & 0x7fu) | (extra ? extra[1] : 0u);
    out[2] = ((core_mask >> 16) & 0x7fu) | (extra ? extra[2] : 0u);
    out[3] = extra ? extra[3] : 0u;
    out[4] = extra ? extra[4] : 0u;
    out[5] = extra ? extra[5] : 0u;
}

static inline uint32_t fault_words_summary_events(const uint32_t reason_words[FAULT_WORD_COUNT]) {
    uint32_t summary = 0u;
    if (reason_words[2] & 0xf80u)
        summary |= FAULT_SENSORLESS_CONTROL;
    if ((reason_words[3] & 0x7ffffu) || (reason_words[4] & 0x1f800u) || (reason_words[5] & 0x3fffu))
        summary |= FAULT_CALIBRATION;
    if (reason_words[4] & 0x7ffu)
        summary |= FAULT_TORQUE_ZERO;
    return summary;
}

static inline unsigned fault_slot_encode(unsigned canonical_index,
                                         const uint8_t bit_map[FAULT_CANONICAL_COUNT]) {
    if (canonical_index >= FAULT_CANONICAL_COUNT)
        return FAULT_SLOT_COUNT;
    if (bit_map && bit_map[canonical_index] >= 1u && bit_map[canonical_index] <= FAULT_SLOT_COUNT)
        return (unsigned)(bit_map[canonical_index] - 1u);
    return fault_canonical_slot(canonical_index);
}

static inline bool fault_word_bits_valid(const uint8_t bit_map[FAULT_CANONICAL_COUNT]) {
    if (!bit_map)
        return true;
    uint32_t used[FAULT_WORD_COUNT] = {0};
    for (unsigned i = 0u; i < FAULT_CANONICAL_COUNT; ++i) {
        if (bit_map[i] > FAULT_SLOT_COUNT)
            return false;
        const unsigned slot = bit_map[i] ? (unsigned)(bit_map[i] - 1u) : fault_canonical_slot(i);
        if (fault_words_has_slot(used, slot))
            return false;
        fault_words_set_slot(used, slot);
    }
    return true;
}

static inline void fault_words_encode(const uint32_t canonical[FAULT_WORD_COUNT],
                                      const uint8_t bit_map[FAULT_CANONICAL_COUNT],
                                      uint32_t wire[FAULT_WORD_COUNT]) {
    for (unsigned w = 0u; w < FAULT_WORD_COUNT; ++w)
        wire[w] = 0u;
    if (!fault_words_any(canonical))
        return;
    bool custom = false;
    if (bit_map) {
        for (unsigned i = 0u; i < FAULT_CANONICAL_COUNT; ++i) {
            if (bit_map[i] != 0u) {
                custom = true;
                break;
            }
        }
    }
    if (!custom) {
        for (unsigned w = 0u; w < FAULT_WORD_COUNT; ++w)
            wire[w] = canonical[w];
        return;
    }
    for (unsigned i = 0u; i < FAULT_CANONICAL_COUNT; ++i) {
        if (fault_words_has_slot(canonical, fault_canonical_slot(i)))
            fault_words_set_slot(wire, fault_slot_encode(i, bit_map));
    }
}

static inline uint16_t fault_error_code_mapped(const uint32_t canonical[FAULT_WORD_COUNT],
                                               const uint8_t bit_map[FAULT_CANONICAL_COUNT]) {
    if (!fault_words_any(canonical))
        return 0u;
    unsigned best_index = FAULT_CANONICAL_COUNT;
    unsigned best_wire = FAULT_SLOT_COUNT;
    for (unsigned i = 0u; i < FAULT_CANONICAL_COUNT; ++i) {
        if (!fault_words_has_slot(canonical, fault_canonical_slot(i)))
            continue;
        const unsigned wire = fault_slot_encode(i, bit_map);
        if (wire < best_wire) {
            best_wire = wire;
            best_index = i;
        }
    }
    if (best_index >= FAULT_CANONICAL_COUNT)
        return 0u;
    return fault_canonical_code(best_index);
}

static inline bool fault_requests_brake(uint32_t faults, uint32_t brake_mask) {
    return faults != 0u && (faults & ~brake_mask) == 0u && !(faults & FAULT_HARDWARE);
}

static inline uint32_t fault_encoder_flags(bool valid, float angle, uint32_t reported) {
    uint32_t faults = reported & (FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM);
    if (!isfinite(angle))
        faults |= FAULT_ENCODER_CHECKSUM;
    if (!valid && !faults)
        faults = FAULT_ENCODER_TIMEOUT;
    return faults;
}

#endif
