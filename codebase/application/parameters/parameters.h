#ifndef PARAMETERS_H
#define PARAMETERS_H
#include "drive.h"
#include "parameter_store.h"
#define PARAMETER_MAGIC 0x31524150u
#define PARAMETER_MAX 9u
#define PARAMETER_MAILBOX_ADDRESS 0x38000800u
#define PARAMETER_ECAT_ADDRESS 0x38000a00u
/* RPC v1, little endian, IEEE CRC32. Separate from the legacy motor mailbox.
 * Header: magic/version/boot/size. Request (16 words): sequence, owner session,
 * op, ID (or descriptor ordinal), instance, type, value bits, expected revision,
 * boot, six zero words, CRC over the first 60 bytes. Publish sequence last.
 * Ops: describe=1, write=2, save=3, restore-saved=4, defaults=5, info=6, apply=7.
 * Apply batches: request ID=count (1..11), instance=CRC of count*16 bytes at
 * mailbox+336; each entry is ID/instance/type/value. Publish payload before
 * request sequence. All entries and derived gains commit together or none do.
 * Response (64 words): sequence/status/boot/revision/saved-revision/count/flags,
 * ID/instance/type/apply-flags/value/saved/default/minimum/maximum;
 * group[32], name[64], unit[16], owner session, request CRC, zero padding, CRC.
 * Types: 1=f32, 2=boolean encoded as u32 0/1. Apply bit 0=disabled only.
 * Storage flags: available=1, readonly-format=2, dirty=4, rejected-fields=8.
 * IDs/instances/types/units never change meaning. Retired IDs are never reused.
 * New semantics get new IDs and explicit generation-aware migrations; schema
 * ordinals are discovery cursors only and must never be persisted as keys.
 * J-Link is implemented; the second address is reserved for a future transport.
 */
typedef struct {
    uint32_t magic, version, boot, size;
    uint32_t request[16];
    uint32_t response[64];
    uint32_t reserved[44];
} ParameterMailbox;
_Static_assert(sizeof(ParameterMailbox) == 512, "parameter mailbox ABI");
typedef struct {
    uint32_t id, type, flags;
    const char *name, *group, *unit;
    float minimum, maximum, default_value;
} ParameterDefinition;
typedef struct {
    ParameterStore store;
    ParameterDefinition definitions[PARAMETER_MAX];
    float saved[PARAMETER_MAX];
    float values[PARAMETER_MAX];
    float observed[PARAMETER_MAX];
    bool edited[PARAMETER_MAX];
    bool reset_to_default[PARAMETER_MAX];
    unsigned count;
    uint32_t boot, revision, saved_revision, rejected;
    uint32_t requests[2][16];
    uint32_t sequence[2];
    int save_client;
    uint8_t buffer[PARAMETER_DATA_MAX];
} Parameters;
void parameters_init(Parameters *, DriveState *, const DriveConfig *, ParameterStorage, uint32_t boot);
void parameters_mailbox_init(Parameters *, volatile ParameterMailbox *);
/* Run after drive_setpoint publication. Pass applied_revision only once both
 * current ISR and background control have consumed that revision (0 otherwise).
 * Requests apply on the next publication; acknowledgement waits for consumption. */
void parameters_service(Parameters *, DriveState *, const DriveConfig *, volatile ParameterMailbox *,
                        unsigned client, uint32_t owner, uint32_t applied_revision, bool authorized, bool disabled);
bool parameters_saving(const Parameters *);
#endif
