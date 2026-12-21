#ifndef ABD_SDO_PARAMETERS_H
#define ABD_SDO_PARAMETERS_H

#include "drive.h"
#include "parameter_store.h"
#define PARAMETER_MAGIC 0x31524150u
#define PARAMETER_CPU_LOAD_MAGIC 0x31555043u
#define PARAMETER_MAX 192u
#define PARAMETER_LOG_QUEUE 32u
#define DIAGNOSTICS_WORDS 45u

typedef struct {
    uint32_t magic, version, boot, size;
    uint32_t request[16];
    uint32_t response[64];
    uint32_t reserved[44];
} ParameterMailbox;

_Static_assert(sizeof(ParameterMailbox) == 512, "parameter mailbox ABI");

typedef struct {
    uint16_t id, index;
    uint32_t type, flags;
    const char *name, *group, *unit;
    float minimum, maximum, default_value;
} ParameterDefinition;

typedef struct {
    uint64_t uptime_us, powered_us, enabled_us;
    uint32_t boot;
    uint32_t faults[FAULT_WORD_COUNT], warnings[FAULT_WORD_COUNT];
    uint32_t faults_added[FAULT_WORD_COUNT], faults_cleared[FAULT_WORD_COUNT];
    uint16_t error_code;
    uint32_t warnings_added[FAULT_WORD_COUNT], warnings_cleared[FAULT_WORD_COUNT];
    uint32_t unexpected, gaps, dropped, kind, torque_reason;
} ParameterLogEntry;

typedef struct {
    uint32_t background_busy_bp;
    uint32_t background_peak_us;
    uint32_t background_skipped;
    uint32_t communication_skipped;
    uint32_t communication_hz;
    bool valid;
} ParameterCpuLoad;

typedef struct {
    ParameterStore store, calibration_store, fault_store;
    uint32_t backup_faults[FAULT_WORD_COUNT], backup_warnings[FAULT_WORD_COUNT];
    uint32_t backup_error, backup_context;
    uint32_t completed_calibrations;
    uint64_t backup_uptime_us, backup_powered_us, backup_enabled_us, backup_log_saved_us;
    uint32_t backup_uptime_sample_us;
    uint32_t backup_unexpected, backup_time_gaps, backup_log_dropped;
    uint32_t backup_torque_reason;
    uint16_t backup_error_code;
    ParameterLogEntry backup_log_queue[PARAMETER_LOG_QUEUE];
    unsigned backup_log_head, backup_log_count;
    bool backup_log_enabled, backup_log_requested, backup_log_armed;
    bool backup_log_preparing, backup_log_writing, backup_log_overflow, backup_zero_pending;
    bool calibration_seen, backup_calibration_pending;
    bool torque_zero_seen, friction_seen, backup_friction_pending;
    bool ripple_seen, backup_ripple_pending;
    bool backup_friction_limit_pending, backup_ripple_limit_pending;
    float backup_harmonic[2 + TORQUE_HARMONIC_TERMS];
    float backup_observed[5], backup_migrated[12];
    TorqueResidualModel backup_residual, review_residual;
    bool backup_residual_pending;
    bool backup_parameter_pending, backup_parameter_saving;
    FrictionConfig review_friction;
    FrictionTable review_table, backup_table;
    TorqueHarmonicConfig review_harmonic;
    float review_position_offset_rad, review_zero_nm;
    float review_alignment[5];
    uint32_t review_faults, review_policy_faults, review_completed;
    bool review_hold, review_awaiting, review_snapshot_valid, review_position_zero;
    bool review_commit_pending, review_discard_pending;
    uint32_t diagnostics[DIAGNOSTICS_WORDS];
    ParameterCpuLoad cpu_load;
    ParameterDefinition definitions[PARAMETER_MAX];
    float saved[PARAMETER_MAX];
    float values[PARAMETER_MAX];
    float observed[PARAMETER_MAX];
    bool edited[PARAMETER_MAX];
    bool reset_to_default[PARAMETER_MAX];
    bool rejected[PARAMETER_MAX];
    unsigned count;
    uint32_t boot, revision, saved_revision;
    uint32_t requests[2][16];
    uint32_t sequence[2];
    int save_client;
    bool external_save;
    bool startup_sound_saving;
    bool startup_sound_cancelling;
    uint8_t startup_sound_error_cause;
    uint32_t startup_sound_error_needed;
    uint32_t startup_sound_staged_len;
    uint8_t startup_sound_staging[STARTUP_SOUND_MAX_BYTES];
    uint8_t buffer[PARAMETER_DATA_MAX];
} Parameters;

void parameters_init(
    Parameters *, DriveState *, const DriveConfig *, ParameterStorage, uint32_t boot);
void parameters_mailbox_init(Parameters *, volatile ParameterMailbox *);

void parameters_service(Parameters *,
                        DriveState *,
                        const DriveConfig *,
                        volatile ParameterMailbox *,
                        unsigned client,
                        uint32_t owner,
                        uint32_t applied_revision,
                        bool authorized,
                        bool disabled);
bool parameters_saving(const Parameters *);
bool parameters_control_saving(const Parameters *);
void parameters_guard_power(Parameters *, DriveCommand *, bool idle, bool feedback_ready);
void parameters_backup_init(Parameters *, DriveState *, const DriveConfig *);
void parameters_backup_service(Parameters *, DriveState *, bool disabled);
void parameters_backup_poll(Parameters *);
void parameters_backup_response(Parameters *, uint32_t response[64], const uint32_t request[16]);

#endif
