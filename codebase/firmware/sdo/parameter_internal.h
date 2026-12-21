#ifndef ABD_SDO_PARAMETER_INTERNAL_H
#define ABD_SDO_PARAMETER_INTERNAL_H

#include "parameters.h"
#include <string.h>

enum {
    PARAMETER_OK = 1,
    PARAMETER_UNSUPPORTED = 2,
    PARAMETER_INVALID = 3,
    PARAMETER_BUSY = 4,
    PARAMETER_CONFLICT = 5,
    PARAMETER_STORAGE_ERROR = 6,
    PARAMETER_READONLY = 7,
    PARAMETER_STALE = 8
};

enum {
    PARAMETER_DESCRIBE = 1,
    PARAMETER_WRITE = 2,
    PARAMETER_SAVE = 3,
    PARAMETER_RESTORE = 4,
    PARAMETER_DEFAULTS = 5,
    PARAMETER_INFO = 6,
    PARAMETER_APPLY = 7,
    PARAMETER_DIAGNOSTICS = 8,
    PARAMETER_HISTORY = 9,
    PARAMETER_HISTORY_READ = 10,
    PARAMETER_FRICTION = 11,
    PARAMETER_TUNE = 12,
    PARAMETER_STARTUP_SOUND = 13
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
    PARAMETER_FLOAT32 = 1,
    PARAMETER_BOOLEAN = 2,
    PARAMETER_DISABLED = 1,
    PARAMETER_CALIBRATION = 2,
    PARAMETER_READ_ONLY = 4,
    PARAMETER_INTEGER = 8,
    PARAMETER_REBOOT = 32
};

static inline uint32_t parameter_float_bits(float value) {
    uint32_t v;
    memcpy(&v, &value, 4);
    return v;
}

static inline float parameter_float_value(uint32_t v) {
    float value;
    memcpy(&value, &v, 4);
    return value;
}

static inline uint32_t parameter_encode(const ParameterDefinition *definition, float v) {
    return definition->type == PARAMETER_BOOLEAN ? (v != 0) : parameter_float_bits(v);
}

static inline float parameter_decode(const ParameterDefinition *definition, uint32_t v) {
    return definition->type == PARAMETER_BOOLEAN ? (float)v : parameter_float_value(v);
}

void parameter_catalog_init(Parameters *, const DriveConfig *);
bool parameter_calibration_value(uint32_t id);
bool parameter_model_complete(const ParameterStore *, uint32_t first, uint32_t last);
const ParameterStore *parameter_value_store(const Parameters *, uint32_t id);
uint32_t parameter_snapshot_copy(const Parameters *, uint8_t *, bool output_axis);
uint32_t parameter_startup_sound_free_bytes(const Parameters *, bool output_axis);
void parameter_startup_sound_load(const ParameterStore *, DriveState *, bool arm_pending);
void parameters_backup_open(Parameters *, const DriveConfig *, ParameterStorage);
uint32_t parameter_calibration_context(const DriveConfig *limits, const DriveConfig *config);
float parameter_config_value(const DriveConfig *, uint32_t id);
void parameter_config_assign(DriveConfig *, uint32_t id, float value);
bool parameter_value_valid(const ParameterDefinition *, float value);
bool parameter_config_valid(const DriveConfig *);
void parameter_config_apply(DriveState *, const DriveConfig *);
void parameter_log_init(Parameters *);
bool parameters_prepare_power(Parameters *, bool requested, bool idle);
void parameter_log_capture(Parameters *, const DriveState *, uint32_t now);
void parameter_log_service(Parameters *, bool disabled);
void parameter_log_poll(Parameters *);
void parameters_respond(Parameters *,
                        const DriveState *,
                        volatile ParameterMailbox *,
                        unsigned client,
                        uint32_t status);

#endif
