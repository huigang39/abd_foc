#ifndef SDO_H
#define SDO_H

#include "drive.h"
#include "driver_statistics.h"
#include "sdo_store.h"
#define SDO_MAILBOX_MAGIC 0x31524150u
#define SDO_EXT_FAULTS_MAGIC 0x31544c46u
#define SDO_TIMING_MAGIC 0x314d4954u
#define SDO_BACKUP_MAGIC 0x31504b42u
#define SDO_CPU_LOAD_MAGIC 0x31555043u
#define SDO_TELEMETRY_MAGIC 0x314d4c54u
#define SDO_PROFILER_MAGIC 0x31465250u
#define SDO_EVENT_LOG_MAGIC 0x314c5645u
#define SDO_GW_CAL_MAGIC 0x31435747u
#define SDO_DIAG_PAGE_PROF_BASE 2u
#define SDO_DIAG_PAGE_PROF_COUNT 4u
#define SDO_DIAG_PAGE_GW_CALIBRATION 6u
#define SDO_DIAG_PAGE_ISR_LOG_BASE 7u
#define SDO_DIAG_PAGE_FG_LOG_BASE 18u
#define SDO_DIAG_PAGE_LOG_COUNT 11u
#define SDO_DIAG_PAGE_RESET 29u
#define SDO_MAX_ENTRIES 384u
#define SDO_LOG_QUEUE 32u
#define SDO_LOG_EVENTS 10u
#define SDO_TABLE_MAX_POINTS 32u
#define SDO_TABLE_MAX_BYTES (4u + SDO_TABLE_MAX_POINTS * 8u)
#define DIAGNOSTICS_WORDS 47u

typedef struct {
    uint32_t magic, version, boot, size;
    uint32_t request[16];
    uint32_t response[64];
    uint32_t reserved[44];
} SdoMailbox;

_Static_assert(sizeof(SdoMailbox) == 512, "sdo mailbox ABI");

typedef struct {
    uint16_t id;
    uint8_t type, flags;
    const char *name, *group, *unit;
    float minimum, maximum, default_value;
} SdoDefinition;

typedef struct {
    uint32_t uptime_lo, uptime_hi;
    uint16_t slot;
    uint8_t kind;
    uint8_t reserved;
} SdoLogFaultEvent;

typedef struct {
    uint64_t uptime_us, powered_us, enabled_us;
    uint32_t boot;
    SdoLogFaultEvent events[SDO_LOG_EVENTS];
    uint8_t event_count;
    uint16_t error_code;
    uint32_t unexpected, gaps, dropped, kind, torque_reason;
} SdoLogEntry;

typedef struct {
    uint32_t background_busy_bp;
    uint32_t background_peak_us;
    uint32_t background_skipped;
    uint32_t communication_skipped;
    uint32_t communication_hz;
    bool valid;
} SdoCpuLoad;

typedef struct {
    SdoStore store, calibration_store, fault_store;
    uint32_t backup_faults[FAULT_WORD_COUNT], backup_warnings[FAULT_WORD_COUNT];
    uint32_t backup_error, backup_context;
    uint32_t completed_calibrations;
    uint64_t backup_uptime_us, backup_powered_us, backup_enabled_us, backup_log_saved_us;
    uint32_t backup_uptime_sample_us;
    uint32_t backup_unexpected, backup_time_gaps, backup_log_dropped;
    uint32_t backup_torque_reason;
    uint16_t backup_error_code;
    SdoLogFaultEvent backup_events[SDO_LOG_EVENTS];
    uint8_t backup_event_count;
    SdoLogEntry backup_log_queue[SDO_LOG_QUEUE];
    unsigned backup_log_head, backup_log_count;
    bool backup_log_enabled, backup_log_requested, backup_log_armed;
    bool backup_log_preparing, backup_log_writing, backup_log_overflow, backup_zero_pending;
    bool calibration_seen, backup_calibration_pending;
    bool torque_zero_seen, friction_seen, backup_friction_pending;
    bool harmonic_reducer_torque_ripple_seen, backup_harmonic_reducer_torque_ripple_pending;
    bool backup_cogging_pending;
    bool backup_friction_limit_pending, backup_harmonic_reducer_torque_ripple_limit_pending,
        backup_cogging_limit_pending;
    float backup_harmonic_reducer_torque_harmonic[2 + HARMONIC_REDUCER_TORQUE_HARMONIC_TERMS];
    float backup_observed[5], backup_migrated[12];
    TorqueResidualModel backup_residual, review_residual;
    bool backup_torque_zero_pending, backup_residual_pending;
    bool backup_sdo_pending, backup_sdo_saving;
    FrictionConfig review_friction;
    FrictionTable review_table, backup_table;
    HarmonicReducerTorqueHarmonicConfig review_harmonic_reducer_torque_harmonic;
    CoggingConfig review_cogging, backup_cogging;
    float review_position_offset_rad, review_zero_nm;
    float review_alignment[5];
    uint32_t review_faults, review_policy_faults, review_completed;
    bool review_hold, review_awaiting, review_snapshot_valid, review_position_zero;
    bool review_commit_pending, review_discard_pending;
    uint32_t diagnostics[DIAGNOSTICS_WORDS];
    EncoderCalibrationReport gw_calibration_report;
    SdoCpuLoad cpu_load;
    SdoDefinition definitions[SDO_MAX_ENTRIES];
    float saved[SDO_MAX_ENTRIES];
    float values[SDO_MAX_ENTRIES];
    float observed[SDO_MAX_ENTRIES];
    bool edited[SDO_MAX_ENTRIES];
    bool reset_to_default[SDO_MAX_ENTRIES];
    bool rejected[SDO_MAX_ENTRIES];
    unsigned count;
    uint32_t boot, revision, saved_revision;
    uint32_t observed_config_crc, observed_config_fnv;
    bool observed_config_valid;
    uint8_t config_poll_divider;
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
    TorqueCalibration torque_table, saved_torque_table;
    StallCurve stall_table, saved_stall_table;
    uint32_t table_staged_id, table_staged_len;
    uint8_t table_staging[SDO_TABLE_MAX_BYTES];
    uint8_t buffer[SDO_DATA_MAX];
} SdoService;

void sdo_init(SdoService *, DriveState *, const DriveConfig *, FlashStorage, uint32_t boot);
void sdo_mailbox_init(SdoService *, volatile SdoMailbox *);

void sdo_service(SdoService *,
                 DriveState *,
                 const DriveConfig *,
                 volatile SdoMailbox *,
                 unsigned client,
                 uint32_t owner,
                 uint32_t applied_revision,
                 bool authorized,
                 bool disabled);
bool sdo_saving(const SdoService *);
bool sdo_control_saving(const SdoService *);
void sdo_guard_power(SdoService *, DriveCommand *, bool idle, bool feedback_ready);
void sdo_backup_init(SdoService *, DriveState *, const DriveConfig *);
void sdo_backup_service(SdoService *, DriveState *, bool disabled);
void sdo_backup_poll(SdoService *);
void sdo_backup_response(SdoService *, uint32_t response[64], const uint32_t request[16]);

#endif
