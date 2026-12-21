#ifndef ABD_APPLICATION_COMMUNICATION_HOST_MAILBOX_H
#define ABD_APPLICATION_COMMUNICATION_HOST_MAILBOX_H

#include <stdbool.h>
#include <stdint.h>

#define HOST_LEGACY_LEASE_US 1000000u
#define HOST_STATUS_STORAGE_BUSY 5u
#define HOST_CAPABILITIES_V1 0x43410000u
#define HOST_CAPABILITIES_V2 0x44000000u
#define HOST_CAPABILITIES_V3 0x45000000u
#define HOST_CAPABILITIES_V4 0x46000000u
#define HOST_CAPABILITIES_V5 0x47000000u
#define HOST_CAPABILITY_CALIBRATION_BACKUP (1u << 0)
#define HOST_CAPABILITY_ELECTRICAL_ZERO (1u << 1)
#define HOST_CAPABILITY_GW_CALIBRATION (1u << 2)
#define HOST_CAPABILITY_OUTPUT_ZERO (1u << 4)
#define HOST_CAPABILITY_TORQUE_ZERO (1u << 5)
#define HOST_CAPABILITY_FRICTION (1u << 6)
#define HOST_FEATURE_FRICTION_TEMPERATURE 1u
#define HOST_FEATURE_UNIFIED_ERRORS 2u
#define HOST_FEATURE_TORQUE_CLOSED_LOOP 4u
#define HOST_FEATURE_TORQUE_LOOP_PDO 8u
#define HOST_FEATURE_TORQUE_LIMITED 16u
#define HOST_CAPABILITY_TORQUE_RIPPLE (1u << 3)
#define HOST_CAPABILITY_SENSORLESS (1u << 23)
#define HOST_CAPABILITY_CST (1u << 12)
#define HOST_CAPABILITY_TORQUE_UNITS (1u << 11)
#define HOST_CAPABILITY_PD (1u << 13)
#define HOST_CAPABILITY_SPEED (1u << 7)
#define HOST_CAPABILITY_PARAMETERS (1u << 8)
#define HOST_CAPABILITY_MOTOR_TEMPERATURE (1u << 9)
#define HOST_CAPABILITY_INVERTER_TEMPERATURE (1u << 10)

typedef struct {
    uint16_t statusword;
    int8_t mode;
    uint8_t valid;
    uint32_t faults, sequence, sample_us;
    float motor_position, motor_velocity, position, velocity, iq;
    float electromagnetic_torque, load_torque, bus_voltage;
    float inverter_temperature, motor_temperature;
    uint32_t calibration_progress;
    uint32_t parameter_sequence;
    uint16_t parameter_status, error_code;

    union {
        float parameter_values[8];

        struct {
            float parameter_value_0, parameter_value_1, parameter_value_2, parameter_value_3;
            float parameter_value_4, parameter_value_5, parameter_value_6, parameter_value_7;
        };
    };
} HostFeedback;

typedef struct {
    uint32_t magic, commit, session, flags;
    float speed_rad_s, iq_a;
    uint16_t controlword;
    int8_t mode;
    uint8_t features;
    uint32_t reserved_word;
} HostCommandEcho;

typedef struct {
    uint32_t magic, version, size, commit;
    uint32_t session, lease_us, request, reserved;
    uint16_t controlword;
    int8_t mode;
    uint8_t flags;
    uint32_t sequence;
    float values[15];
    uint32_t publication, status, source, accepted_commit, accepted_session, reserved_out;
    HostFeedback feedback;
    HostCommandEcho command_echo;
} HostMailbox;

static inline bool host_commit_newer(uint32_t next, uint32_t previous) {
    const uint32_t delta = next - previous;
    return next != 0u && (next & 1u) == 0u && delta != 0u && delta < 0x80000000u;
}

uint32_t host_request_checksum(const volatile HostMailbox *mailbox);
uint32_t host_feedback_checksum(const volatile HostMailbox *mailbox);

#endif
