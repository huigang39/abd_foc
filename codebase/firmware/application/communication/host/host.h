#ifndef ABD_APPLICATION_COMMUNICATION_HOST_H
#define ABD_APPLICATION_COMMUNICATION_HOST_H

#include "drive.h"
#include "low_pass.h"
#include "host_fast_torque.h"
#include "host_mailbox.h"

#define HOST_CONTROLWORD_TUNING_WRITE 0x1000u

enum {
    HOST_TUNING_PD_KP = 1u << 0,
    HOST_TUNING_PD_KD = 1u << 1,
    HOST_TUNING_VELOCITY_KP = 1u << 2,
    HOST_TUNING_VELOCITY_KI = 1u << 3,
    HOST_TUNING_POSITION_KP = 1u << 4,
    HOST_TUNING_TORQUE_KT = 1u << 5,
    HOST_TUNING_TORQUE_KS = 1u << 6,
    HOST_TUNING_TORQUE_KV = 1u << 7,
    HOST_TUNING_TORQUE_LOOP_ENABLE = 1u << 8,
    HOST_TUNING_TORQUE_LOOP_DISABLE = 1u << 9,
    HOST_TUNING_TORQUE_LIMIT = 1u << 10,
    HOST_TUNING_TORQUE_LOOP_MASK = HOST_TUNING_TORQUE_LOOP_ENABLE | HOST_TUNING_TORQUE_LOOP_DISABLE,
    HOST_TUNING_MASK_ALL = 0x7ffu,
    HOST_TUNING_SLOT_COUNT = 9u
};

static inline uint32_t host_tuning_slot_bit(unsigned slot) {
    return slot < 8u ? (1u << slot) : HOST_TUNING_TORQUE_LIMIT;
}

typedef struct {
    uint32_t owner, last_commit, last_command_us, feedback_sequence, lease_us;
    SoundReference sound;
    bool sensorless;
    LowPassState inverter_temperature, motor_temperature;
    uint32_t setpoint_sequence;
    uint32_t feedback_status, feedback_source, accepted_session;
    uint16_t statusword;
    uint8_t previous_flags, previous_review_flag;
    uint8_t calibration_kind, friction_points;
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
    uint32_t pdo_tuning_mask;
    float pdo_tuning_values[HOST_TUNING_SLOT_COUNT];
    volatile HostFastTorque fast_torque;
} HostState;

void host_init(HostState *state, volatile HostMailbox *mailbox);
void host_init_checked(HostState *state, volatile HostMailbox *mailbox);
void host_storage_begin(volatile HostMailbox *mailbox);
DriveCommand host_command(HostState *state,
                          volatile HostMailbox *mailbox,
                          uint32_t now_us,
                          const DriveConfig *config,
                          const DriveOutput *previous);

typedef struct {
    HostState *state;
    volatile HostMailbox *mailbox;
} HostPort;

DriveCommand host_group_command(const HostPort *ports,
                                uint32_t count,
                                uint32_t now_us,
                                const DriveConfig *config,
                                const DriveOutput *previous);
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
bool host_stage_pdo_tuning(HostState *state,
                           uint32_t mask,
                           const float values[HOST_TUNING_SLOT_COUNT]);

#endif
