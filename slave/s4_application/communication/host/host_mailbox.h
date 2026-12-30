#ifndef HOST_MAILBOX_H
#define HOST_MAILBOX_H

#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#define HOST_MAILBOX_VERSION 1u
#define HOST_DEFAULT_LEASE_US 1000000u
#define HOST_STATUS_STORAGE_BUSY 5u
#define HOST_CAPABILITIES_V1 0x43000000u
#define HOST_CAPABILITY_CALIBRATION_BACKUP (1u << 0)
#define HOST_CAPABILITY_ELECTRICAL_ZERO (1u << 1)
#define HOST_CAPABILITY_GW_CALIBRATION (1u << 2)
#define HOST_CAPABILITY_OUTPUT_ZERO (1u << 4)
#define HOST_CAPABILITY_TORQUE_ZERO (1u << 5)
#define HOST_CAPABILITY_FRICTION (1u << 6)
#define HOST_FEATURE_FRICTION_TEMPERATURE 1u
#define HOST_FEATURE_UNIFIED_ERRORS 2u
#define HOST_FEATURE_TORQUE_LIMITED 16u
#define HOST_FEATURE_INPUT_POWER 32u
#define HOST_CAPABILITY_HARMONIC_REDUCER_TORQUE_RIPPLE (1u << 3)
#define HOST_CAPABILITY_CST (1u << 12)
#define HOST_CAPABILITY_TORQUE_UNITS (1u << 11)
#define HOST_CAPABILITY_PD (1u << 13)
#define HOST_CAPABILITY_VELOCITY (1u << 7)
#define HOST_CAPABILITY_TUNING (1u << 8)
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
    uint32_t tuning_sequence;
    uint16_t tuning_status, error_code;

    union {
        float tuning_values[8];

        struct {
            float tuning_value_0, tuning_value_1, tuning_value_2, tuning_value_3;
            float tuning_value_4, tuning_value_5, tuning_value_6, tuning_value_7;
        };
    };
} HostFeedback;

typedef struct {
    uint32_t magic, commit, session, flags;
    float velocity_rad_s, iq_a;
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

static inline uint32_t host_mailbox_next_commit(uint32_t current) {
    const uint32_t next = (current + 2u) & ~1u;
    return next ? next : 2u;
}

uint32_t host_request_checksum(const volatile HostMailbox *mailbox);
uint32_t host_feedback_checksum(const volatile HostMailbox *mailbox);

static inline void host_mailbox_publish_command(volatile HostMailbox *mailbox,
                                                const HostMailbox *command) {
    const uint32_t commit = host_mailbox_next_commit(mailbox->commit);
    HostMailbox staged = *command;
    staged.commit = commit;
    const uint32_t checksum = host_request_checksum(&staged);
    mailbox->commit = commit - 1u;
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->session = staged.session;
    mailbox->lease_us = staged.lease_us;
    mailbox->request = staged.request;
    mailbox->reserved = checksum;
    mailbox->controlword = staged.controlword;
    mailbox->mode = staged.mode;
    mailbox->flags = staged.flags;
    mailbox->sequence = staged.sequence;
    uint32_t raw_values[15];
    memcpy(raw_values, staged.values, sizeof(raw_values));
    volatile uint32_t *dst_values = (volatile uint32_t *)mailbox->values;
    for (unsigned i = 0u; i < 15u; ++i)
        dst_values[i] = raw_values[i];
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->commit = commit;
    atomic_thread_fence(memory_order_seq_cst);
}

#endif
