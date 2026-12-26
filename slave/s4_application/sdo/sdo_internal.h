#ifndef SDO_INTERNAL_H
#define SDO_INTERNAL_H

#include "sdo.h"
#include <string.h>

enum {
    SDO_OK = 1,
    SDO_UNSUPPORTED = 2,
    SDO_INVALID = 3,
    SDO_BUSY = 4,
    SDO_CONFLICT = 5,
    SDO_STORAGE_ERROR = 6,
    SDO_READONLY = 7,
    SDO_STALE = 8
};

enum {
    SDO_OP_DESCRIBE = 1,
    SDO_OP_WRITE = 2,
    SDO_OP_SAVE = 3,
    SDO_OP_RESTORE = 4,
    SDO_OP_DEFAULTS = 5,
    SDO_OP_INFO = 6,
    SDO_OP_APPLY = 7,
    SDO_OP_DIAGNOSTICS = 8,
    SDO_OP_HISTORY = 9,
    SDO_OP_HISTORY_READ = 10,
    SDO_OP_FRICTION = 11,
    SDO_OP_TUNE = 12,
    SDO_OP_STARTUP_SOUND = 13,
    SDO_OP_TABLE = 14
};

enum {
    SDO_TABLE_OP_READ = 0,
    SDO_TABLE_OP_STAGE = 1,
    SDO_TABLE_OP_COMMIT = 2
};

enum {
    SDO_TORQUE_TABLE_ID = 0x1501u,
    SDO_STALL_TABLE_ID = 0x1601u
};

enum {
    STARTUP_SOUND_OP_INFO = 0,
    STARTUP_SOUND_OP_STAGE = 1,
    STARTUP_SOUND_OP_COMMIT = 2,
    STARTUP_SOUND_OP_SET_ENABLED = 3,
    STARTUP_SOUND_OP_CLEAR = 4,
    STARTUP_SOUND_OP_PREVIEW = 5
};

enum {
    SDO_TYPE_FLOAT32 = 1,
    SDO_TYPE_BOOLEAN = 2,
    SDO_TYPE_CURVE = 6,
    SDO_FLAG_DISABLED = 1,
    SDO_FLAG_CALIBRATION = 2,
    SDO_FLAG_READ_ONLY = 4,
    SDO_FLAG_INTEGER = 8,
    SDO_FLAG_LIVE = 16,
    SDO_FLAG_REBOOT = 32,
    SDO_FLAG_MODIFIED = 64
};

static inline uint32_t sdo_float_bits(float value) {
    uint32_t v;
    memcpy(&v, &value, 4);
    return v;
}

static inline float sdo_float_value(uint32_t v) {
    float value;
    memcpy(&value, &v, 4);
    return value;
}

static inline uint32_t sdo_encode(const SdoDefinition *definition, float v) {
    return definition->type == SDO_TYPE_BOOLEAN ? (v != 0) : sdo_float_bits(v);
}

static inline float sdo_decode(const SdoDefinition *definition, uint32_t v) {
    return definition->type == SDO_TYPE_BOOLEAN ? (float)v : sdo_float_value(v);
}

static inline unsigned sdo_lower_bound(const SdoService *sdo, uint32_t id) {
    unsigned lo = 0u, hi = sdo->count;
    while (lo < hi) {
        const unsigned mid = lo + (hi - lo) / 2u;
        if (sdo->definitions[mid].id < id)
            lo = mid + 1u;
        else
            hi = mid;
    }
    return lo;
}

static inline unsigned sdo_find_entry(const SdoService *sdo, uint32_t id) {
    const unsigned idx = sdo_lower_bound(sdo, id);
    return (idx < sdo->count && sdo->definitions[idx].id == id) ? idx : sdo->count;
}

extern DriveConfig sdo_scratch_candidate;
void sdo_catalog_init(SdoService *, const DriveConfig *);
bool sdo_calibration_value(uint32_t id);
bool sdo_curve_id(uint32_t id);
bool sdo_torque_table_equal(const TorqueCalibration *a, const TorqueCalibration *b);
bool sdo_stall_table_equal(const StallCurve *a, const StallCurve *b);
uint32_t sdo_torque_table_encode(const TorqueCalibration *table, uint8_t *out);
uint32_t sdo_stall_table_encode(const StallCurve *table, uint8_t *out);
bool sdo_torque_table_decode(const uint8_t *blob, uint32_t bytes, TorqueCalibration *out);
bool sdo_stall_table_decode(const uint8_t *blob, uint32_t bytes, StallCurve *out);
bool sdo_model_complete(const SdoStore *, uint32_t first, uint32_t last);
const SdoStore *sdo_value_store(const SdoService *, uint32_t id);
uint32_t sdo_snapshot_copy(const SdoService *, uint8_t *);
uint32_t sdo_snapshot_copy_filtered(const SdoService *, uint8_t *, bool skip_startup_sound);
uint32_t sdo_startup_sound_free_bytes(const SdoService *);
void sdo_startup_sound_load(const SdoStore *, DriveState *, bool arm_pending);
void sdo_backup_open(SdoService *, const DriveConfig *, FlashStorage);
uint32_t sdo_calibration_context(const DriveConfig *limits, const DriveConfig *config);
float sdo_config_value(const DriveConfig *, uint32_t id);
void sdo_config_assign(DriveConfig *, uint32_t id, float value);
bool sdo_value_valid(const SdoDefinition *, float value);
bool sdo_config_valid(const DriveConfig *);
void sdo_config_apply(DriveState *, const DriveConfig *);
void sdo_log_init(SdoService *);
bool sdo_prepare_power(SdoService *, bool requested, bool idle);
void sdo_log_capture(SdoService *, const DriveState *, uint32_t now);
void sdo_log_service(SdoService *, bool disabled);
void sdo_log_poll(SdoService *);
void sdo_respond(
    SdoService *, const DriveState *, volatile SdoMailbox *, unsigned client, uint32_t status);

#endif
