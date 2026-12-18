#ifndef ABD_APPLICATION_FAULT_FAULT_FLAGS_H
#define ABD_APPLICATION_FAULT_FAULT_FLAGS_H

#include <stdint.h>
#include <stdbool.h>
#include <math.h>

/* 执行器 */
#define FAULT_PHASE_LOSS 1024u
#define FAULT_MOTOR_TEMPERATURE 524288u

#define FAULT_ENCODER_TIMEOUT 4096u
#define FAULT_ENCODER_CHECKSUM 8192u
#define FAULT_TORQUE_TIMEOUT 67108864u
#define FAULT_TORQUE_CHECKSUM 134217728u
#define FAULT_TORQUE_COMMUNICATION (FAULT_TORQUE_TIMEOUT | FAULT_TORQUE_CHECKSUM)
/* Shares bit 24 with FAULT_OVERSPEED in the existing protocol. */
#define FAULT_TORQUE_SENSOR 16777216u

/* 弓望编码器 */
#define FAULT_GW_OVERSPEED 2097152u
#define FAULT_GW_AIRGAP 4194304u
#define FAULT_GW_OVERTEMPERATURE 8388608u
#define FAULT_ENCODER_DEVICE (FAULT_GW_OVERSPEED | FAULT_GW_AIRGAP | FAULT_GW_OVERTEMPERATURE)

/* 驱动板 */
#define FAULT_CURRENT 2u
#define FAULT_UNDERVOLTAGE 8u
#define FAULT_OVERVOLTAGE 268435456u
#define FAULT_CURRENT_OFFSET 512u
#define FAULT_ADC 1u
#define FAULT_INVERTER_TEMPERATURE 1048576u
#define FAULT_HARDWARE 256u
#define FAULT_VOLTAGE 4u

/* 软件 */
#define FAULT_COMMAND 16u
#define FAULT_NUMERIC 32u
#define FAULT_TIMING 64u
#define FAULT_FOC_TIMEOUT 536870912u
#define FAULT_OVERSPEED 16777216u
#define FAULT_CONTROL_OSCILLATION 2147483648u
/* Shared trip bit. The full error code identifies the software cause. */
#define FAULT_SENSORLESS_CONTROL 1073741824u
#define FAULT_SENSORLESS FAULT_SENSORLESS_CONTROL /* Compatibility alias. */

/* 校准 */
#define FAULT_ELECTRICAL_OFFSET 2048u
#define FAULT_CALIBRATION_TRAVEL 16384u
#define FAULT_CALIBRATION_DIRECTION 32768u
#define FAULT_CALIBRATION_ANGLE 65536u
#define FAULT_CALIBRATION_OUTPUT 131072u
#define FAULT_CALIBRATION_COHERENCE 262144u
#define FAULT_TORQUE_ZERO 33554432u
#define FAULT_CALIBRATION 128u

#define FAULT_ALL (FAULT_ADC | FAULT_CURRENT | FAULT_VOLTAGE | FAULT_UNDERVOLTAGE | \
                   FAULT_OVERVOLTAGE | FAULT_COMMAND | FAULT_NUMERIC | \
                   FAULT_TIMING | FAULT_FOC_TIMEOUT | FAULT_SENSORLESS_CONTROL | \
                   FAULT_CONTROL_OSCILLATION | FAULT_CALIBRATION | FAULT_HARDWARE | \
                   FAULT_CURRENT_OFFSET | FAULT_PHASE_LOSS | FAULT_ELECTRICAL_OFFSET | \
                   FAULT_ENCODER_TIMEOUT | FAULT_ENCODER_CHECKSUM | \
                   FAULT_CALIBRATION_TRAVEL | FAULT_CALIBRATION_DIRECTION | \
                   FAULT_CALIBRATION_ANGLE | FAULT_CALIBRATION_OUTPUT | \
                   FAULT_CALIBRATION_COHERENCE | FAULT_MOTOR_TEMPERATURE | \
                   FAULT_INVERTER_TEMPERATURE | FAULT_ENCODER_DEVICE | \
                   FAULT_OVERSPEED | FAULT_TORQUE_ZERO | FAULT_TORQUE_COMMUNICATION)

/* One primary error for diagnostics. Never use it to drive the protection
 * state machine: all simultaneous trip bits remain in the fault word. */
#define FAULT_REASON_CODES 1
#define ERROR_CALIBRATION_BASE 0xc000u
/* Indexed by the low byte of the unified error. No new transport bits. */
#define CAL_POLICY_ENABLED 1u
#define CAL_POLICY_REPORT 2u
#define CAL_POLICY_BRAKE 4u
#define CAL_POLICY_RESTART 8u
#define CAL_POLICY_WARNING 16u
#define CAL_ENCODER_INVALID_REPLY 0xf3u
#define CAL_ENCODER_FLOW_TIMEOUT 0xf7u

/* Common software reasons. Preserve the wire IDs already used during calibration. */
#define SENSORLESS_LOCK_TIMEOUT 0xf5u
#define SENSORLESS_LOCK_LOST 0xf6u
/* 0xf7 is reserved for the encoder calibration workflow. */
#define SENSORLESS_CONFIG_INVALID 0xf8u
#define SENSORLESS_INPUT_INVALID 0xf9u
#define SENSORLESS_HFI_POLARITY 0xfau

static inline uint8_t sensorless_failure_reason(uint32_t error) {
    /* The HFI startup path adds 10 to its own timeout and lost-lock codes. */
    if (error == 1u || error == 11u) return SENSORLESS_LOCK_TIMEOUT;
    if (error == 3u || error == 13u) return SENSORLESS_LOCK_LOST;
    if (error == 4u) return SENSORLESS_CONFIG_INVALID;
    /* The HFI step rejects bad timing or current samples with error 10. */
    if (error == 2u || error == 10u) return SENSORLESS_INPUT_INVALID;
    if (error == 12u) return SENSORLESS_HFI_POLARITY;
    return 0;
}

static inline bool sensorless_reason(uint32_t reason) {
    return reason == SENSORLESS_LOCK_TIMEOUT || reason == SENSORLESS_LOCK_LOST ||
           (reason >= SENSORLESS_CONFIG_INVALID && reason <= SENSORLESS_HFI_POLARITY);
}

/* A per-cause action affects only the shared sensorless bit. */
static inline uint32_t sensorless_policy_mask(uint32_t mask, uint8_t flags, uint8_t option) {
    if (!(flags & CAL_POLICY_ENABLED)) return mask;
    return (mask & ~(uint32_t)FAULT_SENSORLESS_CONTROL) |
           ((flags & option) ? FAULT_SENSORLESS_CONTROL : 0u);
}

static inline uint16_t fault_error_code(uint32_t faults, const uint16_t codes[32], uint32_t reason) {
    if (reason) return (uint16_t)(ERROR_CALIBRATION_BASE | (reason & 0xffu));
    if (!faults) return 0;
    unsigned bit = 0;
    while (!(faults & 1u)) {
        faults >>= 1;
        ++bit;
    }
    return codes[bit] ? codes[bit] : (uint16_t)(0xf001u + bit);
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
