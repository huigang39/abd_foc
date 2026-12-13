#ifndef ABD_APPLICATION_COMMUNICATION_HOST_H
#define ABD_APPLICATION_COMMUNICATION_HOST_H

#include "drive.h"
#include "low_pass.h"
#include "host_fast_torque.h"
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
    uint32_t parameter_sequence, parameter_status;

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
    uint8_t reserved;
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

typedef struct {
    uint32_t owner, last_commit, last_command_us, feedback_sequence, lease_us;
    SoundReference sound;
    bool sensorless;
    LowPassState inverter_temperature, motor_temperature;
    uint32_t setpoint_sequence;
    uint32_t feedback_status, feedback_source, accepted_session;
    uint16_t statusword;
    uint8_t previous_flags, previous_review_flag;
    uint8_t calibration_kind;
    int8_t mode;
    float iq_a, speed_rad_s;
    float effort, position_rad, pd_kp, pd_kd;
    bool pd_override;
    uint32_t command_commit, command_session;
    uint16_t command_controlword;
    bool calibration_requested, calibration_started, reset_pending, command_bad;
    bool timed_out, enable_requested, torque_zero_pending, position_zero_pending;
    bool calibration_hold, calibration_commit_pending, calibration_discard_pending;
    bool operation_started;
    uint32_t completed_calibrations;
    uint32_t parameter_request, parameter_sequence, parameter_status;
    uint32_t parameter_group, parameter_operation;
    float parameter_input[8], parameter_values[8];
    volatile HostFastTorque fast_torque;
} HostState;

void host_init(HostState *state, volatile HostMailbox *mailbox);
void host_init_checked(HostState *state, volatile HostMailbox *mailbox);
void host_storage_begin(volatile HostMailbox *mailbox);
uint32_t host_request_checksum(const volatile HostMailbox *mailbox);
uint32_t host_feedback_checksum(const volatile HostMailbox *mailbox);
DriveCommand host_command(HostState *state,
                          volatile HostMailbox *mailbox,
                          uint32_t now_us,
                          const DriveConfig *config,
                          const DriveOutput *previous);

typedef struct {
    HostState *state;
    volatile HostMailbox *mailbox;
} HostPort;

DriveCommand host_group_command(const HostPort *ports, uint32_t count, uint32_t now_us,
                                const DriveConfig *config, const DriveOutput *previous);
DriveCommand host_dual_command(HostState *primary_host,
                               volatile HostMailbox *primary_mailbox,
                               HostState *secondary_host,
                               volatile HostMailbox *secondary_mailbox,
                               uint32_t now_us,
                               const DriveConfig *config,
                               const DriveOutput *previous);
void host_feedback(HostState *state,
                   volatile HostMailbox *mailbox,
                   const DriveFrame *frame,
                   const DriveConfig *config,
                   const DriveOutput *output);

void host_parameters(HostState *state, DriveState *drive, const DriveConfig *limits);

#endif
