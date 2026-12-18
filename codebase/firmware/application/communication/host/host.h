#ifndef ABD_APPLICATION_COMMUNICATION_HOST_H
#define ABD_APPLICATION_COMMUNICATION_HOST_H

#include "drive.h"
#include "low_pass.h"
#include "host_fast_torque.h"
#include "host_mailbox.h"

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
